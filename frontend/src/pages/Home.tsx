import { useEffect, useRef, useState } from "react";
import { Link, useNavigate } from "react-router-dom";
import { AlertCircle, ArrowRight, ChevronDown, ChevronUp, Upload, X } from "lucide-react";
import { toast } from "sonner";
import { api, type IngestErrorPayload, type MediaAssetRecord, type ProbeResult } from "@/lib/api";
import { Badge, Button, Card, EmptyState, Modal, ProgressBar, Skeleton, Tabs } from "@/ui";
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
  const [selectedFiles, setSelectedFiles] = useState<File[]>([]);
  const [uploadPct, setUploadPct] = useState<number | null>(null);
  const [uploadEta, setUploadEta] = useState<number | null>(null);
  const [uploadingLabel, setUploadingLabel] = useState<string>("Uploading footage");
  const [rightsModalOpen, setRightsModalOpen] = useState(false);
  const [uploadChoiceOpen, setUploadChoiceOpen] = useState(false);
  const [rightsAccepted, setRightsAccepted] = useState<boolean>(
    () => localStorage.getItem("framely_rights_accepted") === "1"
  );
  const uploadAbortRef = useRef<AbortController | null>(null);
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
        setIngestError({
          code: "probe_failed",
          message: e.message || "Could not probe link — check that the Framely backend is running.",
          action_label: "Upload the file instead",
          action_type: "upload",
          details: e.message || "Request failed",
        });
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

  const handleFilesChosen = (files: File[]) => {
    if (files.length === 0) return;
    setSelectedFiles(files);
    setSelectedFile(files[0]);
    setProbe(null);
    setIngestError(null);
    if (!rightsAccepted) {
      setRightsModalOpen(true);
    } else {
      setUploadChoiceOpen(true);
    }
  };

  const handleDrop = (e: React.DragEvent) => {
    e.preventDefault();
    setDragActive(false);
    const list = Array.from(e.dataTransfer.files || []);
    if (list.length > 0) handleFilesChosen(list);
  };

  const uploadQueuedFiles = async (files: File[]): Promise<MediaAssetRecord[]> => {
    const projectTempId = `pending-${Date.now()}`;
    const ctrl = new AbortController();
    uploadAbortRef.current = ctrl;
    const assets: MediaAssetRecord[] = [];
    for (let i = 0; i < files.length; i++) {
      const f = files[i];
      setUploadingLabel(
        files.length > 1 ? `Uploading ${i + 1}/${files.length}: ${f.name}` : `Uploading ${f.name}`
      );
      setUploadPct(0);
      setUploadEta(null);
      const res = await api.uploadProjectAsset(projectTempId, f, {
        rightsConfirmed: true,
        signal: ctrl.signal,
        onProgress: (pct, eta) => {
          setUploadPct(pct);
          setUploadEta(eta ?? null);
        },
      });
      assets.push(res.asset);
    }
    return assets;
  };

  const handleJustEditUpload = async () => {
    const files = selectedFiles.length > 0 ? selectedFiles : selectedFile ? [selectedFile] : [];
    if (files.length === 0 || submitting) return;
    setUploadChoiceOpen(false);
    setSubmitting(true);
    try {
      const assets = await uploadQueuedFiles(files);
      const primary = assets[0];
      const task = await api.createTask({
        url: `asset://${primary.id}`,
        source_title: primary.display_name,
        processing_mode: "just_edit",
        aspect_ratio: "9:16",
        num_clips: 1,
        caption_template: "default",
        add_subtitles: true,
        quality_mode: "fast",
        asset_ids: assets.map((a) => a.id),
      });
      navigate(`/task/${task.task_id}`);
    } catch (err) {
      if (err instanceof DOMException && err.name === "AbortError") {
        toast.info("Upload cancelled");
      } else {
        toast.error(err instanceof Error ? err.message : "Could not prepare video timeline");
      }
    } finally {
      uploadAbortRef.current = null;
      setSubmitting(false);
      setUploadPct(null);
      setUploadEta(null);
    }
  };

  const handleGenerate = async (cfg: SetupConfig) => {
    if (submitting) return;
    setSubmitting(true);
    try {
      const files = selectedFiles.length > 0 ? selectedFiles : selectedFile ? [selectedFile] : [];
      let sourceUrl = linkInput.trim();
      let sourceTitle = probe?.title || sourceUrl;
      let uploadedAssets: MediaAssetRecord[] = [];

      if (files.length > 0) {
        uploadedAssets = await uploadQueuedFiles(files);
        sourceUrl = `asset://${uploadedAssets[0].id}`;
        sourceTitle = uploadedAssets[0].display_name;
      }

      const commonPayload = {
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
      };

      const task = await api.createTask({
        ...commonPayload,
        url: sourceUrl,
        source_title: sourceTitle,
        asset_ids: uploadedAssets.map((a) => a.id),
      });

      // Multi-source clipping: kick off per-source jobs linked to the shared Media Bin assets
      if (uploadedAssets.length > 1) {
        const extras = uploadedAssets.slice(1).filter((a) => a.kind === "video" || a.kind === "audio");
        await Promise.all(
          extras.map((extra) =>
            api.createTask({
              ...commonPayload,
              url: `asset://${extra.id}`,
              source_title: extra.display_name,
              asset_ids: uploadedAssets.map((a) => a.id),
            })
          )
        );
      }

      setSetupOpen(false);
      navigate(`/task/${task.task_id}`);
    } catch (err) {
      if (err instanceof DOMException && err.name === "AbortError") {
        toast.info("Upload cancelled");
      } else {
        toast.error(err instanceof Error ? err.message : "Could not start clipping job");
      }
    } finally {
      uploadAbortRef.current = null;
      setSubmitting(false);
      setUploadPct(null);
      setUploadEta(null);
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
            multiple
            accept="video/*,audio/*,image/*,.mov,.mkv,.webm,.avi,.ttf,.otf,.woff2,.srt,.vtt,.ass"
            hidden
            onChange={(e) => {
              const list = Array.from(e.target.files || []);
              if (list.length > 0) handleFilesChosen(list);
              e.target.value = "";
            }}
          />
          <span style={{ fontWeight: 600, color: "var(--fr-ink-muted)" }}>or</span>
          <Button variant="secondary" onClick={() => fileInputRef.current?.click()}>
            <Upload size={18} />
            <span>Upload footage</span>
          </Button>
          <span style={{ fontSize: "0.9rem", color: "var(--fr-ink-muted)" }}>
            Works with: {SUPPORTED_LABELS.join(" · ")}
          </span>
        </div>

        {/* Upload progress + cancel */}
        {uploadPct !== null && (
          <div style={{ maxWidth: "560px", margin: "0 auto 24px", textAlign: "left" }}>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: "6px" }}>
              <span style={{ fontWeight: 700, fontSize: "0.9rem" }}>
                {uploadingLabel}
                {uploadEta !== null ? ` (~${Math.ceil(uploadEta)}s left)` : ""}
              </span>
              <Button variant="ghost" size="sm" onClick={() => uploadAbortRef.current?.abort()}>
                <X size={14} /> Cancel
              </Button>
            </div>
            <ProgressBar percent={uploadPct} label={uploadingLabel} />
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
        sourceLabel={
          selectedFiles.length > 1
            ? `${selectedFiles[0].name} + ${selectedFiles.length - 1} more`
            : selectedFile
              ? selectedFile.name
              : linkInput.trim()
        }
        probe={probe}
        probing={probing}
        submitting={submitting}
        onGenerate={handleGenerate}
      />

      {/* First-upload Rights Notice */}
      <Modal
        open={rightsModalOpen}
        onClose={() => {
          setRightsModalOpen(false);
          setSelectedFile(null);
          setSelectedFiles([]);
        }}
        title="Confirm footage rights"
        maxWidth="480px"
      >
        <div style={{ display: "flex", flexDirection: "column", gap: "16px" }}>
          <p style={{ lineHeight: 1.5 }}>
            Uploads stay local on your machine. Please confirm that you own or have permission to edit and publish the files you upload.
          </p>
          <div style={{ display: "flex", justifyContent: "flex-end", gap: "10px" }}>
            <Button
              variant="secondary"
              onClick={() => {
                setRightsModalOpen(false);
                setSelectedFile(null);
                setSelectedFiles([]);
              }}
            >
              Cancel
            </Button>
            <Button
              variant="primary"
              onClick={() => {
                localStorage.setItem("framely_rights_accepted", "1");
                setRightsAccepted(true);
                setRightsModalOpen(false);
                api.updateFeatureSettings({ rights_notice_accepted: true }).catch(() => {});
                setUploadChoiceOpen(true);
              }}
            >
              I confirm &amp; continue
            </Button>
          </div>
        </div>
      </Modal>

      {/* Choice after uploading footage: Find the best clips vs Just edit this video */}
      <Modal
        open={uploadChoiceOpen}
        onClose={() => setUploadChoiceOpen(false)}
        title="How should we start with your footage?"
        maxWidth="520px"
      >
        <div style={{ display: "flex", flexDirection: "column", gap: "14px" }}>
          <p style={{ color: "var(--fr-ink-muted)" }}>
            Selected: <strong>{selectedFiles.length > 1 ? `${selectedFiles.length} files` : selectedFile?.name}</strong>
          </p>
          <Card padding="sm" style={{ backgroundColor: "var(--fr-cream-2)" }}>
            <div style={{ fontFamily: "var(--fr-font-heading)", fontWeight: 700, marginBottom: "6px" }}>
              Find the best clips
            </div>
            <p style={{ fontSize: "0.9rem", color: "var(--fr-ink-muted)", marginBottom: "12px" }}>
              AI scores your footage and cuts multiple upload-ready Shorts with captions and hooks.
            </p>
            <Button
              variant="primary"
              onClick={() => {
                setUploadChoiceOpen(false);
                setSetupOpen(true);
              }}
            >
              Find the best clips
            </Button>
          </Card>

          <Card padding="sm">
            <div style={{ fontFamily: "var(--fr-font-heading)", fontWeight: 700, marginBottom: "6px" }}>
              Just edit this video
            </div>
            <p style={{ fontSize: "0.9rem", color: "var(--fr-ink-muted)", marginBottom: "12px" }}>
              Skip moment selection — keep the full timeline intact with automatic captions ready to edit.
            </p>
            <Button variant="secondary" onClick={handleJustEditUpload}>
              Just edit this video
            </Button>
          </Card>
        </div>
      </Modal>
    </main>
  );
}
