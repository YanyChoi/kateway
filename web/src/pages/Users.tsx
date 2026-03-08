import { useState, useEffect, type FormEvent } from "react";
import { api, type User } from "@/api";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Badge } from "@/components/ui/badge";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { Alert, AlertDescription } from "@/components/ui/alert";

export function UsersPage() {
  const [users, setUsers] = useState<User[]>([]);
  const [showCreate, setShowCreate] = useState(false);
  const [tokenDisplay, setTokenDisplay] = useState<{ userId: string; token: string } | null>(null);
  const [error, setError] = useState("");

  async function load() {
    try {
      const { users } = await api.listUsers();
      setUsers(users);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load users");
    }
  }

  useEffect(() => { load(); }, []);

  async function handleGenerateToken(userId: string) {
    try {
      const { token } = await api.generateToken(userId);
      setTokenDisplay({ userId, token });
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to generate token");
    }
  }

  async function handleDelete(id: string) {
    if (!confirm("Delete this user?")) return;
    try {
      await api.deleteUser(id);
      load();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to delete user");
    }
  }

  return (
    <div className="space-y-4">
      <div className="flex items-center justify-between">
        <h2 className="text-2xl font-semibold tracking-tight">Users</h2>
        <Button onClick={() => setShowCreate(true)}>Add User</Button>
      </div>
      {error && (
        <Alert variant="destructive">
          <AlertDescription>{error}</AlertDescription>
        </Alert>
      )}
      {tokenDisplay && (
        <Card>
          <CardContent className="pt-6">
            <p className="font-medium">Access token for user {tokenDisplay.userId}</p>
            <div className="mt-2 rounded-md bg-muted p-3 font-mono text-xs break-all">
              {tokenDisplay.token}
            </div>
            <p className="mt-2 text-xs text-muted-foreground">
              Copy this token. The user runs: <code className="rounded bg-muted px-1">kateway login --token &lt;token&gt;</code>
            </p>
            <Button variant="outline" size="sm" onClick={() => setTokenDisplay(null)} className="mt-3">
              Dismiss
            </Button>
          </CardContent>
        </Card>
      )}
      {showCreate && <CreateUser onDone={() => { setShowCreate(false); load(); }} />}
      <Card>
        <Table>
          <TableHeader>
            <TableRow>
              <TableHead>Name</TableHead>
              <TableHead>Email</TableHead>
              <TableHead>Roles</TableHead>
              <TableHead>Actions</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {users.map((u) => (
              <TableRow key={u.id}>
                <TableCell className="font-medium">{u.name}</TableCell>
                <TableCell>{u.email}</TableCell>
                <TableCell>
                  <div className="flex gap-1">
                    {u.roles.map((r) => (
                      <Badge key={r} variant="secondary">{r}</Badge>
                    ))}
                  </div>
                </TableCell>
                <TableCell>
                  <div className="flex gap-2">
                    <Button variant="outline" size="sm" onClick={() => handleGenerateToken(u.id)}>
                      Token
                    </Button>
                    <Button variant="destructive" size="sm" onClick={() => handleDelete(u.id)}>
                      Delete
                    </Button>
                  </div>
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </Card>
    </div>
  );
}

function CreateUser({ onDone }: { onDone: () => void }) {
  const [name, setName] = useState("");
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [roles, setRoles] = useState("");
  const [error, setError] = useState("");

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    try {
      await api.createUser({
        name,
        email,
        password: password || undefined,
        roles: roles ? roles.split(",").map((r) => r.trim()) : [],
      });
      onDone();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to create user");
    }
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle>Create User</CardTitle>
      </CardHeader>
      <CardContent>
        {error && (
          <Alert variant="destructive" className="mb-4">
            <AlertDescription>{error}</AlertDescription>
          </Alert>
        )}
        <form onSubmit={handleSubmit} className="space-y-4">
          <div className="space-y-2">
            <Label htmlFor="user-name">Name</Label>
            <Input id="user-name" value={name} onChange={(e) => setName(e.target.value)} required />
          </div>
          <div className="space-y-2">
            <Label htmlFor="user-email">Email</Label>
            <Input id="user-email" type="email" value={email} onChange={(e) => setEmail(e.target.value)} required />
          </div>
          <div className="space-y-2">
            <Label htmlFor="user-password">Password (optional)</Label>
            <Input id="user-password" type="password" value={password} onChange={(e) => setPassword(e.target.value)} />
          </div>
          <div className="space-y-2">
            <Label htmlFor="user-roles">Roles (comma-separated)</Label>
            <Input id="user-roles" value={roles} onChange={(e) => setRoles(e.target.value)} placeholder="developer, sre" />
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
