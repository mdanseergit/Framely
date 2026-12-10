import { useEffect, useMemo, useRef, useState } from "react";
import { Link, useNavigate, useParams } from "react-router-dom";
import {
  AlertCircle,
  ArrowLeft,
  Check,
  ChevronDown,
  ChevronUp,
  Download,
  Edit3,
  RefreshCw,
  Send,
  Sliders,
  ThumbsDown,
  ThumbsUp,
  XCircle,
} from "lucide-react";
import { toast } from "sonner";
import { api } from "@/lib/api";
import { createTaskSSE } from "@/lib/sse";
import { MediaBin } from "@/components/MediaBin";
import { TemplateGalleryModal, type TemplateDef } from "@/components/TemplateGalleryModal";
import { Badge, Button, Card, EmptyState, Input, Modal, ProgressBar, ScoreBadge, Select, Skeleton, Tabs } from "@/ui";

export interface ClipItem {
  id: string;
  task_id: string;
  clip_order: number;
  filename: string;
  start_time: string;
  end_time: string;
  duration: number;
  transcript_text: string;
  virality_score: number;
  hook_score: number;
  engagement_score: number;
  value_score: number;
  shareability_score: number;
  hook_type: string;
  hook_title: string;
  reasoning: string;
  render_status?: string;
  qa_passed?: number;
  why_it_works?: string;
  hook_technique?: string;
  outro_type?: string;
  blueprint_json?: string;
}

interface TaskDetail {
  id: string;
  status: string;
  progress: number;
  progress_message?: string;
  source_url: string;
  source_title?: string;
  source_type: string;
  aspect_ratio: string;
  transcript_cache?: string;
  error_message?: string;
  made_by_agent?: boolean;
  agent_client_name?: string | null;
  eta_low_seconds?: number | null;
  eta_high_seconds?: number | null;
  first_clip_eta_seconds?: number | null;
  quality_bar_note?: string | null;
  clips: ClipItem[];
}

const STAGES = [
  { id: "getting", label: "Getting your video", minPct: 0 },
  { id: "listening", label: "Listening", minPct: 15 },
  { id: "moments", label: "Finding the best moments", minPct: 40 },
  { id: "making", label: "Making clips", minPct: 50 },
];

function currentStageIndex(pct: number): number {
  if (pct >= 50) return 3;
  if (pct >= 40) return 2;
  if (pct >= 15) return 1;
  return 0;
}

function formatSec(secs: number): string {
  const s = Math.max(0, Math.round(secs));
  const m = Math.floor(s / 60);
  const rem = s % 60;
  return `${m}:${rem.toString().padStart(2, "0")}`;
}

