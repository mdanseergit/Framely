import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Eye, EyeOff, Lock, Unlock, Volume2, VolumeX, ZoomIn, ZoomOut } from "lucide-react";
import type { CaptionSegment, Item, Track } from "../types.ts";
import type { VisiblePaintItem } from "../workers/trackPaint.ts";
import { TrackLaneCanvas, type TrackAssetMedia } from "./TrackLaneCanvas.tsx";

const HEADER_COL_W = 188;
const TRACK_ROW_H = 58;
const RULER_H = 30;
const OVERSCAN_PX = 240;

const pickTickIntervalSec = (pxPerSec: number): number => {
  if (pxPerSec >= 180) return 0.5;
  if (pxPerSec >= 90) return 1;
  if (pxPerSec >= 45) return 2;
  if (pxPerSec >= 20) return 5;
  if (pxPerSec >= 8) return 10;
  return 30;
};

const formatRulerTime = (sec: number): string => {
  const s = Math.max(0, sec);
  const mins = Math.floor(s / 60);
  const rem = s % 60;
  return `${mins}:${rem % 1 === 0 ? String(rem).padStart(2, "0") : rem.toFixed(1).padStart(4, "0")}`;
};

interface TimelineRulerAndTracksProps {
  tracks: Track[];
  durationUs: number;
  playheadUs: number;
  pxPerSec: number;
  setPxPerSec: (v: number | ((prev: number) => number)) => void;
  scrollLeftPx: number;
  setScrollLeftPx: (v: number) => void;
  assetMedia: Record<string, TrackAssetMedia>;
  trackStates: Record<string, { muted: boolean; locked: boolean; hidden: boolean }>;
  onToggleTrackFlag: (trackId: string, flag: "muted" | "locked" | "hidden") => void;
  onSeekUs: (us: number) => void;
  selectedId: string | null;
  onSelect: (id: string) => void;
}

