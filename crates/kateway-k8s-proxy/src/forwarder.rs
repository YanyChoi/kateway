use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use anyhow::Result;
use http_body_util::{Either, Full};
use hyper::body::{Body, Bytes, Frame, Incoming};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response, StatusCode};
use hyper_util::client::legacy::Client;
use hyper_util::rt::TokioExecutor;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tracing::{debug, info, warn};

use crate::auth::{AuthError, ProxyState};

/// Parse a K8s API path into (namespace, resource, verb).
fn parse_k8s_request(method: &hyper::Method, path: &str) -> (String, String, String) {
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();

    let mut namespace = String::new();
    let mut resource = String::new();
    let mut resource_idx = 0;

    let mut i = 0;
    while i < segments.len() {
        if segments[i] == "namespaces" && i + 1 < segments.len() {
            namespace = segments[i + 1].to_string();
            if i + 2 < segments.len() {
                resource = segments[i + 2].to_string();
                resource_idx = i + 2;
            }
            break;
        }
        i += 1;
    }

    if namespace.is_empty() && segments.len() >= 3 {
        resource = segments.last().unwrap_or(&"").to_string();
        resource_idx = segments.len() - 1;
    }

    let has_name = !resource.is_empty() && resource_idx + 1 < segments.len();

    let verb = match *method {
        hyper::Method::GET if has_name => "get",
        hyper::Method::GET => "list",
        hyper::Method::POST => "create",
        hyper::Method::PUT => "update",
        hyper::Method::PATCH => "patch",
        hyper::Method::DELETE if has_name => "delete",
        hyper::Method::DELETE => "deletecollection",
        _ => "get",
    };

    (namespace, resource, verb.to_string())
}

fn extract_bearer_token(req: &Request<Incoming>) -> Option<&str> {
    req.headers()
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
}

/// A streaming body that wraps hyper's Incoming and passes frames through.
struct StreamingBody {
    inner: Incoming,
}

impl Body for StreamingBody {
    type Data = Bytes;
    type Error = hyper::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        Pin::new(&mut self.inner).poll_frame(cx)
    }

    fn is_end_stream(&self) -> bool {
        self.inner.is_end_stream()
    }

    fn size_hint(&self) -> hyper::body::SizeHint {
        self.inner.size_hint()
    }
}

type ProxyBody = Either<Full<Bytes>, StreamingBody>;

fn error_response(status: StatusCode, message: &str) -> Response<ProxyBody> {
    let body = serde_json::json!({
        "kind": "Status",
        "apiVersion": "v1",
        "metadata": {},
        "status": "Failure",
        "message": message,
        "code": status.as_u16(),
    });
    Response::builder()
        .status(status)
        .header("content-type", "application/json")
        .body(Either::Left(Full::new(Bytes::from(serde_json::to_vec(&body).unwrap()))))
        .unwrap()
}

fn is_upgrade_request(req: &Request<Incoming>) -> bool {
    req.headers()
        .get("connection")
        .and_then(|v| v.to_str().ok())
        .map(|v| v.to_lowercase().contains("upgrade"))
        .unwrap_or(false)
}

/// A type that implements both AsyncRead + AsyncWrite by wrapping separate halves.
/// Needed because Rust doesn't allow `dyn AsyncRead + AsyncWrite`.
enum UpstreamStream {
    Plain(tokio::net::TcpStream),
    Tls(tokio_rustls::client::TlsStream<tokio::net::TcpStream>),
}

impl AsyncRead for UpstreamStream {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            UpstreamStream::Plain(s) => Pin::new(s).poll_read(cx, buf),
            UpstreamStream::Tls(s) => Pin::new(s).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for UpstreamStream {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        match self.get_mut() {
            UpstreamStream::Plain(s) => Pin::new(s).poll_write(cx, buf),
            UpstreamStream::Tls(s) => Pin::new(s).poll_write(cx, buf),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            UpstreamStream::Plain(s) => Pin::new(s).poll_flush(cx),
            UpstreamStream::Tls(s) => Pin::new(s).poll_flush(cx),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            UpstreamStream::Plain(s) => Pin::new(s).poll_shutdown(cx),
            UpstreamStream::Tls(s) => Pin::new(s).poll_shutdown(cx),
        }
    }
}

type HttpsClient = Client<
    hyper_rustls::HttpsConnector<hyper_util::client::legacy::connect::HttpConnector>,
    Incoming,
>;

