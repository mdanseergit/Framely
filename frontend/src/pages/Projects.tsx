import { useEffect, useState } from "react";
import { Link } from "react-router-dom";
import { Search, Trash2 } from "lucide-react";
import { toast } from "sonner";
import { api } from "@/lib/api";
import { Badge, Button, Card, EmptyState, Input, Skeleton } from "@/ui";

interface ProjectItem {
  id: string;
  status: string;
  source_url: string;
  source_title?: string;
  source_type: string;
  clips_count: number;
  made_by_agent?: boolean;
  agent_client_name?: string | null;
  created_at: string;
}

export default function Projects() {
  const [projects, setProjects] = useState<ProjectItem[]>([]);
  const [loading, setLoading] = useState(true);
  const [query, setQuery] = useState("");

  useEffect(() => {
    api
      .listTasks()
      .then((res) => setProjects(res.tasks || []))
      .catch(() => setProjects([]))
      .finally(() => setLoading(false));
  }, []);

  const filtered = projects.filter((p) => {
    const hay = `${p.source_title || ""} ${p.source_url} ${p.id}`.toLowerCase();
    return hay.includes(query.toLowerCase());
  });

  const handleDelete = async (id: string) => {
    if (!confirm("Delete this project and all its clips?")) return;
    await api.deleteTask(id);
    setProjects((prev) => prev.filter((x) => x.id !== id));
    toast.success("Project deleted");
  };

  return (
    <main className="fr-container" style={{ paddingTop: "40px", paddingBottom: "80px" }}>
      <div style={{ display: "flex", flexWrap: "wrap", justifyContent: "space-between", alignItems: "flex-end", gap: "16px", marginBottom: "32px" }}>
        <div>
          <span className="fr-eyebrow">Library</span>
          <h1 style={{ fontSize: "clamp(2rem, 4vw, 3rem)", marginTop: "4px" }}>Projects</h1>
        </div>
        <div style={{ width: "min(100%, 340px)", display: "flex", alignItems: "center", gap: "8px" }}>
          <Search size={18} />
          <Input
            aria-label="Search projects"
            placeholder="Search by title or link..."
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
        </div>
      </div>

      {loading ? (
        <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(280px, 1fr))", gap: "24px" }}>
          {[0, 1, 2, 3, 4, 5].map((i) => (
            <Card key={i}>
              <Skeleton height="22px" width="75%" />
              <div style={{ marginTop: "12px" }}><Skeleton height="16px" width="45%" /></div>
            </Card>
          ))}
        </div>
      ) : filtered.length === 0 ? (
        <EmptyState
          title="No matching projects"
          description={query ? "Try a different search keyword." : "Paste a video link on Home to create your first project."}
          action={<Link to="/"><Button variant="primary">New project</Button></Link>}
        />
      ) : (
        <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(280px, 1fr))", gap: "24px" }}>
          {filtered.map((p) => (
            <Card key={p.id} variant="interactive" style={{ display: "flex", flexDirection: "column", gap: "12px" }}>
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: "8px", flexWrap: "wrap" }}>
                <div style={{ display: "flex", alignItems: "center", gap: "6px", flexWrap: "wrap" }}>
                  <Badge variant={p.status === "completed" ? "pink" : p.status === "error" ? "black" : "neutral"}>
                    {p.status}
                  </Badge>
                  {p.made_by_agent && (
                    <Badge variant="black">
                      Made by agent{p.agent_client_name ? ` · ${p.agent_client_name}` : ""}
                    </Badge>
                  )}
                </div>
                <span style={{ fontSize: "0.8rem", color: "var(--fr-ink-muted)" }}>
                  {new Date(p.created_at).toLocaleDateString()}
                </span>
              </div>

              <Link to={`/task/${p.id}`} style={{ flex: 1 }}>
                <h2 style={{ fontSize: "1.1rem", marginBottom: "6px", wordBreak: "break-word" }}>
                  {p.source_title || p.source_url}
                </h2>
                <p style={{ fontSize: "0.9rem", color: "var(--fr-ink-muted)" }}>
                  {p.clips_count} {p.clips_count === 1 ? "clip" : "clips"} · {p.source_type}
                </p>
              </Link>

              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", paddingTop: "8px", borderTop: "var(--fr-border-thin)" }}>
                <Link to={`/task/${p.id}`}>
                  <Button variant="secondary" size="sm">Open</Button>
                </Link>
                <Button variant="ghost" size="sm" aria-label="Delete project" onClick={() => handleDelete(p.id)}>
                  <Trash2 size={16} />
                </Button>
              </div>
            </Card>
          ))}
        </div>
      )}
    </main>
  );
}
