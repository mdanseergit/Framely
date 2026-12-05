import { useEffect, useState } from "react";
import { Link, useNavigate, useParams } from "react-router-dom";
import { ArrowLeft, Download, Save, Send, Sliders } from "lucide-react";
import { toast } from "sonner";
import { api } from "@/lib/api";
import { TemplateGalleryModal, type TemplateDef } from "@/components/TemplateGalleryModal";
import { Badge, Button, Card, Drawer, Input, ScoreBadge, Select, Skeleton, Tabs } from "@/ui";
import type { ClipItem } from "./Task";

type EditorTab = "captions" | "layout" | "hook" | "broll" | "audio" | "translate";

const LAYOUT_TILES = [
  { id: "full", label: "Full", desc: "Active speaker fills 9:16" },
  { id: "fit", label: "Fit", desc: "Full frame + blurred pad" },
  { id: "split", label: "Split", desc: "Two stacked speakers" },
  { id: "trio", label: "Trio", desc: "Three-way panel" },
  { id: "grid", label: "Grid", desc: "Four-speaker quad" },
  { id: "pip", label: "PiP", desc: "Screen share + face corner" },
];

const CAPTION_PRESETS = [
  { id: "default", label: "Classic Pop" },
  { id: "bold", label: "Hormozi" },
  { id: "tiktok", label: "TikTok" },
  { id: "podcast", label: "Podcast" },
  { id: "minimal", label: "Minimal" },
  { id: "clean", label: "Boxed" },
];

