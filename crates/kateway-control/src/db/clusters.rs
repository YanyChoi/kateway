use serde::Serialize;

use super::DbPool;
use crate::error::AppError;

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct ClusterRow {
    pub name: String,
    pub proxy_endpoint: String,
    pub proxy_ca: String,
    #[serde(skip)]
    pub join_token: String, // hashed
    pub created_at: String,
    pub updated_at: String,
}

pub async fn list_clusters(pool: &DbPool) -> Result<Vec<ClusterRow>, AppError> {
    let clusters = sqlx::query_as::<_, ClusterRow>(
        "SELECT name, proxy_endpoint, proxy_ca, join_token, created_at, updated_at FROM clusters"
    )
    .fetch_all(pool)
    .await?;
    Ok(clusters)
}

pub async fn get_cluster(pool: &DbPool, name: &str) -> Result<ClusterRow, AppError> {
    sqlx::query_as::<_, ClusterRow>(
        "SELECT name, proxy_endpoint, proxy_ca, join_token, created_at, updated_at FROM clusters WHERE name = ?"
    )
    .bind(name)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("cluster not found".into()))
}

pub async fn create_cluster(
    pool: &DbPool,
    name: &str,
    proxy_endpoint: &str,
    proxy_ca: &str,
    join_token_hash: &str,
) -> Result<(), AppError> {
    sqlx::query(
        "INSERT INTO clusters (name, proxy_endpoint, proxy_ca, join_token, created_at, updated_at) VALUES (?, ?, ?, ?, datetime('now'), datetime('now'))"
    )
    .bind(name)
    .bind(proxy_endpoint)
    .bind(proxy_ca)
    .bind(join_token_hash)
    .execute(pool)
    .await
    .map_err(|e| match e {
        sqlx::Error::Database(ref db_err) if db_err.message().contains("UNIQUE") || db_err.message().contains("PRIMARY") => {
            AppError::Conflict(format!("cluster '{name}' already exists"))
        }
        _ => AppError::from(e),
    })?;
    Ok(())
}

pub async fn update_cluster(
    pool: &DbPool,
    name: &str,
    proxy_endpoint: Option<&str>,
    proxy_ca: Option<&str>,
) -> Result<(), AppError> {
    get_cluster(pool, name).await?;

    if let Some(endpoint) = proxy_endpoint {
        sqlx::query("UPDATE clusters SET proxy_endpoint = ?, updated_at = datetime('now') WHERE name = ?")
            .bind(endpoint)
            .bind(name)
            .execute(pool)
            .await?;
    }
    if let Some(ca) = proxy_ca {
        sqlx::query("UPDATE clusters SET proxy_ca = ?, updated_at = datetime('now') WHERE name = ?")
            .bind(ca)
            .bind(name)
            .execute(pool)
            .await?;
    }
    Ok(())
}

pub async fn update_join_token(pool: &DbPool, name: &str, join_token_hash: &str) -> Result<(), AppError> {
    get_cluster(pool, name).await?;
    sqlx::query("UPDATE clusters SET join_token = ?, updated_at = datetime('now') WHERE name = ?")
        .bind(join_token_hash)
        .bind(name)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn delete_cluster(pool: &DbPool, name: &str) -> Result<(), AppError> {
    get_cluster(pool, name).await?;
    sqlx::query("DELETE FROM clusters WHERE name = ?")
        .bind(name)
        .execute(pool)
        .await?;
    Ok(())
}
