import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Link, useNavigate, useParams, useSearchParams } from "react-router-dom";
import {
  ArrowLeft,
  ChevronDown,
  ChevronUp,
  Download,
  Film,
  Maximize2,
  Pause,
  Play,
  Redo2,
  ShieldCheck,
  SkipBack,
  SkipForward,
  Sparkles,
  Undo2,
  Volume2,
} from "lucide-react";
import { toast } from "sonner";
import { api, parseJsonBody, type MediaAssetRecord } from "@/lib/api";
import { Badge, Button, Card, Modal, Select, Skeleton } from "@/ui";
import { useTimelineStore } from "@/timeline/store";
import type { Timeline } from "@/timeline/types";
import { PreviewCompositor } from "@/timeline/preview/PreviewCompositor";
import { buildAssFromTimeline } from "@/timeline/preview/assBuilder";
import type { CompositorSegment, CompositorStatusSnapshot } from "@/timeline/preview/types";
import type { TrackAssetMedia } from "@/timeline/components/TrackLaneCanvas";
import { TimelineRulerAndTracks } from "@/timeline/components/TimelineRulerAndTracks";

type AssetPanelTab = "media" | "audio" | "text" | "captions" | "elements" | "templates";

const ASSET_TABS: { id: AssetPanelTab; label: string; enabled: boolean }[] = [
  { id: "media", label: "Media", enabled: true },
  { id: "audio", label: "Audio", enabled: false },
  { id: "text", label: "Text", enabled: false },
  { id: "captions", label: "Captions", enabled: false },
  { id: "elements", label: "Elements", enabled: false },
  { id: "templates", label: "Templates", enabled: false },
];

const ASPECT_OPTIONS = [
  { value: "9:16", label: "9:16 Portrait" },
  { value: "1:1", label: "1:1 Square" },
  { value: "4:5", label: "4:5 Social" },
  { value: "16:9", label: "16:9 Landscape" },
];

function canvasSizeForAspect(ratio: string): { w: number; h: number } {
  switch (ratio) {
    case "16:9":
      return { w: 640, h: 360 };
    case "1:1":
      return { w: 480, h: 480 };
    case "4:5":
      return { w: 440, h: 550 };
    default:
      return { w: 360, h: 640 };
  }
}

