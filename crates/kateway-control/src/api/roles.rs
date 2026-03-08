use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use serde::{Deserialize, Serialize};

use kateway_rbac::{ClusterPolicy, ServerPolicy};

use crate::db;
use crate::error::AppError;
use crate::state::AppState;

#[derive(Serialize)]
pub struct RoleResponse {
    pub name: String,
    pub max_session_duration_secs: Option<i64>,
    pub cluster_policies: Vec<ClusterPolicy>,
    pub server_policies: Vec<ServerPolicy>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Serialize)]
pub struct RolesListResponse {
    pub roles: Vec<RoleResponse>,
}

fn row_to_response(row: db::RoleRow) -> Result<RoleResponse, AppError> {
    let cluster_policies: Vec<ClusterPolicy> = serde_json::from_str(&row.cluster_policies)
        .map_err(|e| AppError::Internal(format!("corrupt cluster_policies JSON: {e}")))?;
    let server_policies: Vec<ServerPolicy> = serde_json::from_str(&row.server_policies)
        .map_err(|e| AppError::Internal(format!("corrupt server_policies JSON: {e}")))?;
    Ok(RoleResponse {
        name: row.name,
        max_session_duration_secs: row.max_session_duration_secs,
        cluster_policies,
        server_policies,
        created_at: row.created_at,
        updated_at: row.updated_at,
    })
}

pub async fn list_roles(
    State(state): State<Arc<AppState>>,
) -> Result<Json<RolesListResponse>, AppError> {
    let rows = db::list_roles(&state.db).await?;
    let roles = rows.into_iter().map(row_to_response).collect::<Result<Vec<_>, _>>()?;
    Ok(Json(RolesListResponse { roles }))
}

pub async fn get_role(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
) -> Result<Json<RoleResponse>, AppError> {
    let row = db::get_role(&state.db, &name).await?;
    Ok(Json(row_to_response(row)?))
}

#[derive(Deserialize)]
pub struct CreateRoleRequest {
    pub name: String,
    pub max_session_duration_secs: Option<i64>,
    pub cluster_policies: Vec<ClusterPolicy>,
    pub server_policies: Vec<ServerPolicy>,
}

pub async fn create_role(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CreateRoleRequest>,
) -> Result<StatusCode, AppError> {
    let cp = serde_json::to_string(&req.cluster_policies)
        .map_err(|e| AppError::Internal(format!("failed to serialize cluster_policies: {e}")))?;
    let sp = serde_json::to_string(&req.server_policies)
        .map_err(|e| AppError::Internal(format!("failed to serialize server_policies: {e}")))?;

    db::create_role(&state.db, &req.name, req.max_session_duration_secs, &cp, &sp).await?;
    state.bump_policy_version();
    Ok(StatusCode::CREATED)
}

#[derive(Deserialize)]
pub struct UpdateRoleRequest {
    pub max_session_duration_secs: Option<Option<i64>>,
    pub cluster_policies: Option<Vec<ClusterPolicy>>,
    pub server_policies: Option<Vec<ServerPolicy>>,
}

pub async fn update_role(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Json(req): Json<UpdateRoleRequest>,
) -> Result<StatusCode, AppError> {
    let cp = req.cluster_policies
        .as_ref()
        .map(|v| serde_json::to_string(v))
        .transpose()
        .map_err(|e| AppError::Internal(format!("failed to serialize cluster_policies: {e}")))?;

    let sp = req.server_policies
        .as_ref()
        .map(|v| serde_json::to_string(v))
        .transpose()
        .map_err(|e| AppError::Internal(format!("failed to serialize server_policies: {e}")))?;

    db::update_role(
        &state.db,
        &name,
        req.max_session_duration_secs,
        cp.as_deref(),
        sp.as_deref(),
    )
    .await?;
    state.bump_policy_version();
    Ok(StatusCode::NO_CONTENT)
}

pub async fn delete_role(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
) -> Result<StatusCode, AppError> {
    db::delete_role(&state.db, &name).await?;
    state.bump_policy_version();
    Ok(StatusCode::NO_CONTENT)
}
