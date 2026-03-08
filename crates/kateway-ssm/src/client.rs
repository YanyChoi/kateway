use std::collections::HashMap;

use anyhow::{Context, Result};
use aws_sdk_ssm::Client;
use tracing::debug;

use crate::types::{InstanceFilter, ManagedInstance};

/// Client for querying AWS SSM managed instances.
pub struct SsmClient {
    client: Client,
    filters: Vec<InstanceFilter>,
}

impl SsmClient {
    /// Create a new SSM client with the given AWS config and instance filters.
    pub fn new(client: Client, filters: Vec<InstanceFilter>) -> Self {
        SsmClient { client, filters }
    }

    /// Create from AWS SDK config.
    pub async fn from_region(region: &str, filters: Vec<InstanceFilter>) -> Result<Self> {
        let config = aws_config::defaults(aws_config::BehaviorVersion::latest())
            .region(aws_sdk_ssm::config::Region::new(region.to_string()))
            .load()
            .await;
        let client = Client::new(&config);
        Ok(SsmClient { client, filters })
    }

    /// List all SSM-managed instances matching the configured filters.
    pub async fn list_instances(&self) -> Result<Vec<ManagedInstance>> {
        let mut instances = Vec::new();
        let mut next_token: Option<String> = None;

        loop {
            let mut req = self
                .client
                .describe_instance_information()
                .max_results(50);

            for filter in &self.filters {
                req = req.filters(
                    aws_sdk_ssm::types::InstanceInformationStringFilter::builder()
                        .key(&filter.key)
                        .set_values(Some(filter.values.clone()))
                        .build()
                        .context("failed to build SSM filter")?,
                );
            }

            if let Some(token) = &next_token {
                req = req.next_token(token);
            }

            let resp = req.send().await.context("SSM DescribeInstanceInformation failed")?;

            for info in resp.instance_information_list() {
                let instance_id = info
                    .instance_id()
                    .unwrap_or_default()
                    .to_string();

                let ping_status = info
                    .ping_status()
                    .map(|s: &aws_sdk_ssm::types::PingStatus| s.as_str().to_string())
                    .unwrap_or_default();

                let name = info.name().map(|s: &str| s.to_string());
                let ip_address = info.ip_address().map(|s: &str| s.to_string());
                let platform_type = info
                    .platform_type()
                    .map(|p: &aws_sdk_ssm::types::PlatformType| p.as_str().to_string());

                instances.push(ManagedInstance {
                    instance_id,
                    name,
                    ip_address,
                    platform_type,
                    ping_status,
                    tags: HashMap::new(), // Tags require separate DescribeTags call
                });
            }

            next_token = resp.next_token().map(|s| s.to_string());
            if next_token.is_none() {
                break;
            }
        }

        debug!("found {} SSM managed instances", instances.len());
        Ok(instances)
    }
}
