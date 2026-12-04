import { useEffect, useRef, useState } from "react";
import { Link, useNavigate } from "react-router-dom";
import { AlertCircle, ArrowRight, ChevronDown, ChevronUp, Upload } from "lucide-react";
import { toast } from "sonner";
import { api, type IngestErrorPayload, type ProbeResult } from "@/lib/api";
import { Badge, Button, Card, EmptyState, ProgressBar, Skeleton, Tabs } from "@/ui";
import { SetupModal, type SetupConfig } from "@/components/SetupModal";

type HomeMode = "clipping" | "moments" | "game" | "summarize";

interface RecentProject {
  id: string;
  status: string;
  source_url: string;
  source_title?: string;
  clips_count: number;
  created_at: string;
}

const SUPPORTED_LABELS = [
  "YouTube",
  "TikTok",
  "Instagram",
  "X",
  "Twitch",
  "Facebook",
  "Vimeo",
  "Direct MP4",
];

function formatRelative(iso: string): string {
  const diff = Date.now() - new Date(iso).getTime();
  const mins = Math.max(0, Math.floor(diff / 60000));
  if (mins < 1) return "just now";
  if (mins < 60) return `${mins}m ago`;
  const hours = Math.floor(mins / 60);
  if (hours < 24) return `${hours}h ago`;
  return `${Math.floor(hours / 24)}d ago`;
}

