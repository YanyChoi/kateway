use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::Response;

use kateway_auth::TokenClaims;

use crate::state::AppState;

/// Extension inserted by auth middleware for downstream handlers.
#[derive(Clone)]
pub struct AuthUser {
    pub claims: TokenClaims,
}

pub async fn require_auth(
    State(state): State<Arc<AppState>>,
    mut req: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    let claims = extract_claims(&state, &req)?;
    req.extensions_mut().insert(AuthUser { claims });
    Ok(next.run(req).await)
}

pub async fn require_admin(
    State(state): State<Arc<AppState>>,
    mut req: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    let claims = extract_claims(&state, &req)?;
    if !claims.roles.contains(&"admin".to_string()) {
        return Err(StatusCode::FORBIDDEN);
    }
    req.extensions_mut().insert(AuthUser { claims });
    Ok(next.run(req).await)
}

fn extract_claims(state: &AppState, req: &Request) -> Result<TokenClaims, StatusCode> {
    let header = req
        .headers()
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .ok_or(StatusCode::UNAUTHORIZED)?;

    let token_str = header
        .strip_prefix("Bearer ")
        .ok_or(StatusCode::UNAUTHORIZED)?;

    let token = kateway_auth::AccessToken(token_str.to_string());
    let verifying_key = state.signing_key.verifying_key();

    token.verify(&verifying_key).map_err(|_| StatusCode::UNAUTHORIZED)
}
