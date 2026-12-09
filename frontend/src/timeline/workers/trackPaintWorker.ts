import { paintTrackLane2D, type FilmstripMeta, type VisiblePaintItem } from "./trackPaint.ts";

const canvases = new Map<string, OffscreenCanvas>();
const waveforms = new Map<string, number[]>();
const filmstrips = new Map<string, FilmstripMeta>();

export type TrackWorkerInMsg =
  | { type: "registerCanvas"; trackId: string; canvas: OffscreenCanvas }
  | { type: "resizeCanvas"; trackId: string; width: number; height: number }
  | { type: "unregisterCanvas"; trackId: string }
  | { type: "uploadWaveform"; assetId: string; peaks: number[] }
  | {
      type: "uploadFilmstrip";
      assetId: string;
      bitmap: ImageBitmap;
      cols: number;
      rows: number;
      assetDurationSec: number;
    }
  | {
      type: "paint";
      trackId: string;
      width: number;
      height: number;
      trackType: VisiblePaintItem["kind"];
      items: VisiblePaintItem[];
    };

self.onmessage = (ev: MessageEvent<TrackWorkerInMsg>) => {
  const msg = ev.data;
  if (msg.type === "registerCanvas") {
    canvases.set(msg.trackId, msg.canvas);
    return;
  }
  if (msg.type === "unregisterCanvas") {
    canvases.delete(msg.trackId);
    return;
  }
  if (msg.type === "resizeCanvas") {
    const c = canvases.get(msg.trackId);
    if (c) {
      c.width = Math.max(1, Math.round(msg.width));
      c.height = Math.max(1, Math.round(msg.height));
    }
    return;
  }
  if (msg.type === "uploadWaveform") {
    waveforms.set(msg.assetId, msg.peaks);
    return;
  }
  if (msg.type === "uploadFilmstrip") {
    const prev = filmstrips.get(msg.assetId);
    prev?.bitmap.close();
    filmstrips.set(msg.assetId, {
      bitmap: msg.bitmap,
      cols: Math.max(1, msg.cols),
      rows: Math.max(1, msg.rows),
      tileW: Math.floor(msg.bitmap.width / Math.max(1, msg.cols)),
      tileH: Math.floor(msg.bitmap.height / Math.max(1, msg.rows)),
      assetDurationSec: Math.max(0.5, msg.assetDurationSec),
    });
    return;
  }
  if (msg.type === "paint") {
    const c = canvases.get(msg.trackId);
    if (!c) return;
    if (c.width !== msg.width || c.height !== msg.height) {
      c.width = Math.max(1, Math.round(msg.width));
      c.height = Math.max(1, Math.round(msg.height));
    }
    const ctx = c.getContext("2d");
    if (!ctx) return;
    paintTrackLane2D(ctx, c.width, c.height, msg.trackType, msg.items, waveforms, filmstrips);
  }
};
