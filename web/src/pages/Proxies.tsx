import { useState, useEffect } from "react";
import { api, type Proxy } from "@/api";
import { Badge } from "@/components/ui/badge";
import { Card } from "@/components/ui/card";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { Alert, AlertDescription } from "@/components/ui/alert";

export function ProxiesPage() {
  const [proxies, setProxies] = useState<Proxy[]>([]);
  const [error, setError] = useState("");

  useEffect(() => {
    api
      .listProxies()
      .then(({ proxies }) => setProxies(proxies))
      .catch((err) => setError(err instanceof Error ? err.message : "Failed to load proxies"));
  }, []);

  function statusBadge(status: string) {
    const variant = status === "healthy" ? "default" : status === "unhealthy" ? "destructive" : "secondary";
    return <Badge variant={variant}>{status}</Badge>;
  }

  return (
    <div className="space-y-4">
      <h2 className="text-2xl font-semibold tracking-tight">Proxies</h2>
      {error && (
        <Alert variant="destructive">
          <AlertDescription>{error}</AlertDescription>
        </Alert>
      )}
      <Card>
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>Proxy ID</TableHead>
              <TableHead>Cluster</TableHead>
              <TableHead>Status</TableHead>
              <TableHead>Policy Version</TableHead>
              <TableHead>Connections</TableHead>
              <TableHead>Last Heartbeat</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {proxies.map((p) => (
              <TableRow key={p.proxy_id}>
                <TableCell className="font-mono text-xs">{p.proxy_id}</TableCell>
                <TableCell>{p.cluster_name}</TableCell>
                <TableCell>{statusBadge(p.status)}</TableCell>
                <TableCell>{p.policy_version}</TableCell>
                <TableCell>{p.active_connections}</TableCell>
                <TableCell className="text-xs text-muted-foreground">{p.last_heartbeat}</TableCell>
              </TableRow>
            ))}
            {proxies.length === 0 && (
              <TableRow>
                <TableCell colSpan={6} className="text-center text-muted-foreground">
                  No proxies connected
                </TableCell>
              </TableRow>
            )}
          </TableBody>
        </Table>
      </Card>
    </div>
  );
}