pub async fn serve(
    listener: tokio::net::TcpListener,
    state: Arc<ProxyState>,
    upstream_url: &str,
    insecure_upstream: bool,
) -> Result<()> {
    let upstream = upstream_url.to_string();
    let https_connector = build_https_connector(insecure_upstream);
    let client: HttpsClient = Client::builder(TokioExecutor::new()).build(https_connector);

    // Build a raw TLS connector for upgrade connections
    let tls_connector = build_tls_connector(insecure_upstream);

    loop {
        let (stream, addr) = listener.accept().await?;
        let state = state.clone();
        let client = client.clone();
        let upstream = upstream.clone();
        let tls_connector = tls_connector.clone();

        tokio::spawn(async move {
            let service = service_fn(move |req: Request<Incoming>| {
                let state = state.clone();
                let client = client.clone();
                let upstream = upstream.clone();
                let tls_connector = tls_connector.clone();
                async move { handle_request(req, &state, &client, &upstream, &tls_connector).await }
            });

            if let Err(e) = http1::Builder::new()
                .preserve_header_case(true)
                .serve_connection(hyper_util::rt::TokioIo::new(stream), service)
                .with_upgrades()
                .await
            {
                if !e.to_string().contains("connection closed") {
                    warn!(addr = %addr, "connection error: {e}");
                }
            }
        });
    }
}

async fn handle_request(
    req: Request<Incoming>,
    state: &ProxyState,
    client: &HttpsClient,
    upstream: &str,
    tls_connector: &tokio_rustls::TlsConnector,
) -> Result<Response<ProxyBody>, hyper::Error> {
    let method = req.method().clone();
    let path = req.uri().path().to_string();

    // Health check
    if path == "/healthz" || path == "/readyz" {
        return Ok(Response::builder()
            .status(StatusCode::OK)
            .body(Either::Left(Full::new(Bytes::from("{\"status\":\"ok\"}"))))
            .unwrap());
    }

    // Extract token
    let token = match extract_bearer_token(&req) {
        Some(t) => t.to_string(),
        None => {
            return Ok(error_response(
                StatusCode::UNAUTHORIZED,
                "missing authorization header",
            ));
        }
    };

    let (namespace, resource, verb) = parse_k8s_request(&method, &path);

    // Skip RBAC for API discovery endpoints (e.g. /api, /api/v1, /apis)
    let skip_rbac =
        path.starts_with("/api") && !path.contains("/namespaces/") && path.matches('/').count() <= 3;

    if skip_rbac {
        match state.authorize(&token, "*", "*", "*") {
            Ok(_) => {}
            Err(AuthError::TokenInvalid(msg)) => {
                return Ok(error_response(StatusCode::UNAUTHORIZED, &msg));
            }
            Err(_) => {}
        }
    } else {
        match state.authorize(&token, &namespace, &resource, &verb) {
            Ok(_) => {}
            Err(AuthError::TokenInvalid(msg)) => {
                return Ok(error_response(StatusCode::UNAUTHORIZED, &msg));
            }
            Err(AuthError::Forbidden) => {
                warn!(
                    namespace = %namespace,
                    resource = %resource,
                    verb = %verb,
                    "access denied"
                );
                return Ok(error_response(StatusCode::FORBIDDEN, "access denied"));
            }
            Err(AuthError::MissingToken) => {
                return Ok(error_response(StatusCode::UNAUTHORIZED, "missing token"));
            }
        }
    }

    state.inc_connections();

    // Check if this is an upgrade request (exec, attach, port-forward)
    if is_upgrade_request(&req) {
        let result = handle_upgrade(req, state, upstream, tls_connector).await;
        state.dec_connections();
        return result;
    }

    // Forward normal request to upstream (streaming)
    let upstream_uri = format!(
        "{}{}",
        upstream,
        req.uri()
            .path_and_query()
            .map(|pq| pq.as_str())
            .unwrap_or("/")
    );

    let mut upstream_req = Request::builder()
        .method(req.method())
        .uri(&upstream_uri);

    for (key, value) in req.headers() {
        if key != "authorization" && key != "host" {
            upstream_req = upstream_req.header(key, value);
        }
    }

    if let Ok(sa_token) =
        tokio::fs::read_to_string("/var/run/secrets/kubernetes.io/serviceaccount/token").await
    {
        upstream_req =
            upstream_req.header("authorization", format!("Bearer {}", sa_token.trim()));
    }

    debug!(uri = %upstream_uri, "forwarding request to upstream");
    let upstream_req = upstream_req.body(req.into_body()).unwrap();
    let result = client.request(upstream_req).await;
    state.dec_connections();

    match result {
        Ok(resp) => {
            let status = resp.status();
            debug!(status = %status, path = %path, "upstream response");
            let headers = resp.headers().clone();

            let mut response = Response::builder().status(status);
            for (key, value) in &headers {
                response = response.header(key, value);
            }
            Ok(response
                .body(Either::Right(StreamingBody { inner: resp.into_body() }))
                .unwrap())
        }
        Err(e) => {
            warn!("upstream request failed: {e}");
            Ok(error_response(
                StatusCode::BAD_GATEWAY,
                &format!("upstream error: {e}"),
            ))
        }
    }
}

