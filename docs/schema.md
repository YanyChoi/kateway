# Kateway Database Schema

## Database Choice

**PostgreSQL** for production, **SQLite** for local development.

Why PostgreSQL:
- JSONB for flexible policy storage (no need to normalize deeply nested role policies)
- Native UUID support
- Mature ecosystem with Rust (`sqlx` with compile-time query checking)
- HA-ready (RDS, Aurora) for when the control plane needs high availability

SQLite for dev keeps the local setup zero-dependency — just `cargo run`.

---

## Schema

```sql
-- Users
CREATE TABLE users (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name        TEXT NOT NULL,
    email       TEXT NOT NULL,
    password    TEXT,           -- bcrypt/argon2 hash (NULL for token-only users)
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at  TIMESTAMPTZ
);

CREATE UNIQUE INDEX idx_users_email ON users (email) WHERE deleted_at IS NULL;

-- Roles
-- cluster_policies and server_policies stored as JSONB.
-- They are always read/written as a whole with the role, never queried independently.
CREATE TABLE roles (
    name                      TEXT PRIMARY KEY,
    max_session_duration_secs  BIGINT,  -- NULL = use global default
    cluster_policies           JSONB NOT NULL DEFAULT '[]',
    server_policies            JSONB NOT NULL DEFAULT '[]',
    created_at                 TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at                 TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- User <-> Role mapping
CREATE TABLE user_roles (
    user_id  UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    role     TEXT NOT NULL REFERENCES roles(name) ON DELETE RESTRICT,
    PRIMARY KEY (user_id, role)
);

CREATE INDEX idx_user_roles_role ON user_roles (role);

-- Clusters
CREATE TABLE clusters (
    name            TEXT PRIMARY KEY,
    proxy_endpoint  TEXT NOT NULL,       -- load balancer URL
    proxy_ca        TEXT NOT NULL,       -- base64-encoded TLS CA cert
    join_token      TEXT NOT NULL,       -- current join token (hashed)
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Proxy health registry
-- Tracks live proxy instances. Rows are upserted on each heartbeat.
-- Ephemeral by nature — can be rebuilt from heartbeats after restart.
CREATE TABLE proxies (
    proxy_id            TEXT PRIMARY KEY,
    cluster_name        TEXT NOT NULL REFERENCES clusters(name) ON DELETE CASCADE,
    status              TEXT NOT NULL DEFAULT 'unknown',  -- healthy, unhealthy, unknown
    policy_version      BIGINT NOT NULL DEFAULT 0,
    active_connections  BIGINT NOT NULL DEFAULT 0,
    last_heartbeat      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_proxies_cluster ON proxies (cluster_name);
```

### JSONB Column Formats

**`roles.cluster_policies`**
```json
[
  {
    "cluster": "prod",
    "namespaces": ["app-*"],
    "rules": [
      {
        "group": "",
        "resources": ["pods", "services"],
        "verbs": ["get", "list", "watch"]
      }
    ]
  }
]
```

**`roles.server_policies`**
```json
[
  {
    "type": "ssm",
    "tags": { "environment": "staging" }
  }
]
```

---

## Notes

- **Soft delete**: Users use `deleted_at`. Queries filter `WHERE deleted_at IS NULL` by default. Deleted users' tokens remain valid until expiry (signed tokens can't be revoked), but new tokens cannot be generated for them.
- **Join token storage**: Hashed (argon2/bcrypt) on the `clusters` table. Only one active token per cluster. Rotation replaces the hash. The plaintext is shown once at creation/rotation.
- **Proxy registry**: Persisted in DB so the Web UI can show proxy status across control plane restarts. A background task marks proxies as `unhealthy` if `last_heartbeat` exceeds the threshold.
- **Policy versioning**: Not stored in the schema — the control plane increments an in-memory counter whenever roles change and pushes updates to proxies via gRPC. Proxies report their version in heartbeats (`proxies.policy_version`).
- **SQLite compatibility**: Avoid PostgreSQL-specific features in queries where possible. Use `TEXT` for UUIDs and ISO 8601 strings for timestamps in SQLite mode. JSONB columns become plain `TEXT` holding JSON.