function buildPerfStressTimeline(clipId: string, itemCount: number): Timeline {
  const segDur = 1_500_000;
  const videoItems = [];
  const audioItems = [];
  const captions = [];
  const perTrack = Math.floor(itemCount / 2);
  for (let i = 0; i < perTrack; i++) {
    const start = i * segDur;
    videoItems.push({
      id: `perf-v-${i}`,
      track_id: "v1",
      start_us: start,
      duration_us: segDur,
      asset_id: "perf-asset",
      source_in_us: (i % 4) * 500_000,
      source_out_us: (i % 4) * 500_000 + segDur,
      speed: 1,
      volume: 0,
      fade_in_us: 0,
      fade_out_us: 0,
      opacity: 1,
      transform: {
        x: 0,
        y: 0,
        scale: 1,
        rotation: 0,
        crop: { left: 0, top: 0, right: 0, bottom: 0 },
        mask: null,
        fit: "fill" as const,
      },
      keyframes: [],
      transition_in: null,
      linked_group: `g-${i}`,
      flags: { ai_generated: true, user_modified: false },
      text: null,
      style: null,
    });
    audioItems.push({
      id: `perf-a-${i}`,
      track_id: "a1",
      start_us: start,
      duration_us: segDur,
      asset_id: "perf-asset",
      source_in_us: (i % 4) * 500_000,
      source_out_us: (i % 4) * 500_000 + segDur,
      speed: 1,
      volume: 1,
      fade_in_us: 0,
      fade_out_us: 50_000,
      opacity: 1,
      transform: {
        x: 0,
        y: 0,
        scale: 1,
        rotation: 0,
        crop: { left: 0, top: 0, right: 0, bottom: 0 },
        mask: null,
        fit: "fill" as const,
      },
      keyframes: [],
      transition_in: null,
      linked_group: `g-${i}`,
      flags: { ai_generated: true, user_modified: false },
      text: null,
      style: null,
    });
    captions.push({
      id: `perf-c-${i}`,
      start_us: start + 100_000,
      end_us: start + segDur - 100_000,
      words: [
        { text: `Segment`, start_us: start + 100_000, end_us: start + 700_000 },
        { text: `#${i + 1}`, start_us: start + 700_000, end_us: start + segDur - 100_000 },
      ],
      speaker: "Host",
      style_override: null,
      flags: { ai_generated: true, user_modified: false },
    });
  }
  const totalUs = Math.max(segDur, perTrack * segDur);
  return {
    schema_version: 1,
    id: `tl-${clipId}`,
    clip_id: clipId,
    fps: 30,
    duration_us: totalUs,
    canvas: { w: 1080, h: 1920, ratio: "9:16" },
    tracks: [
      { id: "v1", type: "video", order: 0, name: "Main Video", muted: false, locked: false, hidden: false, magnetic: true, items: videoItems, captions: [] },
      { id: "c1", type: "caption", order: 1, name: "Captions", muted: false, locked: false, hidden: false, magnetic: false, items: [], captions },
      { id: "a1", type: "audio", order: 2, name: "Original Audio", muted: false, locked: false, hidden: false, magnetic: false, items: audioItems, captions: [] },
    ],
    assets: [
      { id: "perf-asset", kind: "video", path_hash: "perf", duration_us: 10_000_000, size: 1024, proxy: null, waveform: null, thumbs: null, license_note: null, uploaded_by_user: false },
    ],
    markers: [],
    caption_style_default: {
      template_id: "default",
      font_family: "THEBOLDFONT",
      font_size: 46,
      primary_color: "#FFFFFF",
      highlight_color: "#EB64B6",
      outline_color: "#0B0D0B",
      position: "bottom",
      animation: "karaoke_pop",
      max_words_per_line: 4,
      speaker_colors: {},
    },
    revision: 1,
  };
}

