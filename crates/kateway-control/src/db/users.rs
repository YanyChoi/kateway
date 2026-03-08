use anyhow::Result;
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, password_hash::SaltString};
use rand::rngs::OsRng;
use serde::Serialize;

use super::DbPool;
use crate::error::AppError;

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct UserRow {
    pub id: String,
    pub name: String,
    pub email: String,
    #[serde(skip)]
    pub password: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    #[serde(skip)]
    pub deleted_at: Option<String>,
}

pub fn hash_password(password: &str) -> Result<String> {
    let salt = SaltString::generate(&mut OsRng);
    let hash = Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| anyhow::anyhow!("failed to hash password: {e}"))?;
    Ok(hash.to_string())
}

pub fn verify_password(password: &str, hash: &str) -> Result<bool> {
    let parsed = PasswordHash::new(hash)
        .map_err(|e| anyhow::anyhow!("invalid password hash: {e}"))?;
    Ok(Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok())
}

pub async fn list_users(pool: &DbPool) -> Result<Vec<UserRow>, AppError> {
    let users = sqlx::query_as::<_, UserRow>(
        "SELECT id, name, email, password, created_at, updated_at, deleted_at FROM users WHERE deleted_at IS NULL"
    )
    .fetch_all(pool)
    .await?;
    Ok(users)
}

pub async fn get_user(pool: &DbPool, id: &str) -> Result<UserRow, AppError> {
    sqlx::query_as::<_, UserRow>(
        "SELECT id, name, email, password, created_at, updated_at, deleted_at FROM users WHERE id = ? AND deleted_at IS NULL"
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("user not found".into()))
}

pub async fn get_user_by_email(pool: &DbPool, email: &str) -> Result<Option<UserRow>, AppError> {
    let user = sqlx::query_as::<_, UserRow>(
        "SELECT id, name, email, password, created_at, updated_at, deleted_at FROM users WHERE email = ? AND deleted_at IS NULL"
    )
    .bind(email)
    .fetch_optional(pool)
    .await?;
    Ok(user)
}

pub async fn create_user(
    pool: &DbPool,
    id: &str,
    name: &str,
    email: &str,
    password_hash: Option<&str>,
) -> Result<(), AppError> {
    sqlx::query(
        "INSERT INTO users (id, name, email, password, created_at, updated_at) VALUES (?, ?, ?, ?, datetime('now'), datetime('now'))"
    )
    .bind(id)
    .bind(name)
    .bind(email)
    .bind(password_hash)
    .execute(pool)
    .await
    .map_err(|e| match e {
        sqlx::Error::Database(ref db_err) if db_err.message().contains("UNIQUE") => {
            AppError::Conflict("email already in use".into())
        }
        _ => AppError::from(e),
    })?;
    Ok(())
}

pub async fn update_user(pool: &DbPool, id: &str, name: Option<&str>, email: Option<&str>) -> Result<(), AppError> {
    // Ensure user exists
    get_user(pool, id).await?;

    if let Some(name) = name {
        sqlx::query("UPDATE users SET name = ?, updated_at = datetime('now') WHERE id = ?")
            .bind(name)
            .bind(id)
            .execute(pool)
            .await?;
    }
    if let Some(email) = email {
        sqlx::query("UPDATE users SET email = ?, updated_at = datetime('now') WHERE id = ?")
            .bind(email)
            .bind(id)
            .execute(pool)
            .await
            .map_err(|e| match e {
                sqlx::Error::Database(ref db_err) if db_err.message().contains("UNIQUE") => {
                    AppError::Conflict("email already in use".into())
                }
                _ => AppError::from(e),
            })?;
    }
    Ok(())
}

pub async fn delete_user(pool: &DbPool, id: &str) -> Result<(), AppError> {
    get_user(pool, id).await?;
    sqlx::query("UPDATE users SET deleted_at = datetime('now'), updated_at = datetime('now') WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn get_user_roles(pool: &DbPool, user_id: &str) -> Result<Vec<String>, AppError> {
    let roles = sqlx::query_scalar::<_, String>(
        "SELECT role FROM user_roles WHERE user_id = ?"
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    Ok(roles)
}

pub async fn set_user_roles(pool: &DbPool, user_id: &str, roles: &[String]) -> Result<(), AppError> {
    sqlx::query("DELETE FROM user_roles WHERE user_id = ?")
        .bind(user_id)
        .execute(pool)
        .await?;

    for role in roles {
        sqlx::query("INSERT INTO user_roles (user_id, role) VALUES (?, ?)")
            .bind(user_id)
            .bind(role)
            .execute(pool)
            .await
            .map_err(|e| match e {
                sqlx::Error::Database(ref db_err) if db_err.message().contains("FOREIGN KEY") => {
                    AppError::Validation(format!("role '{role}' does not exist"))
                }
                _ => AppError::from(e),
            })?;
    }
    Ok(())
}
