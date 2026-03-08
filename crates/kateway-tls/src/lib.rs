use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};
use rustls::ServerConfig;
use rustls_pemfile::{certs, private_key};
use tokio_rustls::TlsAcceptor;

/// Load a TLS server config from cert and key PEM files.
pub fn load_server_config(cert_path: &Path, key_path: &Path) -> Result<ServerConfig> {
    let cert_file = std::fs::File::open(cert_path)
        .with_context(|| format!("failed to open cert: {}", cert_path.display()))?;
    let key_file = std::fs::File::open(key_path)
        .with_context(|| format!("failed to open key: {}", key_path.display()))?;

    let certs: Vec<_> = certs(&mut std::io::BufReader::new(cert_file))
        .collect::<std::result::Result<Vec<_>, _>>()
        .context("failed to parse certificate PEM")?;

    let key = private_key(&mut std::io::BufReader::new(key_file))
        .context("failed to parse private key PEM")?
        .context("no private key found in PEM file")?;

    let config = ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .context("failed to build TLS server config")?;

    Ok(config)
}

/// Create a `TlsAcceptor` from cert and key PEM files.
pub fn make_tls_acceptor(cert_path: &Path, key_path: &Path) -> Result<TlsAcceptor> {
    let config = load_server_config(cert_path, key_path)?;
    Ok(TlsAcceptor::from(Arc::new(config)))
}
