use std::sync::Arc;

use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

use kateway_auth::KeyPair;
use kateway_config::ControlPlaneConfig;

// We need to access internal modules, so we'll test via the HTTP API directly.

/// Create a test app with an in-memory SQLite database.
async fn test_app() -> (axum::Router, Arc<kateway_control::state::AppState>) {
    let config: ControlPlaneConfig = serde_yaml::from_str(
        r#"
controlPlane:
  listen: ":0"
  tls:
    cert: /tmp/test.crt
    key: /tmp/test.key
  auth:
    tokenLifetime: 12h
    signingKey: /tmp/test-signing.key
  storage:
    driver: sqlite
    dsn: "sqlite::memory:"
"#,
    )
    .unwrap();

    let kp = KeyPair::generate();

    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();

    kateway_control::db::migrate(&pool).await.unwrap();
    kateway_control::db::ensure_bootstrap_admin(&pool).await.unwrap();

    let state = Arc::new(kateway_control::state::AppState::new(
        config,
        kp.signing,
        pool,
    ));

    let app = kateway_control::api::router(state.clone());
    (app, state)
}

/// Login as the bootstrap admin and return the token.
async fn admin_login(app: &axum::Router) -> String {
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    json!({"username": "admin@kateway.local", "password": "admin"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(resp.status(), StatusCode::OK);
    let body = parse_body(resp).await;
    body["token"].as_str().unwrap().to_string()
}

async fn parse_body(resp: axum::response::Response) -> Value {
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

fn authed_request(method: &str, uri: &str, token: &str, body: Option<Value>) -> Request<axum::body::Body> {
    let builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json");

    if let Some(b) = body {
        builder.body(axum::body::Body::from(b.to_string())).unwrap()
    } else {
        builder.body(axum::body::Body::empty()).unwrap()
    }
}

// --- Health ---

#[tokio::test]
async fn health_check() {
    let (app, _) = test_app().await;
    let resp = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/healthz")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = parse_body(resp).await;
    assert_eq!(body["status"], "ok");
}

// --- Auth ---

#[tokio::test]
async fn login_success() {
    let (app, _) = test_app().await;
    let token = admin_login(&app).await;
    assert!(!token.is_empty());
}

#[tokio::test]
async fn login_wrong_password() {
    let (app, _) = test_app().await;
    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    json!({"username": "admin@kateway.local", "password": "wrong"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn login_nonexistent_user() {
    let (app, _) = test_app().await;
    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    json!({"username": "nobody@example.com", "password": "test"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn userinfo() {
    let (app, _) = test_app().await;
    let token = admin_login(&app).await;
    let resp = app
        .oneshot(authed_request("GET", "/api/v1/auth/userinfo", &token, None))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = parse_body(resp).await;
    assert_eq!(body["email"], "admin@kateway.local");
    assert!(body["roles"].as_array().unwrap().contains(&json!("admin")));
}

#[tokio::test]
async fn unauthenticated_request_rejected() {
    let (app, _) = test_app().await;
    let resp = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/auth/userinfo")
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);
}

// --- Users ---

#[tokio::test]
async fn user_crud() {
    let (app, _) = test_app().await;
    let token = admin_login(&app).await;

    // Create user
    let resp = app
        .clone()
        .oneshot(authed_request(
            "POST",
            "/api/v1/users",
            &token,
            Some(json!({
                "name": "Alice",
                "email": "alice@example.com",
                "roles": []
            })),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let body = parse_body(resp).await;
    let user_id = body["id"].as_str().unwrap().to_string();
    assert_eq!(body["name"], "Alice");

    // List users
    let resp = app
        .clone()
        .oneshot(authed_request("GET", "/api/v1/users", &token, None))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = parse_body(resp).await;
    let users = body["users"].as_array().unwrap();
    assert!(users.len() >= 2); // admin + alice

    // Get user
    let resp = app
        .clone()
        .oneshot(authed_request(
            "GET",
            &format!("/api/v1/users/{user_id}"),
            &token,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = parse_body(resp).await;
    assert_eq!(body["name"], "Alice");

    // Update user
    let resp = app
        .clone()
        .oneshot(authed_request(
            "PUT",
            &format!("/api/v1/users/{user_id}"),
            &token,
            Some(json!({"name": "Alice Smith"})),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);

    // Verify update
    let resp = app
        .clone()
        .oneshot(authed_request(
            "GET",
            &format!("/api/v1/users/{user_id}"),
            &token,
            None,
        ))
        .await
        .unwrap();
    let body = parse_body(resp).await;
    assert_eq!(body["name"], "Alice Smith");

    // Delete user (soft delete)
    let resp = app
        .clone()
        .oneshot(authed_request(
            "DELETE",
            &format!("/api/v1/users/{user_id}"),
            &token,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);

    // Verify deleted user is not returned
    let resp = app
        .clone()
        .oneshot(authed_request(
            "GET",
            &format!("/api/v1/users/{user_id}"),
            &token,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn duplicate_email_rejected() {
    let (app, _) = test_app().await;
    let token = admin_login(&app).await;

    let resp = app
        .clone()
        .oneshot(authed_request(
            "POST",
            "/api/v1/users",
            &token,
            Some(json!({
                "name": "Bob",
                "email": "bob@example.com",
                "roles": []
            })),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);

    // Same email again
    let resp = app
        .clone()
        .oneshot(authed_request(
            "POST",
            "/api/v1/users",
            &token,
            Some(json!({
                "name": "Bob2",
                "email": "bob@example.com",
                "roles": []
            })),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CONFLICT);
}

// --- Roles ---

#[tokio::test]
async fn role_crud() {
    let (app, _) = test_app().await;
    let token = admin_login(&app).await;

    // Create role
    let resp = app
        .clone()
        .oneshot(authed_request(
            "POST",
            "/api/v1/roles",
            &token,
            Some(json!({
                "name": "developer",
                "max_session_duration_secs": 14400,
                "cluster_policies": [{
                    "cluster": "prod",
                    "namespaces": ["app-*"],
                    "rules": [{"group": "", "resources": ["pods"], "verbs": ["get", "list"]}]
                }],
                "server_policies": []
            })),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);

    // List roles
    let resp = app
        .clone()
        .oneshot(authed_request("GET", "/api/v1/roles", &token, None))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = parse_body(resp).await;
    let roles = body["roles"].as_array().unwrap();
    assert!(roles.iter().any(|r| r["name"] == "developer"));

    // Get role
    let resp = app
        .clone()
        .oneshot(authed_request("GET", "/api/v1/roles/developer", &token, None))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = parse_body(resp).await;
    assert_eq!(body["max_session_duration_secs"], 14400);

    // Update role
    let resp = app
        .clone()
        .oneshot(authed_request(
            "PUT",
            "/api/v1/roles/developer",
            &token,
            Some(json!({"max_session_duration_secs": 7200})),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);

    // Delete role
    let resp = app
        .clone()
        .oneshot(authed_request("DELETE", "/api/v1/roles/developer", &token, None))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);

    // Verify deleted
    let resp = app
        .clone()
        .oneshot(authed_request("GET", "/api/v1/roles/developer", &token, None))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn cannot_delete_role_assigned_to_user() {
    let (app, _) = test_app().await;
    let token = admin_login(&app).await;

    // admin role is assigned to bootstrap admin — can't delete
    let resp = app
        .oneshot(authed_request("DELETE", "/api/v1/roles/admin", &token, None))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CONFLICT);
}

// --- Clusters ---

#[tokio::test]
async fn cluster_crud() {
    let (app, _) = test_app().await;
    let token = admin_login(&app).await;

    // Create cluster
    let resp = app
        .clone()
        .oneshot(authed_request(
            "POST",
            "/api/v1/clusters",
            &token,
            Some(json!({
                "name": "prod",
                "proxy_endpoint": "https://proxy.prod.example.com:6443",
                "proxy_ca": "dGVzdC1jYQ=="
            })),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let body = parse_body(resp).await;
    let join_token = body["join_token"].as_str().unwrap();
    assert!(!join_token.is_empty());

    // List clusters (authenticated, not admin-only)
    let resp = app
        .clone()
        .oneshot(authed_request("GET", "/api/v1/clusters", &token, None))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = parse_body(resp).await;
    let clusters = body["clusters"].as_array().unwrap();
    assert_eq!(clusters.len(), 1);
    assert_eq!(clusters[0]["name"], "prod");
    assert_eq!(clusters[0]["proxy_status"], "unknown"); // no proxy heartbeat yet

    // Get cluster
    let resp = app
        .clone()
        .oneshot(authed_request("GET", "/api/v1/clusters/prod", &token, None))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // Update cluster
    let resp = app
        .clone()
        .oneshot(authed_request(
            "PUT",
            "/api/v1/clusters/prod",
            &token,
            Some(json!({"proxy_endpoint": "https://new-proxy.prod.example.com:6443"})),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);

    // Rotate join token
    let resp = app
        .clone()
        .oneshot(authed_request(
            "POST",
            "/api/v1/clusters/prod/rotate-join-token",
            &token,
            None,
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = parse_body(resp).await;
    let new_token = body["join_token"].as_str().unwrap();
    assert!(!new_token.is_empty());
    assert_ne!(new_token, join_token);

    // Delete cluster
    let resp = app
        .clone()
        .oneshot(authed_request("DELETE", "/api/v1/clusters/prod", &token, None))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);
}

// --- Token generation ---

#[tokio::test]
async fn generate_token_for_user() {
    let (app, _) = test_app().await;
    let token = admin_login(&app).await;

    // Create a user first
    let resp = app
        .clone()
        .oneshot(authed_request(
            "POST",
            "/api/v1/users",
            &token,
            Some(json!({
                "name": "Dev User",
                "email": "dev@example.com",
                "roles": []
            })),
        ))
        .await
        .unwrap();
    let body = parse_body(resp).await;
    let user_id = body["id"].as_str().unwrap().to_string();

    // Generate token for that user
    let resp = app
        .clone()
        .oneshot(authed_request(
            "POST",
            "/api/v1/auth/token",
            &token,
            Some(json!({"user_id": user_id})),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = parse_body(resp).await;
    let user_token = body["token"].as_str().unwrap();
    assert!(!user_token.is_empty());

    // The generated token should work for userinfo
    let resp = app
        .clone()
        .oneshot(authed_request("GET", "/api/v1/auth/userinfo", user_token, None))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = parse_body(resp).await;
    assert_eq!(body["email"], "dev@example.com");
}

// --- Non-admin access ---

#[tokio::test]
async fn non_admin_cannot_access_admin_routes() {
    let (app, _) = test_app().await;
    let admin_token = admin_login(&app).await;

    // Create non-admin user with a password
    let resp = app
        .clone()
        .oneshot(authed_request(
            "POST",
            "/api/v1/users",
            &admin_token,
            Some(json!({
                "name": "Regular User",
                "email": "user@example.com",
                "password": "userpass",
                "roles": []
            })),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);

    // Login as non-admin
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/login")
                .header("content-type", "application/json")
                .body(axum::body::Body::from(
                    json!({"username": "user@example.com", "password": "userpass"}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = parse_body(resp).await;
    let user_token = body["token"].as_str().unwrap();

    // Can access authenticated routes
    let resp = app
        .clone()
        .oneshot(authed_request("GET", "/api/v1/auth/userinfo", user_token, None))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // Cannot access admin routes
    let resp = app
        .clone()
        .oneshot(authed_request("GET", "/api/v1/users", user_token, None))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    let resp = app
        .clone()
        .oneshot(authed_request("GET", "/api/v1/roles", user_token, None))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);
}
