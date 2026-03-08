use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// A managed EC2 instance discovered via SSM.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManagedInstance {
    pub instance_id: String,
    pub name: Option<String>,
    pub ip_address: Option<String>,
    pub platform_type: Option<String>,
    pub ping_status: String,
    pub tags: HashMap<String, String>,
}

/// Filter for SSM instance queries.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstanceFilter {
    pub key: String,
    pub values: Vec<String>,
}
