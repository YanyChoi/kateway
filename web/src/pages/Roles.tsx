import { useState, useEffect, type FormEvent } from "react";
import { api, type Role } from "@/api";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { Alert, AlertDescription } from "@/components/ui/alert";

export function RolesPage() {
  const [roles, setRoles] = useState<Role[]>([]);
  const [showCreate, setShowCreate] = useState(false);
  const [error, setError] = useState("");

  async function load() {
    try {
      const { roles } = await api.listRoles();
      setRoles(roles);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load roles");
    }
  }

  useEffect(() => { load(); }, []);

  async function handleDelete(name: string) {
    if (!confirm(`Delete role "${name}"?`)) return;
    try {
      await api.deleteRole(name);
      load();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to delete role");
    }
  }

  return (
    <div className="space-y-4">
      <div className="flex items-center justify-between">
        <h2 className="text-2xl font-semibold tracking-tight">Roles</h2>
        <Button onClick={() => setShowCreate(true)}>Add Role</Button>
      </div>
      {error && (
        <Alert variant="destructive">
          <AlertDescription>{error}</AlertDescription>
        </Alert>
      )}
      {showCreate && <CreateRole onDone={() => { setShowCreate(false); load(); }} />}
      <Card>
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>Name</TableHead>
              <TableHead>Max Session</TableHead>
              <TableHead>Cluster Policies</TableHead>
              <TableHead>Actions</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {roles.map((r) => (
              <TableRow key={r.name}>
                <TableCell className="font-medium">{r.name}</TableCell>
                <TableCell>{r.max_session_duration_secs ? `${r.max_session_duration_secs / 3600}h` : "default"}</TableCell>
                <TableCell className="text-muted-foreground">{r.cluster_policies.length} policies</TableCell>
                <TableCell>
                  <Button variant="destructive" size="sm" onClick={() => handleDelete(r.name)}>
                    Delete
                  </Button>
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </Card>
    </div>
  );
}

function CreateRole({ onDone }: { onDone: () => void }) {
  const [name, setName] = useState("");
  const [maxSession, setMaxSession] = useState("");
  const [policiesJson, setPoliciesJson] = useState("[]");
  const [error, setError] = useState("");

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    try {
      const cluster_policies = JSON.parse(policiesJson);
      await api.createRole({
        name,
        max_session_duration_secs: maxSession ? parseInt(maxSession) * 3600 : undefined,
        cluster_policies,
        server_policies: [],
      });
      onDone();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to create role");
    }
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle>Create Role</CardTitle>
      </CardHeader>
      <CardContent>
        {error && (
          <Alert variant="destructive" className="mb-4">
            <AlertDescription>{error}</AlertDescription>
          </Alert>
        )}
        <form onSubmit={handleSubmit} className="space-y-4">
          <div className="space-y-2">
            <Label htmlFor="role-name">Name</Label>
            <Input id="role-name" value={name} onChange={(e) => setName(e.target.value)} required />
          </div>
          <div className="space-y-2">
            <Label htmlFor="role-session">Max Session Duration (hours, optional)</Label>
            <Input id="role-session" type="number" value={maxSession} onChange={(e) => setMaxSession(e.target.value)} />
          </div>
          <div className="space-y-2">
            <Label htmlFor="role-policies">Cluster Policies (JSON)</Label>
            <Textarea
              id="role-policies"
              rows={6}
              value={policiesJson}
              onChange={(e) => setPoliciesJson(e.target.value)}
              className="font-mono text-xs"
            />
          </div>
          <div className="flex gap-2">
            <Button type="submit">Create</Button>
            <Button type="button" variant="outline" onClick={onDone}>Cancel</Button>
          </div>
        </form>
      </CardContent>
    </Card>
  );
}
