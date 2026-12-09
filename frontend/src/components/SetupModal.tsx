import { useEffect, useState } from "react";
import { AlertTriangle, ChevronDown, ChevronUp, Clock, Film, Sparkles } from "lucide-react";
import { Badge, Button, Card, Input, Modal, Select } from "@/ui";
import { API_BASE, parseJsonBody, type ProbeResult } from "@/lib/api";

export interface SetupConfig {
  language: string;
  clipLength: string;
  aspectRatio: string;
  captionTemplate: string;
  keywords: string;
  numClips: number;
  autoReframe: boolean;
  reframeLayout: "auto" | "single" | "split";
  fontFamily: string;
  autoEmojis: boolean;
  llmProvider: string;
  sttProvider: string;
  playlistMode: "first" | "all";
  qualityMode?: "fast" | "accurate";
}

interface SetupModalProps {
  open: boolean;
  onClose: () => void;
  sourceLabel: string;
  probe: ProbeResult | null;
  probing: boolean;
  submitting: boolean;
  onGenerate: (cfg: SetupConfig) => void;
}

const CAPTION_CHOICES = [
  { id: "default", label: "Classic Pop", sample: "BIG HOOKS" },
  { id: "bold", label: "Hormozi", sample: "BOLD IMPACT" },
  { id: "tiktok", label: "TikTok", sample: "CLEAN POP" },
  { id: "podcast", label: "Podcast", sample: "Speaker Text" },
  { id: "minimal", label: "Minimal", sample: "Subtle line" },
  { id: "clean", label: "Boxed", sample: "HIGHLIGHT" },
];

function formatDuration(secs?: number | null): string {
  if (!secs || secs <= 0) return "Unknown length";
  const h = Math.floor(secs / 3600);
  const m = Math.floor((secs % 3600) / 60);
  const s = Math.floor(secs % 60);
  if (h > 0) return `${h}h ${m}m`;
  return `${m}m ${s}s`;
}

