use std::sync::Arc;

use tokio_stream::wrappers::WatchStream;
use tonic::{Request, Response, Status};
use tracing::{info, warn};

use kateway_proto::kateway::{
    proxy_service_server::ProxyService,
    AuditLogBatch, AuditLogResponse,
    HeartbeatRequest, HeartbeatResponse,
    JoinRequest, JoinResponse,
    PolicySyncRequest, PolicyUpdate,
};

use crate::db;
use crate::state::AppState;

pub struct ProxyServiceImpl {
    state: Arc<AppState>,
}

impl ProxyServiceImpl {
    pub fn new(state: Arc<AppState>) -> Self {
        ProxyServiceImpl { state }
    }

    async fn build_policy_update(&self) -> Result<PolicyUpdate, Status> {
        let version = self.state.current_policy_version();
        let pub_key = self.state.signing_key.verifying_key().to_bytes().to_vec();

        let roles = db::list_roles(&self.state.db)
            .await
            .map_err(|e| Status::internal(format!("failed to load roles: {e}")))?;

        let role_bytes: Vec<Vec<u8>> = roles
            .into_iter()
            .map(|r| {
                let obj = serde_json::json!({
                    "name": r.name,
                    "max_session_duration_secs": r.max_session_duration_secs,
                    "cluster_policies": serde_json::from_str::<serde_json::Value>(&r.cluster_policies).unwrap_or_default(),
                    "server_policies": serde_json::from_str::<serde_json::Value>(&r.server_policies).unwrap_or_default(),
                });
                serde_json::to_vec(&obj).unwrap_or_default()
            })
            .collect();

        Ok(PolicyUpdate {
            version,
            signing_public_key: pub_key,
            roles: role_bytes,
        })
    }

    async fn verify_join_token(&self, cluster_name: &str, join_token: &str) -> Result<(), Status> {
        let cluster = db::get_cluster(&self.state.db, cluster_name)
            .await
            .map_err(|_| Status::not_found(format!("cluster '{cluster_name}' not found")))?;

        db::verify_password(join_token, &cluster.join_token)
            .map_err(|_| Status::unauthenticated("invalid join token"))?;

        Ok(())
    }
}

#[tonic::async_trait]
impl ProxyService for ProxyServiceImpl {
    async fn join(&self, request: Request<JoinRequest>) -> Result<Response<JoinResponse>, Status> {
        let req = request.into_inner();
        info!(
            proxy_id = %req.proxy_id,
            cluster = %req.cluster_name,
            "proxy join request"
        );

        if let Err(e) = self.verify_join_token(&req.cluster_name, &req.join_token).await {
            warn!(
                proxy_id = %req.proxy_id,
                cluster = %req.cluster_name,
                "join rejected: {e}"
            );
            return Ok(Response::new(JoinResponse {
                accepted: false,
                message: e.message().to_string(),
                signing_public_key: vec![],
                policy_version: 0,
            }));
        }

        // Register the proxy
        db::upsert_proxy(&self.state.db, &req.proxy_id, &req.cluster_name, 0, 0)
            .await
            .map_err(|e| Status::internal(format!("failed to register proxy: {e}")))?;

        let pub_key = self.state.signing_key.verifying_key().to_bytes().to_vec();
        let version = self.state.current_policy_version();

        info!(
            proxy_id = %req.proxy_id,
            cluster = %req.cluster_name,
            "proxy joined successfully"
        );

        Ok(Response::new(JoinResponse {
            accepted: true,
            message: "welcome".into(),
            signing_public_key: pub_key,
            policy_version: version,
        }))
    }

    type SyncPoliciesStream = std::pin::Pin<
        Box<dyn tokio_stream::Stream<Item = Result<PolicyUpdate, Status>> + Send>,
    >;

    async fn sync_policies(
        &self,
        request: Request<PolicySyncRequest>,
    ) -> Result<Response<Self::SyncPoliciesStream>, Status> {
        let req = request.into_inner();
        info!(
            proxy_id = %req.proxy_id,
            from_version = req.policy_version,
            "policy sync stream started"
        );

        // Send initial snapshot immediately
        let initial = self.build_policy_update().await?;

        let rx = self.state.policy_tx().subscribe();
        let state = self.state.clone();

        let stream = async_stream::try_stream! {
            // Always send the current snapshot first
            yield initial;

            let mut watch_stream = WatchStream::new(rx);
            use tokio_stream::StreamExt;
            while let Some(_new_version) = watch_stream.next().await {
                let version = state.current_policy_version();
                let pub_key = state.signing_key.verifying_key().to_bytes().to_vec();

                let roles = db::list_roles(&state.db)
                    .await
                    .map_err(|e| Status::internal(format!("failed to load roles: {e}")))?;

                let role_bytes: Vec<Vec<u8>> = roles
                    .into_iter()
                    .map(|r| {
                        let obj = serde_json::json!({
                            "name": r.name,
                            "max_session_duration_secs": r.max_session_duration_secs,
                            "cluster_policies": serde_json::from_str::<serde_json::Value>(&r.cluster_policies).unwrap_or_default(),
                            "server_policies": serde_json::from_str::<serde_json::Value>(&r.server_policies).unwrap_or_default(),
                        });
                        serde_json::to_vec(&obj).unwrap_or_default()
                    })
                    .collect();

                yield PolicyUpdate {
                    version,
                    signing_public_key: pub_key,
                    roles: role_bytes,
                };
            }
        };

        Ok(Response::new(Box::pin(stream)))
    }

    async fn heartbeat(
        &self,
        request: Request<HeartbeatRequest>,
    ) -> Result<Response<HeartbeatResponse>, Status> {
        let req = request.into_inner();

        db::upsert_proxy(
            &self.state.db,
            &req.proxy_id,
            &req.cluster_name,
            req.policy_version as i64,
            req.active_connections as i64,
        )
        .await
        .map_err(|e| Status::internal(format!("failed to update proxy: {e}")))?;

        Ok(Response::new(HeartbeatResponse {
            acknowledged: true,
        }))
    }

    async fn submit_audit_logs(
        &self,
        request: Request<AuditLogBatch>,
    ) -> Result<Response<AuditLogResponse>, Status> {
        let req = request.into_inner();
        let count = req.entries.len() as u64;

        // For now, just log them. Phase 2 will store in DB/Elasticsearch.
        for entry in &req.entries {
            if let Ok(json) = serde_json::from_slice::<serde_json::Value>(entry) {
                tracing::debug!(proxy_id = %req.proxy_id, audit = %json, "audit entry");
            }
        }

        info!(
            proxy_id = %req.proxy_id,
            count = count,
            "received audit log batch"
        );

        Ok(Response::new(AuditLogResponse {
            accepted_count: count,
        }))
    }
}