/// Handle WebSocket/SPDY upgrade requests (exec, attach, port-forward).
async fn handle_upgrade(
    req: Request<Incoming>,
    _state: &ProxyState,
    upstream: &str,
    tls_connector: &tokio_rustls::TlsConnector,
) -> Result<Response<ProxyBody>, hyper::Error> {
    let path_and_query = req
        .uri()
        .path_and_query()
        .map(|pq| pq.as_str())
        .unwrap_or("/")
        .to_string();
    let path = req.uri().path().to_string();

    let upstream_url: hyper::Uri = upstream.parse().unwrap();
    let host = upstream_url.host().unwrap_or("kubernetes.default.svc");
    let port = upstream_url.port_u16().unwrap_or(443);
    let is_tls = upstream_url.scheme_str() == Some("https");

    info!(path = %path, "handling upgrade request");

    let sa_token = tokio::fs::read_to_string("/var/run/secrets/kubernetes.io/serviceaccount/token")
        .await
        .ok()
        .map(|t| t.trim().to_string());

    // Build the raw HTTP upgrade request
    let mut raw_request = format!(
        "{method} {path_and_query} HTTP/1.1\r\nHost: {host}\r\n",
        method = req.method(),
    );

    for (key, value) in req.headers() {
        if key == "authorization" || key == "host" {
            continue;
        }
        if let Ok(v) = value.to_str() {
            raw_request.push_str(&format!("{}: {}\r\n", key, v));
        }
    }

    if let Some(token) = &sa_token {
        raw_request.push_str(&format!("Authorization: Bearer {}\r\n", token));
    }
    raw_request.push_str("\r\n");

    // Connect to upstream
    let tcp_stream = match tokio::net::TcpStream::connect((host, port)).await {
        Ok(s) => s,
        Err(e) => {
            warn!("failed to connect to upstream for upgrade: {e}");
            return Ok(error_response(
                StatusCode::BAD_GATEWAY,
                &format!("upstream connection failed: {e}"),
            ));
        }
    };

    let mut upstream_stream = if is_tls {
        let server_name = rustls::pki_types::ServerName::try_from(host.to_string())
            .unwrap_or_else(|_| {
                rustls::pki_types::ServerName::IpAddress(
                    host.parse::<std::net::IpAddr>()
                        .unwrap_or(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST))
                        .into(),
                )
            });
        match tls_connector.connect(server_name, tcp_stream).await {
            Ok(s) => UpstreamStream::Tls(s),
            Err(e) => {
                warn!("TLS handshake failed for upgrade: {e}");
                return Ok(error_response(
                    StatusCode::BAD_GATEWAY,
                    &format!("upstream TLS failed: {e}"),
                ));
            }
        }
    } else {
        UpstreamStream::Plain(tcp_stream)
    };

    // Send the HTTP request
    if let Err(e) = upstream_stream.write_all(raw_request.as_bytes()).await {
        warn!("failed to write upgrade request: {e}");
        return Ok(error_response(
            StatusCode::BAD_GATEWAY,
            &format!("upstream write failed: {e}"),
        ));
    }

    // Read response headers
    let mut response_buf = Vec::with_capacity(4096);
    let mut temp = [0u8; 1];
    loop {
        match upstream_stream.read(&mut temp).await {
            Ok(0) => break,
            Ok(_) => {
                response_buf.push(temp[0]);
                if response_buf.len() >= 4
                    && &response_buf[response_buf.len() - 4..] == b"\r\n\r\n"
                {
                    break;
                }
                if response_buf.len() > 16384 {
                    break;
                }
            }
            Err(e) => {
                warn!("failed to read upstream upgrade response: {e}");
                return Ok(error_response(
                    StatusCode::BAD_GATEWAY,
                    &format!("upstream read failed: {e}"),
                ));
            }
        }
    }

    let response_str = String::from_utf8_lossy(&response_buf);

    let status_code = response_str
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .unwrap_or(502);

    if status_code != 101 {
        let body_text = response_str.to_string();
        warn!(status = status_code, "upstream did not upgrade");
        return Ok(Response::builder()
            .status(StatusCode::from_u16(status_code).unwrap_or(StatusCode::BAD_GATEWAY))
            .body(Either::Left(Full::new(Bytes::from(body_text))))
            .unwrap());
    }

    // Build the 101 response
    let mut response = Response::builder().status(StatusCode::SWITCHING_PROTOCOLS);
    for line in response_str.lines().skip(1) {
        let line = line.trim();
        if line.is_empty() {
            break;
        }
        if let Some((key, value)) = line.split_once(':') {
            response = response.header(key.trim(), value.trim());
        }
    }

    // Spawn bidirectional tunnel after client upgrade completes
    tokio::spawn(async move {
        match hyper::upgrade::on(req).await {
            Ok(client_upgraded) => {
                let mut client_io = hyper_util::rt::TokioIo::new(client_upgraded);
                let (mut upstream_read, mut upstream_write) =
                    tokio::io::split(&mut upstream_stream);
                let (mut client_read, mut client_write) =
                    tokio::io::split(&mut client_io);

                let c2u = tokio::io::copy(&mut client_read, &mut upstream_write);
                let u2c = tokio::io::copy(&mut upstream_read, &mut client_write);

                tokio::select! {
                    r = c2u => { if let Err(e) = r { debug!("client->upstream copy ended: {e}"); } }
                    r = u2c => { if let Err(e) = r { debug!("upstream->client copy ended: {e}"); } }
                }
            }
            Err(e) => {
                warn!("client upgrade failed: {e}");
            }
        }
    });

    Ok(response
        .body(Either::Left(Full::new(Bytes::new())))
        .unwrap())
}

