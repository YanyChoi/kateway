# Getting Started

Kateway is a Kubernetes access gateway that provides centralized authentication, RBAC, and audit logging for kubectl access across multiple clusters.

## Prerequisites

- [mise](https://mise.jdx.dev/) (manages Rust toolchain + Node.js)
- `protobuf-compiler` (for gRPC codegen)

```bash
# macOS
brew install mise protobuf

# Install toolchain
mise install
```

## Build

```bash
# All crates
cargo build

# Individual binaries
cargo build -p kateway-control
cargo build -p kateway-k8s-proxy
cargo build -p kateway-cli

# Web UI
cd web && npm install && npm run build
```

## Local Development Setup

### 1. Generate TLS certificates and signing key

```bash
mkdir -p /tmp/kateway/tls /tmp/kateway/keys

# Self-signed TLS cert for the control plane
openssl req -x509 -newkey ed25519 -nodes \
  -keyout /tmp/kateway/tls/server.key \
  -out /tmp/kateway/tls/server.crt \
  -days 365 -subj "/CN=localhost"

# Ed25519 signing key for access tokens
openssl genpkey -algorithm ed25519 -out /tmp/kateway/keys/signing.key
```

### 2. Start the control plane

```bash
cargo run --bin kateway-control -- config.dev.yaml
```

This starts:
- REST API on `https://0.0.0.0:8443`
- gRPC on `0.0.0.0:8444` (for proxy connections)
- SQLite database at `./kateway.db`

On first startup a bootstrap admin user is created with a random password — check the logs for the credentials:

```
INFO creating bootstrap admin user (admin@kateway.local / <random-password>) — save this password, it will not be shown again
```

### 3. Log in and register a cluster

```bash
# Get an access token
curl -sk https://localhost:8443/api/v1/auth/login \
  -H 'Content-Type: application/json' \
  -d '{"username":"admin@kateway.local","password":"<password-from-logs>"}'
# → {"token":"...","expires_at":"..."}

TOKEN=<token-from-response>

# Register a cluster (returns a join token for the proxy)
curl -sk https://localhost:8443/api/v1/clusters \
  -H "Authorization: Bearer $TOKEN" \
  -H 'Content-Type: application/json' \
  -d '{"name":"dev","proxy_endpoint":"https://localhost:6443","proxy_ca":""}'
```

### 4. Start the K8s proxy

The proxy runs inside (or in front of) a Kubernetes cluster and forwards kubectl traffic.

```bash
export CONTROL_PLANE_ADDR="http://127.0.0.1:8444"
export JOIN_TOKEN="<join-token-from-cluster-registration>"
export CLUSTER_NAME="dev"
export UPSTREAM_URL="https://kubernetes.default.svc"  # or your cluster API server
export LISTEN_ADDR="0.0.0.0:6443"
export RUST_LOG="info"

cargo run --bin kateway-proxy
```

Health endpoints:
- `GET /healthz` — liveness
- `GET /readyz` — readiness (connected to control plane)

### 5. Use the CLI

```bash
# Login
kateway login --token <access-token>

# List available clusters
kateway clusters

# Select a cluster (writes kubeconfig)
kateway use dev

# Now kubectl goes through kateway
kubectl get pods
```

The CLI writes a kubeconfig entry that uses `kateway credential` as an exec-based credential plugin, so kubectl automatically obtains tokens from kateway.

## Web UI

For development:

```bash
cd web
npm run dev   # http://localhost:5173
```

The web UI provides admin screens for managing users, roles, clusters, and viewing proxy health.

## Deploy to Kubernetes

### Build the proxy image

```bash
docker build -f Dockerfile.proxy -t kateway-proxy:dev .
```

### Apply manifests

```bash
# Edit deploy/proxy.yaml — set JOIN_TOKEN in the Secret and
# CONTROL_PLANE_ADDR / CLUSTER_NAME in the Deployment env vars.
kubectl apply -f deploy/proxy.yaml
```

This creates:
- `kateway` namespace
- ServiceAccount with cluster-admin binding
- Secret for the join token
- Deployment + Service on port 6443

For external access via Istio:

```bash
kubectl apply -f deploy/istio-gateway.yaml
```

## Configuration Reference

### Control plane (`config.dev.yaml`)

```yaml
controlPlane:
  listen: "0.0.0.0:8443"          # REST API address
  grpcListen: "0.0.0.0:8444"      # gRPC address (proxy connections)
  tls:
    cert: /tmp/kateway/tls/server.crt
    key: /tmp/kateway/tls/server.key
  auth:
    tokenLifetime: 12h             # Max token lifetime
    signingKey: /tmp/kateway/keys/signing.key
  storage:
    driver: sqlite                 # sqlite or postgresql
    dsn: "sqlite:kateway.db?mode=rwc"
```

### K8s proxy (environment variables)

| Variable | Description | Example |
|---|---|---|
| `CONTROL_PLANE_ADDR` | gRPC address of the control plane | `http://control-plane:8444` |
| `JOIN_TOKEN` | Token from cluster registration | `openssl rand -base64 32` |
| `CLUSTER_NAME` | Name matching the registered cluster | `prod` |
| `UPSTREAM_URL` | K8s API server to forward to | `https://kubernetes.default.svc` |
| `LISTEN_ADDR` | Address the proxy listens on | `0.0.0.0:6443` |
| `RUST_LOG` | Log level | `info` |

### CLI (`~/.kateway/config.json`)

```json
{
  "server": "https://control-plane.example.com:8443",
  "token": "<access-token>",
  "current_cluster": "prod"
}
```

## Architecture Overview

```
                 ┌──────────────┐
                 │   Web UI     │
                 └──────┬───────┘
                        │
  ┌──────────┐   ┌──────┴───────┐   ┌─────────────┐
  │   CLI    ├──►│ Control Plane│◄──┤  K8s Proxy   │ (gRPC)
  └────┬─────┘   │  (REST+gRPC) │   └──────┬───────┘
       │         └──────────────┘          │
       │                                   │
       │         ┌──────────────┐          │
       └────────►│  K8s Proxy   ├──────────┤
        (kubectl)│  port 6443   │          ▼
                 └──────────────┘   K8s API Server
```

- **Control plane** handles auth, user/role management, and policy distribution.
- **Proxies** enforce RBAC locally using cached policies and forward allowed requests.
- **CLI** authenticates via the control plane, then talks directly to proxies for kubectl traffic.
- Proxies use Ed25519 public keys to validate tokens without calling back to the control plane.

## Running Tests

```bash
cargo test
```
