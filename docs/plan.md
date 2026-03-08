# Kateway

A Kubernetes access gateway that provides centralized authentication, authorization, and audit control for kubectl access to clusters — similar to Teleport but purpose-built for Kubernetes.

## Overview

Kateway sits between users and Kubernetes clusters, acting as a secure gateway that enforces identity-based access policies. The architecture separates the **control plane** from the **data plane** so that kubectl traffic never bottlenecks through the management layer:

1. **Control Plane** — Handles authentication, user/role management, policy distribution, audit log storage, and **proxy health monitoring**. Includes a **web UI** for admin operations. Auth evolves across phases: access tokens (Phase 1) → OAuth Device Flow + OIDC (Phase 2). Low-traffic, stateful.
2. **K8s Proxy** *(top priority)* — Sits in front of a Kubernetes API server. Caches RBAC policies from the control plane and enforces them locally. One proxy per cluster (scalable with replicas behind a load balancer).
3. **Server Access via AWS SSM** *(early phases)* — Kateway integrates with AWS Systems Manager (SSM) to list EC2 instances. SSH session support via SSM is a future goal once the SSM session protocol complexity is resolved.
4. **Server Proxy** *(future)* — A custom lightweight proxy for non-AWS servers or environments where SSM is not available.

### Primary Environment

AWS — EKS clusters, EC2 instances managed via SSM.

### Why separate Control Plane and K8s Proxy?

If every kubectl request hits the control plane, it becomes a bottleneck and a single point of failure on the hot path. By splitting them:

- **CLI connects directly to the K8s proxy** — the control plane is only used for login, discovery, and admin; all kubectl traffic goes directly to the proxy
- **K8s proxies scale independently** — multiple replicas behind a load balancer per cluster
- **Control plane stays lightweight** — only handles auth, policy changes, health monitoring, and audit ingestion
- **Resilience** — proxies continue serving requests using cached policies even if the control plane is temporarily unavailable
- **Reduced attack surface** — the control plane is not exposed to high-volume user traffic

## Architecture

```
                                  +----------------------------+
                                  |       Control Plane        |
                                  |                            |
  kateway login ────────────────> |  - Auth (token / device     |
  (token or device flow)          |    flow)                   |
                                  |  - Web UI (Admin)          |
                                  |  - User/Role Mgmt         |
  browser (admin) ──────────────> |  - Policy Distribution     |
                                  |  - K8s Proxy Health        |
  kateway clusters / servers ───> |  - SSM Integration         |
  (discovery)                     |  - Audit Log Storage       |
                                  +---+------------------------+
                                      |
                        policy sync   |   health heartbeat
                        + audit upload|
                                      |
                         +------------v-----------+
                         |      K8s Proxy         |
           kubectl       |      (per cluster)     |
           ────────────> |                        |
                         |  - Policy Cache        |
                         |  - API Forwarding      |
                         |  - Authz               |
                         |  - Audit Buffering     |
                         +------------+-----------+
                                      |
                            +---------v----------+
                            |  K8s API Server    |
                            |  (EKS)             |
                            +--------------------+


  Server Access (early phases — list only):

  kateway servers ──────> Control Plane ──────> AWS SSM API
  (list instances)        (queries SSM,         (DescribeInstanceInformation)
                           filters by RBAC)
```

### Request Flow

