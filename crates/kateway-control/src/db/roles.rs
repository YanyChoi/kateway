use serde::Serialize;

use super::DbPool;
use crate::error::AppError;

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct RoleRow {
    pub name: String,
    pub max_session_duration_secs: Option<i64>,
    pub cluster_policies: String, // JSON
    pub server_policies: String,  // JSON
    pub created_at: String,
    pub updated_at: String,
}

pub async fn list_roles(pool: &DbPool) -> Result<Vec<RoleRow>, AppError> {
    let roles = sqlx::query_as::<_, RoleRow>(
        "SELECT name, max_session_duration_secs, cluster_policies, server_policies, created_at, updated_at FROM roles"
    )
    .fetch_all(pool)
    .await?;
    Ok(roles)
}

pub async fn get_role(pool: &DbPool, name: &str) -> Result<RoleRow, AppError> {
    sqlx::query_as::<_, RoleRow>(
        "SELECT name, max_session_duration_secs, cluster_policies, server_policies, created_at, updated_at FROM roles WHERE name = ?"
    )
    .bind(name)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("role not found".into()))
}

pub async fn create_role(
    pool: &DbPool,
    name: &str,
    max_session_duration_secs: Option<i64>,
    cluster_policies: &str,
    server_policies: &str,
) -> Result<(), AppError> {
    sqlx::query(
        "INSERT INTO roles (name, max_session_duration_secs, cluster_policies, server_policies, created_at, updated_at) VALUES (?, ?, ?, ?, datetime('now'), datetime('now'))"
    )
    .bind(name)
    .bind(max_session_duration_secs)
    .bind(cluster_policies)
    .bind(server_policies)
    .execute(pool)
    .await
    .map_err(|e| match e {
        sqlx::Error::Database(ref db_err) if db_err.message().contains("UNIQUE") || db_err.message().contains("PRIMARY") => {
            AppError::Conflict(format!("role '{name}' already exists"))
        }
        _ => AppError::from(e),
    })?;
    Ok(())
}

pub async fn update_role(
    pool: &DbPool,
    name: &str,
    max_session_duration_secs: Option<Option<i64>>,
    cluster_policies: Option<&str>,
    server_policies: Option<&str>,
) -> Result<(), AppError> {
    get_role(pool, name).await?;

    if let Some(duration) = max_session_duration_secs {
        sqlx::query("UPDATE roles SET max_session_duration_secs = ?, updated_at = datetime('now') WHERE name = ?")
            .bind(duration)
            .bind(name)
            .execute(pool)
            .await?;
    }
    if let Some(cp) = cluster_policies {
        sqlx::query("UPDATE roles SET cluster_policies = ?, updated_at = datetime('now') WHERE name = ?")
            .bind(cp)
            .bind(name)
            .execute(pool)
            .await?;
    }
    if let Some(sp) = server_policies {
        sqlx::query("UPDATE roles SET server_policies = ?, updated_at = datetime('now') WHERE name = ?")
            .bind(sp)
            .bind(name)
            .execute(pool)
            .await?;
    }
    Ok(())
}

pub async fn delete_role(pool: &DbPool, name: &str) -> Result<(), AppError> {
    get_role(pool, name).await?;

    let user_count = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM user_roles WHERE role = ?"
    )
    .bind(name)
    .fetch_one(pool)
    .await?;

    if user_count > 0 {
        return Err(AppError::Conflict(format!(
            "role '{name}' is still assigned to {user_count} user(s)"
        )));
    }

    sqlx::query("DELETE FROM roles WHERE name = ?")
        .bind(name)
        .execute(pool)
        .await?;
    Ok(())
}
