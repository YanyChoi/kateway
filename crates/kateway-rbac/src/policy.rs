use serde::{Deserialize, Serialize};

/// A role defines what a user can access across clusters and servers.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Role {
    /// Unique role name (e.g., `developer`, `sre`).
    pub name: String,
    /// Max token lifetime for users with this role, in seconds.
    /// Capped by the global `tokenLifetime`.
    pub max_session_duration_secs: Option<u64>,
    /// K8s access rules per cluster.
    pub cluster_policies: Vec<ClusterPolicy>,
    /// Server visibility rules.
    pub server_policies: Vec<ServerPolicy>,
}

/// Access rules for a specific K8s cluster.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClusterPolicy {
    /// Cluster name.
    pub cluster: String,
    /// Allowed namespaces (supports `*` wildcard, e.g., `app-*`).
    pub namespaces: Vec<String>,
    /// Allowed resources and verbs.
    pub rules: Vec<ResourceRule>,
}

/// A rule defining allowed API group, resources, and verbs.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ResourceRule {
    /// API group (`""` for core, `"apps"`, `"*"` for all).
    pub group: String,
    /// Resource types (`pods`, `deployments`, `*`).
    pub resources: Vec<String>,
    /// Allowed verbs (`get`, `list`, `watch`, `create`, `update`, `delete`, `*`).
    pub verbs: Vec<String>,
}

/// Server visibility rule based on instance tags.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ServerPolicy {
    /// Access method type (`ssm`, `proxy`, `ssh`).
    pub r#type: String,
    /// Required instance tags (e.g., `environment: staging`).
    pub tags: std::collections::HashMap<String, String>,
}
