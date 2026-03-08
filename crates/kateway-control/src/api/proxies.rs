use std::sync::Arc;

use axum::extract::State;
use axum::Json;
use serde::Serialize;

use crate::db;
use crate::error::AppError;
use crate::state::AppState;

#[derive(Serialize)]
pub struct ProxiesListResponse {
    pub proxies: Vec<db::ProxyRow>,
}

pub async fn list_proxies(
    State(state): State<Arc<AppState>>,
) -> Result<Json<ProxiesListResponse>, AppError> {
    let proxies = db::list_proxies(&state.db).await?;
    Ok(Json(ProxiesListResponse { proxies }))
}