export default function ClipEditor() {
  const { id, clipId } = useParams<{ id: string; clipId: string }>();
  const navigate = useNavigate();

  const [clips, setClips] = useState<ClipItem[]>([]);
  const [loading, setLoading] = useState(true);
  const [tab, setTab] = useState<EditorTab>("captions");
  const [mobileSheetOpen, setMobileSheetOpen] = useState(false);

  const [trimStart, setTrimStart] = useState(0);
  const [trimEnd, setTrimEnd] = useState(0);
  const [captionStyle, setCaptionStyle] = useState("default");
  const [layout, setLayout] = useState("full");
  const [hookText, setHookText] = useState("");
  const [brollPrompt, setBrollPrompt] = useState("");
  const [denoiseAudio, setDenoiseAudio] = useState(true);
  const [translateLang, setTranslateLang] = useState("");
  const [saving, setSaving] = useState(false);
  const [intensity, setIntensity] = useState<"clean" | "balanced" | "hyped">("balanced");
  const [galleryOpen, setGalleryOpen] = useState(false);
  const [exactFrameUrl, setExactFrameUrl] = useState<string | null>(null);
  const [renderingFrame, setRenderingFrame] = useState(false);
  const [outroType, setOutroType] = useState<"natural" | "end_card" | "loop" | "part2">("natural");
  const [savingStory, setSavingStory] = useState(false);

  useEffect(() => {
    if (!id) return;
    api
      .getTask(id)
      .then((t) => {
        const list: ClipItem[] = t.clips || [];
        setClips(list);
        const cur = list.find((c) => c.id === clipId) || list[0];
        if (cur) setHookText(cur.hook_title || "");
      })
      .catch(() => {})
      .finally(() => setLoading(false));
  }, [id, clipId]);

  const activeClip = clips.find((c) => c.id === clipId) || clips[0];

  const handleSave = async () => {
    if (!id || !activeClip) return;
    setSaving(true);
    try {
      if (trimStart > 0 || trimEnd > 0) {
        await api.trimClip(id, activeClip.id, trimStart, trimEnd);
      }
      await api.bulkEditTask(id, {
        template_id: captionStyle,
        intensity,
        clip_ids: [activeClip.id],
      });
      if (translateLang) {
        await api.translateCaptions(id, activeClip.id, translateLang).catch(() => {});
      }
      setExactFrameUrl(null);
      toast.success("Clip re-rendered with updated template");
    } catch (err) {
      toast.error(err instanceof Error ? err.message : "Could not save edits");
    } finally {
      setSaving(false);
    }
  };

  if (loading) {
    return (
      <main className="fr-container" style={{ paddingTop: "32px" }}>
        <Skeleton height="540px" />
      </main>
    );
  }

  if (!activeClip || !id) {
    return (
      <main className="fr-container" style={{ paddingTop: "48px" }}>
        <Card>
          <p>Clip not found.</p>
          <div style={{ marginTop: "12px" }}>
            <Link to={`/task/${id || ""}`}><Button variant="primary">Back to project</Button></Link>
          </div>
        </Card>
      </main>
    );
  }

  const rightPanelContent = (
    <div style={{ display: "flex", flexDirection: "column", gap: "16px" }}>
      <Tabs
        ariaLabel="Editor panels"
        activeId={tab}
        onChange={(t) => setTab(t as EditorTab)}
        items={[
          { id: "captions", label: "Captions" },
          { id: "layout", label: "Layout" },
          { id: "hook", label: "Hook" },
          { id: "broll", label: "B-roll" },
          { id: "audio", label: "Audio" },
          { id: "translate", label: "Translate" },
        ]}
      />

      {tab === "captions" && (
        <div style={{ display: "flex", flexDirection: "column", gap: "12px" }}>
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: "8px" }}>
            <span style={{ fontSize: "0.85rem", fontWeight: 700 }}>Template: {captionStyle}</span>
            <Button variant="secondary" size="sm" onClick={() => setGalleryOpen(true)}>
              Browse 30+ / Lab
            </Button>
          </div>
          <div style={{ display: "flex", gap: "6px" }}>
            {(["clean", "balanced", "hyped"] as const).map((lvl) => (
              <button
                key={lvl}
                type="button"
                onClick={() => setIntensity(lvl)}
                className={`fr-brutal-btn ${intensity === lvl ? "fr-btn-primary" : "fr-btn-secondary"}`}
                style={{ flex: 1, padding: "6px", fontSize: "0.75rem", minHeight: "32px" }}
              >
                {lvl.toUpperCase()}
              </button>
            ))}
          </div>
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "10px" }}>
            {CAPTION_PRESETS.map((p) => {
              const active = captionStyle === p.id;
              return (
                <button
                  key={p.id}
                  type="button"
                  onClick={() => setCaptionStyle(p.id)}
                  style={{
                    padding: "12px 10px",
                    border: "var(--fr-border-thin)",
                    backgroundColor: active ? "var(--fr-pink)" : "var(--fr-cream)",
                    color: "var(--fr-black)",
                    boxShadow: active ? "var(--fr-shadow-sm)" : "none",
                    fontFamily: "var(--fr-font-heading)",
                    fontWeight: 700,
                    cursor: "pointer",
                  }}
                >
                  {p.label}
                </button>
              );
            })}
          </div>
        </div>
      )}

      {tab === "layout" && (
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "10px" }}>
          {LAYOUT_TILES.map((tile) => {
            const active = layout === tile.id;
            return (
              <button
                key={tile.id}
                type="button"
                onClick={() => setLayout(tile.id)}
                style={{
                  padding: "14px 12px",
                  border: "var(--fr-border-thin)",
                  backgroundColor: active ? "var(--fr-pink)" : "var(--fr-cream)",
                  color: "var(--fr-black)",
                  boxShadow: active ? "var(--fr-shadow-sm)" : "none",
                  textAlign: "left",
                  cursor: "pointer",
                }}
              >
                <div style={{ fontFamily: "var(--fr-font-heading)", fontWeight: 800 }}>{tile.label}</div>
                <div style={{ fontSize: "0.8rem", color: "var(--fr-ink-muted)", marginTop: "4px" }}>{tile.desc}</div>
              </button>
            );
          })}
        </div>
      )}

      {tab === "hook" && (() => {
        let hookAlts: string[] = [];
        try {
          const parsed = activeClip.blueprint_json ? JSON.parse(activeClip.blueprint_json) : null;
          hookAlts = parsed?.hook?.alternatives || [];
        } catch { /* ignore invalid blueprint JSON */ }
        return (
          <div style={{ display: "flex", flexDirection: "column", gap: "12px" }}>
            <Input
              label="Change hook (1–3s cold open / hook card)"
              value={hookText}
              onChange={(e) => setHookText(e.target.value)}
              placeholder="Why nobody tells you this..."
            />
            {hookAlts.length > 0 && (
              <div style={{ display: "flex", flexDirection: "column", gap: "6px" }}>
                <span style={{ fontSize: "0.75rem", fontWeight: 700, textTransform: "uppercase" }}>3 AI / Story Hook Alternatives</span>
                {hookAlts.map((alt, i) => (
                  <button
                    key={i}
                    type="button"
                    onClick={() => setHookText(alt)}
                    style={{
                      textAlign: "left",
                      padding: "8px 10px",
                      border: "var(--fr-border-thin)",
                      backgroundColor: hookText === alt ? "var(--fr-pink)" : "var(--fr-cream-2)",
                      fontSize: "0.85rem",
                      fontWeight: 600,
                      cursor: "pointer",
                    }}
                  >
                    {alt}
                  </button>
                ))}
              </div>
            )}
            <div style={{ display: "flex", flexDirection: "column", gap: "6px", marginTop: "6px" }}>
              <span style={{ fontSize: "0.75rem", fontWeight: 700, textTransform: "uppercase" }}>Change ending (last 2–4s)</span>
              <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "8px" }}>
                {(["natural", "end_card", "loop", "part2"] as const).map((ot) => (
                  <button
                    key={ot}
                    type="button"
                    onClick={() => setOutroType(ot)}
                    className={`fr-brutal-btn ${outroType === ot ? "fr-btn-primary" : "fr-btn-secondary"}`}
                    style={{ padding: "8px", fontSize: "0.75rem", minHeight: "34px" }}
                  >
                    {ot.replace("_", " ").toUpperCase()}
                  </button>
                ))}
              </div>
            </div>
            <Button
              variant="primary"
              size="sm"
              disabled={savingStory}
              onClick={async () => {
                setSavingStory(true);
                try {
                  await api.storyEditClip(id, activeClip.id, {
                    hook_text: hookText,
                    outro_type: outroType,
                  });
                  toast.success("Updated hook & ending cleanly");
                } catch (err) {
                  toast.error(err instanceof Error ? err.message : "Could not update story hook/ending");
                } finally {
                  setSavingStory(false);
                }
              }}
            >
              {savingStory ? "Applying..." : "Apply hook & ending"}
            </Button>
          </div>
        );
      })()}

      {tab === "broll" && (
        <div style={{ display: "flex", flexDirection: "column", gap: "12px" }}>
          <Input
            label="Search stock B-roll (Pexels / Pixabay)"
            value={brollPrompt}
            onChange={(e) => setBrollPrompt(e.target.value)}
            placeholder="e.g. startup office, coding laptop"
          />
          <p style={{ fontSize: "0.875rem", color: "var(--fr-ink-muted)" }}>
            Stock B-roll inserts cleanly over the selected timestamp range when rendered.
          </p>
        </div>
      )}

      {tab === "audio" && (
        <div style={{ display: "flex", flexDirection: "column", gap: "12px" }}>
          <label style={{ display: "flex", alignItems: "center", gap: "10px", fontWeight: 600 }}>
            <input
              type="checkbox"
              checked={denoiseAudio}
              onChange={(e) => setDenoiseAudio(e.target.checked)}
            />
            Speech Enhancer (denoise + loudness normalize)
          </label>
        </div>
      )}

      {tab === "translate" && (
        <div style={{ display: "flex", flexDirection: "column", gap: "12px" }}>
          <Select
            label="Translate captions"
            value={translateLang}
            onChange={(e) => setTranslateLang(e.target.value)}
            options={[
              { value: "", label: "Keep original language" },
              { value: "es", label: "Spanish" },
              { value: "fr", label: "French" },
              { value: "de", label: "German" },
              { value: "pt", label: "Portuguese" },
              { value: "ja", label: "Japanese" },
              { value: "ko", label: "Korean" },
              { value: "zh", label: "Chinese" },
              { value: "hi", label: "Hindi" },
            ]}
          />
        </div>
      )}
    </div>
  );

  return (
    <main className="fr-container" style={{ paddingTop: "24px", paddingBottom: "48px" }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: "12px", marginBottom: "20px", flexWrap: "wrap" }}>
        <div style={{ display: "flex", alignItems: "center", gap: "12px" }}>
          <Link to={`/task/${id}`}>
            <Button variant="secondary" size="sm"><ArrowLeft size={16} /> Back to clips</Button>
          </Link>
          <h1 style={{ fontSize: "1.4rem" }}>{activeClip.hook_title || `Clip ${activeClip.clip_order + 1}`}</h1>
          <ScoreBadge score={activeClip.virality_score} />
        </div>

        <Button
          variant="secondary"
          size="sm"
          className="fr-editor-drawer-btn"
          onClick={() => setMobileSheetOpen(true)}
        >
          <Sliders size={16} /> Edit tools
        </Button>
      </div>

      {/* Three-zone layout */}
      <div
        style={{
          display: "grid",
          gridTemplateColumns: "repeat(12, minmax(0, 1fr))",
          gap: "24px",
          alignItems: "start",
        }}
      >
        {/* Left: Ranked clip list */}
        <Card padding="sm" className="col-span-12 lg:col-span-3" style={{ maxHeight: "70vh", overflowY: "auto" }}>
          <span className="fr-eyebrow">Ranked clips</span>
          <div style={{ display: "flex", flexDirection: "column", gap: "8px", marginTop: "12px" }}>
            {clips.map((c) => {
              const selected = c.id === activeClip.id;
              return (
                <button
                  key={c.id}
                  type="button"
                  onClick={() => navigate(`/task/${id}/edit/${c.id}`)}
                  style={{
                    padding: "10px",
                    border: "var(--fr-border-thin)",
                    backgroundColor: selected ? "var(--fr-pink)" : "var(--fr-cream-2)",
                    color: "var(--fr-black)",
                    textAlign: "left",
                    cursor: "pointer",
                  }}
                >
                  <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: "6px" }}>
                    <strong style={{ fontSize: "0.875rem" }}>#{c.clip_order + 1}</strong>
                    <Badge variant={selected ? "black" : "outline"}>{Math.round(c.virality_score)}</Badge>
                  </div>
                  <div style={{ fontSize: "0.85rem", fontWeight: 600, marginTop: "4px" }}>
                    {c.hook_title || c.filename}
                  </div>
                </button>
              );
            })}
          </div>
        </Card>

        {/* Center: Player + live caption preview + trim timeline */}
        <Card padding="md" className="col-span-12 lg:col-span-5">
          <div
            style={{
              position: "relative",
              backgroundColor: "var(--fr-black)",
              border: "var(--fr-border)",
              aspectRatio: "9/16",
              maxHeight: "460px",
              margin: "0 auto",
              overflow: "hidden",
            }}
          >
            {exactFrameUrl ? (
              <div style={{ position: "relative", width: "100%", height: "100%" }}>
                <img src={exactFrameUrl} alt="Exact FFmpeg preview" style={{ width: "100%", height: "100%", objectFit: "contain" }} />
                <button
                  type="button"
                  onClick={() => setExactFrameUrl(null)}
                  className="fr-brutal-btn fr-btn-secondary"
                  style={{ position: "absolute", bottom: "10px", right: "10px", padding: "4px 8px", fontSize: "0.75rem", minHeight: "28px" }}
                >
                  Back to video
                </button>
              </div>
            ) : (
              <video
                key={activeClip.id}
                src={api.clipFileUrl(id, activeClip.id)}
                controls
                style={{ width: "100%", height: "100%", objectFit: "contain", display: "block" }}
              />
            )}
            {hookText && (
              <div
                style={{
                  position: "absolute",
                  top: "14px",
                  left: "12px",
                  right: "12px",
                  textAlign: "center",
                  pointerEvents: "none",
                }}
              >
                <span
                  style={{
                    display: "inline-block",
                    backgroundColor: "var(--fr-pink)",
                    color: "var(--fr-black)",
                    border: "var(--fr-border-thin)",
                    padding: "4px 10px",
                    fontFamily: "var(--fr-font-heading)",
                    fontWeight: 800,
                    fontSize: "0.85rem",
                  }}
                >
                  {hookText}
                </span>
              </div>
            )}
          </div>

          {/* Trim timeline + exact FFmpeg frame check */}
          <div style={{ marginTop: "12px", display: "flex", gap: "8px", alignItems: "center", flexWrap: "wrap" }}>
            <Button
              variant="secondary"
              size="sm"
              disabled={renderingFrame}
              onClick={async () => {
                setRenderingFrame(true);
                try {
                  const res = await api.previewClipFrame(id, activeClip.id, {
                    at_offset_sec: 1.5,
                    template_id: captionStyle,
                    intensity,
                  });
                  setExactFrameUrl(res.data_url);
                } catch (err) {
                  toast.error(err instanceof Error ? err.message : "Preview render failed");
                } finally {
                  setRenderingFrame(false);
                }
              }}
            >
              {renderingFrame ? "Rendering..." : "Render exact preview frame"}
            </Button>
          </div>
          <div style={{ marginTop: "12px", display: "grid", gridTemplateColumns: "1fr 1fr", gap: "12px" }}>
            <Input
              label="Trim start (sec)"
              type="number"
              min={0}
              step={0.5}
              value={trimStart}
              onChange={(e) => setTrimStart(Math.max(0, Number(e.target.value)))}
            />
            <Input
              label="Trim end (sec)"
              type="number"
              min={0}
              step={0.5}
              value={trimEnd}
              onChange={(e) => setTrimEnd(Math.max(0, Number(e.target.value)))}
            />
          </div>
        </Card>

        {/* Right: Single open tab panel (desktop) */}
        <Card padding="md" className="fr-editor-desktop-panel lg:col-span-4">
          {rightPanelContent}
        </Card>
      </div>

      {/* Bottom bar: Save, Download, Publish */}
      <Card
        padding="sm"
        style={{
          marginTop: "24px",
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          flexWrap: "wrap",
          gap: "12px",
        }}
      >
        <span style={{ fontSize: "0.9rem", color: "var(--fr-ink-muted)" }}>
          Layout: <strong>{layout}</strong> · Captions: <strong>{captionStyle}</strong>
        </span>
        <div style={{ display: "flex", gap: "10px", flexWrap: "wrap" }}>
          <Button variant="secondary" onClick={handleSave} disabled={saving}>
            <Save size={16} /> {saving ? "Saving..." : "Save"}
          </Button>
          <a href={api.clipFileUrl(id, activeClip.id)} download={activeClip.filename}>
            <Button variant="primary">
              <Download size={16} /> Download
            </Button>
          </a>
          <Button
            variant="secondary"
            onClick={async () => {
              try {
                await api.publishVideo(id, { clip_id: activeClip.id, platforms: ["youtube"] });
                toast.success("Submitted clip to Publish queue");
              } catch (err) {
                toast.error(err instanceof Error ? err.message : "Publish failed");
              }
            }}
          >
            <Send size={16} /> Publish
          </Button>
        </div>
      </Card>

      <Drawer open={mobileSheetOpen} onClose={() => setMobileSheetOpen(false)} title="Clip controls">
        {rightPanelContent}
      </Drawer>

      <TemplateGalleryModal
        open={galleryOpen}
        onClose={() => setGalleryOpen(false)}
        selectedId={captionStyle}
        onSelect={(tpl: TemplateDef) => setCaptionStyle(tpl.id)}
      />
    </main>
  );
}
