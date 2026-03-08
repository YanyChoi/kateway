pub mod control_plane;
pub mod proxy;

pub use control_plane::ControlPlaneConfig;
pub use proxy::ProxyConfig;

use std::path::Path;

use anyhow::{Context, Result};

/// Load a config from a YAML file and expand environment variables in string values.
pub fn load_from_file<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let content = std::fs::read_to_string(path)
        .with_context(|| format!("failed to read config file: {}", path.display()))?;
    let expanded = expand_env_vars(&content);
    serde_yaml::from_str(&expanded)
        .with_context(|| format!("failed to parse config file: {}", path.display()))
}

/// Simple `${VAR}` environment variable expansion.
fn expand_env_vars(input: &str) -> String {
    let mut result = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();

    while let Some(c) = chars.next() {
        if c == '$' && chars.peek() == Some(&'{') {
            chars.next(); // consume '{'
            let mut var_name = String::new();
            for c in chars.by_ref() {
                if c == '}' {
                    break;
                }
                var_name.push(c);
            }
            match std::env::var(&var_name) {
                Ok(val) => result.push_str(&val),
                Err(_) => {
                    // Keep the original placeholder if env var is not set
                    result.push_str(&format!("${{{var_name}}}"));
                }
            }
        } else {
            result.push(c);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expand_env_vars_with_set_var() {
        // SAFETY: test runs single-threaded, no other threads reading this var
        unsafe { std::env::set_var("KATEWAY_TEST_VAR", "hello") };
        let result = expand_env_vars("token: ${KATEWAY_TEST_VAR}");
        assert_eq!(result, "token: hello");
        unsafe { std::env::remove_var("KATEWAY_TEST_VAR") };
    }

    #[test]
    fn expand_env_vars_unset_preserved() {
        let result = expand_env_vars("token: ${KATEWAY_NONEXISTENT_VAR}");
        assert_eq!(result, "token: ${KATEWAY_NONEXISTENT_VAR}");
    }

    #[test]
    fn expand_no_vars() {
        let result = expand_env_vars("plain text");
        assert_eq!(result, "plain text");
    }
}
