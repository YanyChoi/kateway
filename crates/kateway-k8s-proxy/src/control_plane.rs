use std::sync::Arc;

use anyhow::{Context, Result};
use tracing::info;

use kateway_proto::kateway::{
    proxy_service_client::ProxyServiceClient,
    HeartbeatRequest, JoinRequest, JoinResponse, PolicySyncRequest,
};

use crate::auth::ProxyState;

#[derive(Clone)]
pub struct ControlPlaneClient {
    client: ProxyServiceClient<tonic::transport::Channel>,
}

impl ControlPlaneClient {
    pub async fn connect(addr: &str) -> Result<Self> {
        let client = ProxyServiceClient::connect(addr.to_string())
            .await
            .with_context(|| format!("failed to connect to control plane at {addr}"))?;
        info!("connected to control plane at {addr}");
        Ok(ControlPlaneClient { client })
    }

    pub async fn join(
        &mut self,
        join_token: &str,
        proxy_id: &str,
        cluster_name: &str,
    ) -> Result<JoinResponse> {
        let resp = self
            .client
            .join(JoinRequest {
                join_token: join_token.into(),
                proxy_id: proxy_id.into(),
                cluster_name: cluster_name.into(),
            })
            .await
            .context("join RPC failed")?;
        Ok(resp.into_inner())
    }

    pub async fn sync_policies(
        &mut self,
        proxy_id: &str,
        from_version: u64,
        state: Arc<ProxyState>,
    ) -> Result<()> {
        let mut stream = self
            .client
            .sync_policies(PolicySyncRequest {
                proxy_id: proxy_id.into(),
                policy_version: from_version,
            })
            .await
            .context("sync_policies RPC failed")?
            .into_inner();

        use tokio_stream::StreamExt;
        while let Some(update) = stream.next().await {
            let update = update.context("policy stream error")?;
            info!(version = update.version, roles = update.roles.len(), "received policy update");
            state.apply_policy_update(&update)?;
        }

        info!("policy sync stream ended");
        Ok(())
    }

    pub async fn heartbeat(
        &mut self,
        proxy_id: &str,
        cluster_name: &str,
        policy_version: u64,
        active_connections: u64,
    ) -> Result<()> {
        self.client
            .heartbeat(HeartbeatRequest {
                proxy_id: proxy_id.into(),
                cluster_name: cluster_name.into(),
                policy_version,
                active_connections,
            })
            .await
            .context("heartbeat RPC failed")?;
        Ok(())
    }
}
