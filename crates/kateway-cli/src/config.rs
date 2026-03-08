use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct CliConfig {
    #[serde(default)]
    pub server: String,
    #[serde(default)]
    pub token: String,
    #[serde(default)]
    pub current_cluster: Option<String>,
}

fn config_dir() -> Result<PathBuf> {
    let home = dirs::home_dir().context("could not determine home directory")?;
    Ok(home.join(".kateway"))
}

fn config_path() -> Result<PathBuf> {
    Ok(config_dir()?.join("config.json"))
}

pub fn load() -> Result<CliConfig> {
    let path = config_path()?;
    if !path.exists() {
        return Ok(CliConfig::default());
    }
    let data = std::fs::read_to_string(&path)
        .with_context(|| format!("failed to read {}", path.display()))?;
    let cfg: CliConfig =
        serde_json::from_str(&data).with_context(|| format!("failed to parse {}", path.display()))?;
    Ok(cfg)
}

pub fn save(cfg: &CliConfig) -> Result<()> {
    let dir = config_dir()?;
    std::fs::create_dir_all(&dir)?;
    let path = config_path()?;
    let data = serde_json::to_string_pretty(cfg)?;
    std::fs::write(&path, data).with_context(|| format!("failed to write {}", path.display()))?;
    Ok(())
}

/// Load config and apply --server override, bail if no server or token.
pub fn load_with_server(server: Option<String>) -> Result<CliConfig> {
    let mut cfg = load()?;
    if let Some(s) = server {
        cfg.server = s;
    }
    if cfg.server.is_empty() {
        anyhow::bail!("No server configured. Use --server <url> or set it in ~/.kateway/config.json");
    }
    if cfg.token.is_empty() {
        anyhow::bail!("Not logged in. Run: kateway login --token <token>");
    }
    Ok(cfg)
}
