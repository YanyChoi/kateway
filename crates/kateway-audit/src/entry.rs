use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// A single audit log entry for a proxied K8s API request.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEntry {
    /// User ID from the access token.
    pub user_id: String,
    /// Timestamp of the request.
    pub timestamp: DateTime<Utc>,
    /// Target cluster name.
    pub cluster: String,
    /// K8s namespace.
    pub namespace: String,
    /// K8s resource type (e.g., `pods`).
    pub resource: String,
    /// K8s API group.
    pub api_group: String,
    /// HTTP verb / K8s verb (e.g., `get`, `list`, `delete`).
    pub verb: String,
    /// Resource name (if applicable).
    pub resource_name: Option<String>,
    /// HTTP response status code.
    pub status_code: u16,
    /// Whether the request was allowed by RBAC.
    pub allowed: bool,
    /// Request latency in milliseconds.
    pub latency_ms: u64,
}

impl AuditEntry {
    pub fn new(
        user_id: impl Into<String>,
        cluster: impl Into<String>,
        namespace: impl Into<String>,
        resource: impl Into<String>,
        api_group: impl Into<String>,
        verb: impl Into<String>,
    ) -> Self {
        AuditEntry {
            user_id: user_id.into(),
            timestamp: Utc::now(),
            cluster: cluster.into(),
            namespace: namespace.into(),
            resource: resource.into(),
            api_group: api_group.into(),
            verb: verb.into(),
            resource_name: None,
            status_code: 0,
            allowed: false,
            latency_ms: 0,
        }
    }

    pub fn with_resource_name(mut self, name: impl Into<String>) -> Self {
        self.resource_name = Some(name.into());
        self
    }

    pub fn with_result(mut self, status_code: u16, allowed: bool, latency_ms: u64) -> Self {
        self.status_code = status_code;
        self.allowed = allowed;
        self.latency_ms = latency_ms;
        self
    }
}
