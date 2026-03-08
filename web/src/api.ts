const BASE = "/api/v1";

async function request<T>(
  path: string,
  options: RequestInit = {}
): Promise<T> {
  const token = localStorage.getItem("kateway_token");
  const headers: Record<string, string> = {
    "Content-Type": "application/json",
    ...((options.headers as Record<string, string>) ?? {}),
  };
  if (token) {
    headers["Authorization"] = `Bearer ${token}`;
  }

  const res = await fetch(`${BASE}${path}`, { ...options, headers });
  if (!res.ok) {
    const body = await res.json().catch(() => null);
    throw new Error(
      body?.error?.message ?? `Request failed: ${res.status}`
    );
  }
  return res.json();
}

export interface TokenResponse {
  token: string;
  expires_at: string;
}

export interface UserInfo {
  id: string;
  name: string;
  email: string;
  roles: string[];
  token_expires_at: string;
}

export interface User {
  id: string;
  name: string;
  email: string;
  roles: string[];
  created_at: string;
}

export interface Role {
  name: string;
  max_session_duration_secs: number | null;
  cluster_policies: ClusterPolicy[];
  server_policies: ServerPolicy[];
  created_at: string;
  updated_at: string;
}

export interface ClusterPolicy {
  cluster: string;
  namespaces: string[];
  rules: ResourceRule[];
}

export interface ResourceRule {
  group: string;
  resources: string[];
  verbs: string[];
}

export interface ServerPolicy {
  type: string;
  tags: Record<string, string>;
}

export interface Cluster {
  name: string;
  proxy_endpoint: string;
  proxy_ca: string;
  proxy_status: string;
  last_heartbeat: string | null;
  created_at: string;
}

export interface CreateClusterResponse extends Cluster {
  join_token: string;
}

export interface Proxy {
  proxy_id: string;
  cluster_name: string;
  status: string;
  policy_version: number;
  active_connections: number;
  last_heartbeat: string;
}

export const api = {
  login: (username: string, password: string) =>
    request<TokenResponse>("/auth/login", {
      method: "POST",
      body: JSON.stringify({ username, password }),
    }),

  userinfo: () => request<UserInfo>("/auth/userinfo"),

  generateToken: (userId: string) =>
    request<TokenResponse>("/auth/token", {
      method: "POST",
      body: JSON.stringify({ user_id: userId }),
    }),

  listUsers: () => request<{ users: User[] }>("/users"),

  createUser: (data: {
    name: string;
    email: string;
    password?: string;
    roles: string[];
  }) =>
    request<User>("/users", {
      method: "POST",
      body: JSON.stringify(data),
    }),

  updateUser: (id: string, data: Partial<{ name: string; email: string; roles: string[] }>) =>
    request<void>(`/users/${id}`, {
      method: "PUT",
      body: JSON.stringify(data),
    }),

  deleteUser: (id: string) =>
    request<void>(`/users/${id}`, { method: "DELETE" }),

  listRoles: () => request<{ roles: Role[] }>("/roles"),

  createRole: (data: {
    name: string;
    max_session_duration_secs?: number;
    cluster_policies: ClusterPolicy[];
    server_policies: ServerPolicy[];
  }) =>
    request<void>("/roles", {
      method: "POST",
      body: JSON.stringify(data),
    }),

  deleteRole: (name: string) =>
    request<void>(`/roles/${name}`, { method: "DELETE" }),

  listClusters: () => request<{ clusters: Cluster[] }>("/clusters"),

  createCluster: (data: {
    name: string;
    proxy_endpoint: string;
    proxy_ca: string;
  }) =>
    request<CreateClusterResponse>("/clusters", {
      method: "POST",
      body: JSON.stringify(data),
    }),

  deleteCluster: (name: string) =>
    request<void>(`/clusters/${name}`, { method: "DELETE" }),

  rotateJoinToken: (name: string) =>
    request<{ join_token: string }>(`/clusters/${name}/rotate-join-token`, {
      method: "POST",
    }),

  listProxies: () => request<{ proxies: Proxy[] }>("/proxies"),
};
