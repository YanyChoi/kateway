mod client;
mod config;
mod credential;

use anyhow::Result;
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "kateway", about = "Kateway — Kubernetes access gateway CLI")]
struct Cli {
    /// Control plane URL (overrides config)
    #[arg(long, global = true)]
    server: Option<String>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Authenticate with the control plane
    Login {
        /// Access token provided by admin
        #[arg(long)]
        token: String,
    },
    /// Clear local credentials
    Logout,
    /// List available Kubernetes clusters
    Clusters,
    /// Select a cluster and configure kubeconfig
    Use {
        /// Cluster name
        cluster: String,
    },
    /// Output ExecCredential for kubectl (called automatically)
    Credential,
    /// Show current session info
    Status,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Command::Login { token } => cmd_login(cli.server, token).await,
        Command::Logout => cmd_logout(),
        Command::Clusters => cmd_clusters(cli.server).await,
        Command::Use { cluster } => cmd_use(cli.server, cluster).await,
        Command::Credential => cmd_credential(),
        Command::Status => cmd_status(cli.server).await,
    }
}

async fn cmd_login(server: Option<String>, token: String) -> Result<()> {
    let mut cfg = config::load()?;
    if let Some(s) = server {
        cfg.server = s;
    }
    if cfg.server.is_empty() {
        anyhow::bail!("No server configured. Use --server <url> or set it in ~/.kateway/config.json");
    }

    cfg.token = token.clone();

    // Validate token by calling userinfo
    let c = client::Client::new(&cfg.server, &cfg.token)?;
    let info = c.userinfo().await?;

    config::save(&cfg)?;

    println!("Logged in as {} ({})", info.name, info.email);
    println!("Roles: {}", info.roles.join(", "));
    println!("Token expires: {}", info.token_expires_at);
    Ok(())
}

fn cmd_logout() -> Result<()> {
    let mut cfg = config::load()?;
    cfg.token.clear();
    cfg.current_cluster.take();
    config::save(&cfg)?;
    println!("Logged out. Local credentials cleared.");
    println!("Note: signed tokens remain valid until expiry.");
    Ok(())
}

async fn cmd_clusters(server: Option<String>) -> Result<()> {
    let cfg = config::load_with_server(server)?;
    let c = client::Client::new(&cfg.server, &cfg.token)?;
    let clusters = c.list_clusters().await?;

    if clusters.is_empty() {
        println!("No clusters available.");
        return Ok(());
    }

    use tabled::{Table, Tabled};

    #[derive(Tabled)]
    struct Row {
        #[tabled(rename = "NAME")]
        name: String,
        #[tabled(rename = "ENDPOINT")]
        endpoint: String,
        #[tabled(rename = "STATUS")]
        status: String,
        #[tabled(rename = "LAST HEARTBEAT")]
        last_heartbeat: String,
    }

    let rows: Vec<Row> = clusters
        .into_iter()
        .map(|c| Row {
            name: c.name,
            endpoint: c.proxy_endpoint,
            status: c.proxy_status,
            last_heartbeat: c.last_heartbeat.unwrap_or_else(|| "-".into()),
        })
        .collect();

    println!("{}", Table::new(rows));
    Ok(())
}

async fn cmd_use(server: Option<String>, cluster: String) -> Result<()> {
    let mut cfg = config::load_with_server(server)?;
    let c = client::Client::new(&cfg.server, &cfg.token)?;

    // Verify cluster exists and user has access
    let cluster_info = c.get_cluster(&cluster).await?;

    cfg.current_cluster = Some(cluster.clone());
    config::save(&cfg)?;

    // Write kubeconfig entry
    credential::write_kubeconfig(&cluster, &cluster_info.proxy_endpoint, &cluster_info.proxy_ca)?;

    println!("Switched to cluster \"{}\"", cluster);
    println!("Proxy endpoint: {}", cluster_info.proxy_endpoint);
    println!("Kubeconfig context \"kateway-{}\" configured.", cluster);
    println!();
    println!("Run: kubectl --context kateway-{} get pods", cluster);
    Ok(())
}

fn cmd_credential() -> Result<()> {
    let cfg = config::load()?;
    if cfg.token.is_empty() {
        anyhow::bail!("Not logged in. Run: kateway login --token <token>");
    }
    let cred = credential::exec_credential(&cfg.token);
    println!("{}", serde_json::to_string(&cred)?);
    Ok(())
}

async fn cmd_status(server: Option<String>) -> Result<()> {
    let cfg = config::load_with_server(server)?;

    if cfg.token.is_empty() {
        println!("Not logged in.");
        return Ok(());
    }

    let c = client::Client::new(&cfg.server, &cfg.token)?;
    match c.userinfo().await {
        Ok(info) => {
            println!("Server:  {}", cfg.server);
            println!("User:    {} ({})", info.name, info.email);
            println!("Roles:   {}", info.roles.join(", "));
            println!("Expires: {}", info.token_expires_at);
            if let Some(cluster) = &cfg.current_cluster {
                println!("Cluster: {}", cluster);
            } else {
                println!("Cluster: (none selected)");
            }
        }
        Err(e) => {
            println!("Server: {}", cfg.server);
            println!("Session invalid: {}", e);
        }
    }
    Ok(())
}
