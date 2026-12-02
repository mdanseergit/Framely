import { useEffect, useState } from "react";
import { Calendar, Send } from "lucide-react";
import { toast } from "sonner";
import { api } from "@/lib/api";
import { Badge, Button, Card, EmptyState, Input, Select } from "@/ui";

interface ScheduledPost {
  id: string;
  taskId: string;
  title: string;
  platform: string;
  scheduledAt: string;
  status: "queued" | "posted";
}

const STORAGE_KEY = "framely_publish_queue";

export default function Publish() {
  const [queue, setQueue] = useState<ScheduledPost[]>(() => {
    try {
      return JSON.parse(localStorage.getItem(STORAGE_KEY) || "[]");
    } catch {
      return [];
    }
  });
  const [tasks, setTasks] = useState<{ id: string; source_title?: string; source_url: string }[]>([]);
  const [selectedTaskId, setSelectedTaskId] = useState("");
  const [platform, setPlatform] = useState("youtube");
  const [title, setTitle] = useState("");
  const [dateStr, setDateStr] = useState(() => new Date().toISOString().slice(0, 16));
  const [submitting, setSubmitting] = useState(false);

  useEffect(() => {
    api
      .listTasks()
      .then((res) => {
        const list = (res.tasks || []).filter((t: { status: string }) => t.status === "completed");
        setTasks(list);
        if (list[0]) setSelectedTaskId(list[0].id);
      })
      .catch(() => {});
  }, []);

  const persist = (next: ScheduledPost[]) => {
    setQueue(next);
    localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
  };

  const handleSchedule = (e: React.FormEvent) => {
    e.preventDefault();
    if (!selectedTaskId) {
      toast.error("Select a completed project first.");
      return;
    }
    const chosen = tasks.find((t) => t.id === selectedTaskId);
    const entry: ScheduledPost = {
      id: crypto.randomUUID(),
      taskId: selectedTaskId,
      title: title.trim() || chosen?.source_title || "Framely Clip",
      platform,
      scheduledAt: dateStr,
      status: "queued",
    };
    persist([entry, ...queue]);
    setTitle("");
    toast.success("Added to publish calendar");
  };

  const handlePostNow = async (item: ScheduledPost) => {
    setSubmitting(true);
    try {
      await api.publishVideo(item.taskId, {
        platforms: [item.platform],
        title: item.title,
      });
      persist(queue.map((q) => (q.id === item.id ? { ...q, status: "posted" } : q)));
      toast.success(`Posted to ${item.platform}`);
    } catch (err) {
      toast.error(err instanceof Error ? err.message : "Publish failed");
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <main className="fr-container" style={{ paddingTop: "40px", paddingBottom: "80px" }}>
      <header style={{ marginBottom: "32px" }}>
        <span className="fr-eyebrow">Distribution</span>
        <h1 style={{ fontSize: "clamp(2rem, 4vw, 3rem)", marginTop: "4px" }}>Publish</h1>
      </header>

      <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(300px, 1fr))", gap: "24px", alignItems: "start" }}>
        <Card>
          <h2 style={{ fontSize: "1.25rem", marginBottom: "16px" }}>Schedule or post</h2>
          <form onSubmit={handleSchedule} style={{ display: "flex", flexDirection: "column", gap: "16px" }}>
            <Select
              label="Project"
              value={selectedTaskId}
              onChange={(e) => setSelectedTaskId(e.target.value)}
              options={
                tasks.length > 0
                  ? tasks.map((t) => ({ value: t.id, label: t.source_title || t.source_url }))
                  : [{ value: "", label: "No completed projects yet" }]
              }
            />
            <Select
              label="Platform"
              value={platform}
              onChange={(e) => setPlatform(e.target.value)}
              options={[
                { value: "youtube", label: "YouTube Shorts" },
                { value: "tiktok", label: "TikTok" },
                { value: "instagram", label: "Instagram Reels" },
                { value: "linkedin", label: "LinkedIn" },
                { value: "x", label: "X / Twitter" },
                { value: "facebook", label: "Facebook" },
              ]}
            />
            <Input
              label="Post title / caption"
              placeholder="Optional override title"
              value={title}
              onChange={(e) => setTitle(e.target.value)}
            />
            <Input
              label="Schedule time"
              type="datetime-local"
              value={dateStr}
              onChange={(e) => setDateStr(e.target.value)}
            />
            <Button type="submit" variant="primary" size="lg">
              <Calendar size={18} /> Add to queue
            </Button>
          </form>
        </Card>

        <Card>
          <h2 style={{ fontSize: "1.25rem", marginBottom: "16px" }}>Calendar &amp; queue</h2>
          {queue.length === 0 ? (
            <EmptyState
              title="Queue is empty"
              description="Schedule a clip on the left or publish directly from a project's Clips tab."
            />
          ) : (
            <div style={{ display: "flex", flexDirection: "column", gap: "12px" }}>
              {queue.map((item) => (
                <div
                  key={item.id}
                  style={{
                    padding: "14px",
                    border: "var(--fr-border-thin)",
                    backgroundColor: "var(--fr-cream-2)",
                    display: "flex",
                    justifyContent: "space-between",
                    alignItems: "center",
                    gap: "12px",
                    flexWrap: "wrap",
                  }}
                >
                  <div>
                    <div style={{ display: "flex", gap: "8px", marginBottom: "4px" }}>
                      <Badge variant={item.status === "posted" ? "pink" : "black"}>{item.platform}</Badge>
                      <Badge variant="outline">{item.status}</Badge>
                    </div>
                    <strong style={{ display: "block" }}>{item.title}</strong>
                    <span style={{ fontSize: "0.85rem", color: "var(--fr-ink-muted)" }}>
                      {new Date(item.scheduledAt).toLocaleString()}
                    </span>
                  </div>
                  {item.status !== "posted" && (
                    <Button variant="primary" size="sm" disabled={submitting} onClick={() => handlePostNow(item)}>
                      <Send size={14} /> Post now
                    </Button>
                  )}
                </div>
              ))}
            </div>
          )}
        </Card>
      </div>
    </main>
  );
}
