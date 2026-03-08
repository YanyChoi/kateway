use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProxyConfig {
    #[serde(rename = "k8sProxy")]
    pub k8s_proxy: K8sProxy,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct K8sProxy {
    pub listen: String,
    pub tls: ProxyTlsConfig,
    #[serde(rename = "controlPlane")]
    pub control_plane: ControlPlaneConnection,
    #[serde(default)]
    pub audit: Option<ProxyAuditConfig>,
    #[serde(default, rename = "rateLimit")]
    pub rate_limit: Option<RateLimitConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProxyTlsConfig {
    pub cert: String,
    pub key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlPlaneConnection {
    pub endpoint: String,
    #[serde(rename = "joinToken")]
    pub join_token: String,
    #[serde(rename = "policySyncInterval")]
    pub policy_sync_interval: String,
    #[serde(rename = "heartbeatInterval")]
    pub heartbeat_interval: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProxyAuditConfig {
    #[serde(rename = "bufferSize")]
    pub buffer_size: usize,
    #[serde(rename = "flushInterval")]
    pub flush_interval: String,
    #[serde(rename = "localFallbackPath")]
    pub local_fallback_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RateLimitConfig {
    #[serde(rename = "requestsPerSecond")]
    pub requests_per_second: u32,
    #[serde(rename = "burstSize")]
    pub burst_size: u32,
}