export function TimelineRulerAndTracks({
  tracks,
  durationUs,
  playheadUs,
  pxPerSec,
  setPxPerSec,
  scrollLeftPx,
  setScrollLeftPx,
  assetMedia,
  trackStates,
  onToggleTrackFlag,
  onSeekUs,
  selectedId,
  onSelect,
}: TimelineRulerAndTracksProps) {
  const viewportRef = useRef<HTMLDivElement>(null);
  const [viewportW, setViewportW] = useState(960);
  const [verticalScrollPx, setVerticalScrollPx] = useState(0);
  const [viewportH, setViewportH] = useState(240);
  const [isScrubbing, setIsScrubbing] = useState(false);

  const durationSec = Math.max(1, durationUs / 1_000_000);
  const totalContentW = Math.max(viewportW, Math.ceil(durationSec * pxPerSec) + 120);

  useEffect(() => {
    const el = viewportRef.current;
    if (!el) return;
    const sync = () => {
      setViewportW(Math.max(320, el.clientWidth));
      setViewportH(Math.max(140, el.clientHeight));
    };
    sync();
    const ro = new ResizeObserver(sync);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  // Horizontal & vertical windowing bounds for strict 60fps virtualization
  const viewStartSec = Math.max(0, (scrollLeftPx - OVERSCAN_PX) / pxPerSec);
  const viewEndSec = (scrollLeftPx + viewportW + OVERSCAN_PX) / pxPerSec;
  const viewStartUs = viewStartSec * 1_000_000;
  const viewEndUs = viewEndSec * 1_000_000;

  const firstVisibleRow = Math.max(0, Math.floor(verticalScrollPx / TRACK_ROW_H) - 1);
  const lastVisibleRow = Math.min(
    tracks.length - 1,
    Math.ceil((verticalScrollPx + viewportH) / TRACK_ROW_H) + 1
  );

  const clientXToTimeUs = useCallback(
    (clientX: number) => {
      const el = viewportRef.current;
      if (!el) return 0;
      const rect = el.getBoundingClientRect();
      const relX = clientX - rect.left + el.scrollLeft;
      const sec = Math.max(0, Math.min(durationSec, relX / pxPerSec));
      return Math.round(sec * 1_000_000);
    },
    [durationSec, pxPerSec]
  );

  useEffect(() => {
    if (!isScrubbing) return;
    const onMove = (e: PointerEvent) => onSeekUs(clientXToTimeUs(e.clientX));
    const onUp = () => setIsScrubbing(false);
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp, { once: true });
    return () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
    };
  }, [isScrubbing, clientXToTimeUs, onSeekUs]);

  const handleWheel = (e: React.WheelEvent<HTMLDivElement>) => {
    if (e.ctrlKey || e.metaKey) {
      e.preventDefault();
      const factor = e.deltaY < 0 ? 1.15 : 0.87;
      setPxPerSec((prev) => Math.max(6, Math.min(360, Math.round(prev * factor * 10) / 10)));
    }
  };

  const handleFit = () => {
    const usable = Math.max(260, viewportW - 40);
    setPxPerSec(Math.max(6, Math.min(320, Math.round((usable / durationSec) * 10) / 10)));
    if (viewportRef.current) {
      viewportRef.current.scrollLeft = 0;
      setScrollLeftPx(0);
    }
  };

  // Build visible ruler ticks
  const tickStepSec = pickTickIntervalSec(pxPerSec);
  const ticks = useMemo(() => {
    const out: { sec: number; x: number; label: string }[] = [];
    const t0 = Math.floor(Math.max(0, scrollLeftPx / pxPerSec) / tickStepSec) * tickStepSec;
    const t1 = Math.min(durationSec + tickStepSec, (scrollLeftPx + viewportW) / pxPerSec + tickStepSec);
    for (let t = t0; t <= t1 + 1e-6; t += tickStepSec) {
      const rounded = Math.round(t * 100) / 100;
      out.push({ sec: rounded, x: Math.round(rounded * pxPerSec), label: formatRulerTime(rounded) });
    }
    return out;
  }, [scrollLeftPx, viewportW, pxPerSec, tickStepSec, durationSec]);

  // Compute virtualized rendered rows & visible DOM item counts cleanly
  const renderedTracks = useMemo(() => {
    return tracks.map((track, rowIdx) => {
      const tState = trackStates[track.id] || {
        muted: track.muted,
        locked: track.locked,
        hidden: track.hidden,
      };
      const isRowVisible = rowIdx >= firstVisibleRow && rowIdx <= lastVisibleRow;

      const visItems: Item[] = [];
      const visCaps: CaptionSegment[] = [];
      if (track.type === "caption") {
        if (isRowVisible) {
          for (const cap of track.captions) {
            if (cap.end_us >= viewStartUs && cap.start_us <= viewEndUs) {
              visCaps.push(cap);
            }
          }
        }
      } else if (isRowVisible) {
        for (const it of track.items) {
          if (it.start_us + it.duration_us >= viewStartUs && it.start_us <= viewEndUs) {
            visItems.push(it);
          }
        }
      }

      const paintItems: VisiblePaintItem[] = visItems.map((it) => ({
        id: it.id,
        assetId: it.asset_id ?? null,
        kind: track.type,
        x: (it.start_us / 1_000_000) * pxPerSec - scrollLeftPx,
        w: Math.max(6, (it.duration_us / 1_000_000) * pxPerSec),
        sourceInSec: it.source_in_us / 1_000_000,
        durationSec: it.duration_us / 1_000_000,
        speed: it.speed || 1,
        label: it.text || it.id,
        aiGenerated: it.flags?.ai_generated ?? false,
      }));

      return { track, tState, isRowVisible, visItems, visCaps, paintItems };
    });
  }, [tracks, trackStates, firstVisibleRow, lastVisibleRow, viewStartUs, viewEndUs, pxPerSec, scrollLeftPx]);

  const totalItemsCount = useMemo(
    () => tracks.reduce((acc, tr) => acc + (tr.type === "caption" ? tr.captions.length : tr.items.length), 0),
    [tracks],
  );
  const visibleDomCount = useMemo(
    () => renderedTracks.reduce((acc, row) => acc + row.visItems.length + row.visCaps.length, 0),
    [renderedTracks],
  );

  const playheadX = Math.round((playheadUs / 1_000_000) * pxPerSec);

  return (
    <section
      aria-label="Timeline workspace"
      style={{
        display: "flex",
        flexDirection: "column",
        borderTop: "var(--fr-border)",
        backgroundColor: "var(--fr-cream)",
        minHeight: "230px",
      }}
    >
      {/* Timeline Sub-Toolbar */}
      <div
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          padding: "6px 12px",
          borderBottom: "var(--fr-border-thin)",
          backgroundColor: "var(--fr-cream-2)",
          gap: "8px",
          flexWrap: "wrap",
        }}
      >
        <div style={{ display: "flex", alignItems: "center", gap: "8px", fontSize: "0.78rem", fontWeight: 700 }}>
          <span>TRACKS ({tracks.length})</span>
          <span style={{ color: "var(--fr-ink-muted)", fontVariantNumeric: "tabular-nums" }} data-testid="timeline-virtual-stats">
            {visibleDomCount} / {totalItemsCount} visible
          </span>
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: "6px" }}>
          <button
            type="button"
            aria-label="Zoom out timeline"
            title="Zoom out (-)"
            onClick={() => setPxPerSec((p) => Math.max(6, Math.round(p * 0.78 * 10) / 10))}
            style={{
              padding: "4px 8px",
              border: "var(--fr-border-thin)",
              backgroundColor: "var(--fr-cream)",
              cursor: "pointer",
              display: "inline-flex",
              alignItems: "center",
            }}
          >
            <ZoomOut size={14} />
          </button>
          <span
            style={{
              minWidth: "56px",
              textAlign: "center",
              fontSize: "0.75rem",
              fontWeight: 700,
              fontVariantNumeric: "tabular-nums",
            }}
          >
            {Math.round(pxPerSec)} px/s
          </span>
          <button
            type="button"
            aria-label="Zoom in timeline"
            title="Zoom in (+)"
            onClick={() => setPxPerSec((p) => Math.min(360, Math.round(p * 1.28 * 10) / 10))}
            style={{
              padding: "4px 8px",
              border: "var(--fr-border-thin)",
              backgroundColor: "var(--fr-cream)",
              cursor: "pointer",
              display: "inline-flex",
              alignItems: "center",
            }}
          >
            <ZoomIn size={14} />
          </button>
          <button
            type="button"
            onClick={handleFit}
            style={{
              padding: "4px 10px",
              border: "var(--fr-border-thin)",
              backgroundColor: "var(--fr-cream)",
              fontWeight: 700,
              fontSize: "0.75rem",
              cursor: "pointer",
            }}
          >
            Fit
          </button>
        </div>
      </div>

      {/* Main Split: Sticky Left Header Column + Horizontally Virtualized Ruler/Tracks */}
      <div style={{ display: "flex", flex: 1, minHeight: "180px", overflow: "hidden" }}>
        {/* Left Sticky Track Header Column */}
        <div
          style={{
            width: `${HEADER_COL_W}px`,
            flexShrink: 0,
            borderRight: "var(--fr-border)",
            backgroundColor: "var(--fr-cream-2)",
            display: "flex",
            flexDirection: "column",
          }}
        >
          <div
            style={{
              height: `${RULER_H}px`,
              borderBottom: "var(--fr-border-thin)",
              display: "flex",
              alignItems: "center",
              padding: "0 10px",
              fontSize: "0.72rem",
              fontWeight: 800,
              letterSpacing: "0.04em",
            }}
          >
            TIME
          </div>
          {renderedTracks.map(({ track, tState }) => (
            <div
              key={track.id}
              style={{
                height: `${TRACK_ROW_H}px`,
                borderBottom: "1px solid var(--fr-black)",
                padding: "6px 8px",
                display: "flex",
                flexDirection: "column",
                justifyContent: "space-between",
                backgroundColor: tState.hidden ? "var(--fr-cream)" : "var(--fr-cream-2)",
                opacity: tState.hidden ? 0.65 : 1,
              }}
            >
              <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: "4px" }}>
                <span style={{ fontSize: "0.78rem", fontWeight: 700, whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" }}>
                  {track.name}
                </span>
                <span style={{ fontSize: "0.65rem", fontWeight: 700, textTransform: "uppercase", color: "var(--fr-ink-muted)" }}>
                  {track.type}
                </span>
              </div>
              <div style={{ display: "flex", gap: "4px" }}>
                <button
                  type="button"
                  aria-label={`${tState.muted ? "Unmute" : "Mute"} ${track.name}`}
                  aria-pressed={tState.muted}
                  onClick={() => onToggleTrackFlag(track.id, "muted")}
                  title="Mute track"
                  style={{
                    padding: "2px 6px",
                    border: "1px solid var(--fr-black)",
                    backgroundColor: tState.muted ? "var(--fr-black)" : "var(--fr-cream)",
                    color: tState.muted ? "var(--fr-cream)" : "var(--fr-black)",
                    cursor: "pointer",
                    display: "inline-flex",
                    alignItems: "center",
                  }}
                >
                  {tState.muted ? <VolumeX size={12} /> : <Volume2 size={12} />}
                </button>
                <button
                  type="button"
                  aria-label={`${tState.locked ? "Unlock" : "Lock"} ${track.name}`}
                  aria-pressed={tState.locked}
                  onClick={() => onToggleTrackFlag(track.id, "locked")}
                  title="Lock track"
                  style={{
                    padding: "2px 6px",
                    border: "1px solid var(--fr-black)",
                    backgroundColor: tState.locked ? "var(--fr-black)" : "var(--fr-cream)",
                    color: tState.locked ? "var(--fr-cream)" : "var(--fr-black)",
                    cursor: "pointer",
                    display: "inline-flex",
                    alignItems: "center",
                  }}
                >
                  {tState.locked ? <Lock size={12} /> : <Unlock size={12} />}
                </button>
                <button
                  type="button"
                  aria-label={`${tState.hidden ? "Show" : "Hide"} ${track.name}`}
                  aria-pressed={tState.hidden}
                  onClick={() => onToggleTrackFlag(track.id, "hidden")}
                  title="Toggle track visibility"
                  style={{
                    padding: "2px 6px",
                    border: "1px solid var(--fr-black)",
                    backgroundColor: tState.hidden ? "var(--fr-black)" : "var(--fr-cream)",
                    color: tState.hidden ? "var(--fr-cream)" : "var(--fr-black)",
                    cursor: "pointer",
                    display: "inline-flex",
                    alignItems: "center",
                  }}
                >
                  {tState.hidden ? <EyeOff size={12} /> : <Eye size={12} />}
                </button>
              </div>
            </div>
          ))}
        </div>

        {/* Right Scrollable Ruler + Virtualized Track Lanes */}
        <div
          ref={viewportRef}
          data-testid="timeline-scroll-viewport"
          onWheel={handleWheel}
          onScroll={(e) => {
            setScrollLeftPx(e.currentTarget.scrollLeft);
            setVerticalScrollPx(e.currentTarget.scrollTop);
          }}
          style={{
            flex: 1,
            overflowX: "auto",
            overflowY: "auto",
            position: "relative",
            backgroundColor: "var(--fr-cream)",
          }}
        >
          <div style={{ width: `${totalContentW}px`, position: "relative", minHeight: "100%" }}>
            {/* Time Ruler (click & scrub) */}
            <div
              role="slider"
              aria-label="Timeline playhead position"
              aria-valuemin={0}
              aria-valuemax={Math.round(durationSec * 10) / 10}
              aria-valuenow={Math.round((playheadUs / 1_000_000) * 10) / 10}
              tabIndex={0}
              onPointerDown={(e) => {
                setIsScrubbing(true);
                onSeekUs(clientXToTimeUs(e.clientX));
              }}
              onKeyDown={(e) => {
                if (e.key === "ArrowLeft") {
                  e.preventDefault();
                  onSeekUs(Math.max(0, playheadUs - (e.shiftKey ? 1_000_000 : 100_000)));
                } else if (e.key === "ArrowRight") {
                  e.preventDefault();
                  onSeekUs(Math.min(durationUs, playheadUs + (e.shiftKey ? 1_000_000 : 100_000)));
                }
              }}
              style={{
                height: `${RULER_H}px`,
                borderBottom: "var(--fr-border-thin)",
                backgroundColor: "var(--fr-cream-2)",
                position: "sticky",
                top: 0,
                zIndex: 4,
                cursor: "ew-resize",
                userSelect: "none",
              }}
            >
              {ticks.map((tk) => (
                <div
                  key={tk.sec}
                  style={{
                    position: "absolute",
                    left: `${tk.x}px`,
                    bottom: 0,
                    height: "14px",
                    borderLeft: "2px solid var(--fr-black)",
                    paddingLeft: "4px",
                    fontSize: "0.7rem",
                    fontWeight: 700,
                    fontVariantNumeric: "tabular-nums",
                    pointerEvents: "none",
                  }}
                >
                  {tk.label}
                </div>
              ))}
            </div>

            {/* Track Rows */}
            <div role="listbox" aria-label="Timeline tracks and items">
              {renderedTracks.map(({ track, tState, isRowVisible, visItems, visCaps, paintItems }) => (
                <div
                  key={track.id}
                  style={{
                    height: `${TRACK_ROW_H}px`,
                    borderBottom: "1px solid var(--fr-black)",
                    position: "relative",
                    opacity: tState.hidden ? 0.35 : 1,
                    backgroundColor: "var(--fr-cream)",
                  }}
                >
                  {isRowVisible && track.type !== "caption" && (
                    <>
                      {/* Fixed viewport-sized offscreen worker canvas pinned to scrollLeftPx */}
                      <div
                        style={{
                          position: "sticky",
                          left: 0,
                          width: `${viewportW}px`,
                          height: `${TRACK_ROW_H}px`,
                          pointerEvents: "none",
                        }}
                      >
                        <TrackLaneCanvas
                          trackId={track.id}
                          trackType={track.type}
                          width={viewportW}
                          height={TRACK_ROW_H}
                          items={paintItems}
                          assetMedia={assetMedia}
                        />
                      </div>
                      {/* Accessible focusable interactive overlays ONLY for items in viewport window */}
                      {visItems.map((it) => {
                        const left = (it.start_us / 1_000_000) * pxPerSec;
                        const width = Math.max(8, (it.duration_us / 1_000_000) * pxPerSec);
                        const isSel = selectedId === it.id;
                        return (
                          <div
                            key={it.id}
                            role="option"
                            aria-selected={isSel}
                            aria-label={`${track.name} item ${it.id} (${(it.start_us / 1_000_000).toFixed(1)}s–${((it.start_us + it.duration_us) / 1_000_000).toFixed(1)}s)`}
                            tabIndex={0}
                            onClick={() => onSelect(it.id)}
                            onKeyDown={(e) => {
                              if (e.key === "Enter" || e.key === " ") {
                                e.preventDefault();
                                onSelect(it.id);
                              }
                            }}
                            style={{
                              position: "absolute",
                              left: `${left}px`,
                              top: "4px",
                              width: `${width}px`,
                              height: `${TRACK_ROW_H - 8}px`,
                              border: isSel ? "3px solid var(--fr-pink)" : "2px solid transparent",
                              cursor: "pointer",
                              boxSizing: "border-box",
                            }}
                          />
                        );
                      })}
                    </>
                  )}

                  {/* Caption Track Items rendered directly in viewport window with legible text */}
                  {isRowVisible &&
                    track.type === "caption" &&
                    visCaps.map((cap) => {
                      const left = (cap.start_us / 1_000_000) * pxPerSec;
                      const width = Math.max(24, ((cap.end_us - cap.start_us) / 1_000_000) * pxPerSec);
                      const text = cap.words.map((w) => w.text).join(" ");
                      const isSel = selectedId === cap.id;
                      return (
                        <button
                          key={cap.id}
                          type="button"
                          role="option"
                          aria-selected={isSel}
                          aria-label={`Caption ${text}`}
                          onClick={() => {
                            onSelect(cap.id);
                            onSeekUs(cap.start_us);
                          }}
                          style={{
                            position: "absolute",
                            left: `${left}px`,
                            top: "8px",
                            width: `${width}px`,
                            height: `${TRACK_ROW_H - 16}px`,
                            border: isSel ? "3px solid var(--fr-pink)" : "2px solid var(--fr-black)",
                            backgroundColor: isSel ? "var(--fr-pink-soft)" : "var(--fr-cream-2)",
                            color: "var(--fr-black)",
                            padding: "2px 6px",
                            fontSize: "0.75rem",
                            fontWeight: 700,
                            textAlign: "left",
                            whiteSpace: "nowrap",
                            overflow: "hidden",
                            textOverflow: "ellipsis",
                            cursor: "pointer",
                            boxShadow: "2px 2px 0 var(--fr-black)",
                          }}
                        >
                          {text || "(caption)"}
                        </button>
                      );
                    })}
                </div>
              ))}
            </div>

            {/* Pink-headed Playhead spanning ruler + all tracks */}
            <div
              aria-hidden="true"
              style={{
                position: "absolute",
                left: `${playheadX}px`,
                top: 0,
                bottom: 0,
                width: "2px",
                backgroundColor: "var(--fr-pink)",
                pointerEvents: "none",
                zIndex: 6,
              }}
            >
              <div
                style={{
                  position: "sticky",
                  top: 0,
                  marginLeft: "-7px",
                  width: "16px",
                  height: "14px",
                  backgroundColor: "var(--fr-pink)",
                  border: "2px solid var(--fr-black)",
                }}
              />
            </div>
          </div>
        </div>
      </div>
    </section>
  );
}
