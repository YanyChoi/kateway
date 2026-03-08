# Kateway Control Plane API

Base URL: `https://<control-plane>:8443/api/v1`

All endpoints require authentication unless noted. Admin endpoints require the `admin` role.

---

## Authentication

### POST /auth/login

Login with username and password (Phase 1 admin login).

**Public** — no auth required.

```json
// Request
{
  "username": "admin",
  "password": "changeme"
}

// Response 200
{
  "token": "<signed-access-token>",
  "expires_at": "2026-03-09T12:00:00Z"
}
```

### POST /auth/token

Generate an access token for a user (admin only). The token is displayed once in the Web UI for the admin to share with the user. The user then runs `kateway login --token <token>` to store it locally.

```json
// Request
{
  "user_id": "user-abc123"
}

// Response 200
{
  "token": "<signed-access-token>",
  "expires_at": "2026-03-09T12:00:00Z"
}
```

### GET /auth/userinfo

Get the current authenticated user's info. Authenticated.

```json
// Response 200
{
  "id": "user-abc123",
  "name": "Alice",
  "email": "alice@example.com",
  "roles": ["developer"],
  "token_expires_at": "2026-03-09T12:00:00Z"
}
```

---

## Users

### GET /users

List all users. Admin only.

```json
// Response 200
{
  "users": [
    {
      "id": "user-abc123",
      "name": "Alice",
      "email": "alice@example.com",
      "roles": ["developer"],
      "created_at": "2026-03-01T00:00:00Z"
    }
  ]
}
```

### POST /users

Create a user. Admin only.

```json
// Request
{
  "name": "Alice",
  "email": "alice@example.com",
  "password": "initial-password",
  "roles": ["developer"]
}

// Response 201
{
  "id": "user-abc123",
  "name": "Alice",
  "email": "alice@example.com",
  "roles": ["developer"],
  "created_at": "2026-03-08T00:00:00Z"
}
```

### GET /users/:id

Get a user by ID. Admin only.

### PUT /users/:id

Update a user. Admin only.

```json
// Request (partial update)
{
  "name": "Alice Smith",
  "roles": ["developer", "sre"]
}
```

### DELETE /users/:id

Soft delete a user (sets `deleted_at` in the database). Admin only. Deleted users cannot authenticate.

---

## Roles

### GET /roles

List all roles. Admin only.

```json
// Response 200
{
  "roles": [
    {
      "name": "developer",
      "max_session_duration_secs": 14400,
      "cluster_policies": [...],
      "server_policies": [...]
    }
  ]
}
```

### POST /roles

Create a role. Admin only.

```json
// Request
{
  "name": "developer",
  "max_session_duration_secs": 14400,
  "cluster_policies": [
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
  ],
  "server_policies": [
    {
      "type": "ssm",
      "tags": { "environment": "staging" }
    }
  ]
}

// Response 201
{ ... }
```

### GET /roles/:name

Get a role by name. Admin only.

### PUT /roles/:name

Update a role. Admin only.

### DELETE /roles/:name

Delete a role. Admin only. Fails if the role is still assigned to users.

---

## Clusters

### GET /clusters

List registered K8s clusters. Authenticated users see only clusters they have access to (based on roles). Includes proxy health status.

```json
// Response 200
{
  "clusters": [
    {
      "name": "prod",
      "proxy_endpoint": "https://proxy.prod.example.com:6443",
      "proxy_ca": "<base64-encoded-CA-cert>",
      "proxy_status": "healthy",
      "last_heartbeat": "2026-03-08T12:00:00Z",
      "created_at": "2026-03-01T00:00:00Z"
    }
  ]
}
```

### POST /clusters

Register a new K8s cluster. Admin only. Returns a join token for the proxy.

```json
// Request
{
  "name": "prod",
  "proxy_endpoint": "https://proxy.prod.example.com:6443",
  "proxy_ca": "<base64-encoded-CA-cert>"
}

// Response 201
{
  "name": "prod",
  "proxy_endpoint": "https://proxy.prod.example.com:6443",
  "proxy_ca": "<base64-encoded-CA-cert>",
  "join_token": "<generated-join-token>",
  "created_at": "2026-03-08T00:00:00Z"
}
```

### GET /clusters/:name

Get cluster details. Authenticated.

### PUT /clusters/:name

Update cluster info (proxy endpoint, CA). Admin only.

### DELETE /clusters/:name

Remove a cluster registration. Admin only.

### POST /clusters/:name/rotate-join-token

Generate a new join token, invalidating the old one. Admin only.

```json
// Response 200
{
  "join_token": "<new-join-token>"
}
```

---

## Proxies

### GET /proxies

List all registered proxy instances and their health. Admin only.

```json
// Response 200
{
  "proxies": [
    {
      "proxy_id": "proxy-prod-abc",
      "cluster_name": "prod",
      "status": "healthy",
      "policy_version": 42,
      "active_connections": 15,
      "last_heartbeat": "2026-03-08T12:00:05Z"
    }
  ]
}
```

---

## Health

### GET /healthz

Health check. **Public** — no auth required.

```json
// Response 200
{ "status": "ok" }
```

---

## Error Format

All errors use a consistent format:

```json
// 4xx / 5xx
{
  "error": {
    "code": "not_found",
    "message": "User not found"
  }
}
```

Common error codes: `unauthorized`, `forbidden`, `not_found`, `conflict`, `validation_error`, `internal_error`.

---

## Authentication Header

All authenticated requests use a Bearer token:

```
Authorization: Bearer <signed-access-token>
```

---

## gRPC Service

Proxy-to-control-plane communication uses gRPC (defined in `kateway-proto`):

- `Join` — proxy authenticates with join token
- `SyncPolicies` — server-streaming policy updates (roles + signing public key)
- `Heartbeat` — periodic health reporting
- `SubmitAuditLogs` — batch audit log upload

See `crates/kateway-proto/proto/kateway.proto` for full message definitions.