export default function TaskPage() {
  const { id } = useParams<{ id: string }>();
  const navigate = useNavigate();

  const [task, setTask] = useState<TaskDetail | null>(null);
  const [loading, setLoading] = useState(true);
  const [activeTab, setActiveTab] = useState<"clips" | "transcript" | "summary" | "media">("clips");
  const [sortBy, setSortBy] = useState<"score" | "order" | "duration">("score");
  const [selectMode, setSelectMode] = useState(false);
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [showDetails, setShowDetails] = useState(false);
  const [logs, setLogs] = useState<string[]>([]);
  const [publishOpen, setPublishOpen] = useState(false);
  const [publishPlatforms, setPublishPlatforms] = useState<string[]>(["youtube"]);
  const [publishing, setPublishing] = useState(false);
  const [galleryOpen, setGalleryOpen] = useState(false);
  const [bulkTemplate, setBulkTemplate] = useState<string>("framely-brutal-pink");
  const [bulkIntensity, setBulkIntensity] = useState<"clean" | "balanced" | "hyped">("balanced");
  const [letAiChoose, setLetAiChoose] = useState(false);
  const [brandOpen, setBrandOpen] = useState(false);
  const [brandFont, setBrandFont] = useState(() => localStorage.getItem("framely_brand_font") || "SpaceGrotesk-Bold");
  const [brandLowerThird, setBrandLowerThird] = useState("");
  const [applyingBulk, setApplyingBulk] = useState(false);
  const [relaxedClips, setRelaxedClips] = useState<Array<{ title: string; start_time: string; end_time: string; overall: number; why_it_works: string; transcript_text: string }>>([]);
  const [elapsedSec, setElapsedSec] = useState(0);
  const [timelineEditorEnabled, setTimelineEditorEnabled] = useState(() => import.meta.env.DEV);

  useEffect(() => {
    api.getFeatureSettings().then((f) => {
      if (typeof f.timeline_editor === "boolean") {
        setTimelineEditorEnabled(f.timeline_editor);
      }
    }).catch(() => {});
  }, []);

  const fetchTask = async () => {
    if (!id) return;
    try {
      const data = await api.getTask(id);
      setTask(data);
    } catch {
      setTask(null);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    let active = true;
    const t0 = Date.now();
    (async () => {
      if (!id) return;
      try {
        const data = await api.getTask(id);
        if (active) setTask(data);
      } catch {
        if (active) setTask(null);
      } finally {
        if (active) {
          setElapsedSec((Date.now() - t0) / 1000);
          setLoading(false);
        }
      }
    })();
    const tick = window.setInterval(() => {
      if (active) setElapsedSec((Date.now() - t0) / 1000);
    }, 1000);
    return () => {
      active = false;
      window.clearInterval(tick);
    };
  }, [id]);

  useEffect(() => {
    if (!id || !task) return;
    if (task.status !== "queued" && task.status !== "processing") return;

    const es = createTaskSSE(
      id,
      (ev) => {
        setTask((prev) =>
          prev
            ? {
              ...prev,
              progress: ev.percent,
              progress_message: ev.message,
              status: ev.status,
              eta_low_seconds: ev.eta_low_seconds ?? prev.eta_low_seconds,
              eta_high_seconds: ev.eta_high_seconds ?? prev.eta_high_seconds,
              first_clip_eta_seconds: ev.first_clip_eta_seconds ?? prev.first_clip_eta_seconds,
            }
            : prev
        );
        if (ev.message) {
          setLogs((prev) => (prev[prev.length - 1] === ev.message ? prev : [...prev.slice(-30), ev.message]));
        }
        // Stream newly finished clips into the results grid as they arrive
        if (ev.percent >= 50) {
          fetchTask();
        }
      },
      () => {
        fetchTask();
      },
      () => {
        fetchTask();
      },
      (msg) => {
        setTask((prev) => (prev ? { ...prev, status: "error", error_message: msg } : prev));
      }
    );

    const poll = setInterval(() => {
      fetchTask();
    }, 3500);

    return () => {
      es.close();
      clearInterval(poll);
    };
  }, [id, task?.status]);

  const sortedClips = useMemo(() => {
    const list = [...(task?.clips || [])];
    if (sortBy === "score") {
      list.sort((a, b) => b.virality_score - a.virality_score);
    } else if (sortBy === "duration") {
      list.sort((a, b) => b.duration - a.duration);
    } else {
      list.sort((a, b) => a.clip_order - b.clip_order);
    }
    return list;
  }, [task?.clips, sortBy]);

  const toggleSelect = (clipId: string) => {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (next.has(clipId)) next.delete(clipId);
      else next.add(clipId);
      return next;
    });
  };

  const downloadSelected = () => {
    if (!task) return;
    const ids = Array.from(selectedIds);
    if (ids.length === 0) {
      toast.error("Select at least one clip first.");
      return;
    }
    const a = document.createElement("a");
    a.href = api.downloadAllUrl(task.id, ids);
    a.download = `framely-selected-${task.id.slice(0, 8)}.zip`;
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    toast.success(`Streaming ZIP for ${ids.length} selected clip(s)`);
  };

  const handlePublish = async () => {
    if (!task) return;
    setPublishing(true);
    try {
      const firstId = Array.from(selectedIds)[0] || sortedClips[0]?.id;
      await api.publishVideo(task.id, {
        clip_id: firstId,
        platforms: publishPlatforms,
      });
      toast.success("Submitted to Upload-Post");
      setPublishOpen(false);
    } catch (err) {
      toast.error(err instanceof Error ? err.message : "Publish failed");
    } finally {
      setPublishing(false);
    }
  };

  if (loading) {
    return (
      <main className="fr-container" style={{ paddingTop: "40px", paddingBottom: "80px" }}>
        <Skeleton height="48px" width="320px" />
        <div style={{ marginTop: "24px", display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(260px, 1fr))", gap: "24px" }}>
          {[0, 1, 2, 3].map((i) => (
            <Card key={i} padding="sm">
              <Skeleton height="320px" />
              <div style={{ marginTop: "12px" }}><Skeleton height="20px" width="80%" /></div>
            </Card>
          ))}
        </div>
      </main>
    );
  }

  if (!task) {
    return (
      <main className="fr-container" style={{ paddingTop: "48px", paddingBottom: "80px" }}>
        <EmptyState
          title="Project not found"
          description="That project may have been deleted or the backend API is not reachable."
          action={<Link to="/"><Button variant="primary">Back to Home</Button></Link>}
        />
      </main>
    );
  }

  const isRunning = task.status === "queued" || task.status === "processing";
  const stageIdx = currentStageIndex(task.progress || 0);
  const remainingSec =
    task.progress > 5 && task.progress < 100
      ? Math.round((elapsedSec * (100 - task.progress)) / task.progress)
      : null;

  return (
    <main className="fr-container" style={{ paddingTop: "32px", paddingBottom: "80px" }}>
      {/* Header */}
      <div style={{ display: "flex", flexWrap: "wrap", alignItems: "center", justifyContent: "space-between", gap: "16px", marginBottom: "24px" }}>
        <div style={{ display: "flex", alignItems: "center", gap: "12px", minWidth: 0 }}>
          <Link to="/" aria-label="Back to Home">
            <Button variant="secondary" size="sm"><ArrowLeft size={16} /></Button>
          </Link>
          <div style={{ minWidth: 0 }}>
            <h1 style={{ fontSize: "clamp(1.5rem, 3vw, 2.2rem)", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
              {task.source_title || task.source_url}
            </h1>
          </div>
        </div>

        <div style={{ display: "flex", flexWrap: "wrap", gap: "8px", alignItems: "center" }}>
          <Badge variant={task.status === "completed" ? "pink" : task.status === "error" ? "black" : "neutral"}>
            {task.status}
          </Badge>
          {task.made_by_agent && (
            <Badge variant="black">
              Made by agent{task.agent_client_name ? ` · ${task.agent_client_name}` : ""}
            </Badge>
          )}
          <Badge variant="outline">{task.aspect_ratio}</Badge>
        </div>
      </div>

      {/* Screen 2: Calm 4-stage Processing Card */}
      {isRunning && (
        <Card style={{ marginBottom: "32px" }}>
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: "16px", flexWrap: "wrap", marginBottom: "20px" }}>
            <div>
              <span className="fr-eyebrow">Processing</span>
              <h2 style={{ fontSize: "1.5rem", marginTop: "4px" }}>{STAGES[stageIdx].label}</h2>
            </div>
            <div style={{ display: "flex", gap: "12px", alignItems: "center", flexWrap: "wrap" }}>
              {task.eta_high_seconds && task.eta_high_seconds > 0 ? (
                <span style={{ fontWeight: 600, color: "var(--fr-ink-muted)" }}>
                  {task.eta_high_seconds < 60
                    ? `~${task.eta_low_seconds || 1}–${task.eta_high_seconds}s left`
                    : `~${Math.max(1, Math.round((task.eta_low_seconds || 1) / 60))}–${Math.max(1, Math.round(task.eta_high_seconds / 60))} min left`}
                  {task.clips.length === 0 && task.first_clip_eta_seconds
                    ? ` · first draft ~${task.first_clip_eta_seconds}s`
                    : ""}
                </span>
              ) : remainingSec !== null ? (
                <span style={{ fontWeight: 600, color: "var(--fr-ink-muted)" }}>
                  ~{formatSec(remainingSec)} remaining
                </span>
              ) : null}
              <Button
                variant="secondary"
                size="sm"
                onClick={async () => {
                  await api.cancelTask(task.id);
                  toast("Cancelled job");
                  fetchTask();
                }}
              >
                <XCircle size={16} /> Cancel
              </Button>
            </div>
          </div>

          <ProgressBar percent={task.progress} label={STAGES[stageIdx].label} />

          {/* 4 plain stages */}
          <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(180px, 1fr))", gap: "12px", marginTop: "20px" }}>
            {STAGES.map((st, idx) => {
              const done = idx < stageIdx;
              const current = idx === stageIdx;
              return (
                <div
                  key={st.id}
                  style={{
                    padding: "10px 12px",
                    border: "var(--fr-border-thin)",
                    backgroundColor: current ? "var(--fr-pink)" : done ? "var(--fr-cream-2)" : "var(--fr-cream)",
                    fontFamily: "var(--fr-font-heading)",
                    fontWeight: 700,
                    fontSize: "0.875rem",
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "space-between",
                  }}
                >
                  <span>{idx + 1}. {st.label}</span>
                  {done && <Check size={16} />}
                </div>
              );
            })}
          </div>

          <div style={{ marginTop: "16px" }}>
            <button
              type="button"
              onClick={() => setShowDetails((s) => !s)}
              className="fr-brutal-btn fr-btn-ghost"
              style={{ padding: "6px 10px", minHeight: "36px" }}
            >
              {showDetails ? <ChevronUp size={16} /> : <ChevronDown size={16} />}
              <span>Details</span>
            </button>
            {showDetails && (
              <pre
                style={{
                  marginTop: "12px",
                  padding: "12px",
                  backgroundColor: "var(--fr-black)",
                  color: "var(--fr-cream)",
                  fontFamily: "var(--fr-font-mono)",
                  fontSize: "0.8rem",
                  maxHeight: "180px",
                  overflowY: "auto",
                }}
              >
                {(logs.length > 0 ? logs : [task.progress_message || "Waiting for worker..."]).join("\n")}
              </pre>
            )}
          </div>
        </Card>
      )}

      {/* Friendly Error State */}
      {task.status === "error" && (() => {
        const rawErr = task.error_message || "Try again or paste a different link.";
        const sep = rawErr.indexOf("::");
        let parsedErr: { code?: string; message?: string; action_label?: string; action_target?: string } | null = null;
        if (sep > 0 && rawErr.trim().startsWith("{")) {
          try { parsedErr = JSON.parse(rawErr.slice(0, sep)); } catch { /* ignore plain error string */ }
        }
        return (
          <div className="fr-error-block" style={{ marginBottom: "32px" }} role="alert">
            <div style={{ display: "flex", gap: "12px", alignItems: "flex-start" }}>
              <AlertCircle size={20} style={{ color: "var(--fr-pink)", flexShrink: 0, marginTop: "2px" }} />
              <div style={{ flex: 1 }}>
                <h2 style={{ color: "var(--fr-cream)", fontSize: "1.2rem", marginBottom: "6px" }}>
                  We could not finish processing this video{parsedErr?.code ? ` (${parsedErr.code})` : ""}
                </h2>
                <p style={{ marginBottom: "14px" }}>
                  {parsedErr?.message || rawErr}
                </p>
                <div style={{ display: "flex", gap: "10px", flexWrap: "wrap", alignItems: "center" }}>
                  <Button
                    variant="primary"
                    size="sm"
                    onClick={async () => {
                      await api.resumeTask(task.id);
                      toast.success("Retrying task");
                      fetchTask();
                    }}
                  >
                    <RefreshCw size={15} /> Try again
                  </Button>
                  <label className="fr-brutal-btn fr-btn-secondary" style={{ cursor: "pointer", padding: "6px 12px", minHeight: "36px" }}>
                    <span>Upload .srt / .vtt</span>
                    <input
                      type="file"
                      accept=".srt,.vtt"
                      style={{ display: "none" }}
                      onChange={async (e) => {
                        const file = e.target.files?.[0];
                        if (!file) return;
                        try {
                          const content = await file.text();
                          await api.uploadTranscript(task.id, content, file.name);
                          toast.success("Subtitles uploaded — resuming with uploaded transcript");
                          await api.resumeTask(task.id);
                          fetchTask();
                        } catch (err) {
                          toast.error(err instanceof Error ? err.message : "Could not upload subtitles");
                        }
                      }}
                    />
                  </label>
                  <Link to="/">
                    <Button variant="secondary" size="sm">Paste a different link</Button>
                  </Link>
                </div>
              </div>
            </div>
          </div>
        );
      })()}

      {/* Screen 3: 3 Tabs (Clips | Transcript | Summary) */}
      <div style={{ display: "flex", flexWrap: "wrap", alignItems: "center", justifyContent: "space-between", gap: "16px", marginBottom: "24px" }}>
        <Tabs
          ariaLabel="Project sections"
          activeId={activeTab}
          onChange={(t) => setActiveTab(t as "clips" | "transcript" | "summary" | "media")}
          items={[
            { id: "clips", label: "Clips", count: sortedClips.length },
            { id: "media", label: "Media bin" },
            { id: "transcript", label: "Transcript" },
            { id: "summary", label: "Summary" },
          ]}
        />

        {activeTab === "clips" && sortedClips.length > 0 && (
          <div style={{ display: "flex", flexWrap: "wrap", gap: "10px", alignItems: "center" }}>
            <div style={{ width: "165px" }}>
              <Select
                aria-label="Sort clips"
                value={sortBy}
                onChange={(e) => setSortBy(e.target.value as "score" | "order" | "duration")}
                options={[
                  { value: "score", label: "Sort: Top Score" },
                  { value: "order", label: "Sort: Timeline" },
                  { value: "duration", label: "Sort: Duration" },
                ]}
              />
            </div>

            <Button
              variant={selectMode ? "primary" : "secondary"}
              size="sm"
              onClick={() => {
                setSelectMode((s) => !s);
                setSelectedIds(new Set());
              }}
            >
              {selectMode ? `Selected (${selectedIds.size})` : "Select"}
            </Button>

            {selectMode && selectedIds.size > 0 && (
              <Button variant="primary" size="sm" onClick={downloadSelected}>
                <Download size={16} /> Download selected
              </Button>
            )}

            <a href={api.downloadAllUrl(task.id)} download>
              <Button variant="primary" size="sm">
                <Download size={16} /> Download all (ZIP)
              </Button>
            </a>

            <Button variant="secondary" size="sm" onClick={() => setPublishOpen(true)}>
              <Send size={16} /> Publish
            </Button>
          </div>
        )}
      </div>

      {/* Clips Tab */}
      {activeTab === "clips" && sortedClips.length > 0 && (
        <div
          style={{
            marginBottom: "16px",
            padding: "12px 14px",
            border: "var(--fr-border)",
            backgroundColor: "var(--fr-cream)",
            display: "flex",
            flexWrap: "wrap",
            alignItems: "center",
            gap: "10px",
          }}
        >
          <Button variant="secondary" size="sm" onClick={() => setGalleryOpen(true)}>
            Template: {bulkTemplate}
          </Button>
          <div style={{ display: "inline-flex", border: "var(--fr-border-thin)" }}>
            {(["clean", "balanced", "hyped"] as const).map((lvl) => (
              <button
                key={lvl}
                type="button"
                onClick={() => setBulkIntensity(lvl)}
                style={{
                  padding: "6px 10px",
                  border: "none",
                  borderRight: lvl !== "hyped" ? "var(--fr-border-thin)" : "none",
                  backgroundColor: bulkIntensity === lvl ? "var(--fr-pink)" : "transparent",
                  color: "var(--fr-black)",
                  fontWeight: 700,
                  fontSize: "0.75rem",
                  textTransform: "uppercase",
                  cursor: "pointer",
                }}
              >
                {lvl}
              </button>
            ))}
          </div>
          <label style={{ display: "inline-flex", alignItems: "center", gap: "6px", fontSize: "0.85rem", fontWeight: 600, cursor: "pointer" }}>
            <input
              type="checkbox"
              checked={letAiChoose}
              onChange={(e) => setLetAiChoose(e.target.checked)}
              style={{ width: "16px", height: "16px", accentColor: "var(--fr-pink)" }}
            />
            AI chooses
          </label>
          <Button variant="ghost" size="sm" onClick={() => setBrandOpen((b) => !b)}>
            Brand kit
          </Button>
          <Button
            variant="primary"
            size="sm"
            disabled={applyingBulk}
            onClick={async () => {
              if (!task) return;
              setApplyingBulk(true);
              try {
                const clipIds = selectMode && selectedIds.size > 0 ? Array.from(selectedIds) : undefined;
                const res = await api.bulkEditTask(task.id, {
                  template_id: bulkTemplate,
                  intensity: bulkIntensity,
                  let_ai_choose: letAiChoose,
                  brand_kit: { font_family: brandFont, lower_third_name: brandLowerThird || undefined },
                  clip_ids: clipIds,
                });
                toast.success(`Updated ${res.updated_count} clip(s) cleanly from cache`);
                fetchTask();
              } catch (err) {
                toast.error(err instanceof Error ? err.message : "Bulk edit failed");
              } finally {
                setApplyingBulk(false);
              }
            }}
          >
            {applyingBulk ? "Applying..." : selectMode && selectedIds.size > 0 ? `Apply to ${selectedIds.size}` : "Apply to all"}
          </Button>
          <Button
            variant="secondary"
            size="sm"
            onClick={async () => {
              if (!task || sortedClips.length === 0) return;
              const targetId = selectMode && selectedIds.size > 0 ? Array.from(selectedIds)[0] : sortedClips[0].id;
              try {
                await api.undoClipEdit(task.id, targetId);
                toast.success("Reverted edit plan");
                fetchTask();
              } catch (err) {
                toast.error(err instanceof Error ? err.message : "Nothing to undo");
              }
            }}
          >
            Undo
          </Button>
          {brandOpen && (
            <div style={{ width: "100%", display: "flex", gap: "10px", paddingTop: "8px", borderTop: "var(--fr-border-thin)", flexWrap: "wrap" }}>
              <div style={{ width: "180px" }}>
                <Input label="Brand font" value={brandFont} onChange={(e) => setBrandFont(e.target.value)} />
              </div>
              <div style={{ width: "220px" }}>
                <Input label="Lower-third label" value={brandLowerThird} onChange={(e) => setBrandLowerThird(e.target.value)} placeholder="@yourhandle" />
              </div>
            </div>
          )}
        </div>
      )}

      {activeTab === "clips" && task.quality_bar_note && (
        <div
          style={{
            marginBottom: "16px",
            padding: "12px 16px",
            border: "var(--fr-border)",
            backgroundColor: "var(--fr-cream-2)",
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            gap: "12px",
            flexWrap: "wrap",
          }}
        >
          <span style={{ fontSize: "0.9rem", fontWeight: 600 }}>{task.quality_bar_note}</span>
          <Button
            variant="secondary"
            size="sm"
            onClick={async () => {
              try {
                const res = await api.showRelaxedClips(task.id);
                setRelaxedClips(res.relaxed_candidates || []);
                toast.success(`Loaded ${(res.relaxed_candidates || []).length} relaxed candidate(s)`);
              } catch {
                toast.error("Could not load lower-scoring candidates");
              }
            }}
          >
            Show lower-scoring ones
          </Button>
        </div>
      )}
      {activeTab === "clips" && relaxedClips.length > 0 && (
        <div style={{ marginBottom: "16px", padding: "12px 16px", border: "var(--fr-border-thin)", backgroundColor: "var(--fr-cream)" }}>
          <strong style={{ fontSize: "0.85rem" }}>Lower-scoring candidates ({relaxedClips.length}):</strong>
          <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(240px, 1fr))", gap: "10px", marginTop: "8px" }}>
            {relaxedClips.slice(0, 6).map((rc, i) => (
              <div key={i} style={{ padding: "8px", border: "var(--fr-border-thin)", backgroundColor: "var(--fr-cream-2)", fontSize: "0.8rem" }}>
                <strong>{rc.title}</strong> ({rc.start_time}–{rc.end_time}, {rc.overall}/100)
                <div style={{ color: "var(--fr-ink-muted)", marginTop: "4px" }}>{rc.why_it_works}</div>
              </div>
            ))}
          </div>
        </div>
      )}

      {activeTab === "clips" && (
        sortedClips.length === 0 ? (
          isRunning ? (
            <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(260px, 1fr))", gap: "24px" }}>
              {[0, 1, 2, 3].map((i) => (
                <Card key={i} padding="sm">
                  <Skeleton height="340px" />
                  <div style={{ marginTop: "12px" }}><Skeleton height="20px" width="80%" /></div>
                </Card>
              ))}
            </div>
          ) : (
            <EmptyState
              title="No clips generated yet"
              description="Try another video link or adjust clip length options."
              action={<Link to="/"><Button variant="primary">Paste a different link</Button></Link>}
            />
          )
        ) : (
          <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(260px, 1fr))", gap: "24px" }}>
            {sortedClips.map((clip) => {
              const checked = selectedIds.has(clip.id);
              return (
                <Card key={clip.id} variant="interactive" padding="none" style={{ display: "flex", flexDirection: "column" }}>
                  <div
                    style={{
                      position: "relative",
                      aspectRatio: task.aspect_ratio === "16:9" ? "16/9" : task.aspect_ratio === "1:1" ? "1/1" : "9/16",
                      backgroundColor: "var(--fr-black)",
                      borderBottom: "var(--fr-border)",
                      overflow: "hidden",
                    }}
                  >
                    <video
                      src={api.clipFileUrl(task.id, clip.id)}
                      muted
                      loop
                      playsInline
                      preload="metadata"
                      onMouseEnter={(e) => { e.currentTarget.play().catch(() => { }); }}
                      onMouseLeave={(e) => { e.currentTarget.pause(); e.currentTarget.currentTime = 0; }}
                      style={{ width: "100%", height: "100%", objectFit: "cover", display: "block" }}
                    />
                    <div style={{ position: "absolute", top: "10px", left: "10px", display: "flex", gap: "6px", alignItems: "center" }}>
                      <ScoreBadge score={clip.virality_score} />
                      {clip.render_status === "draft" && (
                        <Badge variant="black">Draft</Badge>
                      )}
                    </div>
                    <div style={{ position: "absolute", bottom: "10px", right: "10px" }}>
                      <Badge variant="black">{formatSec(clip.duration)}</Badge>
                    </div>
                    {selectMode && (
                      <button
                        type="button"
                        onClick={() => toggleSelect(clip.id)}
                        aria-label={`Select ${clip.hook_title || "clip"}`}
                        style={{
                          position: "absolute",
                          top: "10px",
                          right: "10px",
                          width: "32px",
                          height: "32px",
                          border: "var(--fr-border-thin)",
                          backgroundColor: checked ? "var(--fr-pink)" : "var(--fr-cream)",
                          color: "var(--fr-black)",
                          cursor: "pointer",
                          display: "flex",
                          alignItems: "center",
                          justifyContent: "center",
                        }}
                      >
                        {checked && <Check size={18} />}
                      </button>
                    )}
                  </div>

                  <div style={{ padding: "16px", display: "flex", flexDirection: "column", gap: "10px", flex: 1 }}>
                    <h3 style={{ fontSize: "1.05rem", lineHeight: 1.25 }}>
                      {clip.hook_title || `Clip ${clip.clip_order + 1}`}
                    </h3>
                    {/* Segmented Hook | Body | Outro story arc bar */}
                    <div aria-label="Story arc structure" style={{ display: "flex", gap: "3px", alignItems: "center", fontSize: "0.68rem", fontWeight: 800, textTransform: "uppercase" }}>
                      <span style={{ flex: 2, backgroundColor: "var(--fr-pink)", color: "var(--fr-black)", padding: "2px 6px", border: "1px solid var(--fr-black)", textAlign: "center" }}>
                        Hook
                      </span>
                      <span style={{ flex: 5, backgroundColor: "var(--fr-black)", color: "var(--fr-cream)", padding: "2px 6px", border: "1px solid var(--fr-black)", textAlign: "center" }}>
                        Body
                      </span>
                      <span style={{ flex: 2, backgroundColor: "var(--fr-cream-2)", color: "var(--fr-black)", padding: "2px 6px", border: "1px solid var(--fr-black)", textAlign: "center" }}>
                        {clip.outro_type && clip.outro_type !== "natural" ? clip.outro_type.replace("_", " ") : "Outro"}
                      </span>
                    </div>
                    <p style={{ fontSize: "0.85rem", color: "var(--fr-ink-muted)", flex: 1 }}>
                      {clip.why_it_works || clip.reasoning || `${clip.start_time} – ${clip.end_time}`}
                    </p>
                    <div style={{ display: "flex", gap: "6px", alignItems: "center", flexWrap: "wrap" }}>
                      {clip.render_status === "draft" ? (
                        <Button variant="secondary" size="sm" disabled title="Final 1080p HD render is finishing in background" style={{ flex: "1 1 110px", minWidth: 0 }}>
                          Finalizing HD...
                        </Button>
                      ) : (
                        <a
                          href={`${api.clipFileUrl(task.id, clip.id)}?download=1`}
                          download={clip.filename || `clip-${clip.clip_order + 1}.mp4`}
                          style={{ flex: "1 1 110px", minWidth: 0 }}
                        >
                          <Button variant="primary" size="sm" fullWidth>
                            <Download size={15} /> Download
                          </Button>
                        </a>
                      )}
                      {timelineEditorEnabled && (
                        <Button
                          variant="primary"
                          size="sm"
                          style={{ flexShrink: 0 }}
                          onClick={() => navigate(`/task/${task.id}/timeline/${clip.id}`)}
                        >
                          <Sliders size={15} /> Edit timeline
                        </Button>
                      )}
                      <Button
                        variant="secondary"
                        size="sm"
                        style={{ flexShrink: 0 }}
                        onClick={() => navigate(`/task/${task.id}/edit/${clip.id}`)}
                      >
                        <Edit3 size={15} /> Edit
                      </Button>
                      <button
                        type="button"
                        aria-label="Thumbs up"
                        title="Good clip"
                        onClick={() => api.sendClipFeedback(task.id, clip.id, 1).then(() => toast.success("Marked good"))}
                        style={{ padding: "6px 7px", display: "inline-flex", alignItems: "center", justifyContent: "center", flexShrink: 0, border: "var(--fr-border-thin)", backgroundColor: "var(--fr-cream)", cursor: "pointer" }}
                      >
                        <ThumbsUp size={14} />
                      </button>
                      <button
                        type="button"
                        aria-label="Thumbs down"
                        title="Weak clip"
                        onClick={() => api.sendClipFeedback(task.id, clip.id, -1).then(() => toast.success("Feedback noted"))}
                        style={{ padding: "6px 7px", display: "inline-flex", alignItems: "center", justifyContent: "center", flexShrink: 0, border: "var(--fr-border-thin)", backgroundColor: "var(--fr-cream)", cursor: "pointer" }}
                      >
                        <ThumbsDown size={14} />
                      </button>
                    </div>
                  </div>
                </Card>
              );
            })}
          </div>
        )
      )}

      {/* Transcript Tab */}
      {activeTab === "transcript" && (
        <Card>
          <h2 style={{ fontSize: "1.25rem", marginBottom: "16px" }}>Transcript</h2>
          {task.transcript_cache ? (
            <pre
              style={{
                whiteSpace: "pre-wrap",
                fontFamily: "var(--fr-font-ui)",
                lineHeight: 1.65,
                fontSize: "0.95rem",
              }}
            >
              {task.transcript_cache}
            </pre>
          ) : (
            <p style={{ color: "var(--fr-ink-muted)" }}>Transcript will appear here once listening finishes.</p>
          )}
        </Card>
      )}

      {/* Summary Tab */}
      {activeTab === "summary" && (
        <Card>
          <h2 style={{ fontSize: "1.25rem", marginBottom: "16px" }}>Video Highlights Summary</h2>
          {sortedClips.length > 0 ? (
            <div style={{ display: "flex", flexDirection: "column", gap: "16px" }}>
              {sortedClips.map((c) => (
                <div
                  key={c.id}
                  style={{
                    padding: "14px",
                    border: "var(--fr-border-thin)",
                    backgroundColor: "var(--fr-cream-2)",
                    display: "flex",
                    justifyContent: "space-between",
                    gap: "12px",
                    alignItems: "flex-start",
                  }}
                >
                  <div>
                    <div style={{ fontFamily: "var(--fr-font-heading)", fontWeight: 700 }}>
                      {c.hook_title || `Moment ${c.clip_order + 1}`} ({c.start_time} – {c.end_time})
                    </div>
                    <p style={{ fontSize: "0.9rem", color: "var(--fr-ink-muted)", marginTop: "4px" }}>
                      {c.reasoning}
                    </p>
                  </div>
                  <ScoreBadge score={c.virality_score} />
                </div>
              ))}
            </div>
          ) : (
            <p style={{ color: "var(--fr-ink-muted)" }}>Summary highlights will populate after clip scoring.</p>
          )}
        </Card>
      )}

      {activeTab === "media" && id && (
        <MediaBin projectId={id} />
      )}

      {/* Quick Publish Modal */}
      <Modal open={publishOpen} onClose={() => setPublishOpen(false)} title="Publish clip" maxWidth="480px">
        <div style={{ display: "flex", flexDirection: "column", gap: "16px" }}>
          <p style={{ color: "var(--fr-ink-muted)" }}>
            Choose platforms configured in your Upload-Post profile.
          </p>
          <div style={{ display: "flex", gap: "12px", flexWrap: "wrap" }}>
            {["youtube", "tiktok", "instagram"].map((p) => {
              const active = publishPlatforms.includes(p);
              return (
                <Button
                  key={p}
                  variant={active ? "primary" : "secondary"}
                  size="sm"
                  onClick={() =>
                    setPublishPlatforms((prev) =>
                      prev.includes(p) ? prev.filter((x) => x !== p) : [...prev, p]
                    )
                  }
                >
                  {p.toUpperCase()}
                </Button>
              );
            })}
          </div>
          <Button variant="primary" size="lg" disabled={publishing || publishPlatforms.length === 0} onClick={handlePublish}>
            <Send size={18} /> {publishing ? "Publishing..." : "Post now"}
          </Button>
        </div>
      </Modal>
      <TemplateGalleryModal
        open={galleryOpen}
        onClose={() => setGalleryOpen(false)}
        selectedId={bulkTemplate}
        onSelect={(tpl: TemplateDef) => setBulkTemplate(tpl.id)}
      />
    </main>
  );
}