export function SetupModal({
  open,
  onClose,
  sourceLabel,
  probe,
  probing,
  submitting,
  onGenerate,
}: SetupModalProps) {
  const [language, setLanguage] = useState("");
  const [clipLength, setClipLength] = useState("auto");
  const [aspectRatio, setAspectRatio] = useState("9:16");
  const [captionTemplate, setCaptionTemplate] = useState("default");
  const [keywords, setKeywords] = useState("");
  const [clipCountChoice, setClipCountChoice] = useState("auto");
  const [showMore, setShowMore] = useState(false);
  const [autoReframe, setAutoReframe] = useState(true);
  const [reframeLayout, setReframeLayout] = useState<"auto" | "single" | "split">("auto");
  const [fontFamily, setFontFamily] = useState("THEBOLDFONT");
  const [autoEmojis, setAutoEmojis] = useState(true);
  const [sttProvider, setSttProvider] = useState(
    () => localStorage.getItem("framely_stt_provider") || "whisper"
  );
  const [llmProvider, setLlmProvider] = useState(
    () => localStorage.getItem("framely_llm_provider") || "openrouter/free"
  );
  const [playlistMode, setPlaylistMode] = useState<"first" | "all">("first");
  const [qualityMode, setQualityMode] = useState<"fast" | "accurate">("fast");
  const [etaEst, setEtaEst] = useState<{
    resolved_num_clips: number;
    low_seconds: number;
    high_seconds: number;
    first_clip_seconds: number;
    label: string;
  } | null>(null);

  const resolvedNumClips =
    clipCountChoice === "auto" ? 0 : parseInt(clipCountChoice, 10) || 0;

  useEffect(() => {
    if (!open) return;
    const dur = probe?.duration_seconds || 600;
    fetch(
      `${API_BASE}/api/v1/estimate?duration_seconds=${Math.round(dur)}&num_clips=${resolvedNumClips}&quality_mode=${qualityMode}`
    )
      .then((r) => (r.ok ? parseJsonBody(r) : null))
      .then((d) => {
        if (d && d.label) setEtaEst(d);
      })
      .catch(() => {});
  }, [open, probe?.duration_seconds, resolvedNumClips, qualityMode]);

  const estMinutes = probe?.estimated_seconds
    ? Math.max(1, Math.round(probe.estimated_seconds / 60))
    : 2;

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    onGenerate({
      language,
      clipLength,
      aspectRatio,
      captionTemplate,
      keywords,
      numClips: resolvedNumClips,
      autoReframe,
      reframeLayout,
      fontFamily,
      autoEmojis,
      llmProvider,
      sttProvider,
      playlistMode,
      qualityMode,
    });
  };

  return (
    <Modal open={open} onClose={onClose} title="Clip setup" maxWidth="880px">
      <form onSubmit={handleSubmit}>
        <div
          style={{
            display: "grid",
            gridTemplateColumns: "repeat(auto-fit, minmax(280px, 1fr))",
            gap: "24px",
            alignItems: "start",
          }}
        >
          {/* Left: Preview */}
          <Card variant="alt" padding="sm">
            <div
              style={{
                aspectRatio: "16/9",
                backgroundColor: "var(--fr-black)",
                border: "var(--fr-border-thin)",
                display: "flex",
                alignItems: "center",
                justifyContent: "center",
                overflow: "hidden",
                marginBottom: "16px",
              }}
            >
              {probe?.thumbnail ? (
                <img
                  src={probe.thumbnail}
                  alt={probe.title}
                  style={{ width: "100%", height: "100%", objectFit: "cover" }}
                />
              ) : (
                <Film size={40} color="var(--fr-cream)" />
              )}
            </div>

            <div style={{ display: "flex", flexWrap: "wrap", gap: "8px", marginBottom: "10px" }}>
              <Badge variant="black">{probe?.platform_label || "Video source"}</Badge>
              {probe?.duration_seconds && (
                <Badge variant="outline">{formatDuration(probe.duration_seconds)}</Badge>
              )}
              {probing && <Badge variant="pink">Checking link...</Badge>}
            </div>

            <h3 style={{ fontSize: "1.05rem", marginBottom: "6px", wordBreak: "break-word" }}>
              {probe?.title || sourceLabel}
            </h3>

            {probe?.warnings && probe.warnings.length > 0 && (
              <div style={{ display: "flex", flexDirection: "column", gap: "8px", marginTop: "12px" }}>
                {probe.warnings.map((w) => (
                  <div
                    key={w.code}
                    style={{
                      display: "flex",
                      gap: "8px",
                      alignItems: "flex-start",
                      padding: "10px",
                      border: "var(--fr-border-thin)",
                      backgroundColor: "var(--fr-pink-soft)",
                      fontSize: "0.85rem",
                      fontWeight: 600,
                    }}
                  >
                    <AlertTriangle size={16} style={{ flexShrink: 0, marginTop: "2px" }} />
                    <span>{w.message}</span>
                  </div>
                ))}
              </div>
            )}

            {probe?.is_playlist && (
              <div style={{ marginTop: "12px" }}>
                <Select
                  label="Playlist handling"
                  value={playlistMode}
                  onChange={(e) => setPlaylistMode(e.target.value as "first" | "all")}
                  options={[
                    { value: "first", label: "Clip first video only" },
                    { value: "all", label: "Process playlist videos" },
                  ]}
                />
              </div>
            )}
          </Card>

          {/* Right: Smart Defaults */}
          <div style={{ display: "flex", flexDirection: "column", gap: "16px" }}>
            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "12px" }}>
              <Select
                label="Language"
                value={language}
                onChange={(e) => setLanguage(e.target.value)}
                options={[
                  { value: "", label: "Original (Auto)" },
                  { value: "en", label: "English" },
                  { value: "es", label: "Spanish" },
                  { value: "fr", label: "French" },
                  { value: "de", label: "German" },
                  { value: "pt", label: "Portuguese" },
                  { value: "ja", label: "Japanese" },
                  { value: "ko", label: "Korean" },
                  { value: "hi", label: "Hindi" },
                ]}
              />

              <Select
                label="Clip length"
                value={clipLength}
                onChange={(e) => setClipLength(e.target.value)}
                options={[
                  { value: "auto", label: "Auto (25–50s)" },
                  { value: "<30s", label: "< 30s" },
                  { value: "30-60s", label: "30–60s" },
                  { value: "60-90s", label: "60–90s" },
                  { value: "90s+", label: "90s+" },
                ]}
              />

              <Select
                label="Aspect ratio"
                value={aspectRatio}
                onChange={(e) => setAspectRatio(e.target.value)}
                options={[
                  { value: "9:16", label: "9:16 Vertical" },
                  { value: "1:1", label: "1:1 Square" },
                  { value: "4:5", label: "4:5 Portrait" },
                  { value: "16:9", label: "16:9 Landscape" },
                ]}
              />

              <Select
                label="Clip count"
                value={clipCountChoice}
                onChange={(e) => setClipCountChoice(e.target.value)}
                options={[
                  { value: "auto", label: etaEst ? `Auto (~${etaEst.resolved_num_clips} clips)` : "Auto (scaled to length)" },
                  { value: "5", label: "5 clips" },
                  { value: "10", label: "10 clips" },
                  { value: "15", label: "15 clips" },
                  { value: "20", label: "20 clips" },
                  { value: "30", label: "30 clips (max)" },
                ]}
              />
            </div>

            <div>
              <span
                style={{
                  display: "block",
                  fontFamily: "var(--fr-font-heading)",
                  fontSize: "0.875rem",
                  fontWeight: 700,
                  marginBottom: "8px",
                }}
              >
                Caption style
              </span>
              <div style={{ display: "grid", gridTemplateColumns: "repeat(3, minmax(0, 1fr))", gap: "8px" }}>
                {CAPTION_CHOICES.map((c) => {
                  const selected = captionTemplate === c.id;
                  return (
                    <button
                      key={c.id}
                      type="button"
                      onClick={() => setCaptionTemplate(c.id)}
                      style={{
                        padding: "10px 8px",
                        border: "var(--fr-border-thin)",
                        backgroundColor: selected ? "var(--fr-pink)" : "var(--fr-cream)",
                        color: "var(--fr-black)",
                        boxShadow: selected ? "var(--fr-shadow-sm)" : "none",
                        cursor: "pointer",
                        textAlign: "center",
                      }}
                    >
                      <div style={{ fontFamily: "var(--fr-font-heading)", fontWeight: 800, fontSize: "0.8rem" }}>
                        {c.sample}
                      </div>
                      <div style={{ fontSize: "0.75rem", color: "var(--fr-ink-muted)" }}>{c.label}</div>
                    </button>
                  );
                })}
              </div>
            </div>

            <Input
              label="Topic or keywords (optional)"
              placeholder="e.g. pricing, founding story, funniest moments"
              value={keywords}
              onChange={(e) => setKeywords(e.target.value)}
            />

            <button
              type="button"
              onClick={() => setShowMore((s) => !s)}
              className="fr-brutal-btn fr-btn-ghost"
              style={{ alignSelf: "flex-start", padding: "6px 10px", minHeight: "36px" }}
            >
              {showMore ? <ChevronUp size={16} /> : <ChevronDown size={16} />}
              <span>{showMore ? "Hide more options" : "More options"}</span>
            </button>

            {showMore && (
              <Card variant="alt" padding="sm">
                <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "12px" }}>
                  <Select
                    label="Reframe layout"
                    value={reframeLayout}
                    onChange={(e) => setReframeLayout(e.target.value as "auto" | "single" | "split")}
                    options={[
                      { value: "auto", label: "Auto by speaker count" },
                      { value: "single", label: "Full / Single subject" },
                      { value: "split", label: "Split screen" },
                    ]}
                  />
                  <Select
                    label="Caption font"
                    value={fontFamily}
                    onChange={(e) => setFontFamily(e.target.value)}
                    options={[
                      { value: "THEBOLDFONT", label: "The Bold Font" },
                      { value: "TikTokSans-Bold", label: "TikTok Sans Bold" },
                      { value: "TikTokSans-Regular", label: "TikTok Sans Regular" },
                    ]}
                  />
                  <Select
                    label="Speech-to-Text"
                    value={sttProvider}
                    onChange={(e) => setSttProvider(e.target.value)}
                    options={[
                      { value: "whisper", label: "Whisper Local (Free)" },
                      { value: "vosk", label: "Vosk Local (Free)" },
                      { value: "deepgram", label: "Deepgram Nova-3" },
                    ]}
                  />
                  <Select
                    label="Transcription & render speed"
                    value={qualityMode}
                    onChange={(e) => setQualityMode(e.target.value as "fast" | "accurate")}
                    options={[
                      { value: "fast", label: "Fast (default — int8/HW)" },
                      { value: "accurate", label: "Accurate (higher detail)" },
                    ]}
                  />
                  <Select
                    label="AI Model"
                    value={llmProvider}
                    onChange={(e) => setLlmProvider(e.target.value)}
                    options={[
                      { value: "openrouter/free", label: "OpenRouter Free" },
                      { value: "gemini-3.1-flash-lite", label: "Gemini 3.1 Flash-Lite" },
                      { value: "gemini-3.1-pro", label: "Gemini 3.1 Pro" },
                    ]}
                  />
                </div>
                <div style={{ display: "flex", gap: "16px", marginTop: "12px", flexWrap: "wrap" }}>
                  <label style={{ display: "inline-flex", alignItems: "center", gap: "8px", fontSize: "0.9rem", fontWeight: 600 }}>
                    <input
                      type="checkbox"
                      checked={autoReframe}
                      onChange={(e) => setAutoReframe(e.target.checked)}
                    />
                    AI subject tracking reframe
                  </label>
                  <label style={{ display: "inline-flex", alignItems: "center", gap: "8px", fontSize: "0.9rem", fontWeight: 600 }}>
                    <input
                      type="checkbox"
                      checked={autoEmojis}
                      onChange={(e) => setAutoEmojis(e.target.checked)}
                    />
                    Auto emojis
                  </label>
                </div>
              </Card>
            )}

            <div
              style={{
                display: "flex",
                alignItems: "center",
                justifyContent: "space-between",
                gap: "12px",
                paddingTop: "8px",
                borderTop: "var(--fr-border-thin)",
                flexWrap: "wrap",
              }}
            >
              <span style={{ display: "inline-flex", alignItems: "center", gap: "6px", fontSize: "0.9rem", color: "var(--fr-ink-muted)" }}>
                <Clock size={16} />{" "}
                {etaEst
                  ? `Est. ${etaEst.low_seconds < 60 ? `${etaEst.low_seconds}-${etaEst.high_seconds}s` : `${Math.max(1, Math.round(etaEst.low_seconds / 60))}-${Math.max(1, Math.round(etaEst.high_seconds / 60))} min`} (first draft ~${etaEst.first_clip_seconds}s)`
                  : `Est. ~${estMinutes} min`}
              </span>
              <Button type="submit" variant="primary" size="lg" disabled={submitting}>
                <Sparkles size={18} />
                <span>{submitting ? "Starting..." : "Generate clips"}</span>
              </Button>
            </div>
          </div>
        </div>
      </form>
    </Modal>
  );
}