fn build_tls_connector(insecure: bool) -> tokio_rustls::TlsConnector {
    let tls_config = build_client_tls_config(insecure);
    tokio_rustls::TlsConnector::from(Arc::new(tls_config))
}

fn build_client_tls_config(insecure: bool) -> rustls::ClientConfig {
    let provider = rustls::crypto::ring::default_provider();

    if insecure {
        rustls::ClientConfig::builder_with_provider(provider.into())
            .with_safe_default_protocol_versions()
            .unwrap()
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(InsecureVerifier))
            .with_no_client_auth()
    } else {
        let mut roots = rustls::RootCertStore::empty();

        if let Ok(ca_bytes) = std::fs::read("/var/run/secrets/kubernetes.io/serviceaccount/ca.crt")
        {
            let mut reader = &ca_bytes[..];
            let certs = rustls_pemfile::certs(&mut reader);
            for cert in certs.flatten() {
                let _ = roots.add(cert);
            }
        }

        for cert in rustls_native_certs::load_native_certs().certs {
            let _ = roots.add(cert);
        }

        rustls::ClientConfig::builder_with_provider(
            rustls::crypto::ring::default_provider().into(),
        )
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth()
    }
}

fn build_https_connector(
    insecure: bool,
) -> hyper_rustls::HttpsConnector<hyper_util::client::legacy::connect::HttpConnector> {
    let tls_config = build_client_tls_config(insecure);

    hyper_rustls::HttpsConnectorBuilder::new()
        .with_tls_config(tls_config)
        .https_or_http()
        .enable_http1()
        .build()
}

#[derive(Debug)]
struct InsecureVerifier;

impl rustls::client::danger::ServerCertVerifier for InsecureVerifier {
    fn verify_server_cert(
        &self,
        _: &rustls::pki_types::CertificateDer<'_>,
        _: &[rustls::pki_types::CertificateDer<'_>],
        _: &rustls::pki_types::ServerName<'_>,
        _: &[u8],
        _: rustls::pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        Ok(rustls::client::danger::ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &rustls::pki_types::CertificateDer<'_>,
        _: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
    }
    fn verify_tls13_signature(
        &self,
        _: &[u8],
        _: &rustls::pki_types::CertificateDer<'_>,
        _: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
    }
    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        rustls::crypto::ring::default_provider()
            .signature_verification_algorithms
            .supported_schemes()
    }
}
