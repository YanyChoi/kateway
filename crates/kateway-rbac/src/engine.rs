use crate::policy::{ClusterPolicy, Role};

/// Request context for policy evaluation.
#[derive(Debug)]
pub struct KubeRequest<'a> {
    pub cluster: &'a str,
    pub namespace: &'a str,
    pub api_group: &'a str,
    pub resource: &'a str,
    pub verb: &'a str,
}

/// The policy engine evaluates whether a request is allowed given a set of roles.
#[derive(Debug, Default)]
pub struct PolicyEngine {
    roles: Vec<Role>,
}

impl PolicyEngine {
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace all cached roles with a new set (called on policy sync).
    pub fn set_roles(&mut self, roles: Vec<Role>) {
        self.roles = roles;
    }

    /// Get the current roles.
    pub fn roles(&self) -> &[Role] {
        &self.roles
    }

    /// Check if a K8s request is allowed for the given role names.
    pub fn is_allowed(&self, role_names: &[String], request: &KubeRequest) -> bool {
        for role_name in role_names {
            let Some(role) = self.roles.iter().find(|r| &r.name == role_name) else {
                continue;
            };
            for policy in &role.cluster_policies {
                if policy_matches(policy, request) {
                    return true;
                }
            }
        }
        false
    }
}

fn policy_matches(policy: &ClusterPolicy, req: &KubeRequest) -> bool {
    if policy.cluster != "*" && policy.cluster != req.cluster {
        return false;
    }

    if !namespace_matches(&policy.namespaces, req.namespace) {
        return false;
    }

    for rule in &policy.rules {
        if rule_matches_group(&rule.group, req.api_group)
            && list_matches(&rule.resources, req.resource)
            && list_matches(&rule.verbs, req.verb)
        {
            return true;
        }
    }
    false
}

fn namespace_matches(patterns: &[String], namespace: &str) -> bool {
    for pattern in patterns {
        if pattern == "*" {
            return true;
        }
        if pattern.ends_with('*') {
            let prefix = &pattern[..pattern.len() - 1];
            if namespace.starts_with(prefix) {
                return true;
            }
        } else if pattern == namespace {
            return true;
        }
    }
    false
}

fn rule_matches_group(pattern: &str, group: &str) -> bool {
    pattern == "*" || pattern == group
}

fn list_matches(patterns: &[String], value: &str) -> bool {
    patterns.iter().any(|p| p == "*" || p == value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::policy::{ClusterPolicy, ResourceRule, Role};

    fn make_engine() -> PolicyEngine {
        let mut engine = PolicyEngine::new();
        engine.set_roles(vec![
            Role {
                name: "developer".into(),
                max_session_duration_secs: Some(14400),
                cluster_policies: vec![ClusterPolicy {
                    cluster: "prod".into(),
                    namespaces: vec!["app-*".into()],
                    rules: vec![ResourceRule {
                        group: "".into(),
                        resources: vec!["pods".into(), "services".into()],
                        verbs: vec!["get".into(), "list".into(), "watch".into()],
                    }],
                }],
                server_policies: vec![],
            },
            Role {
                name: "sre".into(),
                max_session_duration_secs: None,
                cluster_policies: vec![ClusterPolicy {
                    cluster: "*".into(),
                    namespaces: vec!["*".into()],
                    rules: vec![ResourceRule {
                        group: "*".into(),
                        resources: vec!["*".into()],
                        verbs: vec!["*".into()],
                    }],
                }],
                server_policies: vec![],
            },
        ]);
        engine
    }

    #[test]
    fn developer_can_get_pods_in_app_namespace() {
        let engine = make_engine();
        let req = KubeRequest {
            cluster: "prod",
            namespace: "app-frontend",
            api_group: "",
            resource: "pods",
            verb: "get",
        };
        assert!(engine.is_allowed(&["developer".into()], &req));
    }

    #[test]
    fn developer_cannot_delete_pods() {
        let engine = make_engine();
        let req = KubeRequest {
            cluster: "prod",
            namespace: "app-frontend",
            api_group: "",
            resource: "pods",
            verb: "delete",
        };
        assert!(!engine.is_allowed(&["developer".into()], &req));
    }

    #[test]
    fn developer_cannot_access_system_namespace() {
        let engine = make_engine();
        let req = KubeRequest {
            cluster: "prod",
            namespace: "kube-system",
            api_group: "",
            resource: "pods",
            verb: "get",
        };
        assert!(!engine.is_allowed(&["developer".into()], &req));
    }

    #[test]
    fn sre_can_do_anything() {
        let engine = make_engine();
        let req = KubeRequest {
            cluster: "staging",
            namespace: "kube-system",
            api_group: "apps",
            resource: "deployments",
            verb: "delete",
        };
        assert!(engine.is_allowed(&["sre".into()], &req));
    }

    #[test]
    fn unknown_role_denied() {
        let engine = make_engine();
        let req = KubeRequest {
            cluster: "prod",
            namespace: "default",
            api_group: "",
            resource: "pods",
            verb: "get",
        };
        assert!(!engine.is_allowed(&["nonexistent".into()], &req));
    }

    #[test]
    fn multiple_roles_any_match() {
        let engine = make_engine();
        let req = KubeRequest {
            cluster: "prod",
            namespace: "kube-system",
            api_group: "",
            resource: "pods",
            verb: "delete",
        };
        // developer alone can't, but sre can
        assert!(!engine.is_allowed(&["developer".into()], &req));
        assert!(engine.is_allowed(&["developer".into(), "sre".into()], &req));
    }
}
