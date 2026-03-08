# Kateway

A Kubernetes access gateway that provides centralized authentication, authorization, and audit control for kubectl access to clusters.

## Overview

Kateway sits between users and Kubernetes clusters, acting as a secure gateway that enforces identity-based access policies. It separates the **control plane** (auth, RBAC, policy distribution, audit) from the **data plane** (K8s proxy per cluster) so kubectl traffic never bottlenecks through the management layer.

See [docs/plan.md](docs/plan.md) for the full architecture, requirements, and development roadmap.

## Tech Stack

- **Language**: Rust
- **Control Plane**: tokio, axum, tonic (gRPC)
- **K8s Proxy**: tokio, hyper, tonic
- **CLI**: clap
- **Web UI**: React / Next.js
- **Storage**: PostgreSQL (sqlx)

## Project Structure

```
kateway/
├── crates/
│   ├── kateway-control/      # Control plane binary
│   ├── kateway-k8s-proxy/    # K8s proxy binary
│   ├── kateway-cli/          # CLI binary
│   ├── kateway-auth/         # Authentication (Ed25519 tokens)
│   ├── kateway-rbac/         # Role and policy engine
│   ├── kateway-audit/        # Audit logging
│   ├── kateway-ssm/          # AWS SSM integration
│   ├── kateway-config/       # Configuration loading
│   ├── kateway-tls/          # Certificate management (rustls)
│   └── kateway-proto/        # gRPC protobuf definitions
├── web/                      # Admin web UI
├── deploy/
│   ├── helm/                 # Helm chart (EKS)
│   └── terraform/            # AWS infrastructure
├── docs/
│   └── plan.md               # Architecture & requirements
├── Cargo.toml
└── mise.toml
```

## Prerequisites

- [mise](https://mise.jdx.dev/) for toolchain management
- Rust (managed via mise)

## Getting Started

```sh
# Install dependencies via mise
mise install

# Build all crates
cargo build

# Run tests
cargo test
```

## License

TBD
