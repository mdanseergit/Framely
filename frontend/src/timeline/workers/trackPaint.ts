export interface VisiblePaintItem {
  id: string;
  assetId: string | null;
  kind: "video" | "audio" | "caption" | "overlay" | "text" | "effect";
  x: number;
  w: number;
  sourceInSec: number;
  durationSec: number;
  speed: number;
  label: string;
  aiGenerated: boolean;
}

export interface FilmstripMeta {
  bitmap: ImageBitmap;
  cols: number;
  rows: number;
  tileW: number;
  tileH: number;
  assetDurationSec: number;
}

export function paintTrackLane2D(
  ctx: CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D,
  width: number,
  height: number,
  trackType: VisiblePaintItem["kind"],
  items: VisiblePaintItem[],
  waveforms: Map<string, number[]>,
  filmstrips: Map<string, FilmstripMeta>
) {
  ctx.clearRect(0, 0, width, height);
  if (width <= 0 || height <= 0) return;

  // Subtle cream grid baseline
  ctx.fillStyle = "#FBF3E4";
  ctx.fillRect(0, 0, width, height);

  for (const it of items) {
    const x0 = Math.max(-2, Math.floor(it.x));
    const x1 = Math.min(width + 2, Math.ceil(it.x + it.w));
    const drawW = x1 - x0;
    if (drawW <= 1) continue;

    if (trackType === "video") {
      ctx.fillStyle = "#0B0D0B";
      ctx.fillRect(it.x, 3, Math.max(4, it.w), height - 6);

      const meta = it.assetId ? filmstrips.get(it.assetId) : undefined;
      if (meta && meta.assetDurationSec > 0) {
        const thumbW = Math.round(((height - 10) * meta.tileW) / Math.max(1, meta.tileH));
        const tileStep = Math.max(28, thumbW);
        ctx.save();
        ctx.beginPath();
        ctx.rect(it.x + 2, 5, Math.max(0, it.w - 4), height - 10);
        ctx.clip();

        const startVis = Math.max(it.x, 0);
        const endVis = Math.min(it.x + it.w, width);
        const firstTileOffset = Math.floor((startVis - it.x) / tileStep) * tileStep;
        const totalTiles = Math.max(1, meta.cols * meta.rows);

        for (let px = firstTileOffset; it.x + px < endVis; px += tileStep) {
          const fracLocal = it.w > 0 ? px / it.w : 0;
          const srcSec = it.sourceInSec + fracLocal * it.durationSec * it.speed;
          const tileIdx = Math.min(
            totalTiles - 1,
            Math.max(0, Math.floor((srcSec / meta.assetDurationSec) * totalTiles))
          );
          const col = tileIdx % meta.cols;
          const row = Math.floor(tileIdx / meta.cols);
          ctx.drawImage(
            meta.bitmap,
            col * meta.tileW,
            row * meta.tileH,
            meta.tileW,
            meta.tileH,
            it.x + px,
            5,
            tileStep,
            height - 10
          );
        }
        ctx.restore();
      } else {
        // Filmstrip placeholder bars until sprite arrives
        ctx.fillStyle = "#262825";
        ctx.fillRect(it.x + 2, 5, Math.max(2, it.w - 4), height - 10);
      }
      ctx.strokeStyle = it.aiGenerated ? "#EB64B6" : "#0B0D0B";
      ctx.lineWidth = 2;
      ctx.strokeRect(it.x + 1, 4, Math.max(2, it.w - 2), height - 8);
    } else if (trackType === "audio") {
      ctx.fillStyle = "#F3E7CF";
      ctx.fillRect(it.x, 4, Math.max(4, it.w), height - 8);

      const peaks = it.assetId ? waveforms.get(it.assetId) : undefined;
      ctx.fillStyle = "#0B0D0B";
      const midY = height / 2;
      const maxAmp = (height - 14) / 2;
      const stepPx = 3;
      const startVis = Math.max(it.x + 2, 0);
      const endVis = Math.min(it.x + it.w - 2, width);

      for (let gx = startVis; gx < endVis; gx += stepPx) {
        let amp: number;
        if (peaks && peaks.length > 0) {
          const frac = (gx - it.x) / Math.max(1, it.w);
          const idx = Math.min(peaks.length - 1, Math.max(0, Math.floor(frac * peaks.length)));
          amp = Math.max(0.08, Math.min(1.0, peaks[idx] ?? 0.2));
        } else {
          amp = 0.2 + 0.55 * Math.abs(Math.sin(gx * 0.14));
        }
        const barH = Math.max(2, Math.round(amp * maxAmp * 2));
        ctx.fillRect(gx, Math.round(midY - barH / 2), 2, barH);
      }

      ctx.strokeStyle = "#0B0D0B";
      ctx.lineWidth = 2;
      ctx.strokeRect(it.x + 1, 5, Math.max(2, it.w - 2), height - 10);
    }
  }
}
