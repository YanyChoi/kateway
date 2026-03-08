use anyhow::{Context, Result};
use serde::Deserialize;

pub struct Client {
    http: reqwest::Client,
    base_url: String,
    token: String,
}

#[derive(Debug, Deserialize)]
pub struct UserInfo {
    #[allow(dead_code)]
    pub id: String,
    pub name: String,
    pub email: String,
    pub roles: Vec<String>,
    pub token_expires_at: String,
}

#[derive(Debug, Deserialize)]
pub struct Cluster {
    pub name: String,
    pub proxy_endpoint: String,
    pub proxy_ca: String,
    pub proxy_status: String,
    pub last_heartbeat: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ErrorBody {
    error: ErrorDetail,
}

#[derive(Debug, Deserialize)]
struct ErrorDetail {
    message: String,
}

impl Client {
    pub fn new(base_url: &str, token: &str) -> Result<Self> {
        let http = reqwest::Client::builder()
            .danger_accept_invalid_certs(true)
            .build()
            .context("failed to create HTTP client")?;
        Ok(Client {
            http,
            base_url: base_url.trim_end_matches('/').to_string(),
            token: token.to_string(),
        })
    }

    async fn get<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<T> {
        let url = format!("{}/api/v1{}", self.base_url, path);
        let resp = self
            .http
            .get(&url)
            .header("Authorization", format!("Bearer {}", self.token))
            .send()
            .await
            .with_context(|| format!("request to {} failed", url))?;

        if !resp.status().is_success() {
            let status = resp.status();
            if let Ok(body) = resp.json::<ErrorBody>().await {
                anyhow::bail!("{}: {}", status, body.error.message);
            }
            anyhow::bail!("request failed: {}", status);
        }

        resp.json().await.context("failed to parse response")
    }

    pub async fn userinfo(&self) -> Result<UserInfo> {
        self.get("/auth/userinfo").await
    }

    pub async fn list_clusters(&self) -> Result<Vec<Cluster>> {
        #[derive(Deserialize)]
        struct Resp {
            clusters: Vec<Cluster>,
        }
        let resp: Resp = self.get("/clusters").await?;
        Ok(resp.clusters)
    }

    pub async fn get_cluster(&self, name: &str) -> Result<Cluster> {
        self.get(&format!("/clusters/{}", name)).await
    }
}
