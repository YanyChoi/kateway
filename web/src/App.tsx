import { useState, useEffect } from "react";
import { api, type UserInfo } from "@/api";
import { Login } from "@/pages/Login";
import { Dashboard } from "@/pages/Dashboard";

export function App() {
  const [user, setUser] = useState<UserInfo | null>(null);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    const token = localStorage.getItem("kateway_token");
    if (!token) {
      setLoading(false);
      return;
    }
    api
      .userinfo()
      .then(setUser)
      .catch(() => {
        localStorage.removeItem("kateway_token");
      })
      .finally(() => setLoading(false));
  }, []);

  if (loading) return null;

  if (!user) {
    return (
      <Login
        onLogin={(u) => setUser(u)}
      />
    );
  }

  return (
    <Dashboard
      user={user}
      onLogout={() => {
        localStorage.removeItem("kateway_token");
        setUser(null);
      }}
    />
  );
}
