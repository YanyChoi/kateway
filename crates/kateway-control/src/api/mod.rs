mod auth;
mod users;
mod roles;
mod clusters;
mod proxies;
pub mod middleware;

use std::sync::Arc;

use axum::Router;
use axum::routing::{get, post};

use crate::state::AppState;

pub fn router(state: Arc<AppState>) -> Router {
    let require_auth = axum::middleware::from_fn_with_state(state.clone(), middleware::require_auth);
    let require_admin =
        axum::middleware::from_fn_with_state(state.clone(), middleware::require_admin);

    Router::new()
        // Public
        .route("/api/v1/healthz", get(health))
        .route("/api/v1/auth/login", post(auth::login))
        // Authenticated
        .route(
            "/api/v1/auth/userinfo",
            get(auth::userinfo).route_layer(require_auth.clone()),
        )
        .route(
            "/api/v1/auth/token",
            post(auth::generate_token).route_layer(require_admin.clone()),
        )
        // Users (admin)
        .route(
            "/api/v1/users",
            get(users::list_users)
                .post(users::create_user)
                .route_layer(require_admin.clone()),
        )
        .route(
            "/api/v1/users/:id",
            get(users::get_user)
                .put(users::update_user)
                .delete(users::delete_user)
                .route_layer(require_admin.clone()),
        )
        // Roles (admin)
        .route(
            "/api/v1/roles",
            get(roles::list_roles)
                .post(roles::create_role)
                .route_layer(require_admin.clone()),
        )
        .route(
            "/api/v1/roles/:name",
            get(roles::get_role)
                .put(roles::update_role)
                .delete(roles::delete_role)
                .route_layer(require_admin.clone()),
        )
        // Clusters (mixed: GET is authenticated, mutations are admin)
        .route(
            "/api/v1/clusters",
            get(clusters::list_clusters)
                .route_layer(require_auth.clone())
                .post(clusters::create_cluster)
                .route_layer(require_admin.clone()),
        )
        .route(
            "/api/v1/clusters/:name",
            get(clusters::get_cluster)
                .route_layer(require_auth.clone())
                .put(clusters::update_cluster)
                .delete(clusters::delete_cluster)
                .route_layer(require_admin.clone()),
        )
        .route(
            "/api/v1/clusters/:name/rotate-join-token",
            post(clusters::rotate_join_token).route_layer(require_admin.clone()),
        )
        // Proxies (admin)
        .route(
            "/api/v1/proxies",
            get(proxies::list_proxies).route_layer(require_admin.clone()),
        )
        .with_state(state)
}

async fn health() -> axum::Json<serde_json::Value> {
    axum::Json(serde_json::json!({ "status": "ok" }))
}
