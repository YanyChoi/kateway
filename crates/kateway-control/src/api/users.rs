use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db;
use crate::error::AppError;
use crate::state::AppState;

#[derive(Serialize)]
pub struct UserResponse {
    pub id: String,
    pub name: String,
    pub email: String,
    pub roles: Vec<String>,
    pub created_at: String,
}

#[derive(Serialize)]
pub struct UsersListResponse {
    pub users: Vec<UserResponse>,
}

pub async fn list_users(
    State(state): State<Arc<AppState>>,
) -> Result<Json<UsersListResponse>, AppError> {
    let users = db::list_users(&state.db).await?;
    let mut result = Vec::with_capacity(users.len());
    for user in users {
        let roles = db::get_user_roles(&state.db, &user.id).await?;
        result.push(UserResponse {
            id: user.id,
            name: user.name,
            email: user.email,
            roles,
            created_at: user.created_at,
        });
    }
    Ok(Json(UsersListResponse { users: result }))
}

#[derive(Deserialize)]
pub struct CreateUserRequest {
    pub name: String,
    pub email: String,
    pub password: Option<String>,
    pub roles: Vec<String>,
}

pub async fn create_user(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CreateUserRequest>,
) -> Result<(StatusCode, Json<UserResponse>), AppError> {
    let id = Uuid::new_v4().to_string();
    let password_hash = req
        .password
        .as_deref()
        .map(db::hash_password)
        .transpose()
        .map_err(|e| AppError::Internal(format!("failed to hash password: {e}")))?;

    db::create_user(&state.db, &id, &req.name, &req.email, password_hash.as_deref()).await?;
    db::set_user_roles(&state.db, &id, &req.roles).await?;

    Ok((StatusCode::CREATED, Json(UserResponse {
        id,
        name: req.name,
        email: req.email,
        roles: req.roles,
        created_at: chrono::Utc::now().to_rfc3339(),
    })))
}

pub async fn get_user(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<UserResponse>, AppError> {
    let user = db::get_user(&state.db, &id).await?;
    let roles = db::get_user_roles(&state.db, &user.id).await?;
    Ok(Json(UserResponse {
        id: user.id,
        name: user.name,
        email: user.email,
        roles,
        created_at: user.created_at,
    }))
}

#[derive(Deserialize)]
pub struct UpdateUserRequest {
    pub name: Option<String>,
    pub email: Option<String>,
    pub roles: Option<Vec<String>>,
}

pub async fn update_user(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(req): Json<UpdateUserRequest>,
) -> Result<StatusCode, AppError> {
    db::update_user(&state.db, &id, req.name.as_deref(), req.email.as_deref()).await?;
    if let Some(roles) = &req.roles {
        db::set_user_roles(&state.db, &id, roles).await?;
        state.bump_policy_version();
    }
    Ok(StatusCode::NO_CONTENT)
}

pub async fn delete_user(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<StatusCode, AppError> {
    db::delete_user(&state.db, &id).await?;
    Ok(StatusCode::NO_CONTENT)
}
