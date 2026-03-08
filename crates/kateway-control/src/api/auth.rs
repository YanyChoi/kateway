use std::sync::Arc;

use axum::extract::{Extension, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::Duration;
use serde::{Deserialize, Serialize};

use kateway_auth::{AccessToken, TokenClaims};

use crate::db;
use crate::error::AppError;
use crate::state::AppState;

use super::middleware::AuthUser;

#[derive(Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

#[derive(Serialize)]
pub struct TokenResponse {
    pub token: String,
    pub expires_at: String,
}

pub async fn login(
    State(state): State<Arc<AppState>>,
    Json(req): Json<LoginRequest>,
) -> Result<(StatusCode, Json<TokenResponse>), AppError> {
    // Look up user by email (username is email for Phase 1)
    let user = db::get_user_by_email(&state.db, &req.username)
        .await?
        .ok_or(AppError::Unauthorized)?;

    let password_hash = user.password.as_deref().ok_or(AppError::Unauthorized)?;
    if !db::verify_password(&req.password, password_hash)? {
        return Err(AppError::Unauthorized);
    }

    let roles = db::get_user_roles(&state.db, &user.id).await?;
    let (token, claims) = sign_token(&state, &user.id, roles)?;

    Ok((StatusCode::OK, Json(TokenResponse {
        token: token.as_str().to_string(),
        expires_at: claims.exp.to_rfc3339(),
    })))
}

#[derive(Deserialize)]
pub struct GenerateTokenRequest {
    pub user_id: String,
}

pub async fn generate_token(
    State(state): State<Arc<AppState>>,
    Extension(auth): Extension<AuthUser>,
    Json(req): Json<GenerateTokenRequest>,
) -> Result<(StatusCode, Json<TokenResponse>), AppError> {
    // Only admins can generate tokens (enforced by middleware)
    if !auth.claims.roles.contains(&"admin".to_string()) {
        return Err(AppError::Forbidden);
    }

    // Verify target user exists
    let _user = db::get_user(&state.db, &req.user_id).await?;
    let roles = db::get_user_roles(&state.db, &req.user_id).await?;
    let (token, claims) = sign_token(&state, &req.user_id, roles)?;

    Ok((StatusCode::OK, Json(TokenResponse {
        token: token.as_str().to_string(),
        expires_at: claims.exp.to_rfc3339(),
    })))
}

#[derive(Serialize)]
pub struct UserInfoResponse {
    pub id: String,
    pub name: String,
    pub email: String,
    pub roles: Vec<String>,
    pub token_expires_at: String,
}

pub async fn userinfo(
    State(state): State<Arc<AppState>>,
    Extension(auth): Extension<AuthUser>,
) -> Result<Json<UserInfoResponse>, AppError> {
    let user = db::get_user(&state.db, &auth.claims.sub).await?;
    let roles = db::get_user_roles(&state.db, &user.id).await?;

    Ok(Json(UserInfoResponse {
        id: user.id,
        name: user.name,
        email: user.email,
        roles,
        token_expires_at: auth.claims.exp.to_rfc3339(),
    }))
}

fn sign_token(
    state: &AppState,
    user_id: &str,
    roles: Vec<String>,
) -> Result<(AccessToken, TokenClaims), AppError> {
    let lifetime_str = &state.config.control_plane.auth.token_lifetime;
    let lifetime_hours: i64 = lifetime_str
        .trim_end_matches('h')
        .parse()
        .map_err(|_| AppError::Internal("invalid tokenLifetime config".into()))?;
    let lifetime = Duration::hours(lifetime_hours);

    // TODO: fetch max_session_duration_secs from each role and apply min()
    let claims = TokenClaims::new(user_id, roles, lifetime, &[]);
    let token = AccessToken::sign(&claims, &state.signing_key)
        .map_err(|e| AppError::Internal(format!("failed to sign token: {e}")))?;

    Ok((token, claims))
}
