use anyhow::{Context, Result};
use serde::Serialize;
use std::path::PathBuf;
use std::process::Command;

/// Kubernetes ExecCredential response for kubectl exec-based auth.
/// See: https://kubernetes.io/docs/reference/config-api/client-authentication.v1/
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecCredential {
    api_version: String,
    kind: String,
    status: ExecCredentialStatus,
}

#[derive(Serialize)]
pub struct ExecCredentialStatus {
    token: String,
}

pub fn exec_credential(token: &str) -> ExecCredential {
    ExecCredential {
        api_version: "client.authentication.k8s.io/v1".into(),
        kind: "ExecCredential".into(),
        status: ExecCredentialStatus {
            token: token.to_string(),
        },
    }
}

/// Write a kubeconfig context pointing at the kateway proxy for the given cluster.
/// Uses `kubectl config` commands to set cluster, user, and context entries.
pub fn write_kubeconfig(cluster_name: &str, proxy_endpoint: &str, proxy_ca_b64: &str) -> Result<()> {
    let context_name = format!("kateway-{}", cluster_name);
    let user_name = format!("kateway-{}", cluster_name);
    let cluster_entry = format!("kateway-{}", cluster_name);

    // Find the kateway binary path for the exec credential plugin
    let kateway_bin = std::env::current_exe().context("could not determine kateway binary path")?;
    let kateway_bin = kateway_bin.to_string_lossy();

    // Write CA cert to file (only if non-empty)
    let ca_path = ca_cert_path(cluster_name)?;
    if !proxy_ca_b64.is_empty() {
        if let Ok(ca_bytes) = base64_decode(proxy_ca_b64) {
            if !ca_bytes.is_empty() {
                if let Some(parent) = ca_path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(&ca_path, ca_bytes)?;
            }
        }
    }

    // Set cluster
    let mut args = vec![
        "config",
        "set-cluster",
        &cluster_entry,
        "--server",
        proxy_endpoint,
    ];
    let ca_path_str = ca_path.to_string_lossy().to_string();
    if ca_path.exists() {
        args.push("--certificate-authority");
        args.push(&ca_path_str);
    } else {
        args.push("--insecure-skip-tls-verify=true");
    }
    kubectl(&args)?;

    // Set user with exec credential plugin
    kubectl(&[
        "config",
        "set-credentials",
        &user_name,
        "--exec-api-version=client.authentication.k8s.io/v1",
        &format!("--exec-command={}", kateway_bin),
        "--exec-arg=credential",
        "--exec-interactive-mode=Never",
    ])?;

    // Set context
    kubectl(&[
        "config",
        "set-context",
        &context_name,
        &format!("--cluster={}", cluster_entry),
        &format!("--user={}", user_name),
    ])?;

    Ok(())
}

fn kubectl(args: &[&str]) -> Result<()> {
    let output = Command::new("kubectl")
        .args(args)
        .output()
        .context("failed to run kubectl")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("kubectl {} failed: {}", args.join(" "), stderr.trim());
    }
    Ok(())
}

fn ca_cert_path(cluster_name: &str) -> Result<PathBuf> {
    let home = dirs::home_dir().context("could not determine home directory")?;
    Ok(home.join(".kateway").join("certs").join(format!("{}.crt", cluster_name)))
}

fn base64_decode(input: &str) -> Result<Vec<u8>> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    Ok(STANDARD.decode(input)?)
}
