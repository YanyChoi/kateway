mod auth;
mod control_plane;
mod forwarder;

use std::sync::Arc;

use anyhow::Result;
use clap::Parser;
use tracing::info;
use tracing_subscriber::EnvFilter;

use crate::auth::ProxyState;
use crate::control_plane::ControlPlaneClient;

#[derive(Parser)]
#[command(name = "kateway-proxy", about = "Kateway K8s Proxy")]
struct Cli {
    /// Control plane gRPC address (e.g. http://127.0.0.1:8444)
    #[arg(long, env = "CONTROL_PLANE_ADDR")]
    control_plane: String,

    /// Join token for authenticating to the control plane
    #[arg(long, env = "JOIN_TOKEN")]
    join_token: String,

    /// Cluster name this proxy serves
    #[arg(long, env = "CLUSTER_NAME")]
    cluster_name: String,

    /// Unique proxy instance ID (defaults to hostname)
    #[arg(long, env = "PROXY_ID")]
    proxy_id: Option<String>,

    /// Upstream K8s API server URL (e.g. https://kubernetes.default.svc)
    #[arg(long, env = "UPSTREAM_URL")]
    upstream_url: String,

    /// Listen address for kubectl connections
    #[arg(long, default_value = "0.0.0.0:6443", env = "LISTEN_ADDR")]
    listen: String,

    /// Accept any upstream TLS certificate (dev only)
    #[arg(long, env = "INSECURE_UPSTREAM")]
    insecure_upstream: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let cli = Cli::parse();

    let proxy_id = cli.proxy_id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    info!(
        proxy_id = %proxy_id,
        cluster = %cli.cluster_name,
        upstream = %cli.upstream_url,
        "starting kateway proxy"
    );

    // Connect to control plane
    let mut cp_client = ControlPlaneClient::connect(&cli.control_plane).await?;

    // Join
    let join_resp = cp_client
        .join(&cli.join_token, &proxy_id, &cli.cluster_name)
        .await?;

    if !join_resp.accepted {
        anyhow::bail!("join rejected: {}", join_resp.message);
    }
    info!("joined control plane successfully");

    // Initialize proxy state with the signing key from join response
    let state = Arc::new(ProxyState::new(
        &join_resp.signing_public_key,
        &cli.cluster_name,
    )?);

    // Start policy sync in background
    let state_clone = state.clone();
    let mut cp_for_sync = cp_client.clone();
    let proxy_id_sync = proxy_id.clone();
    tokio::spawn(async move {
        if let Err(e) = cp_for_sync
            .sync_policies(&proxy_id_sync, 0, state_clone)
            .await
        {
            tracing::error!("policy sync failed: {e}");
        }
    });

    // Wait for first policy sync before accepting traffic
    state.wait_ready().await;
    info!("policy sync complete, proxy is ready");

    // Start heartbeat in background
    let state_for_hb = state.clone();
    let mut cp_for_hb = cp_client.clone();
    let proxy_id_hb = proxy_id.clone();
    let cluster_hb = cli.cluster_name.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;
            let version = state_for_hb.policy_version();
            let conns = state_for_hb.active_connections();
            if let Err(e) = cp_for_hb
                .heartbeat(&proxy_id_hb, &cluster_hb, version, conns)
                .await
            {
                tracing::warn!("heartbeat failed: {e}");
            }
        }
    });

    // Start the HTTP reverse proxy
    let listener = tokio::net::TcpListener::bind(&cli.listen).await?;
    info!("proxy listening on {}", cli.listen);

    forwarder::serve(listener, state, &cli.upstream_url, cli.insecure_upstream).await
}
