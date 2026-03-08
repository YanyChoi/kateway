use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use tracing::info;
use tracing_subscriber::EnvFilter;

use kateway_auth::KeyPair;
use kateway_config::ControlPlaneConfig;
use kateway_control::{api, db, grpc, state};
use kateway_proto::kateway::proxy_service_server::ProxyServiceServer;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let config_path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "config.yaml".to_string());

    let config: ControlPlaneConfig = kateway_config::load_from_file(&PathBuf::from(&config_path))?;

    let signing_key_path = PathBuf::from(&config.control_plane.auth.signing_key);
    let signing_key = if signing_key_path.exists() {
        info!("loading signing key from {}", signing_key_path.display());
        kateway_auth::SigningKey::from_pem_file(&signing_key_path)?
    } else {
        info!("generating new signing key at {}", signing_key_path.display());
        let kp = KeyPair::generate();
        if let Some(parent) = signing_key_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        kp.signing.save_pem(&signing_key_path)?;
        kp.signing
    };

    let pool = db::connect(&config.control_plane.storage).await?;
    db::migrate(&pool).await?;
    db::ensure_bootstrap_admin(&pool).await?;

    // Policy change notification channel
    let (policy_tx, _policy_rx) = tokio::sync::watch::channel(1u64);
    let state = Arc::new(state::AppState::new(config.clone(), signing_key, pool, policy_tx));

    let grpc_service = grpc::ProxyServiceImpl::new(state.clone());

    // Start gRPC server for proxy connections
    let grpc_listen = config.control_plane.grpc_listen.parse()?;
    let grpc_handle = tokio::spawn(async move {
        info!("gRPC server listening on {}", grpc_listen);
        tonic::transport::Server::builder()
            .add_service(ProxyServiceServer::new(grpc_service))
            .serve(grpc_listen)
            .await
    });

    // Start HTTP server for REST API + Web UI
    let listen = &config.control_plane.listen;
    let app = api::router(state);
    let listener = tokio::net::TcpListener::bind(listen).await?;
    info!("control plane listening on {listen}");

    tokio::select! {
        result = axum::serve(listener, app) => {
            result?;
        }
        result = grpc_handle => {
            result??;
        }
    }

    Ok(())
}
