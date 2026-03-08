use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::RwLock;

use anyhow::{Context, Result};
use tokio::sync::Notify;

use kateway_auth::{AccessToken, TokenClaims, VerifyingKey};
use kateway_proto::kateway::PolicyUpdate;
use kateway_rbac::{KubeRequest, PolicyEngine, Role};

/// Shared proxy state: signing key, cached policies, readiness.
pub struct ProxyState {
    verifying_key: RwLock<VerifyingKey>,
    policy_engine: RwLock<PolicyEngine>,
    policy_version: AtomicU64,
    connections: AtomicU64,
    cluster_name: String,
    ready: Notify,
    ready_flag: std::sync::atomic::AtomicBool,
}

impl ProxyState {
    pub fn new(signing_public_key: &[u8], cluster_name: &str) -> Result<Self> {
        let key_bytes: [u8; 32] = signing_public_key
            .try_into()
            .map_err(|_| anyhow::anyhow!("invalid signing public key length"))?;
        let verifying_key =
            VerifyingKey::from_bytes(&key_bytes).context("invalid signing public key")?;

        Ok(ProxyState {
            verifying_key: RwLock::new(verifying_key),
            policy_engine: RwLock::new(PolicyEngine::new()),
            policy_version: AtomicU64::new(0),
            connections: AtomicU64::new(0),
            cluster_name: cluster_name.to_string(),
            ready: Notify::new(),
            ready_flag: std::sync::atomic::AtomicBool::new(false),
        })
    }

    /// Apply a policy update from the control plane.
    pub fn apply_policy_update(&self, update: &PolicyUpdate) -> Result<()> {
        // Update signing key
        if update.signing_public_key.len() == 32 {
            let key_bytes: [u8; 32] = update.signing_public_key.clone().try_into().unwrap();
            if let Ok(key) = VerifyingKey::from_bytes(&key_bytes) {
                *self.verifying_key.write().unwrap() = key;
            }
        }

        // Parse roles
        let roles: Vec<Role> = update
            .roles
            .iter()
            .filter_map(|bytes| serde_json::from_slice(bytes).ok())
            .collect();

        let mut engine = self.policy_engine.write().unwrap();
        engine.set_roles(roles);
        drop(engine);

        self.policy_version
            .store(update.version, Ordering::SeqCst);

        // Mark ready after first update
        if !self.ready_flag.load(Ordering::SeqCst) {
            self.ready_flag.store(true, Ordering::SeqCst);
            self.ready.notify_waiters();
        }

        Ok(())
    }

    /// Wait until the first policy sync is complete.
    pub async fn wait_ready(&self) {
        if self.ready_flag.load(Ordering::SeqCst) {
            return;
        }
        self.ready.notified().await;
    }

    /// Validate a bearer token and check RBAC for the given request.
    pub fn authorize(
        &self,
        token_str: &str,
        namespace: &str,
        resource: &str,
        verb: &str,
    ) -> Result<TokenClaims, AuthError> {
        let key = self.verifying_key.read().unwrap();
        let token = AccessToken(token_str.to_string());
        let claims = token.verify(&key).map_err(|e| AuthError::TokenInvalid(e.to_string()))?;

        let engine = self.policy_engine.read().unwrap();
        let request = KubeRequest {
            cluster: &self.cluster_name,
            namespace,
            api_group: "",
            resource,
            verb,
        };
        if !engine.is_allowed(&claims.roles, &request) {
            return Err(AuthError::Forbidden);
        }

        Ok(claims)
    }

    pub fn policy_version(&self) -> u64 {
        self.policy_version.load(Ordering::SeqCst)
    }

    pub fn active_connections(&self) -> u64 {
        self.connections.load(Ordering::SeqCst)
    }

    pub fn inc_connections(&self) {
        self.connections.fetch_add(1, Ordering::SeqCst);
    }

    pub fn dec_connections(&self) {
        self.connections.fetch_sub(1, Ordering::SeqCst);
    }
}

#[derive(Debug)]
pub enum AuthError {
    TokenInvalid(String),
    Forbidden,
    MissingToken,
}

impl std::fmt::Display for AuthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AuthError::TokenInvalid(msg) => write!(f, "invalid token: {msg}"),
            AuthError::Forbidden => write!(f, "forbidden"),
            AuthError::MissingToken => write!(f, "missing authorization header"),
        }
    }
}
