use std::sync::Arc;

use axum::extract::{Extension, Path, State};
use axum::http::StatusCode;
use axum::Json;
use serde::{Deserialize, Serialize};

use crate::db;
use crate::error::AppError;
use crate::state::AppState;

use super::middleware::AuthUser;

#[derive(Serialize)]
pub struct ClusterResponse {
    pub name: String,
    pub proxy_endpoint: String,
    pub proxy_ca: String,
    pub proxy_status: String,
    pub last_heartbeat: Option<String>,
    pub created_at: String,
}

#[derive(Serialize)]
pub struct ClustersListResponse {
    pub clusters: Vec<ClusterResponse>,
}

pub async fn list_clusters(
    State(state): State<Arc<AppState>>,
    Extension(auth): Extension<AuthUser>,
) -> Result<Json<ClustersListResponse>, AppError> {
    let rows = db::list_clusters(&state.db).await?;
    let user_roles = &auth.claims.roles;
    let all_roles = db::list_roles(&state.db).await?;

    // Filter clusters by user's role-based access
    let accessible_clusters: Vec<String> = all_roles
        .iter()
        .filter(|r| user_roles.contains(&r.name))
        .flat_map(|r| {
            let policies: Vec<kateway_rbac::ClusterPolicy> =
                serde_json::from_str(&r.cluster_policies).unwrap_or_default();
            policies.into_iter().map(|p| p.cluster)
        })
        .collect();

    let is_admin = user_roles.contains(&"admin".to_string());

    let mut clusters = Vec::new();
    for row in rows {
        if !is_admin && !accessible_clusters.iter().any(|c| *c == "*" || *c == row.name) {
            continue;
        }
        let proxy = db::get_proxy_status_for_cluster(&state.db, &row.name).await?;
        clusters.push(ClusterResponse {
            name: row.name,
            proxy_endpoint: row.proxy_endpoint,
            proxy_ca: row.proxy_ca,
            proxy_status: proxy.as_ref().map(|p| p.status.clone()).unwrap_or_else(|| "unknown".into()),
            last_heartbeat: proxy.map(|p| p.last_heartbeat),
            created_at: row.created_at,
        });
    }
    Ok(Json(ClustersListResponse { clusters }))
}

pub async fn get_cluster(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
) -> Result<Json<ClusterResponse>, AppError> {
    let row = db::get_cluster(&state.db, &name).await?;
    let proxy = db::get_proxy_status_for_cluster(&state.db, &name).await?;
    Ok(Json(ClusterResponse {
        name: row.name,
        proxy_endpoint: row.proxy_endpoint,
        proxy_ca: row.proxy_ca,
        proxy_status: proxy.as_ref().map(|p| p.status.clone()).unwrap_or_else(|| "unknown".into()),
        last_heartbeat: proxy.map(|p| p.last_heartbeat),
        created_at: row.created_at,
    }))
}

#[derive(Deserialize)]
pub struct CreateClusterRequest {
    pub name: String,
    pub proxy_endpoint: String,
    pub proxy_ca: String,
}

#[derive(Serialize)]
pub struct CreateClusterResponse {
    pub name: String,
    pub proxy_endpoint: String,
    pub proxy_ca: String,
    pub join_token: String,
    pub created_at: String,
}

pub async fn create_cluster(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CreateClusterRequest>,
) -> Result<(StatusCode, Json<CreateClusterResponse>), AppError> {
    let join_token = generate_join_token();
    let token_hash = db::hash_password(&join_token)
        .map_err(|e| AppError::Internal(format!("failed to hash join token: {e}")))?;

    db::create_cluster(&state.db, &req.name, &req.proxy_endpoint, &req.proxy_ca, &token_hash).await?;

    Ok((StatusCode::CREATED, Json(CreateClusterResponse {
        name: req.name,
        proxy_endpoint: req.proxy_endpoint,
        proxy_ca: req.proxy_ca,
        join_token,
        created_at: chrono::Utc::now().to_rfc3339(),
    })))
}

#[derive(Deserialize)]
pub struct UpdateClusterRequest {
    pub proxy_endpoint: Option<String>,
    pub proxy_ca: Option<String>,
}

pub async fn update_cluster(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Json(req): Json<UpdateClusterRequest>,
) -> Result<StatusCode, AppError> {
    db::update_cluster(&state.db, &name, req.proxy_endpoint.as_deref(), req.proxy_ca.as_deref()).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn delete_cluster(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
) -> Result<StatusCode, AppError> {
    db::delete_cluster(&state.db, &name).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize)]
pub struct RotateJoinTokenResponse {
    pub join_token: String,
}

pub async fn rotate_join_token(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
) -> Result<Json<RotateJoinTokenResponse>, AppError> {
    let join_token = generate_join_token();
    let token_hash = db::hash_password(&join_token)
        .map_err(|e| AppError::Internal(format!("failed to hash join token: {e}")))?;
    db::update_join_token(&state.db, &name, &token_hash).await?;
    Ok(Json(RotateJoinTokenResponse { join_token }))
}

fn generate_join_token() -> String {
    let mut bytes = [0u8; 32];
    rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut bytes);
    base64::Engine::encode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, &bytes)
}
