import { useEffect, useState } from "react";
import { Sparkles, Upload } from "lucide-react";
import { toast } from "sonner";
import { api, API_BASE } from "@/lib/api";
import { Badge, Button, Card, Input, Modal } from "@/ui";

export interface TemplateDef {
  id: string;
  name: string;
  category: string;
  description: string;
  font_family: string;
  font_size: number;
  primary_hex: string;
  highlight_hex: string;
  stroke_hex: string;
  caption_animation: string;
  color_grade: string;
  zoom_punch: boolean;
  progress_bar: boolean;
  hook_card: boolean;
  preview_mp4_url?: string;
  preview_jpg_url?: string;
}

interface TemplateGalleryModalProps {
  open: boolean;
  onClose: () => void;
  selectedId: string;
  onSelect: (template: TemplateDef) => void;
}

export function TemplateGalleryModal({ open, onClose, selectedId, onSelect }: TemplateGalleryModalProps) {
  const [templates, setTemplates] = useState<TemplateDef[]>([]);
  const [category, setCategory] = useState<string>("All");
  const [labMode, setLabMode] = useState(false);
  const [labName, setLabName] = useState("My Reference Style");
  const [labFile, setLabFile] = useState<File | null>(null);
  const [extracting, setExtracting] = useState(false);
  const [draftJson, setDraftJson] = useState<string>("");

  useEffect(() => {
    if (!open) return;
    api
      .listTemplates()
      .then((res) => setTemplates(res.templates || []))
      .catch(() => toast.error("Could not load templates"));
  }, [open]);

  const categories = ["All", ...Array.from(new Set(templates.map((t) => t.category)))];
  const visible = category === "All" ? templates : templates.filter((t) => t.category === category);

  const handleExtractLab = async () => {
    if (!labFile) {
      toast.error("Choose a short reference MP4/MOV file first");
      return;
    }
    setExtracting(true);
    try {
      const res = await api.extractTemplateLab(labFile, labName);
      const tpl = res.template as TemplateDef;
      setDraftJson(JSON.stringify(tpl, null, 2));
      setTemplates((prev) => [{ ...tpl, preview_mp4_url: res.preview_mp4_url, preview_jpg_url: res.preview_jpg_url }, ...prev]);
      toast.success("Extracted editable style template");
    } catch (err) {
      toast.error(err instanceof Error ? err.message : "Extraction failed");
    } finally {
      setExtracting(false);
    }
  };

  return (
    <Modal open={open} onClose={onClose} title={labMode ? "Template Lab" : `Template Gallery (${templates.length})`}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: "10px", marginBottom: "14px", flexWrap: "wrap" }}>
        <div style={{ display: "flex", gap: "8px" }}>
          <Button variant={!labMode ? "primary" : "secondary"} size="sm" onClick={() => setLabMode(false)}>
            All Templates ({templates.length})
          </Button>
          <Button variant={labMode ? "primary" : "secondary"} size="sm" onClick={() => setLabMode(true)}>
            <Sparkles size={14} /> Template Lab
          </Button>
        </div>
      </div>

      {!labMode ? (
        <>
          <div style={{ display: "flex", gap: "6px", flexWrap: "wrap", marginBottom: "14px" }}>
            {categories.map((cat) => (
              <button
                key={cat}
                type="button"
                onClick={() => setCategory(cat)}
                className={`fr-brutal-btn ${category === cat ? "fr-btn-primary" : "fr-btn-secondary"}`}
                style={{ padding: "4px 10px", fontSize: "0.75rem", minHeight: "30px" }}
              >
                {cat}
              </button>
            ))}
          </div>

          <div
            style={{
              display: "grid",
              gridTemplateColumns: "repeat(auto-fill, minmax(175px, 1fr))",
              gap: "12px",
              maxHeight: "60vh",
              overflowY: "auto",
              paddingRight: "4px",
            }}
          >
            {visible.map((t) => {
              const active = t.id === selectedId;
              return (
                <Card
                  key={t.id}
                  padding="sm"
                  style={{
                    cursor: "pointer",
                    borderColor: active ? "var(--fr-pink)" : "var(--fr-black)",
                    boxShadow: active ? "0 0 0 2px var(--fr-pink)" : undefined,
                  }}
                  onClick={() => {
                    onSelect(t);
                    onClose();
                  }}
                >
                  <div
                    style={{
                      position: "relative",
                      aspectRatio: "9/16",
                      backgroundColor: "#14161C",
                      border: "var(--fr-border-thin)",
                      overflow: "hidden",
                      marginBottom: "8px",
                    }}
                  >
                    <video
                      src={t.preview_mp4_url ? `${API_BASE}${t.preview_mp4_url}` : undefined}
                      poster={t.preview_jpg_url ? `${API_BASE}${t.preview_jpg_url}` : undefined}
                      muted
                      loop
                      playsInline
                      preload="none"
                      onMouseEnter={(e) => {
                        e.currentTarget.play().catch(() => {});
                      }}
                      onMouseLeave={(e) => {
                        e.currentTarget.pause();
                      }}
                      style={{ width: "100%", height: "100%", objectFit: "cover" }}
                    />
                    <div
                      style={{
                        position: "absolute",
                        bottom: "10px",
                        left: "8px",
                        right: "8px",
                        textAlign: "center",
                        fontWeight: 800,
                        fontSize: "0.85rem",
                        color: t.primary_hex,
                        textShadow: `0 2px 0 ${t.stroke_hex}`,
                        pointerEvents: "none",
                      }}
                    >
                      THIS IS{" "}
                      <span style={{ color: t.highlight_hex }}>FRAMELY</span>
                    </div>
                  </div>
                  <div style={{ fontWeight: 700, fontSize: "0.85rem", marginBottom: "4px" }}>{t.name}</div>
                  <div style={{ display: "flex", gap: "4px", flexWrap: "wrap" }}>
                    <Badge variant="outline">{t.caption_animation}</Badge>
                    <Badge variant="black">{t.color_grade}</Badge>
                  </div>
                </Card>
              );
            })}
          </div>
        </>
      ) : (
        <div style={{ display: "flex", flexDirection: "column", gap: "12px" }}>
          <p style={{ fontSize: "0.85rem", color: "var(--fr-ink-muted)" }}>
            Upload a short clip you own or have rights to use as style inspiration. Framely extracts only typography,
            pacing, color grade, and motion style parameters — never source frames, logos, or watermarks.
          </p>
          <Input
            label="Style name"
            value={labName}
            onChange={(e) => setLabName(e.target.value)}
            placeholder="e.g. Fast Creator Pink"
          />
          <label className="fr-brutal-btn fr-btn-secondary" style={{ cursor: "pointer", alignSelf: "flex-start" }}>
            <Upload size={16} />
            <span>{labFile ? labFile.name : "Choose reference MP4 / MOV"}</span>
            <input
              type="file"
              accept="video/mp4,video/quicktime,video/webm"
              style={{ display: "none" }}
              onChange={(e) => setLabFile(e.target.files?.[0] || null)}
            />
          </label>
          <Button variant="primary" disabled={extracting} onClick={handleExtractLab}>
            {extracting ? "Extracting..." : "Extract editable template"}
          </Button>
          {draftJson && (
            <div style={{ display: "flex", flexDirection: "column", gap: "8px" }}>
              <label style={{ fontSize: "0.75rem", fontWeight: 700, textTransform: "uppercase" }}>
                Editable Template JSON
              </label>
              <textarea
                value={draftJson}
                onChange={(e) => setDraftJson(e.target.value)}
                rows={8}
                style={{
                  fontFamily: "var(--fr-font-mono)",
                  fontSize: "0.75rem",
                  padding: "10px",
                  border: "var(--fr-border)",
                  backgroundColor: "var(--fr-black)",
                  color: "var(--fr-cream)",
                }}
              />
              <Button
                variant="secondary"
                size="sm"
                onClick={async () => {
                  try {
                    const parsed = JSON.parse(draftJson) as TemplateDef;
                    await api.saveTemplate(parsed);
                    toast.success("Saved custom template");
                    onSelect(parsed);
                    onClose();
                  } catch {
                    toast.error("Invalid JSON or save failed");
                  }
                }}
              >
                Save & Select Template
              </Button>
            </div>
          )}
        </div>
      )}
    </Modal>
  );
}