1. **Login**:
   - **Phase 1**: Admin generates an access token via Web UI/API. User runs `kateway login --token <token>`. Token is stored locally in `~/.kateway/credentials.json`.
   - **Phase 2+**: User runs `kateway login`. The CLI initiates an [OAuth 2.0 Device Authorization Flow](https://datatracker.ietf.org/doc/html/rfc8628):
     - CLI requests a device code from the control plane
     - CLI displays a URL and user code (e.g., `https://kateway.example.com/device` + code `ABCD-1234`)
     - User opens the URL in a browser, logs in via OIDC provider, and confirms the code
     - CLI polls the control plane until authorization completes, then receives a token
     - Token is stored locally in `~/.kateway/credentials.json`
2. **Discovery** — CLI queries the control plane for available targets:
   - `kateway clusters` — returns K8s clusters + their K8s proxy addresses (filtered by health)
   - `kateway servers` — returns EC2 instances available via SSM (filtered by RBAC)
3. **K8s access** — `kateway use <cluster>` queries the control plane for the cluster's proxy endpoint and TLS CA, then writes a kubeconfig entry with:
   - `server:` pointing at the K8s proxy load balancer
   - `certificate-authority-data:` the proxy's TLS CA (so kubectl trusts the proxy)
   - `exec:` credential plugin calling `kateway credential` which reads the token from `~/.kateway/credentials.json`
   - From then on, plain `kubectl` goes straight to the proxy — no control plane in the path.
4. **Server discovery** — `kateway servers` queries the control plane, which lists SSM-managed EC2 instances filtered by the user's RBAC role. (SSH session support is a future goal.)
5. **K8s proxy** — Validates the access token (signed, verified locally), checks cached RBAC policies, and forwards allowed requests to the K8s API server (using its pod's cluster-admin service account).
6. **Audit** — K8s proxy asynchronously ships audit logs to the control plane (buffered).
7. **Admin** — Admins manage users, roles, clusters, servers, and view audit logs through the control plane web UI.

### Health Monitoring

**K8s Proxies** send periodic heartbeats to the control plane:
- Control plane maintains a registry of proxy status (healthy / unhealthy / unknown)
- CLI discovery commands only return clusters with healthy proxies
- Web UI shows proxy status in the dashboard
- If a proxy misses N consecutive heartbeats, the control plane marks it unhealthy

**Servers (EC2)** — health is determined by querying SSM:
- Control plane periodically calls `DescribeInstanceInformation` to get SSM-managed instance status
- Only instances with SSM agent online and matching configured tags/filters are shown as available

## Requirements

### 1. Control Plane

#### 1.1 Authentication

**Phase 1 — Signed Access Tokens:**
- Admin generates access tokens via the Web UI or REST API
- Tokens are **signed by the control plane** (Ed25519) — contain user ID, roles, and expiry
- Asymmetric signing: control plane holds the private key, proxies only need the public key (if a proxy is compromised, tokens cannot be forged)
- User runs `kateway login --token <token>` to store the token locally
- K8s proxy validates tokens locally using the control plane's **signing public key** (synced via policy distribution) — no token list sync needed
- Token expiry = **min(global `tokenLifetime`, min(role `maxSessionDuration`))** — global `tokenLifetime` (default 12h) is the ceiling, per-role `maxSessionDuration` can only shorten it. If a user has roles with 8h and 4h, the most restrictive wins (4h). Enforced at token generation time.

**Phase 2+ — OAuth Device Flow:**
- OAuth 2.0 Device Authorization Flow for CLI login (`kateway login`)
  - `/device/code` — issue device code + user code
  - `/device/verify` — web page where user enters code and authenticates via OIDC
  - `/device/token` — CLI polls for token once user approves
- Support OIDC as the upstream identity provider (Google, Okta, Keycloak, etc.)
- Enforce MFA via the OIDC provider
- Replaces manual token generation with self-service login

#### 1.2 Web UI (Admin Dashboard)
- Served by the control plane at `/` (SPA or server-rendered)
- Admin login: Phase 1 uses username/password (bootstrap admin created on first run), Phase 2+ adds OIDC browser redirect flow
- **User management** — view, invite, deactivate users
- **Role management** — create, edit, delete roles and role bindings
- **Cluster management** — register K8s clusters (proxy endpoint, proxy TLS CA), view K8s proxy health
- **Server management** — configure SSM integration (AWS region, tag filters), view available EC2 instances
- **K8s proxy overview** — list proxies, status, last heartbeat
- **Audit log viewer** — search and filter audit logs by user, cluster, server, resource, time range

#### 1.3 User & Role Management
- CRUD operations for users and role bindings (via Web UI and REST API)
- Define custom roles that map to Kubernetes RBAC permissions
- Support namespace-scoped and cluster-scoped access policies
- Allow fine-grained control per resource type (pods, deployments, secrets, etc.)
- Support time-bound access grants (e.g., 4-hour access windows)
- Role hierarchy with inheritance

#### 1.4 Proxy Authentication
- K8s proxies authenticate to the control plane using a **join token** (generated when registering a cluster via Web UI/API)
- Join token is provided to the proxy via its config; the proxy presents it on the initial gRPC connection
- After initial join, the control plane can issue a short-lived mTLS certificate for ongoing communication
- This ensures only authorized proxies can receive policies and upload audit logs

#### 1.5 Policy Distribution
- Push RBAC policies (+ token signing public key) to K8s proxies via gRPC stream
- Proxies pull latest policy snapshot on startup and receive incremental updates
- Policy versioning — proxies report which version they're running
- Graceful handling of control plane unavailability (proxies keep last-known-good policy)

#### 1.6 K8s Proxy Health Registry
- Receive periodic heartbeats from K8s proxies
- Maintain a registry of proxy status (healthy / unhealthy / unknown)
- Expose health data to CLI discovery commands and web UI
- Mark proxies unhealthy after N missed heartbeats

#### 1.7 SSM Integration (Server Discovery)
- Query AWS SSM `DescribeInstanceInformation` to list available EC2 instances
- Filter instances by configurable tags (e.g., `kateway:managed=true`, `environment=staging`)
- Map Kateway roles to allowed instance tags (e.g., "developer" can see `environment=staging` instances)
- Periodically refresh instance list (configurable interval)
- Future: initiate SSM sessions on behalf of users

#### 1.8 Audit Log Storage
- Receive audit log batches from K8s proxies
- Store in configurable backends (PostgreSQL, Elasticsearch, S3)
- Provide a query interface for audit log search
- Retention policies and log rotation

#### 1.9 Resource Management
- Register and manage K8s clusters via Web UI / REST API, storing:
  - Cluster name
  - K8s proxy external endpoint (load balancer URL) — used by CLI for kubeconfig generation
  - K8s proxy TLS CA certificate — written into kubeconfig so kubectl trusts the proxy
- Configure SSM server groups (AWS region, account, tag filters)
- Per-cluster and per-server-group access policies
- All resource data stored in the database (no static config)

### 2. K8s Proxy

One K8s proxy is deployed per Kubernetes cluster (can be scaled with replicas behind a load balancer).

#### 2.1 API Server Forwarding
- Proxy all kubectl requests to the target cluster's API server
- Proxy runs **inside the target cluster** and authenticates to K8s using its pod's **cluster-admin service account** (mounted token) — all requests appear as the proxy to K8s
- Kateway's own RBAC (not K8s RBAC) is the authorization layer; the proxy enforces it before forwarding
- Connection multiplexing and keepalive management
- WebSocket upgrade support for exec/attach/port-forward

#### 2.2 Policy Enforcement
- Cache RBAC policies received from the control plane in-memory
- Evaluate every request against cached policy before forwarding
- Reject unauthorized requests immediately (no round-trip to control plane)
- Token signature validation using the control plane's public signing key (synced via policy distribution, cached locally)

#### 2.3 Audit Logging
- Log every request with: user identity, timestamp, resource, verb, namespace, response code
- Buffer audit logs locally and ship to the control plane in batches (async)
- Session recording for interactive commands (exec, attach)
- Continue logging to local disk if the control plane is unreachable

#### 2.4 Scaling & Resilience
- Stateless — deploy behind a load balancer with N replicas per cluster
- **Cold-start**: proxy is not ready until it completes the first policy sync from the control plane. Readiness probe fails until synced — K8s won't route traffic to unsynced pods.
- Graceful degradation when the control plane goes down **after** initial sync (cached policy + local audit)
- Health check and readiness endpoints
- Rate limiting per user/token
- Periodic heartbeat to the control plane

### 3. Server Access (AWS SSM)

In early phases, server access leverages AWS Systems Manager for **instance discovery and listing**. SSM agent is pre-installed on most Amazon Linux / Ubuntu AMIs.

#### 3.1 How it Works (Early Phases — List Only)
- Control plane queries SSM API (`DescribeInstanceInformation`) to discover managed EC2 instances
- Instances are filtered by configurable tags (e.g., `kateway:managed=true`)
- CLI runs `kateway servers` to list available instances (further filtered by the user's RBAC role)
- Provides visibility into the server fleet alongside K8s clusters in a single tool

#### 3.2 RBAC for Servers
- Roles define which instance tags a user can see (e.g., `environment=staging`, `team=backend`)
- Control plane enforces these filters when returning the server list

#### 3.3 Future: SSH Session Support
- SSM `StartSession` returns a `StreamUrl` (websocket) and `TokenValue` that can be used for direct connection
- However, the SSM session protocol over websocket is a custom binary protocol — implementing it in Rust is non-trivial
- Options being evaluated:
  - Shell out to the AWS Session Manager plugin (adds client dependency)
  - Reimplement the SSM session protocol in Rust
  - Use a custom server proxy instead of SSM for sessions
- For now, users can use the server list from Kateway and connect via their existing SSM/SSH workflow

#### 3.4 Future: Custom Server Proxy
- For non-AWS servers or environments without SSM, a custom server proxy can be added later
- This would be a lightweight binary running on the server with mTLS registration

### 4. CLI (`kateway`)

#### 4.1 Commands
- `kateway login` — Authenticate with the control plane (Phase 1: `--token <token>`, Phase 2+: OAuth Device Flow)
- `kateway logout` — Clear local credentials (`~/.kateway/credentials.json`). Note: signed tokens remain valid until expiry; logout only removes the local copy.
- `kateway clusters` — List available K8s clusters and their proxy health (queries control plane)
- `kateway servers` — List available EC2 instances via SSM (queries control plane, filtered by RBAC)
- `kateway use <cluster>` — Write a kubeconfig entry pointing directly at the K8s proxy for that cluster
- `kateway credential` — Exec credential plugin for kubeconfig (outputs token in [ExecCredential](https://kubernetes.io/docs/reference/config-api/client-authentication.v1/) format, called automatically by kubectl)
- `kateway status` — Show current session, token expiry, and active cluster

#### 4.2 Credential Storage
- Tokens stored in `~/.kateway/credentials.json`
- `kateway use <cluster>` generates a kubeconfig entry with an `exec` credential plugin pointing to `kateway credential` — after that, plain `kubectl` works
- kubectl calls `kateway credential` on each request, which reads the cached token and outputs it in ExecCredential format
- No plaintext tokens in the kubeconfig file itself

#### 4.3 Routing Logic
- The CLI talks to the **control plane** for: login, discovery (`clusters`, `servers`), and `kateway use` (fetches proxy endpoint + TLS CA)
- `kateway credential` is **purely local** — reads the cached token from `~/.kateway/credentials.json`, no network call. This ensures kubectl never hits the control plane.
- For kubectl: kubeconfig exec plugin (`kateway credential`) provides the token → kubectl sends requests directly to the K8s proxy

> **Note:** Admin operations (user/role/cluster management) are performed through the **web UI**, not the CLI. The CLI is focused on developer workflows.

### 5. Configuration

#### 5.1 Control Plane Config
```yaml
controlPlane:
  listen: ":8443"
  tls:
    cert: /etc/kateway/tls/server.crt
    key: /etc/kateway/tls/server.key
  auth:
    tokenLifetime: 12h
    signingKey: /etc/kateway/keys/signing.key   # Ed25519 private key for token signing
    # Phase 2+: OIDC provider config
    # oidc:
    #   issuer: https://accounts.google.com
    #   clientID: kateway
    #   clientSecret: ${OIDC_CLIENT_SECRET}
  storage:
    driver: postgresql
    dsn: postgres://kateway:${DB_PASSWORD}@db:5432/kateway
  # Clusters and servers are managed dynamically via Web UI / REST API.
  # No static cluster definitions — the database is the source of truth.
  aws:
    region: ap-northeast-2
    ssm:
      instanceFilters:
        - key: "tag:kateway:managed"
          values: ["true"]
      refreshInterval: 60s
  audit:
    backend: elasticsearch
    endpoint: https://es.internal:9200
```

#### 5.2 K8s Proxy Config
```yaml
k8sProxy:
  listen: ":6443"
  tls:
    cert: /etc/kateway/tls/proxy.crt
    key: /etc/kateway/tls/proxy.key
  controlPlane:
    endpoint: https://control-plane.kateway.svc:8443
    joinToken: ${JOIN_TOKEN}    # generated when registering cluster via Web UI/API
    policySyncInterval: 30s
    heartbeatInterval: 10s
  # K8s API server connection uses in-cluster config automatically
  # (service account token + CA from pod environment)
  audit:
    bufferSize: 1000
    flushInterval: 5s
    localFallbackPath: /var/log/kateway/audit.log
  rateLimit:
    requestsPerSecond: 100
    burstSize: 200
```

#### 5.3 Data Model

Roles are managed via the Web UI and stored in the database. Key models:

**Role**
| Field              | Type                | Description                                                        |
|--------------------|---------------------|--------------------------------------------------------------------|
| name               | string              | Unique role name (e.g., `developer`, `sre`)                       |
| maxSessionDuration | duration            | Max token lifetime for users with this role (capped by global `tokenLifetime`) |
| clusterPolicies    | []ClusterPolicy     | K8s access rules per cluster                                      |
| serverPolicies     | []ServerPolicy      | Server visibility rules                                           |

**ClusterPolicy**
| Field      | Type              | Description                                                  |
|------------|-------------------|--------------------------------------------------------------|
| cluster    | string            | Cluster name                                                 |
| namespaces | []string          | Allowed namespaces (supports `*` wildcard, e.g., `app-*`)   |
| rules      | []ResourceRule    | Allowed resources and verbs                                  |

**ResourceRule**
| Field     | Type     | Description                                         |
|-----------|----------|-----------------------------------------------------|
| group     | string   | API group (`""` for core, `"apps"`, `"*"` for all) |
| resources | []string | Resource types (`pods`, `deployments`, `*`)         |
| verbs     | []string | Allowed verbs (`get`, `list`, `watch`, `update`, `*`) |

**ServerPolicy**
| Field | Type            | Description                                              |
|-------|-----------------|----------------------------------------------------------|
| type  | string          | Access method (`ssm`, `proxy`, `ssh` — extensible)      |
| tags  | map[string]string | Required instance tags (e.g., `environment: staging`)  |

**User**
| Field  | Type     | Description                          |
|--------|----------|--------------------------------------|
| id     | string   | Unique user ID                       |
| name   | string   | Display name                         |
| email  | string   | Email address                        |
| roles  | []string | Assigned role names                  |
| active | bool     | Whether the user is active           |

### 6. Non-Functional Requirements

- **Performance**: < 5ms added latency on proxied API requests (proxy only, no control plane hop)
- **Availability**: Control plane supports HA with leader election; K8s proxies are stateless and horizontally scalable
- **Scalability**: Handle 1000+ concurrent kubectl sessions per K8s proxy instance; scale by adding replicas
- **Compatibility**: Support Kubernetes 1.26+
- **Storage**: Pluggable backend for control plane state (PostgreSQL, SQLite for dev)
- **Cloud**: AWS-first (EKS, EC2, SSM, S3, CloudWatch)

## Tech Stack

| Component        | Technology                        |
|------------------|----------------------------------|
| Control Plane    | Rust (tokio, axum, tonic)        |
| K8s Proxy        | Rust (tokio, hyper, tonic)       |
| CLI              | Rust (clap)                      |
| Web UI           | React / Next.js (embedded SPA)   |
| Auth             | Access tokens (Phase 1), OAuth 2.0 Device Flow + OIDC (Phase 2+) |
| Server Access    | AWS SSM (Session Manager)        |
| Transport        | gRPC (tonic) + mTLS (rustls)     |
| Storage          | PostgreSQL (sqlx) / SQLite       |
| Audit Logs       | Elasticsearch / S3 / CloudWatch  |
| Serialization    | serde + serde_yaml / serde_json  |
| AWS SDK          | aws-sdk-rust (ssm, sts)          |
| Deployment       | Helm chart (EKS)                 |

## Project Structure

```
kateway/
├── crates/
│   ├── kateway-control/      # Control plane binary
│   ├── kateway-k8s-proxy/    # K8s proxy binary
│   ├── kateway-cli/          # CLI binary
│   ├── kateway-auth/         # Authentication (Ed25519 token signing, device flow, OIDC)
│   ├── kateway-rbac/         # Role and policy engine
│   ├── kateway-audit/        # Audit logging
│   ├── kateway-ssm/          # AWS SSM integration
│   ├── kateway-config/       # Configuration loading
│   ├── kateway-tls/          # Certificate management (rustls)
│   └── kateway-proto/        # gRPC protobuf definitions (tonic-build)
├── web/                      # Admin web UI (React/Next.js SPA)
│   ├── src/
│   └── package.json
├── deploy/
│   ├── helm/                 # Helm chart for control plane + K8s proxy (EKS)
│   └── terraform/            # AWS infrastructure (IAM roles, SSM config, S3)
├── docs/                     # Documentation
├── README.md
├── Cargo.toml                # Workspace root
├── Cargo.lock
└── Dockerfile
```

## Development Roadmap

### Phase 1 — Control Plane + K8s Proxy (top priority)
- [ ] Control plane with signed access token authentication (admin generates tokens via Web UI/API)
- [ ] Token signing (Ed25519) and public key distribution to proxies
- [ ] K8s proxy with API forwarding to a single EKS cluster (in-cluster, pod's cluster-admin SA)
- [ ] Proxy authenticates to control plane via join token
- [ ] Kateway RBAC: role definitions loaded from database, synced to proxy
- [ ] Proxy validates token signature and enforces RBAC before forwarding
- [ ] Request audit logging to stdout (proxy-side)
- [ ] CLI: `kateway login --token`, `kateway clusters`, `kateway use`, `kateway credential` (exec plugin)
- [ ] kubeconfig generation with exec credential plugin + proxy TLS CA
- [ ] gRPC policy sync + heartbeat between control plane and K8s proxy
- [ ] Proxy health registry in control plane
- [ ] Web UI: basic admin with username/password auth (register clusters, generate tokens, manage users/roles)
- [ ] Cluster registration via Web UI/API (proxy endpoint, proxy TLS CA, join token generation)
- [ ] Helm chart for deploying control plane + K8s proxy on EKS

### Phase 2 — OAuth Device Flow + SSM Server Discovery
- [ ] OAuth 2.0 Device Flow login (`kateway login` without `--token`)
- [ ] OIDC upstream provider integration
- [ ] Web UI admin login via OIDC
- [ ] AWS SSM integration in control plane (list instances by tags)
- [ ] RBAC enforcement for server visibility (role → allowed instance tags)
- [ ] CLI: `kateway servers` (list only)
- [ ] Terraform module for IAM roles and SSM configuration

### Phase 3 — Advanced RBAC + Production UI
- [ ] Incremental policy push from control plane to K8s proxies
- [ ] Namespace and resource-level policy enforcement
- [ ] Per-server-group access policies (by instance tags)
- [ ] Time-bound access grants
- [ ] Role hierarchy with inheritance
- [ ] Web UI: full audit log viewer, proxy health dashboard

### Phase 4 — Multi-Cluster & Production Hardening
- [ ] Multi-cluster registration and management (multiple EKS clusters)
- [ ] HA control plane with leader election
- [ ] Audit log shipping from K8s proxies to control plane (batched, async)
- [ ] Audit log backends (Elasticsearch, S3)
- [ ] Certificate auto-rotation
- [ ] Session recording for exec/attach
- [ ] Proxy graceful degradation (cached policy when control plane is down)

### Phase 5 — Advanced UI & Integrations
- [ ] Web UI: unified audit log viewer (K8s + SSM sessions)
- [ ] Web UI: real-time proxy health dashboard
- [ ] Slack / webhook notifications for access events
- [ ] Terraform provider for policy-as-code
- [ ] (Optional) Custom server proxy for non-AWS environments

## License

TBD
