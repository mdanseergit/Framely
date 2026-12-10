import { useCallback, useEffect, useRef, useState } from "react";
import { AlertCircle, Film, Image as ImageIcon, Music, Subtitles, Trash2, Type, Upload, X } from "lucide-react";
import { toast } from "sonner";
import { api, type MediaAssetRecord } from "@/lib/api";
import { Badge, Button, Card, EmptyState, Modal, ProgressBar } from "@/ui";

interface MediaBinProps {
  projectId: string;
  onInsertAsset?: (asset: MediaAssetRecord) => void;
}

function formatDurationMs(ms?: number | null): string {
  if (!ms || ms <= 0) return "--:--";
  const s = Math.round(ms / 1000);
  const m = Math.floor(s / 60);
  const rem = s % 60;
  return `${m}:${rem.toString().padStart(2, "0")}`;
}

function formatBytes(b: number): string {
  if (b < 1024 * 1024) return `${Math.max(1, Math.round(b / 1024))} KB`;
  if (b < 1024 * 1024 * 1024) return `${(b / (1024 * 1024)).toFixed(1)} MB`;
  return `${(b / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

function KindIcon({ kind }: { kind: MediaAssetRecord["kind"] }) {
  if (kind === "video") return <Film size={18} />;
  if (kind === "audio") return <Music size={18} />;
  if (kind === "image") return <ImageIcon size={18} />;
  if (kind === "font") return <Type size={18} />;
  return <Subtitles size={18} />;
}

export function MediaBin({ projectId, onInsertAsset }: MediaBinProps) {
  const [assets, setAssets] = useState<MediaAssetRecord[]>([]);
  const [loading, setLoading] = useState(true);
  const [dragActive, setDragActive] = useState(false);
  const [rightsAccepted, setRightsAccepted] = useState<boolean>(
    () => localStorage.getItem("framely_rights_accepted") === "1"
  );
  const [rightsModalOpen, setRightsModalOpen] = useState(false);
  const [pendingFiles, setPendingFiles] = useState<File[]>([]);
  const [uploadState, setUploadState] = useState<{
    filename: string;
    pct: number;
    eta: number | null;
  } | null>(null);
  const abortRef = useRef<AbortController | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  const loadAssets = useCallback(async () => {
    try {
      const res = await api.listProjectAssets(projectId);
      setAssets(res.assets || []);
    } catch {
      /* backend offline during static inspection */
    } finally {
      setLoading(false);
    }
  }, [projectId]);

  useEffect(() => {
    let active = true;
    api
      .listProjectAssets(projectId)
      .then((res) => {
        if (active) setAssets(res.assets || []);
      })
      .catch(() => {})
      .finally(() => {
        if (active) setLoading(false);
      });
    api
      .getFeatureSettings()
      .then((s) => {
        if (active && s.rights_notice_accepted) {
          localStorage.setItem("framely_rights_accepted", "1");
          setRightsAccepted(true);
        }
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [projectId]);

  useEffect(() => {
    const normalizing = assets.some((a) => a.status === "normalizing");
    if (!normalizing) return;
    const t = setInterval(loadAssets, 2500);
    return () => clearInterval(t);
  }, [assets, loadAssets]);

  const uploadBatch = async (files: File[], confirmedRights: boolean) => {
    for (const file of files) {
      const ctrl = new AbortController();
      abortRef.current = ctrl;
      setUploadState({ filename: file.name, pct: 0, eta: null });
      try {
        await api.uploadProjectAsset(projectId, file, {
          rightsConfirmed: confirmedRights,
          signal: ctrl.signal,
          onProgress: (pct, eta) =>
            setUploadState({ filename: file.name, pct, eta: eta ?? null }),
        });
        toast.success(`Added ${file.name} to Media Bin`);
      } catch (err) {
        if (err instanceof DOMException && err.name === "AbortError") {
          toast.info(`Cancelled ${file.name}`);
          break;
        }
        toast.error(err instanceof Error ? err.message : `Could not add ${file.name}`);
      } finally {
        abortRef.current = null;
        setUploadState(null);
      }
    }
    loadAssets();
  };

  const handleFilesSelected = (list: FileList | null) => {
    if (!list || list.length === 0) return;
    const files = Array.from(list);
    if (!rightsAccepted) {
      setPendingFiles(files);
      setRightsModalOpen(true);
      return;
    }
    uploadBatch(files, true);
  };

  const acceptRightsAndUpload = async () => {
    localStorage.setItem("framely_rights_accepted", "1");
    setRightsAccepted(true);
    setRightsModalOpen(false);
    api.updateFeatureSettings({ rights_notice_accepted: true }).catch(() => {});
    const queue = pendingFiles;
    setPendingFiles([]);
    await uploadBatch(queue, true);
  };

  const handleDelete = async (asset: MediaAssetRecord) => {
    const ok = await api.deleteProjectAsset(projectId, asset.id);
    if (ok) {
      setAssets((prev) => prev.filter((a) => a.id !== asset.id));
      toast.success(`Removed ${asset.display_name}`);
    } else {
      toast.error("Could not remove asset");
    }
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: "18px" }}>
      <div
        onDragOver={(e) => {
          e.preventDefault();
          setDragActive(true);
        }}
        onDragLeave={() => setDragActive(false)}
        onDrop={(e) => {
          e.preventDefault();
          setDragActive(false);
          handleFilesSelected(e.dataTransfer.files);
        }}
        style={{
          border: "3px dashed var(--fr-black)",
          backgroundColor: dragActive ? "var(--fr-pink-soft)" : "var(--fr-cream)",
          padding: "20px",
          display: "flex",
          flexWrap: "wrap",
          alignItems: "center",
          justifyContent: "space-between",
          gap: "12px",
        }}
      >
        <input
          ref={inputRef}
          type="file"
          multiple
          accept="video/*,audio/*,image/*,.mov,.mkv,.webm,.avi,.ttf,.otf,.woff2,.srt,.vtt,.ass"
          hidden
          onChange={(e) => {
            handleFilesSelected(e.target.files);
            e.target.value = "";
          }}
        />
        <div>
          <div style={{ fontFamily: "var(--fr-font-heading)", fontWeight: 700, fontSize: "1.05rem" }}>
            Project Media Bin
          </div>
          <p style={{ fontSize: "0.88rem", color: "var(--fr-ink-muted)", marginTop: "2px" }}>
            Drop videos, audio, PNG/JPG/WebP/GIF images, fonts (.ttf/.otf/.woff2), or .srt/.vtt/.ass files.
          </p>
        </div>
        <Button variant="secondary" size="sm" onClick={() => inputRef.current?.click()}>
          <Upload size={16} />
          <span>Add media</span>
        </Button>
      </div>

      {uploadState && (
        <Card padding="sm" style={{ backgroundColor: "var(--fr-cream-2)" }}>
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: "12px", marginBottom: "8px" }}>
            <span style={{ fontWeight: 700, fontSize: "0.9rem" }}>
              Uploading {uploadState.filename}
              {uploadState.eta !== null ? ` (~${Math.ceil(uploadState.eta)}s left)` : ""}
            </span>
            <Button variant="ghost" size="sm" onClick={() => abortRef.current?.abort()}>
              <X size={14} /> Cancel
            </Button>
          </div>
          <ProgressBar percent={uploadState.pct} label={uploadState.filename} />
        </Card>
      )}

      {loading ? (
        <p style={{ color: "var(--fr-ink-muted)" }}>Loading media bin...</p>
      ) : assets.length === 0 ? (
        <EmptyState
          title="Media bin is empty"
          description="Upload footage, music tracks, overlays, fonts, or subtitle files to use across this project."
        />
      ) : (
        <div
          style={{
            display: "grid",
            gridTemplateColumns: "repeat(auto-fill, minmax(260px, 1fr))",
            gap: "16px",
          }}
        >
          {assets.map((asset) => (
            <Card key={asset.id} padding="sm" style={{ display: "flex", flexDirection: "column", gap: "10px" }}>
              <div
                style={{
                  height: "110px",
                  backgroundColor: "var(--fr-black)",
                  color: "var(--fr-cream)",
                  border: "2px solid var(--fr-black)",
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "center",
                  overflow: "hidden",
                  position: "relative",
                }}
              >
                {asset.kind === "image" && asset.status === "ready" ? (
                  <img
                    src={api.assetFileUrl(asset.id)}
                    alt={asset.display_name}
                    style={{ width: "100%", height: "100%", objectFit: "contain" }}
                  />
                ) : asset.kind === "video" && asset.filmstrip_path && asset.status === "ready" ? (
                  <img
                    src={api.assetFilmstripUrl(asset.id)}
                    alt={asset.display_name}
                    style={{ width: "100%", height: "100%", objectFit: "cover" }}
                  />
                ) : (
                  <div style={{ display: "flex", flexDirection: "column", alignItems: "center", gap: "6px" }}>
                    <KindIcon kind={asset.kind} />
                    <span style={{ fontSize: "0.75rem", textTransform: "uppercase", fontWeight: 700 }}>
                      {asset.ext}
                    </span>
                  </div>
                )}
                <div style={{ position: "absolute", top: "6px", left: "6px", display: "flex", gap: "4px" }}>
                  <Badge variant={asset.status === "ready" ? "pink" : asset.status === "failed" ? "black" : "neutral"}>
                    {asset.kind.toUpperCase()}
                  </Badge>
                </div>
              </div>

              <div style={{ minWidth: 0 }}>
                <div
                  title={asset.display_name}
                  style={{
                    fontFamily: "var(--fr-font-heading)",
                    fontWeight: 700,
                    fontSize: "0.95rem",
                    whiteSpace: "nowrap",
                    overflow: "hidden",
                    textOverflow: "ellipsis",
                  }}
                >
                  {asset.display_name}
                </div>
                <div style={{ fontSize: "0.8rem", color: "var(--fr-ink-muted)", marginTop: "4px", display: "flex", flexWrap: "wrap", gap: "8px" }}>
                  {asset.duration_ms ? <span>{formatDurationMs(asset.duration_ms)}</span> : null}
                  <span>{formatBytes(asset.bytes)}</span>
                  <span>used in {asset.used_in_count} {asset.used_in_count === 1 ? "clip" : "clips"}</span>
                </div>
                {asset.is_vfr === 1 || asset.is_hdr === 1 || asset.rotation !== 0 ? (
                  <div style={{ fontSize: "0.75rem", color: "var(--fr-ink-muted)", marginTop: "4px" }}>
                    {[
                      asset.is_vfr === 1 ? "VFR->CFR" : null,
                      asset.is_hdr === 1 ? "HDR->SDR" : null,
                      asset.rotation !== 0 ? `Rotated ${asset.rotation}deg` : null,
                    ]
                      .filter(Boolean)
                      .join(" · ")}
                  </div>
                ) : null}
                {asset.kind === "font" && (
                  <div style={{ fontSize: "0.76rem", color: "var(--fr-ink-muted)", marginTop: "4px" }}>
                    Font {asset.font_family || asset.display_name}
                    {asset.font_license ? ` — ${asset.font_license}` : " — verify commercial font license before publishing"}
                  </div>
                )}
              </div>

              {asset.status === "normalizing" && (
                <ProgressBar percent={asset.progress || 25} label="Normalizing & building proxy" />
              )}

              {asset.status === "failed" && asset.error_message && (
                <div style={{ display: "flex", gap: "6px", alignItems: "flex-start", fontSize: "0.78rem", color: "var(--fr-black)", backgroundColor: "var(--fr-pink-soft)", padding: "6px 8px", border: "2px solid var(--fr-black)" }}>
                  <AlertCircle size={14} style={{ flexShrink: 0, marginTop: "2px" }} />
                  <span>{asset.error_message}</span>
                </div>
              )}

              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginTop: "auto", gap: "8px" }}>
                {onInsertAsset && asset.status === "ready" ? (
                  <Button variant="primary" size="sm" onClick={() => onInsertAsset(asset)}>
                    Add to timeline
                  </Button>
                ) : (
                  <span style={{ fontSize: "0.78rem", fontWeight: 700, textTransform: "uppercase" }}>
                    {asset.status === "ready" ? "Ready" : asset.status}
                  </span>
                )}
                <button
                  type="button"
                  aria-label={`Remove ${asset.display_name}`}
                  onClick={() => handleDelete(asset)}
                  style={{
                    background: "transparent",
                    border: "2px solid var(--fr-black)",
                    padding: "4px 6px",
                    cursor: "pointer",
                  }}
                >
                  <Trash2 size={14} />
                </button>
              </div>
            </Card>
          ))}
        </div>
      )}

      <Modal
        open={rightsModalOpen}
        onClose={() => {
          setRightsModalOpen(false);
          setPendingFiles([]);
        }}
        title="Content rights confirmation"
      >
        <div style={{ display: "flex", flexDirection: "column", gap: "16px" }}>
          <p style={{ lineHeight: 1.5 }}>
            By uploading footage, music, images, or fonts into Framely, you confirm that you own the rights or have permission to use and distribute this material. No copyrighted audio is bundled with Framely.
          </p>
          <div style={{ display: "flex", justifyContent: "flex-end", gap: "10px" }}>
            <Button
              variant="secondary"
              onClick={() => {
                setRightsModalOpen(false);
                setPendingFiles([]);
              }}
            >
              Cancel
            </Button>
            <Button variant="primary" onClick={acceptRightsAndUpload}>
              I confirm &amp; upload
            </Button>
          </div>
        </div>
      </Modal>
    </div>
  );
}
