mod users;
mod roles;
mod clusters;
mod proxies;

pub use users::*;
pub use roles::*;
pub use clusters::*;
pub use proxies::*;

use anyhow::{Context, Result};
use kateway_config::control_plane::StorageConfig;
use rand::Rng;
use tracing::info;

// Use SQLite as the default database for development.
// Switch to PostgreSQL for production by changing the DSN.
pub type Db = sqlx::Sqlite;
pub type DbPool = sqlx::Pool<Db>;

pub async fn connect(config: &StorageConfig) -> Result<DbPool> {
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(5)
        .connect(&config.dsn)
        .await
        .with_context(|| format!("failed to connect to database: {}", config.dsn))?;

    info!("connected to database");
    Ok(pool)
}

pub async fn migrate(pool: &DbPool) -> Result<()> {
    sqlx::raw_sql(SCHEMA).execute(pool).await.context("failed to run migrations")?;
    info!("database migrations complete");
    Ok(())
}

pub async fn ensure_bootstrap_admin(pool: &DbPool) -> Result<()> {
    let exists = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM user_roles WHERE role = 'admin'")
        .fetch_one(pool)
        .await?;

    if exists > 0 {
        return Ok(());
    }

    // Generate a random password for the bootstrap admin
    let password: String = rand::thread_rng()
        .sample_iter(&rand::distributions::Alphanumeric)
        .take(24)
        .map(char::from)
        .collect();

    info!("creating bootstrap admin user (admin@kateway.local / {password}) — save this password, it will not be shown again");

    // Create admin role if it doesn't exist
    sqlx::query(
        "INSERT OR IGNORE INTO roles (name, cluster_policies, server_policies) VALUES ('admin', '[]', '[]')"
    )
    .execute(pool)
    .await?;

    // Create admin user
    let password_hash = users::hash_password(&password)?;
    let id = uuid::Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO users (id, name, email, password, created_at, updated_at) VALUES (?, 'admin', 'admin@kateway.local', ?, datetime('now'), datetime('now'))"
    )
    .bind(&id)
    .bind(&password_hash)
    .execute(pool)
    .await?;

    sqlx::query("INSERT INTO user_roles (user_id, role) VALUES (?, 'admin')")
        .bind(&id)
        .execute(pool)
        .await?;

    info!("bootstrap admin created");
    Ok(())
}

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS users (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL,
    email       TEXT NOT NULL,
    password    TEXT,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL,
    deleted_at  TEXT
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_users_email ON users (email) WHERE deleted_at IS NULL;

CREATE TABLE IF NOT EXISTS roles (
    name                      TEXT PRIMARY KEY,
    max_session_duration_secs  INTEGER,
    cluster_policies           TEXT NOT NULL DEFAULT '[]',
    server_policies            TEXT NOT NULL DEFAULT '[]',
    created_at                 TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at                 TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS user_roles (
    user_id  TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    role     TEXT NOT NULL REFERENCES roles(name) ON DELETE RESTRICT,
    PRIMARY KEY (user_id, role)
);

CREATE INDEX IF NOT EXISTS idx_user_roles_role ON user_roles (role);

CREATE TABLE IF NOT EXISTS clusters (
    name            TEXT PRIMARY KEY,
    proxy_endpoint  TEXT NOT NULL,
    proxy_ca        TEXT NOT NULL,
    join_token      TEXT NOT NULL,
    created_at      TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at      TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS proxies (
    proxy_id            TEXT PRIMARY KEY,
    cluster_name        TEXT NOT NULL REFERENCES clusters(name) ON DELETE CASCADE,
    status              TEXT NOT NULL DEFAULT 'unknown',
    policy_version      INTEGER NOT NULL DEFAULT 0,
    active_connections  INTEGER NOT NULL DEFAULT 0,
    last_heartbeat      TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE INDEX IF NOT EXISTS idx_proxies_cluster ON proxies (cluster_name);
"#;
