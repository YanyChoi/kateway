use std::sync::atomic::{AtomicU64, Ordering};

use kateway_auth::SigningKey;
use kateway_config::ControlPlaneConfig;
use sqlx::Pool;
use tokio::sync::watch;

use crate::db::Db;

pub struct AppState {
    pub config: ControlPlaneConfig,
    pub signing_key: SigningKey,
    pub db: Pool<Db>,
    pub policy_version: AtomicU64,
    policy_tx: watch::Sender<u64>,
}

impl AppState {
    pub fn new(
        config: ControlPlaneConfig,
        signing_key: SigningKey,
        db: Pool<Db>,
        policy_tx: watch::Sender<u64>,
    ) -> Self {
        AppState {
            config,
            signing_key,
            db,
            policy_version: AtomicU64::new(1),
            policy_tx,
        }
    }

    pub fn bump_policy_version(&self) -> u64 {
        let new_version = self.policy_version.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = self.policy_tx.send(new_version);
        new_version
    }

    pub fn current_policy_version(&self) -> u64 {
        self.policy_version.load(Ordering::SeqCst)
    }

    pub fn policy_tx(&self) -> &watch::Sender<u64> {
        &self.policy_tx
    }
}
