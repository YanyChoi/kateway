use serde::Serialize;

use super::DbPool;
use crate::error::AppError;

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct ProxyRow {
    pub proxy_id: String,
    pub cluster_name: String,
    pub status: String,
    pub policy_version: i64,
    pub active_connections: i64,
    pub last_heartbeat: String,
}

pub async fn list_proxies(pool: &DbPool) -> Result<Vec<ProxyRow>, AppError> {
    let proxies = sqlx::query_as::<_, ProxyRow>(
        "SELECT proxy_id, cluster_name, status, policy_version, active_connections, last_heartbeat FROM proxies"
    )
    .fetch_all(pool)
    .await?;
    Ok(proxies)
}

pub async fn get_proxy_status_for_cluster(pool: &DbPool, cluster_name: &str) -> Result<Option<ProxyRow>, AppError> {
    let proxy = sqlx::query_as::<_, ProxyRow>(
        "SELECT proxy_id, cluster_name, status, policy_version, active_connections, last_heartbeat FROM proxies WHERE cluster_name = ? ORDER BY last_heartbeat DESC LIMIT 1"
    )
    .bind(cluster_name)
    .fetch_optional(pool)
    .await?;
    Ok(proxy)
}

pub async fn upsert_proxy(
    pool: &DbPool,
    proxy_id: &str,
    cluster_name: &str,
    policy_version: i64,
    active_connections: i64,
) -> Result<(), AppError> {
    sqlx::query(
        "INSERT INTO proxies (proxy_id, cluster_name, status, policy_version, active_connections, last_heartbeat) VALUES (?, ?, 'healthy', ?, ?, datetime('now')) ON CONFLICT(proxy_id) DO UPDATE SET status = 'healthy', policy_version = excluded.policy_version, active_connections = excluded.active_connections, last_heartbeat = datetime('now')"
    )
    .bind(proxy_id)
    .bind(cluster_name)
    .bind(policy_version)
    .bind(active_connections)
    .execute(pool)
    .await?;
    Ok(())
}