export default function Home() {
  const navigate = useNavigate();
  const fileInputRef = useRef<HTMLInputElement>(null);

  const [mode, setMode] = useState<HomeMode>("clipping");
  const [linkInput, setLinkInput] = useState("");
  const [recent, setRecent] = useState<RecentProject[]>([]);
  const [loadingRecent, setLoadingRecent] = useState(true);

  const [probe, setProbe] = useState<ProbeResult | null>(null);
  const [probing, setProbing] = useState(false);
  const [ingestError, setIngestError] = useState<IngestErrorPayload | null>(null);
  const [showErrorDetails, setShowErrorDetails] = useState(false);

  const [selectedFile, setSelectedFile] = useState<File | null>(null);
  const [uploadPct, setUploadPct] = useState<number | null>(null);
  const [dragActive, setDragActive] = useState(false);

  const [setupOpen, setSetupOpen] = useState(false);
  const [submitting, setSubmitting] = useState(false);

  useEffect(() => {
    api
      .listTasks()
      .then((res) => {
        setRecent((res.tasks || []).slice(0, 6));
      })
      .catch(() => {
        setRecent([]);
      })
      .finally(() => setLoadingRecent(false));
  }, []);

  const runProbe = async (rawUrl: string) => {
    const trimmed = rawUrl.trim();
    if (!trimmed) return;
    setProbing(true);
    setIngestError(null);
    setShowErrorDetails(false);
    try {
      const result = await api.probeLink(trimmed);
      setProbe(result);
    } catch (err) {
      const e = err as Error & { ingestError?: IngestErrorPayload };
      if (e.ingestError) {
        setIngestError(e.ingestError);
      } else {
        setProbe(null);
      }
    } finally {
      setProbing(false);
    }
  };

  const handleLinkSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = linkInput.trim();
    if (!trimmed) {
      toast.error("Paste a video link or upload a file first.");
      return;
    }
    if (mode === "moments") {
      navigate(`/tools/find-moments?url=${encodeURIComponent(trimmed)}`);
      return;
    }
    if (mode === "game") {
      navigate(`/tools/game-clips?url=${encodeURIComponent(trimmed)}`);
      return;
    }
    if (mode === "summarize") {
      navigate(`/tools/find-moments?tab=summary&url=${encodeURIComponent(trimmed)}`);
      return;
    }

    setSelectedFile(null);
    setSetupOpen(true);
    await runProbe(trimmed);
  };

  const handleFileChosen = (file: File) => {
    setSelectedFile(file);
    setProbe(null);
    setIngestError(null);
    setSetupOpen(true);
  };

  const handleDrop = (e: React.DragEvent) => {
    e.preventDefault();
    setDragActive(false);
    const f = e.dataTransfer.files[0];
    if (f) handleFileChosen(f);
  };

  const handleGenerate = async (cfg: SetupConfig) => {
    if (submitting) return;
    setSubmitting(true);
    try {
      let sourceUrl = linkInput.trim();
      let sourceTitle = probe?.title || sourceUrl;

      if (selectedFile) {
        setUploadPct(0);
        const up = await api.uploadVideo(selectedFile, (pct) => setUploadPct(pct));
        sourceUrl = up.video_path;
        sourceTitle = selectedFile.name;
      }

      const task = await api.createTask({
        url: sourceUrl,
        source_title: sourceTitle,
        aspect_ratio: cfg.aspectRatio,
        num_clips: cfg.numClips,
        caption_template: cfg.captionTemplate,
        font_family: cfg.fontFamily,
        auto_emojis: cfg.autoEmojis,
        auto_vertical_reframe: cfg.autoReframe && cfg.aspectRatio === "9:16",
        reframe_layout: cfg.reframeLayout,
        translate_language: cfg.language,
        stt_provider: cfg.sttProvider,
        llm_provider: cfg.llmProvider,
        quality_mode: cfg.qualityMode || "fast",
        filtered_words: cfg.keywords
          ? cfg.keywords.split(",").map((k) => k.trim()).filter(Boolean)
          : [],
      });

      setSetupOpen(false);
      navigate(`/task/${task.task_id}`);
    } catch (err) {
      toast.error(err instanceof Error ? err.message : "Could not start clipping job");
    } finally {
      setSubmitting(false);
      setUploadPct(null);
    }
  };

  return (
    <main className="fr-container" style={{ paddingTop: "48px", paddingBottom: "80px" }}>
      {/* Hero */}
      <section style={{ maxWidth: "820px", margin: "0 auto", textAlign: "center" }}>
        <h1 style={{ marginBottom: "24px" }}>Turn long videos into short clips.</h1>

        <div style={{ display: "flex", justifyContent: "center", marginBottom: "24px" }}>
          <Tabs
            ariaLabel="Creation mode"
            activeId={mode}
            onChange={(id) => setMode(id as HomeMode)}
            items={[
              { id: "clipping", label: "AI Clipping" },
              { id: "moments", label: "Find Moments" },
              { id: "game", label: "Game Clips" },
              { id: "summarize", label: "Summarize" },
            ]}
          />
        </div>

        {/* Main paste box */}
        <form
          onSubmit={handleLinkSubmit}
          className="fr-paste-form"
        >
          <input
            type="url"
            aria-label="Paste a video link"
            placeholder="Paste a video link..."
            value={linkInput}
            onChange={(e) => setLinkInput(e.target.value)}
            onPaste={(e) => {
              const pasted = e.clipboardData.getData("text");
              if (pasted && mode === "clipping") {
                setTimeout(() => runProbe(pasted), 50);
              }
            }}
            className="fr-paste-input"
            style={{
              backgroundColor: "var(--fr-cream)",
              color: "var(--fr-black)",
              border: "var(--fr-border)",
              boxShadow: "var(--fr-shadow)",
              padding: "16px 20px",
              fontSize: "1.0625rem",
              fontFamily: "var(--fr-font-ui)",
              minHeight: "56px",
            }}
          />
          <Button type="submit" variant="primary" size="lg" style={{ minHeight: "56px", padding: "0 28px" }}>
            GENERATE
          </Button>
        </form>

        {/* Upload + supported platforms */}
        <div
          style={{
            display: "flex",
            flexWrap: "wrap",
            alignItems: "center",
            justifyContent: "center",
            gap: "16px",
            marginBottom: "24px",
          }}
        >
          <input
            ref={fileInputRef}
            type="file"
            accept="video/*,audio/*"
            hidden
            onChange={(e) => {
              const f = e.target.files?.[0];
              if (f) handleFileChosen(f);
            }}
          />
          <span style={{ fontWeight: 600, color: "var(--fr-ink-muted)" }}>or</span>
          <Button variant="secondary" onClick={() => fileInputRef.current?.click()}>
            <Upload size={18} />
            <span>Upload a file</span>
          </Button>
          <span style={{ fontSize: "0.9rem", color: "var(--fr-ink-muted)" }}>
            Works with: {SUPPORTED_LABELS.join(" · ")}
          </span>
        </div>

        {/* Upload progress */}
        {uploadPct !== null && (
          <div style={{ maxWidth: "560px", margin: "0 auto 24px" }}>
            <ProgressBar percent={uploadPct} label="Uploading video file" />
          </div>
        )}

        {/* Friendly error card with fallback drag-and-drop */}
        {ingestError && (
          <div
            className="fr-error-block"
            style={{ textAlign: "left", marginBottom: "32px" }}
            role="alert"
          >
            <div style={{ display: "flex", alignItems: "flex-start", justifyContent: "space-between", gap: "16px", flexWrap: "wrap" }}>
              <div style={{ display: "flex", gap: "12px", alignItems: "flex-start", flex: 1 }}>
                <AlertCircle size={20} style={{ flexShrink: 0, marginTop: "2px", color: "var(--fr-pink)" }} />
                <div>
                  <div style={{ fontFamily: "var(--fr-font-heading)", fontWeight: 700, fontSize: "1.05rem" }}>
                    {ingestError.message}
                  </div>
                  <div style={{ marginTop: "10px", display: "flex", gap: "10px", flexWrap: "wrap" }}>
                    {ingestError.action_type === "open_link_access" ? (
                      <Link to="/settings?tab=link-access">
                        <Button variant="primary" size="sm">{ingestError.action_label}</Button>
                      </Link>
                    ) : ingestError.action_type === "upload" ? (
                      <Button variant="primary" size="sm" onClick={() => fileInputRef.current?.click()}>
                        {ingestError.action_label}
                      </Button>
                    ) : (
                      <Button variant="primary" size="sm" onClick={() => runProbe(linkInput)}>
                        {ingestError.action_label}
                      </Button>
                    )}

                    <button
                      type="button"
                      onClick={() => setShowErrorDetails((s) => !s)}
                      style={{
                        background: "transparent",
                        border: "2px solid var(--fr-cream)",
                        color: "var(--fr-cream)",
                        padding: "6px 12px",
                        cursor: "pointer",
                        fontFamily: "var(--fr-font-heading)",
                        fontWeight: 700,
                        fontSize: "0.85rem",
                        display: "inline-flex",
                        alignItems: "center",
                        gap: "6px",
                      }}
                    >
                      {showErrorDetails ? <ChevronUp size={14} /> : <ChevronDown size={14} />}
                      <span>Details</span>
                    </button>
                  </div>
                </div>
              </div>
            </div>

            {showErrorDetails && (
              <pre
                style={{
                  marginTop: "12px",
                  padding: "12px",
                  border: "1px solid var(--fr-cream)",
                  fontFamily: "var(--fr-font-mono)",
                  fontSize: "0.78rem",
                  whiteSpace: "pre-wrap",
                  overflowX: "auto",
                }}
              >
                {ingestError.details}
              </pre>
            )}

            {/* Drag-and-drop fallback directly inside the error card */}
            <div
              onDragOver={(e) => {
                e.preventDefault();
                setDragActive(true);
              }}
              onDragLeave={() => setDragActive(false)}
              onDrop={handleDrop}
              onClick={() => fileInputRef.current?.click()}
              style={{
                marginTop: "16px",
                padding: "16px",
                border: "2px dashed var(--fr-pink)",
                backgroundColor: dragActive ? "var(--fr-pink)" : "transparent",
                color: dragActive ? "var(--fr-black)" : "var(--fr-cream)",
                textAlign: "center",
                cursor: "pointer",
                fontWeight: 600,
              }}
            >
              Upload the file instead — drag and drop a video here, or click to choose.
            </div>
          </div>
        )}

        <div style={{ marginTop: "8px", fontSize: "0.9rem", color: "var(--fr-ink-muted)" }}>
          Using Claude Code, Cursor, or Codex?{" "}
          <Link to="/get-started" style={{ textDecoration: "underline", fontWeight: 700, color: "var(--fr-black)" }}>
            Connect an agent <ArrowRight size={14} style={{ display: "inline", verticalAlign: "middle" }} />
          </Link>
        </div>
      </section>

      {/* Recent Projects (max 6 cards) */}
      <section style={{ marginTop: "56px" }}>
        <div
          style={{
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            marginBottom: "20px",
          }}
        >
          <h2 style={{ fontSize: "1.5rem" }}>Recent projects</h2>
          <Link to="/projects">
            <Button variant="ghost" size="sm">View all</Button>
          </Link>
        </div>

        {loadingRecent ? (
          <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(280px, 1fr))", gap: "24px" }}>
            {[0, 1, 2].map((i) => (
              <Card key={i} padding="sm">
                <Skeleton height="24px" width="70%" />
                <div style={{ marginTop: "12px" }}>
                  <Skeleton height="16px" width="45%" />
                </div>
              </Card>
            ))}
          </div>
        ) : recent.length === 0 ? (
          <EmptyState
            title="No projects yet"
            description="Paste any public video link or upload a file above to generate your first batch of vertical clips."
          />
        ) : (
          <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(280px, 1fr))", gap: "24px" }}>
            {recent.map((item) => (
              <Link key={item.id} to={`/task/${item.id}`}>
                <Card variant="interactive" padding="md" style={{ height: "100%" }}>
                  <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: "8px", marginBottom: "12px" }}>
                    <Badge variant={item.status === "completed" ? "pink" : "neutral"}>
                      {item.status}
                    </Badge>
                    <span style={{ fontSize: "0.8rem", color: "var(--fr-ink-muted)" }}>
                      {formatRelative(item.created_at)}
                    </span>
                  </div>
                  <h3
                    style={{
                      fontSize: "1.05rem",
                      marginBottom: "8px",
                      overflow: "hidden",
                      textOverflow: "ellipsis",
                      whiteSpace: "nowrap",
                    }}
                  >
                    {item.source_title || item.source_url}
                  </h3>
                  <p style={{ fontSize: "0.9rem", color: "var(--fr-ink-muted)" }}>
                    {item.clips_count} {item.clips_count === 1 ? "clip" : "clips"}
                  </p>
                </Card>
              </Link>
            ))}
          </div>
        )}
      </section>

      <footer
        style={{
          marginTop: "56px",
          paddingTop: "20px",
          borderTop: "var(--fr-border-thin)",
          display: "flex",
          flexWrap: "wrap",
          gap: "16px",
          justifyContent: "space-between",
          alignItems: "center",
          fontSize: "0.9rem",
          color: "var(--fr-ink-muted)",
        }}
      >
        <span>Framely • Self-hosted local clipper & MCP agent hub</span>
        <div style={{ display: "flex", flexWrap: "wrap", gap: "16px", fontWeight: 700, color: "var(--fr-black)" }}>
          <Link to="/get-started">Get Started (Agents)</Link>
          <Link to="/showcases">Showcases</Link>
          <Link to="/guides">Guides</Link>
          <Link to="/faq">FAQ</Link>
        </div>
      </footer>

      <SetupModal
        open={setupOpen}
        onClose={() => setSetupOpen(false)}
        sourceLabel={selectedFile ? selectedFile.name : linkInput.trim()}
        probe={probe}
        probing={probing}
        submitting={submitting}
        onGenerate={handleGenerate}
      />
    </main>
  );
}
