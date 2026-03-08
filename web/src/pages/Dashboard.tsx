import React, { useState } from "react";
import type { UserInfo } from "@/api";
import { UsersPage } from "./Users";
import { RolesPage } from "./Roles";
import { ClustersPage } from "./Clusters";
import { ProxiesPage } from "./Proxies";
import { Avatar, AvatarFallback } from "@/components/ui/avatar";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { ChevronDownIcon } from "lucide-react";

type Page = "users" | "roles" | "clusters" | "proxies";

interface Props {
  user: UserInfo;
  onLogout: () => void;
}

const infraPages: { key: Page; label: string }[] = [
  { key: "clusters", label: "Clusters" },
  { key: "proxies", label: "Proxies" },
];

const accessPages: { key: Page; label: string }[] = [
  { key: "users", label: "Users" },
  { key: "roles", label: "Roles" },
];

function NavDropdown({
  label,
  items,
  current,
  onSelect,
}: {
  label: string;
  items: { key: Page; label: string }[];
  current: Page;
  onSelect: (page: Page) => void;
}) {
  const [open, setOpen] = useState(false);
  const timeoutRef = React.useRef<ReturnType<typeof setTimeout> | null>(null);
  const isActive = items.some((i) => i.key === current);

  function handleEnter() {
    if (timeoutRef.current) clearTimeout(timeoutRef.current);
    setOpen(true);
  }

  function handleLeave() {
    timeoutRef.current = setTimeout(() => setOpen(false), 150);
  }

  return (
    <div onMouseEnter={handleEnter} onMouseLeave={handleLeave}>
      <DropdownMenu open={open} onOpenChange={setOpen}>
        <DropdownMenuTrigger className={`inline-flex h-9 items-center gap-1 rounded-md px-3 text-sm font-medium transition-colors outline-none hover:bg-accent hover:text-accent-foreground focus-visible:ring-2 focus-visible:ring-ring ${isActive ? "bg-accent text-accent-foreground" : "text-muted-foreground"}`}>
          {label}
          <ChevronDownIcon className="size-3.5" />
        </DropdownMenuTrigger>
        <DropdownMenuContent align="start" className="w-56 p-2">
          {items.map((item) => (
            <DropdownMenuItem
              key={item.key}
              onClick={() => { onSelect(item.key); setOpen(false); }}
              className={`px-3 py-2.5 text-sm ${current === item.key ? "bg-accent" : ""}`}
            >
              {item.label}
            </DropdownMenuItem>
          ))}
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
  );
}

export function Dashboard({ user, onLogout }: Props) {
  const [page, setPage] = useState<Page>("clusters");

  const initials = user.name
    .split(" ")
    .map((n) => n[0])
    .join("")
    .toUpperCase()
    .slice(0, 2);

  return (
    <div className="min-h-screen bg-background">
      <header className="border-b">
        <div className="flex h-14 items-center justify-between px-6">
          <div className="flex items-center gap-4">
            <h1 className="text-lg font-semibold">Kateway</h1>
            <nav className="flex items-center gap-1">
              <NavDropdown label="Infrastructure" items={infraPages} current={page} onSelect={setPage} />
              <NavDropdown label="Access Control" items={accessPages} current={page} onSelect={setPage} />
            </nav>
          </div>
          <DropdownMenu>
            <DropdownMenuTrigger className="flex items-center gap-2 rounded-full outline-none ring-ring focus-visible:ring-2">
              <Avatar className="h-8 w-8">
                <AvatarFallback className="text-xs">{initials}</AvatarFallback>
              </Avatar>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" className="w-48">
              <DropdownMenuLabel>
                <div className="text-sm font-medium">{user.name}</div>
                <div className="text-xs text-muted-foreground">{user.email}</div>
              </DropdownMenuLabel>
              <DropdownMenuSeparator />
              <DropdownMenuItem onClick={onLogout}>Sign out</DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
      </header>
      <main className="mx-auto max-w-6xl p-6">
        {page === "clusters" && <ClustersPage />}
        {page === "users" && <UsersPage />}
        {page === "roles" && <RolesPage />}
        {page === "proxies" && <ProxiesPage />}
      </main>
    </div>
  );
}
