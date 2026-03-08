import { useState, useEffect, type FormEvent } from "react";
import { api, type Cluster } from "@/api";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { Badge } from "@/components/ui/badge";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { Alert, AlertDescription } from "@/components/ui/alert";

export function ClustersPage() {
  const [clusters, setClusters] = useState<Cluster[]>([]);
  const [showCreate, setShowCreate] = useState(false);
  const [joinTokenDisplay, setJoinTokenDisplay] = useState<{ name: string; token: string } | null>(null);
  const [error, setError] = useState("");

  async function load() {
    try {
      const { clusters } = await api.listClusters();
      setClusters(clusters);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load clusters");
    }
  }

  useEffect(() => { load(); }, []);

  async function handleRotateToken(name: string) {
    try {
      const { join_token } = await api.rotateJoinToken(name);
      setJoinTokenDisplay({ name, token: join_token });
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to rotate token");
    }
  }

  async function handleDelete(name: string) {
    if (!confirm(`Delete cluster "${name}"?`)) return;
    try {
      await api.deleteCluster(name);
      load();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to delete cluster");
    }
  }

  function statusBadge(status: string) {
    const variant = status === "healthy" ? "default" : status === "unhealthy" ? "destructive" : "secondary";
    return <Badge variant={variant}>{status}</Badge>;
  }

  return (
    <div className="space-y-4">
      <div className="flex items-center justify-between">
        <h2 className="text-2xl font-semibold tracking-tight">Clusters</h2>
        <Button onClick={() => setShowCreate(true)}>Register Cluster</Button>
      </div>
      {error && (
        <Alert variant="destructive">
          <AlertDescription>{error}</AlertDescription>
        </Alert>
      )}
      {joinTokenDisplay && (
        <Card>
          <CardContent className="pt-6">
            <p className="font-medium">Join token for cluster "{joinTokenDisplay.name}"</p>
            <div className="mt-2 rounded-md bg-muted p-3 font-mono text-xs break-all">
              {joinTokenDisplay.token}
            </div>
            <p className="mt-2 text-xs text-muted-foreground">
              Set this as the proxy's <code className="rounded bg-muted px-1">JOIN_TOKEN</code> environment variable.
            </p>
            <Button variant="outline" size="sm" onClick={() => setJoinTokenDisplay(null)} className="mt-3">
              Dismiss
            </Button>
          </CardContent>
        </Card>
      )}
      {showCreate && (
        <CreateCluster
          onDone={(result) => {
            setShowCreate(false);
            if (result) {
              setJoinTokenDisplay({ name: result.name, token: result.joinToken });
            }
            load();
          }}
        />
      )}
      <Card>
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>Name</TableHead>
              <TableHead>Proxy Endpoint</TableHead>
              <TableHead>Status</TableHead>
              <TableHead>Last Heartbeat</TableHead>
              <TableHead>Actions</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {clusters.map((c) => (
              <TableRow key={c.name}>
                <TableCell className="font-medium">{c.name}</TableCell>
                <TableCell className="font-mono text-xs">{c.proxy_endpoint}</TableCell>
                <TableCell>{statusBadge(c.proxy_status)}</TableCell>
                <TableCell className="text-xs text-muted-foreground">{c.last_heartbeat ?? "-"}</TableCell>
                <TableCell>
                  <div className="flex gap-2">
                    <Button variant="outline" size="sm" onClick={() => handleRotateToken(c.name)}>
                      Rotate Token
                    </Button>
                    <Button variant="destructive" size="sm" onClick={() => handleDelete(c.name)}>
                      Delete
                    </Button>
                  </div>
                </TableCell>
              </TableRow>
            ))}
            {clusters.length === 0 && (
              <TableRow>
                <TableCell colSpan={5} className="text-center text-muted-foreground">
                  No clusters registered
                </TableCell>
              </TableRow>
            )}
          </TableBody>
        </Table>
      </Card>
    </div>
  );
}

function CreateCluster({ onDone }: { onDone: (result?: { name: string; joinToken: string }) => void }) {
  const [name, setName] = useState("");
  const [endpoint, setEndpoint] = useState("");
  const [ca, setCa] = useState("");
  const [error, setError] = useState("");

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    try {
      const result = await api.createCluster({
        name,
        proxy_endpoint: endpoint,
        proxy_ca: ca,
      });
      onDone({ name: result.name, joinToken: result.join_token });
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to register cluster");
    }
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle>Register Cluster</CardTitle>
      </CardHeader>
      <CardContent>
        {error && (
          <Alert variant="destructive" className="mb-4">
            <AlertDescription>{error}</AlertDescription>
          </Alert>
        )}
        <form onSubmit={handleSubmit} className="space-y-4">
          <div className="space-y-2">
            <Label htmlFor="cluster-name">Cluster Name</Label>
            <Input id="cluster-name" value={name} onChange={(e) => setName(e.target.value)} placeholder="prod" required />
          </div>
          <div className="space-y-2">
            <Label htmlFor="cluster-endpoint">Proxy Endpoint</Label>
            <Input id="cluster-endpoint" value={endpoint} onChange={(e) => setEndpoint(e.target.value)} placeholder="https://proxy.example.com:6443" required />
          </div>
          <div className="space-y-2">
            <Label htmlFor="cluster-ca">Proxy TLS CA (base64)</Label>
            <Textarea id="cluster-ca" rows={3} value={ca} onChange={(e) => setCa(e.target.value)} className="font-mono text-xs" required />
          </div>
          <div className="flex gap-2">
            <Button type="submit">Register</Button>
            <Button type="button" variant="outline" onClick={() => onDone()}>Cancel</Button>
          </div>
        </form>
      </CardContent>
    </Card>
  );
}