export default function TimelineEditor() {
  const { id, clipId } = useParams<{ id: string; clipId: string }>();
  const navigate = useNavigate();
  const [searchParams] = useSearchParams();

  const doc = useTimelineStore((s) => s.doc);
  const saveStatus = useTimelineStore((s) => s.saveStatus);
  const playheadUs = useTimelineStore((s) => s.playheadUs);
  const selectedItemId = useTimelineStore((s) => s.selectedItemId);
  const loadTimeline = useTimelineStore((s) => s.loadTimeline);
  const setPlayheadUs = useTimelineStore((s) => s.setPlayheadUs);
  const setSelectedItemId = useTimelineStore((s) => s.setSelectedItemId);

  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [clipTitle, setClipTitle] = useState("Untitled Short");
  const [previewAspect, setPreviewAspect] = useState("9:16");
  const [safeZone, setSafeZone] = useState(false);
  const [activeAssetTab, setActiveAssetTab] = useState<AssetPanelTab>("media");
  const [projectAssets, setProjectAssets] = useState<MediaAssetRecord[]>([]);
  const [assetMedia, setAssetMedia] = useState<Record<string, TrackAssetMedia>>({});
  const [timelineCollapsed, setTimelineCollapsed] = useState(false);
  const [timelineHeight, setTimelineHeight] = useState(305);
  const [pxPerSec, setPxPerSec] = useState(72);
  const [scrollLeftPx, setScrollLeftPx] = useState(0);
  const [trackFlags, setTrackFlags] = useState<Record<string, { muted: boolean; locked: boolean; hidden: boolean }>>({});

  const [compState, setCompState] = useState<CompositorStatusSnapshot>({
    playing: false,
    currentTimeSec: 0,
    durationSec: 1,
    audioBlocked: false,
    jassubReady: false,
    fallbackMode: false,
    fallbackReason: null,
    renderedFrames: 0,
    droppedFrames: 0,
    lastDrawMs: 0,
  });

  const [exactFrameModal, setExactFrameModal] = useState<{ open: boolean; url: string | null; loading: boolean }>({
    open: false,
    url: null,
    loading: false,
  });

  const videoCanvasRef = useRef<HTMLCanvasElement>(null);
  const subHostRef = useRef<HTMLDivElement>(null);
  const compositorRef = useRef<PreviewCompositor | null>(null);

  const forceFallback = searchParams.get("fallback") === "1";
  const perfItemsParam = Number(searchParams.get("perf_items") || 0);

  // Load Timeline document (or synthetic 200-item stress benchmark in ?perf_items=200)
  useEffect(() => {
    let active = true;
    const tMount = performance.now();
    (async () => {
      setLoading(true);
      setLoadError(null);
      try {
        if (perfItemsParam >= 40) {
          const stressDoc = buildPerfStressTimeline(clipId || "perf-clip", perfItemsParam);
          if (!active) return;
          loadTimeline(stressDoc);
          setClipTitle(`Perf Benchmark (${perfItemsParam} items)`);
          setPreviewAspect(stressDoc.canvas.ratio);
          setPxPerSec(28);
          setLoading(false);
          (window as unknown as { __timelinePerfOpenMs?: number }).__timelinePerfOpenMs =
            Math.round(performance.now() - tMount);
          return;
        }

        if (!id || !clipId) throw new Error("Missing task or clip ID");
        const [taskData, tlResp] = await Promise.all([
          api.getTask(id).catch(() => null),
          api.getClipTimeline(clipId),
        ]);
        if (!active) return;

        const loaded: Timeline = tlResp.timeline;
        loadTimeline(loaded);
        setPreviewAspect(loaded.canvas?.ratio || "9:16");

        const clipMeta = (taskData?.clips || []).find((c: { id: string; hook_title?: string }) => c.id === clipId);
        if (clipMeta?.hook_title) setClipTitle(clipMeta.hook_title);
        else if (taskData?.source_title) setClipTitle(taskData.source_title);

        // Fetch project MediaBin + waveforms cleanly (Task.tsx binds MediaBin to task id)
        const projectId = taskData?.project_id || id;
        let fetchedAssets: MediaAssetRecord[] = [];
        if (projectId) {
          try {
            const bin = await api.listProjectAssets(projectId);
            fetchedAssets = bin.assets || [];
            if (active) setProjectAssets(fetchedAssets);
          } catch {
            /* ignore if project assets endpoint not populated */
          }
        }

        const mediaMap: Record<string, TrackAssetMedia> = {};
        for (const a of loaded.assets || []) {
          const binAsset = fetchedAssets.find((b) => b.id === a.id);
          const entry: TrackAssetMedia = {
            assetId: a.id,
            assetDurationSec: (a.duration_us || 5_000_000) / 1_000_000,
            filmstripCols: binAsset?.filmstrip_cols || 10,
            filmstripRows: binAsset?.filmstrip_rows || 1,
            filmstripUrl: a.thumbs || binAsset?.filmstrip_path ? api.assetFilmstripUrl(a.id) : undefined,
          };
          if (a.waveform || binAsset?.waveform_path) {
            try {
              const wf = await fetch(api.assetWaveformUrl(a.id)).then((r) =>
                r.ok ? parseJsonBody<{ peaks_100hz?: number[]; peaks_10hz?: number[] }>(r) : null
              );
              if (wf?.peaks_100hz) entry.peaks = wf.peaks_100hz;
              else if (wf?.peaks_10hz) entry.peaks = wf.peaks_10hz;
            } catch {
              /* optional */
            }
          }
          mediaMap[a.id] = entry;
        }
        if (active) setAssetMedia(mediaMap);
        (window as unknown as { __timelinePerfOpenMs?: number }).__timelinePerfOpenMs =
          Math.round(performance.now() - tMount);
      } catch (err) {
        if (active) {
          setLoadError(err instanceof Error ? err.message : "Could not load timeline");
        }
      } finally {
        if (active) setLoading(false);
      }
    })();
    return () => {
      active = false;
    };
  }, [id, clipId, perfItemsParam, loadTimeline]);

  // Mount PreviewCompositor + lazy JASSUB captions cleanly on editor route only
  const canvasDims = useMemo(() => canvasSizeForAspect(previewAspect), [previewAspect]);

  useEffect(() => {
    const canvas = videoCanvasRef.current;
    const subHost = subHostRef.current;
    if (loading || !canvas || !doc) return;

    const comp = new PreviewCompositor(
      canvas,
      subHost,
      {
        onStatus: (snap) => setCompState(snap),
        onTimeUpdate: (tSec) => setPlayheadUs(Math.round(tSec * 1_000_000)),
      },
      forceFallback
    );
    compositorRef.current = comp;

    const vTrack = doc.tracks.find((t) => t.type === "video");
    const segs: CompositorSegment[] = (vTrack?.items || []).map((it) => {
      const a = doc.assets.find((x) => x.id === it.asset_id);
      const srcUrl = a?.proxy && it.asset_id
        ? api.assetProxyUrl(it.asset_id)
        : id && clipId
          ? api.clipFileUrl(id, clipId)
          : "";
      return {
        id: it.id,
        timelineStartSec: it.start_us / 1_000_000,
        timelineEndSec: (it.start_us + it.duration_us) / 1_000_000,
        src: srcUrl,
        sourceInSec: it.source_in_us / 1_000_000,
        speed: it.speed || 1,
        volume: 1,
        fit: it.transform?.fit || "fill",
      };
    });
    comp.setSegments(segs, doc.duration_us / 1_000_000);
    const ass = buildAssFromTimeline(doc, canvasDims.w, canvasDims.h);
    void comp.setAssContent(ass);
    if (segs.length > 0 && segs[0].src) {
      void comp.seek(0);
    }

    return () => {
      comp.destroy();
      compositorRef.current = null;
    };
  }, [loading, doc, id, clipId, canvasDims.w, canvasDims.h, forceFallback, setPlayheadUs]);

  const handleTogglePlay = useCallback(() => {
    const c = compositorRef.current;
    if (!c) return;
    if (compState.playing) c.pause();
    else void c.play();
  }, [compState.playing]);

  const handleSeekUs = useCallback(
    (us: number) => {
      const clamped = Math.max(0, Math.min(doc?.duration_us || 1, us));
      setPlayheadUs(clamped);
      void compositorRef.current?.seek(clamped / 1_000_000);
    },
    [doc?.duration_us, setPlayheadUs]
  );

  // Sync track mute/hide state into compositor audio
  const handleToggleTrackFlag = (trackId: string, flag: "muted" | "locked" | "hidden") => {
    setTrackFlags((prev) => {
      const cur = prev[trackId] || { muted: false, locked: false, hidden: false };
      const next = { ...cur, [flag]: !cur[flag] };
      if (flag === "muted") {
        compositorRef.current?.setMuted(next.muted);
      }
      return { ...prev, [trackId]: next };
    });
  };

  // Global keyboard transport (Space / J / K / L / Arrows / Shift+Arrows / +/- zoom)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement | null)?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
      const durUs = doc?.duration_us || 0;
      if (e.code === "Space") {
        e.preventDefault();
        handleTogglePlay();
      } else if (e.key === "k" || e.key === "K") {
        e.preventDefault();
        compositorRef.current?.pause();
      } else if (e.key === "j" || e.key === "J") {
        e.preventDefault();
        handleSeekUs(Math.max(0, playheadUs - 1_000_000));
      } else if (e.key === "l" || e.key === "L") {
        e.preventDefault();
        if (compState.playing) handleSeekUs(Math.min(durUs, playheadUs + 1_000_000));
        else void compositorRef.current?.play();
      } else if (e.key === "ArrowLeft") {
        e.preventDefault();
        handleSeekUs(Math.max(0, playheadUs - (e.shiftKey ? 1_000_000 : 100_000)));
      } else if (e.key === "ArrowRight") {
        e.preventDefault();
        handleSeekUs(Math.min(durUs, playheadUs + (e.shiftKey ? 1_000_000 : 100_000)));
      } else if (e.key === "=" || e.key === "+") {
        setPxPerSec((p) => Math.min(360, Math.round(p * 1.25)));
      } else if (e.key === "-") {
        setPxPerSec((p) => Math.max(6, Math.round(p * 0.8)));
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [doc?.duration_us, playheadUs, compState.playing, handleSeekUs, handleTogglePlay]);

  const handleRenderExactFrame = async () => {
    if (!id || !clipId) return;
    setExactFrameModal({ open: true, url: null, loading: true });
    try {
      const res = await api.previewClipFrame(id, clipId, {
        at_offset_sec: Math.max(0.1, playheadUs / 1_000_000),
      });
      setExactFrameModal({ open: true, url: res.data_url, loading: false });
    } catch (err) {
      setExactFrameModal({ open: false, url: null, loading: false });
      toast.error(err instanceof Error ? err.message : "Could not render exact frame");
    }
  };

  const formatTc = (us: number) => {
    const s = Math.max(0, us / 1_000_000);
    const m = Math.floor(s / 60);
    const r = (s % 60).toFixed(1).padStart(4, "0");
    return `${String(m).padStart(2, "0")}:${r}`;
  };

  if (loading) {
    return (
      <main className="fr-container" style={{ paddingTop: "24px", paddingBottom: "32px" }}>
        <Skeleton height="48px" style={{ marginBottom: "16px" }} />
        <Skeleton height="420px" />
      </main>
    );
  }

  if (loadError || !doc) {
    return (
      <main className="fr-container" style={{ paddingTop: "32px", paddingBottom: "48px" }}>
        <Card padding="lg">
          <h1 style={{ fontSize: "1.4rem", marginBottom: "8px" }}>Could not open Timeline Editor</h1>
          <p style={{ color: "var(--fr-ink-muted)", marginBottom: "16px" }}>
            {loadError || "Timeline document missing"}
          </p>
          <Button variant="primary" onClick={() => navigate(id ? `/task/${id}` : "/")}>
            Back to results
          </Button>
        </Card>
      </main>
    );
  }

  return (
    <div
      style={{
        display: "flex",
        flexDirection: "column",
        minHeight: "calc(100dvh - 64px)",
        backgroundColor: "var(--fr-cream)",
        color: "var(--fr-black)",
      }}
    >
      {/* Top Brutalist Editor Header */}
      <header
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          gap: "12px",
          padding: "10px 16px",
          borderBottom: "var(--fr-border)",
          backgroundColor: "var(--fr-cream-2)",
          flexWrap: "wrap",
        }}
      >
        <div style={{ display: "flex", alignItems: "center", gap: "10px", minWidth: 0 }}>
          <Link to={id ? `/task/${id}` : "/"}>
            <Button variant="secondary" size="sm" aria-label="Back to results">
              <ArrowLeft size={15} /> Back
            </Button>
          </Link>
          <h1
            style={{
              fontSize: "1.05rem",
              fontWeight: 800,
              margin: 0,
              whiteSpace: "nowrap",
              overflow: "hidden",
              textOverflow: "ellipsis",
              maxWidth: "260px",
            }}
          >
            {clipTitle}
          </h1>
          <Badge variant="neutral">Rev {doc.revision}</Badge>
          <Badge variant={saveStatus === "error" ? "black" : "neutral"}>
            {saveStatus === "saving" ? "Saving..." : "Saved"}
          </Badge>
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: "8px", flexWrap: "wrap" }}>
          <Select
            aria-label="Preview aspect ratio"
            value={previewAspect}
            onChange={(e) => setPreviewAspect(e.target.value)}
            options={ASPECT_OPTIONS}
          />
          <Button
            variant="secondary"
            size="sm"
            disabled
            title="Undo enables in Slice 2"
            aria-label="Undo (Slice 2)"
          >
            <Undo2 size={15} />
          </Button>
          <Button
            variant="secondary"
            size="sm"
            disabled
            title="Redo enables in Slice 2"
            aria-label="Redo (Slice 2)"
          >
            <Redo2 size={15} />
          </Button>
          <Button
            variant="primary"
            size="sm"
            onClick={() => toast.info("Timeline Export wires in Slice 2 / T6 — using current rendered clip for now.")}
          >
            <Download size={15} /> Export
          </Button>
        </div>
      </header>

      {/* Main 3-Column Stage: Asset Bin (left) | Compositor Player (center) | Properties (right) */}
      <div
        className="fr-editor-stage"
        style={{
          display: "grid",
          gridTemplateColumns: "minmax(220px, 260px) minmax(0, 1fr) minmax(220px, 260px)",
          flex: 1,
          minHeight: "300px",
        }}
      >
        {/* Left Asset Panel */}
        <aside
          aria-label="Asset library"
          style={{
            borderRight: "var(--fr-border)",
            backgroundColor: "var(--fr-cream)",
            display: "flex",
            flexDirection: "column",
            minWidth: 0,
          }}
        >
          <div
            role="tablist"
            aria-label="Asset tabs"
            style={{
              display: "grid",
              gridTemplateColumns: "repeat(3, 1fr)",
              borderBottom: "var(--fr-border-thin)",
              backgroundColor: "var(--fr-cream-2)",
            }}
          >
            {ASSET_TABS.map((t) => {
              const active = activeAssetTab === t.id;
              return (
                <button
                  key={t.id}
                  type="button"
                  role="tab"
                  aria-selected={active}
                  aria-disabled={!t.enabled}
                  disabled={!t.enabled}
                  onClick={() => t.enabled && setActiveAssetTab(t.id)}
                  title={t.enabled ? t.label : `${t.label} (Slice 3)`}
                  style={{
                    padding: "8px 4px",
                    border: "none",
                    borderRight: "1px solid var(--fr-black)",
                    borderBottom: "1px solid var(--fr-black)",
                    backgroundColor: active ? "var(--fr-pink)" : "transparent",
                    color: "var(--fr-black)",
                    fontWeight: 700,
                    fontSize: "0.74rem",
                    cursor: t.enabled ? "pointer" : "not-allowed",
                    opacity: t.enabled ? 1 : 0.48,
                  }}
                >
                  {t.label}
                </button>
              );
            })}
          </div>

          <div style={{ padding: "12px", overflowY: "auto", flex: 1 }}>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: "10px" }}>
              <span style={{ fontSize: "0.78rem", fontWeight: 800, textTransform: "uppercase" }}>
                Media Bin
              </span>
              <Badge variant="neutral">{projectAssets.length || doc.assets.length}</Badge>
            </div>
            {(projectAssets.length > 0 ? projectAssets : doc.assets.map((a) => ({
              id: a.id,
              kind: a.kind,
              display_name: a.id,
              duration_ms: Math.round(a.duration_us / 1000),
              bytes: a.size,
              width: null,
              height: null,
              status: "ready",
            }))).map((asset) => (
              <div
                key={asset.id}
                style={{
                  border: "var(--fr-border-thin)",
                  backgroundColor: "var(--fr-cream-2)",
                  padding: "8px",
                  marginBottom: "8px",
                  boxShadow: "var(--fr-shadow-sm)",
                }}
              >
                <div style={{ display: "flex", alignItems: "center", gap: "6px", fontWeight: 700, fontSize: "0.82rem" }}>
                  <Film size={14} />
                  <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                    {asset.display_name}
                  </span>
                </div>
                <div style={{ fontSize: "0.74rem", color: "var(--fr-ink-muted)", marginTop: "4px", fontVariantNumeric: "tabular-nums" }}>
                  {asset.kind.toUpperCase()} · {asset.duration_ms ? `${(asset.duration_ms / 1000).toFixed(1)}s` : "—"}
                  {asset.width && asset.height ? ` · ${asset.width}x${asset.height}` : ""}
                </div>
              </div>
            ))}
          </div>
        </aside>

        {/* Center Preview Player */}
        <main
          aria-label="Video preview player"
          style={{
            display: "flex",
            flexDirection: "column",
            alignItems: "center",
            justifyContent: "space-between",
            padding: "14px 16px",
            backgroundColor: "var(--fr-cream)",
            minWidth: 0,
            gap: "10px",
          }}
        >
          {/* Audio blocked or Firefox fallback banners */}
          <div style={{ display: "flex", gap: "8px", flexWrap: "wrap", justifyContent: "center" }}>
            {compState.audioBlocked && (
              <Button
                variant="primary"
                size="sm"
                onClick={() => void compositorRef.current?.unlockAudio()}
              >
                <Volume2 size={14} /> Click to enable audio
              </Button>
            )}
            {compState.fallbackMode && (
              <Badge variant="black" title={compState.fallbackReason || undefined}>
                Single-video fallback mode
              </Badge>
            )}
          </div>

          {/* Aspect-locked Canvas + JASSUB container */}
          <div
            style={{
              position: "relative",
              width: previewAspect === "16:9" ? "min(100%, 380px)" : "min(100%, 190px)",
              aspectRatio: previewAspect.replace(":", " / "),
              backgroundColor: "var(--fr-black)",
              border: "var(--fr-border)",
              boxShadow: "var(--fr-shadow)",
              overflow: "hidden",
            }}
          >
            <canvas
              ref={videoCanvasRef}
              width={canvasDims.w}
              height={canvasDims.h}
              style={{ width: "100%", height: "100%", display: "block" }}
            />
            <div
              ref={subHostRef}
              style={{ position: "absolute", inset: 0, width: "100%", height: "100%", pointerEvents: "none" }}
            />
          </div>

          {/* Transport + Safe Zone + Ground-Truth Exact Frame */}
          <div
            style={{
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
              gap: "8px",
              flexWrap: "wrap",
              width: "100%",
            }}
          >
            <Button
              variant="secondary"
              size="sm"
              aria-label="Step back 1 second"
              onClick={() => handleSeekUs(Math.max(0, playheadUs - 1_000_000))}
            >
              <SkipBack size={14} />
            </Button>
            <Button
              variant="primary"
              size="sm"
              aria-label={compState.playing ? "Pause (Space)" : "Play (Space)"}
              onClick={handleTogglePlay}
            >
              {compState.playing ? <Pause size={15} /> : <Play size={15} />}
              {compState.playing ? "Pause" : "Play"}
            </Button>
            <Button
              variant="secondary"
              size="sm"
              aria-label="Step forward 1 second"
              onClick={() => handleSeekUs(Math.min(doc.duration_us, playheadUs + 1_000_000))}
            >
              <SkipForward size={14} />
            </Button>
            <span
              style={{
                fontWeight: 800,
                fontSize: "0.84rem",
                fontVariantNumeric: "tabular-nums",
                padding: "4px 10px",
                border: "var(--fr-border-thin)",
                backgroundColor: "var(--fr-cream-2)",
              }}
            >
              {formatTc(playheadUs)} / {formatTc(doc.duration_us)}
            </span>
            <Button
              variant={safeZone ? "primary" : "secondary"}
              size="sm"
              aria-pressed={safeZone}
              onClick={() => {
                const next = !safeZone;
                setSafeZone(next);
                compositorRef.current?.setSafeZone(next);
              }}
            >
              <ShieldCheck size={14} /> Safe zones
            </Button>
            <Button
              variant="secondary"
              size="sm"
              onClick={() => void handleRenderExactFrame()}
            >
              <Sparkles size={14} /> Render exact preview frame
            </Button>
          </div>
        </main>

        {/* Right Context-Sensitive Properties Panel (Empty state in Slice 1) */}
        <aside
          aria-label="Properties inspector"
          style={{
            borderLeft: "var(--fr-border)",
            backgroundColor: "var(--fr-cream)",
            padding: "14px",
            display: "flex",
            flexDirection: "column",
            gap: "12px",
          }}
        >
          <div style={{ fontSize: "0.78rem", fontWeight: 800, textTransform: "uppercase", borderBottom: "var(--fr-border-thin)", paddingBottom: "6px" }}>
            Properties
          </div>
          <div
            style={{
              border: "var(--fr-border-thin)",
              backgroundColor: "var(--fr-cream-2)",
              padding: "14px",
              boxShadow: "var(--fr-shadow-sm)",
            }}
          >
            <p style={{ fontWeight: 700, fontSize: "0.86rem", marginBottom: "6px" }}>
              {selectedItemId ? `Selected: ${selectedItemId}` : "Nothing selected"}
            </p>
            <p style={{ fontSize: "0.8rem", color: "var(--fr-ink-muted)" }}>
              {selectedItemId
                ? "Item transform, speed, volume, and caption editing unlock in Slices 2–3."
                : "Click a video clip, audio region, or caption block on the timeline below to inspect or scrub."}
            </p>
          </div>

          <div style={{ fontSize: "0.75rem", color: "var(--fr-ink-muted)", display: "flex", flexDirection: "column", gap: "4px", fontVariantNumeric: "tabular-nums" }}>
            <span>Canvas: {doc.canvas.w}x{doc.canvas.h} ({doc.canvas.ratio})</span>
            <span>FPS: {doc.fps}</span>
            <span>Tracks: {doc.tracks.length}</span>
            <span>Compositor draw: {compState.lastDrawMs.toFixed(2)} ms</span>
            <span>Shortcuts: Space play/pause · J/K/L · ←/→ · Ctrl+Wheel zoom</span>
          </div>
        </aside>
      </div>

      {/* Bottom Timeline Resize/Collapse Handle */}
      <div
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          padding: "2px 12px",
          backgroundColor: "var(--fr-black)",
          color: "var(--fr-cream)",
          fontSize: "0.72rem",
          fontWeight: 700,
        }}
      >
        <span>MULTI-TRACK TIMELINE (SLICE 1)</span>
        <div style={{ display: "flex", alignItems: "center", gap: "8px" }}>
          <button
            type="button"
            aria-label="Decrease timeline height"
            onClick={() => setTimelineHeight((h) => Math.max(190, h - 40))}
            style={{ background: "none", border: "none", color: "var(--fr-cream)", cursor: "pointer", padding: "2px 4px" }}
          >
            <Maximize2 size={12} /> Compact
          </button>
          <button
            type="button"
            aria-label={timelineCollapsed ? "Expand timeline" : "Collapse timeline"}
            onClick={() => setTimelineCollapsed((c) => !c)}
            style={{ background: "none", border: "none", color: "var(--fr-pink)", cursor: "pointer", padding: "2px 4px", display: "inline-flex", alignItems: "center", gap: "4px", fontWeight: 800 }}
          >
            {timelineCollapsed ? <ChevronUp size={14} /> : <ChevronDown size={14} />}
            {timelineCollapsed ? "Show timeline" : "Hide timeline"}
          </button>
        </div>
      </div>

      {!timelineCollapsed && (
        <div style={{ height: `${timelineHeight}px`, display: "flex", flexDirection: "column" }}>
          <TimelineRulerAndTracks
            tracks={doc.tracks}
            durationUs={doc.duration_us}
            playheadUs={playheadUs}
            pxPerSec={pxPerSec}
            setPxPerSec={setPxPerSec}
            scrollLeftPx={scrollLeftPx}
            setScrollLeftPx={setScrollLeftPx}
            assetMedia={assetMedia}
            trackStates={trackFlags}
            onToggleTrackFlag={handleToggleTrackFlag}
            onSeekUs={handleSeekUs}
            selectedId={selectedItemId}
            onSelect={(sid) => setSelectedItemId(sid)}
          />
        </div>
      )}

      {/* Ground-truth backend exact preview frame modal */}
      <Modal
        open={exactFrameModal.open}
        onClose={() => setExactFrameModal({ open: false, url: null, loading: false })}
        title={`Ground-Truth FFmpeg Frame (${formatTc(playheadUs)})`}
      >
        {exactFrameModal.loading ? (
          <Skeleton height="340px" />
        ) : exactFrameModal.url ? (
          <div style={{ display: "flex", flexDirection: "column", alignItems: "center", gap: "10px" }}>
            <img
              src={exactFrameModal.url}
              alt="Exact backend rendered frame"
              style={{ maxWidth: "100%", maxHeight: "420px", border: "var(--fr-border)" }}
            />
            <p style={{ fontSize: "0.8rem", color: "var(--fr-ink-muted)" }}>
              Rendered directly on backend FFmpeg filtergraph at {formatTc(playheadUs)}.
            </p>
          </div>
        ) : null}
      </Modal>
    </div>
  );
}
