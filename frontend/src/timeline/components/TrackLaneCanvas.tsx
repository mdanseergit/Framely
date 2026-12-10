import { useEffect, useRef, useState } from "react";
import {
  paintTrackLane2D,
  type FilmstripMeta,
  type VisiblePaintItem,
} from "../workers/trackPaint.ts";
import type { TrackWorkerInMsg } from "../workers/trackPaintWorker.ts";

// Shared singleton paint worker across track rows (with main-thread fallback if OffscreenCanvas throws)
let sharedWorker: Worker | null = null;
let workerFailed = false;
const uploadedWaveforms = new Set<string>();
const uploadedFilmstrips = new Set<string>();
const mainWaveforms = new Map<string, number[]>();
const mainFilmstrips = new Map<string, FilmstripMeta>();

function getWorker(): Worker | null {
  if (workerFailed || typeof Worker === "undefined") return null;
  if (!sharedWorker) {
    try {
      sharedWorker = new Worker(
        new URL("../workers/trackPaintWorker.ts", import.meta.url),
        { type: "module" }
      );
    } catch {
      workerFailed = true;
      return null;
    }
  }
  return sharedWorker;
}

export interface TrackAssetMedia {
  assetId: string;
  peaks?: number[];
  filmstripUrl?: string;
  filmstripCols?: number;
  filmstripRows?: number;
  assetDurationSec?: number;
}

interface TrackLaneCanvasProps {
  trackId: string;
  trackType: VisiblePaintItem["kind"];
  width: number;
  height: number;
  items: VisiblePaintItem[];
  assetMedia: Record<string, TrackAssetMedia>;
}

export function TrackLaneCanvas({
  trackId,
  trackType,
  width,
  height,
  items,
  assetMedia,
}: TrackLaneCanvasProps) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const offscreenTransferredRef = useRef(false);
  const [paintSeq, setPaintSeq] = useState(0);

  // Register canvas with worker once (strict-mode safe via fresh element or fallback)
  useEffect(() => {
    const c = canvasRef.current;
    if (!c) return;
    const worker = getWorker();
    const canTransfer =
      worker &&
      typeof (c as HTMLCanvasElement & { transferControlToOffscreen?: () => OffscreenCanvas })
        .transferControlToOffscreen === "function";

    if (worker && canTransfer && !offscreenTransferredRef.current) {
      try {
        const off = c.transferControlToOffscreen();
        offscreenTransferredRef.current = true;
        const msg: TrackWorkerInMsg = { type: "registerCanvas", trackId, canvas: off };
        worker.postMessage(msg, [off]);
        return () => {
          worker.postMessage({ type: "unregisterCanvas", trackId } satisfies TrackWorkerInMsg);
        };
      } catch {
        // React StrictMode re-run cleanly falls back to main-thread 2D canvas
        offscreenTransferredRef.current = true;
      }
    }
    return undefined;
  }, [trackId]);

  // Upload newly seen waveforms & filmstrip bitmaps once per asset
  useEffect(() => {
    const worker = getWorker();
    for (const [assetId, media] of Object.entries(assetMedia)) {
      if (media.peaks && media.peaks.length > 0 && !uploadedWaveforms.has(assetId)) {
        uploadedWaveforms.add(assetId);
        mainWaveforms.set(assetId, media.peaks);
        worker?.postMessage({
          type: "uploadWaveform",
          assetId,
          peaks: media.peaks,
        } satisfies TrackWorkerInMsg);
      }
      if (
        media.filmstripUrl &&
        !uploadedFilmstrips.has(assetId) &&
        typeof createImageBitmap === "function"
      ) {
        uploadedFilmstrips.add(assetId);
        fetch(media.filmstripUrl)
          .then((r) => (r.ok ? r.blob() : null))
          .then((blob) => (blob ? createImageBitmap(blob) : null))
          .then((bitmap) => {
            if (!bitmap) return;
            const cols = media.filmstripCols || 10;
            const rows = media.filmstripRows || 1;
            const dur = media.assetDurationSec || 5;
            mainFilmstrips.set(assetId, {
              bitmap,
              cols,
              rows,
              tileW: Math.floor(bitmap.width / Math.max(1, cols)),
              tileH: Math.floor(bitmap.height / Math.max(1, rows)),
              assetDurationSec: dur,
            });
            if (worker) {
              // Clone a bitmap so main-thread fallback also stays valid
              createImageBitmap(bitmap).then((workerBmp) => {
                worker.postMessage(
                  {
                    type: "uploadFilmstrip",
                    assetId,
                    bitmap: workerBmp,
                    cols,
                    rows,
                    assetDurationSec: dur,
                  } satisfies TrackWorkerInMsg,
                  [workerBmp]
                );
                setPaintSeq((s) => s + 1);
              }).catch(() => {});
            } else {
              setPaintSeq((s) => s + 1);
            }
          })
          .catch(() => {});
      }
    }
  }, [assetMedia]);

  // Paint visible viewport items cleanly via worker or fallback
  useEffect(() => {
    const c = canvasRef.current;
    if (!c || width <= 0 || height <= 0) return;
    const worker = getWorker();
    if (worker && offscreenTransferredRef.current) {
      try {
        worker.postMessage({
          type: "paint",
          trackId,
          width: Math.round(width),
          height: Math.round(height),
          trackType,
          items,
        } satisfies TrackWorkerInMsg);
        return;
      } catch {
        /* fallback */
      }
    }
    if (c.width !== Math.round(width)) c.width = Math.round(width);
    if (c.height !== Math.round(height)) c.height = Math.round(height);
    const ctx = c.getContext("2d");
    if (ctx) {
      paintTrackLane2D(ctx, c.width, c.height, trackType, items, mainWaveforms, mainFilmstrips);
    }
  }, [trackId, trackType, width, height, items, assetMedia, paintSeq]);

  return (
    <canvas
      ref={canvasRef}
      width={Math.max(1, Math.round(width))}
      height={Math.max(1, Math.round(height))}
      aria-hidden="true"
      style={{
        display: "block",
        width: `${Math.max(1, width)}px`,
        height: `${Math.max(1, height)}px`,
        pointerEvents: "none",
      }}
    />
  );
}
