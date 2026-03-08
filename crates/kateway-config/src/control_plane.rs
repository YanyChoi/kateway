use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlPlaneConfig {
    #[serde(rename = "controlPlane")]
    pub control_plane: ControlPlane,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlPlane {
    pub listen: String,
    /// gRPC listen address for proxy connections (default: 127.0.0.1:8444)
    #[serde(rename = "grpcListen", default = "default_grpc_listen")]
    pub grpc_listen: String,
    pub tls: TlsConfig,
    pub auth: AuthConfig,
    pub storage: StorageConfig,
    #[serde(default)]
    pub aws: Option<AwsConfig>,
    #[serde(default)]
    pub audit: Option<AuditBackendConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TlsConfig {
    pub cert: String,
    pub key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthConfig {
    /// Global token lifetime (e.g., "12h").
    #[serde(rename = "tokenLifetime")]
    pub token_lifetime: String,
    /// Path to Ed25519 private signing key.
    #[serde(rename = "signingKey")]
    pub signing_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageConfig {
    pub driver: String,
    pub dsn: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AwsConfig {
    pub region: String,
    #[serde(default)]
    pub ssm: Option<SsmConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SsmConfig {
    #[serde(rename = "instanceFilters")]
    pub instance_filters: Vec<InstanceFilter>,
    #[serde(rename = "refreshInterval")]
    pub refresh_interval: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstanceFilter {
    pub key: String,
    pub values: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditBackendConfig {
    pub backend: String,
    pub endpoint: String,
}

fn default_grpc_listen() -> String {
    "127.0.0.1:8444".to_string()
}
