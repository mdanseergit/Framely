import type JASSUBType from "jassub";
import type {
  BrowserSupportInfo,
  CompositorSegment,
  CompositorStatusSnapshot,
} from "./types.ts";

export function detectBrowserSupport(forceSingleFallback = false): BrowserSupportInfo {
  const hasVideo = typeof HTMLVideoElement !== "undefined";
  const hasRvfc =
    hasVideo &&
    typeof (HTMLVideoElement.prototype as HTMLVideoElement & { requestVideoFrameCallback?: unknown })
      .requestVideoFrameCallback === "function";
  const hasOffscreenCanvas = typeof OffscreenCanvas !== "undefined";
  const ua = typeof navigator !== "undefined" ? navigator.userAgent : "";
  const isFirefox = /Firefox\//i.test(ua);

  const fallbackMode = forceSingleFallback || !hasRvfc;
  let fallbackReason: string | null = null;
  if (forceSingleFallback) {
    fallbackReason = "Single-video compatibility mode active (reduced multi-track lookahead).";
  } else if (!hasRvfc) {
    fallbackReason =
      "Browser lacks requestVideoFrameCallback; single-video fallback active.";
  }

  return {
    hasRvfc,
    hasOffscreenCanvas,
    isFirefox,
    fallbackMode,
    fallbackReason,
  };
}

export function findSegmentAtTime(
  segments: CompositorSegment[],
  tSec: number
): { index: number; segment: CompositorSegment | null } {
  if (segments.length === 0) return { index: -1, segment: null };
  for (let i = 0; i < segments.length; i++) {
    const seg = segments[i];
    if (tSec < seg.timelineEndSec) {
      return { index: i, segment: seg };
    }
  }
  return { index: segments.length - 1, segment: segments[segments.length - 1] };
}

export function computeFitDrawRect(
  srcW: number,
  srcH: number,
  dstW: number,
  dstH: number,
  fit: "fill" | "fit" | "blur"
): { sx: number; sy: number; sw: number; sh: number; dx: number; dy: number; dw: number; dh: number } {
  if (srcW <= 0 || srcH <= 0 || dstW <= 0 || dstH <= 0) {
    return { sx: 0, sy: 0, sw: srcW, sh: srcH, dx: 0, dy: 0, dw: dstW, dh: dstH };
  }
  const srcAspect = srcW / srcH;
  const dstAspect = dstW / dstH;
  if (fit === "fill") {
    if (srcAspect > dstAspect) {
      const cropW = srcH * dstAspect;
      return {
        sx: (srcW - cropW) / 2,
        sy: 0,
        sw: cropW,
        sh: srcH,
        dx: 0,
        dy: 0,
        dw: dstW,
        dh: dstH,
      };
    } else {
      const cropH = srcW / dstAspect;
      return {
        sx: 0,
        sy: (srcH - cropH) / 2,
        sw: srcW,
        sh: cropH,
        dx: 0,
        dy: 0,
        dw: dstW,
        dh: dstH,
      };
    }
  }
  // "fit" or "blur": preserve entire source centered
  if (srcAspect > dstAspect) {
    const dh = dstW / srcAspect;
    return { sx: 0, sy: 0, sw: srcW, sh: srcH, dx: 0, dy: (dstH - dh) / 2, dw: dstW, dh };
  } else {
    const dw = dstH * srcAspect;
    return { sx: 0, sy: 0, sw: srcW, sh: srcH, dx: (dstW - dw) / 2, dy: 0, dw, dh: dstH };
  }
}

export interface CompositorCallbacks {
  onStatus?: (snap: CompositorStatusSnapshot) => void;
  onTimeUpdate?: (tSec: number) => void;
}

/**
 * Pooled HTML5 + Canvas 2D + Web Audio + lazy-loaded JASSUB preview compositor
 * promoted from `SpikePreview` for Slice 1+ editorial timeline playback.
 */
export class PreviewCompositor {
  private canvas: HTMLCanvasElement;
  private subHost: HTMLElement | null;
  private vPool: [HTMLVideoElement, HTMLVideoElement];
  private activeSlot = 0;
  private segments: CompositorSegment[] = [];
  private durationSec = 0;
  private currentTimeSec = 0;
  private playing = false;
  private showSafeZone = false;
  private muted = false;

  private audioCtx: AudioContext | null = null;
  private gainNodes: [GainNode | null, GainNode | null] = [null, null];
  private jassub: JASSUBType | null = null;
  private jassubReady = false;
  private subCanvas: HTMLCanvasElement | null = null;
  private assContent = "";
  private destroyed = false;

  private rafId: number | null = null;
  private watchdogId: ReturnType<typeof setInterval> | null = null;
  private clockAnchorAc = 0;
  private clockAnchorPerf = 0;
  private playStartTimelineSec = 0;
  private useAcClock = false;
  private activeSegIdx = -1;
  private prefetchedSegIdx = -1;
  private prerolledSegIdx = -1;

  private renderedFrames = 0;
  private droppedFrames = 0;
  private lastDrawMs = 0;

  private support: BrowserSupportInfo;
  private callbacks: CompositorCallbacks;

  constructor(
    canvas: HTMLCanvasElement,
    subHost: HTMLElement | null,
    callbacks: CompositorCallbacks = {},
    forceFallback = false
  ) {
    this.canvas = canvas;
    this.subHost = subHost;
    this.callbacks = callbacks;
    this.support = detectBrowserSupport(forceFallback);

    const makeHiddenVideo = () => {
      const v = document.createElement("video");
      v.playsInline = true;
      v.preload = "auto";
      v.crossOrigin = "anonymous";
      v.muted = true; // Web Audio graph handles audible unmuted gain cleanly once unlocked
      v.style.display = "none";
      v.addEventListener("loadeddata", () => {
        if (!this.destroyed && !this.playing && this.vPool[this.activeSlot] === v) {
          this.drawFrameAt(this.currentTimeSec);
          this.emitStatus();
        }
      });
      return v;
    };
    this.vPool = [makeHiddenVideo(), makeHiddenVideo()];
    this.emitStatus();
  }

  getSupport(): BrowserSupportInfo {
    return this.support;
  }

  setSafeZone(enabled: boolean) {
    this.showSafeZone = enabled;
    this.drawFrameAt(this.currentTimeSec);
  }

  setMuted(muted: boolean) {
    this.muted = muted;
    if (this.gainNodes[0] && this.gainNodes[1] && this.audioCtx) {
      const t = this.audioCtx.currentTime;
      if (muted) {
        this.gainNodes[0].gain.setTargetAtTime(0, t, 0.015);
        this.gainNodes[1].gain.setTargetAtTime(0, t, 0.015);
      } else {
        const gActive = this.gainNodes[this.activeSlot];
        const seg = findSegmentAtTime(this.segments, this.currentTimeSec).segment;
        if (gActive) gActive.gain.setTargetAtTime(seg?.volume ?? 1.0, t, 0.015);
      }
    }
  }

  setSegments(segments: CompositorSegment[], durationSec: number) {
    this.segments = [...segments].sort((a, b) => a.timelineStartSec - b.timelineStartSec);
    this.durationSec = Math.max(0.2, durationSec);
    if (this.segments.length > 0 && !this.vPool[0].src) {
      this.vPool[0].src = this.segments[0].src;
    }
  }

  async setAssContent(assContent: string) {
    if (assContent === this.assContent && this.jassub) return;
    this.assContent = assContent;
    if (!this.subHost || typeof window === "undefined") return;

    if (!this.jassub) {
      const subCanvas = document.createElement("canvas");
      subCanvas.width = this.canvas.width;
      subCanvas.height = this.canvas.height;
      subCanvas.style.cssText = "width:100%;height:100%;display:block;pointer-events:none;";
      this.subHost.replaceChildren(subCanvas);
      this.subCanvas = subCanvas;

      try {
        const { default: JASSUB } = await import("jassub");
        if (this.destroyed) return;
        const sub = new JASSUB({
          canvas: subCanvas,
          subContent: assContent || "[Script Info]\nScriptType: v4.00+\n[Events]\n",
        });
        await sub.ready;
        if (this.destroyed) {
          sub.destroy().catch(() => {});
          return;
        }
        this.jassub = sub;
        this.jassubReady = true;
        await sub.resize(true, this.canvas.width, this.canvas.height).catch(() => {});
        await this.renderCaptionAt(this.currentTimeSec);
        this.emitStatus();
      } catch {
        this.jassubReady = false;
      }
    } else if (this.jassubReady) {
      await Promise.resolve(this.jassub.renderer.setTrack(assContent)).catch(() => {});
      await this.renderCaptionAt(this.currentTimeSec);
    }
  }

  async unlockAudio(): Promise<boolean> {
    if (typeof window === "undefined") return false;
    if (!this.audioCtx) {
      const AC =
        window.AudioContext ||
        (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
      if (!AC) return false;
      const ac = new AC();
      const wire = (el: HTMLVideoElement, initial: number) => {
        try {
          el.muted = false;
          const src = ac.createMediaElementSource(el);
          const gain = ac.createGain();
          gain.gain.value = initial;
          src.connect(gain).connect(ac.destination);
          return gain;
        } catch {
          return null;
        }
      };
      this.gainNodes = [wire(this.vPool[0], 1.0), wire(this.vPool[1], 0.0)];
      this.audioCtx = ac;
    }
    try {
      if (this.audioCtx.state === "suspended") {
        await Promise.race([
          this.audioCtx.resume(),
          new Promise<void>((r) => setTimeout(r, 250)),
        ]);
      }
    } catch {
      /* blocked without user gesture */
    }
    const unlocked = this.audioCtx.state === "running";
    this.emitStatus();
    return unlocked;
  }

  async seek(tSec: number) {
    const target = Math.max(0, Math.min(this.durationSec, tSec));
    this.currentTimeSec = target;
    const { index, segment } = findSegmentAtTime(this.segments, target);
    this.activeSegIdx = index;

    if (segment) {
      const vMain = this.vPool[this.activeSlot];
      const localOff = segment.sourceInSec + (target - segment.timelineStartSec) * segment.speed;
      if (!vMain.src || !vMain.src.endsWith(segment.src)) {
        vMain.src = segment.src;
      }
      vMain.playbackRate = segment.speed;
      await this.waitSeeked(vMain, localOff);
    }
    this.drawFrameAt(target);
    await this.renderCaptionAt(target);
    this.callbacks.onTimeUpdate?.(target);
    this.emitStatus();
  }

  async play() {
    if (this.playing || this.segments.length === 0) return;
    await this.unlockAudio();
    const startT = this.currentTimeSec >= this.durationSec - 0.05 ? 0 : this.currentTimeSec;
    await this.seek(startT);

    const ac = this.audioCtx;
    this.useAcClock = Boolean(ac && ac.state === "running");
    this.clockAnchorAc = ac ? ac.currentTime : 0;
    this.clockAnchorPerf = performance.now();
    this.playStartTimelineSec = startT;
    this.playing = true;
    this.prefetchedSegIdx = -1;
    this.prerolledSegIdx = -1;

    const vActive = this.vPool[this.activeSlot];
    await Promise.race([
      vActive.play().catch(() => {}),
      new Promise<void>((r) => setTimeout(r, 800)),
    ]);

    // Drive pixel-fresh video composite draws via requestVideoFrameCallback where supported
    const attachRvfc = (slot: 0 | 1) => {
      const v = this.vPool[slot] as HTMLVideoElement & {
        requestVideoFrameCallback?: (cb: () => void) => number;
      };
      if (!v.requestVideoFrameCallback) return;
      const tick = () => {
        if (!this.playing || this.destroyed) return;
        if (this.activeSlot === slot) {
          this.drawFrameAt(this.currentTimeSec);
        }
        v.requestVideoFrameCallback?.(tick);
      };
      v.requestVideoFrameCallback(tick);
    };
    attachRvfc(0);
    if (!this.support.fallbackMode) attachRvfc(1);

    this.watchdogId = setInterval(() => {
      if (!this.playing) return;
      const wallT = this.playStartTimelineSec + (performance.now() - this.clockAnchorPerf) / 1000;
      if (wallT >= this.durationSec) {
        this.pause();
        this.currentTimeSec = 0;
        this.callbacks.onTimeUpdate?.(0);
        this.emitStatus();
      }
    }, 200);

    const step = () => {
      if (!this.playing || this.destroyed) return;
      const acNow = this.audioCtx;
      const elapsed =
        this.useAcClock && acNow && acNow.state === "running"
          ? acNow.currentTime - this.clockAnchorAc
          : (performance.now() - this.clockAnchorPerf) / 1000;
      const tSec = this.playStartTimelineSec + Math.max(0, elapsed);
      if (tSec >= this.durationSec) {
        this.pause();
        this.currentTimeSec = this.durationSec;
        this.drawFrameAt(this.durationSec);
        this.callbacks.onTimeUpdate?.(this.durationSec);
        this.emitStatus();
        return;
      }

      this.currentTimeSec = tSec;
      const { index, segment } = findSegmentAtTime(this.segments, tSec);

      // Pooled next-segment pre-seek (1.8s) + 90ms preroll (when not in single-video fallback)
      if (!this.support.fallbackMode && index >= 0 && index + 1 < this.segments.length && segment) {
        const nextIdx = index + 1;
        const nextSeg = this.segments[nextIdx];
        const standby = this.vPool[1 - this.activeSlot];
        const timeToCut = segment.timelineEndSec - tSec;
        if (timeToCut <= 1.8 && this.prefetchedSegIdx !== nextIdx) {
          this.prefetchedSegIdx = nextIdx;
          if (!standby.src.endsWith(nextSeg.src)) standby.src = nextSeg.src;
          standby.pause();
          standby.playbackRate = nextSeg.speed;
          standby.currentTime = nextSeg.sourceInSec;
        }
        if (timeToCut <= 0.09 && this.prerolledSegIdx !== nextIdx) {
          this.prerolledSegIdx = nextIdx;
          standby.play().catch(() => {});
        }
      }

      // Switch cut cleanly at boundary
      if (index !== this.activeSegIdx && segment) {
        if (this.support.fallbackMode) {
          const vSingle = this.vPool[0];
          if (!vSingle.src.endsWith(segment.src)) vSingle.src = segment.src;
          vSingle.playbackRate = segment.speed;
          vSingle.currentTime = segment.sourceInSec;
          vSingle.play().catch(() => {});
          this.activeSegIdx = index;
        } else {
          const prevVid = this.vPool[this.activeSlot];
          prevVid.pause();
          this.activeSlot = 1 - this.activeSlot;
          this.activeSegIdx = index;
          const nextVid = this.vPool[this.activeSlot];
          if (nextVid.paused) nextVid.play().catch(() => {});
          if (acNow && this.gainNodes[0] && this.gainNodes[1]) {
            const gOn = this.gainNodes[this.activeSlot];
            const gOff = this.gainNodes[1 - this.activeSlot];
            gOff?.gain.setTargetAtTime(0, acNow.currentTime, 0.015);
            gOn?.gain.setTargetAtTime(this.muted ? 0 : segment.volume, acNow.currentTime, 0.015);
          }
        }
      }

      const activeVid = this.vPool[this.activeSlot];
      if (activeVid.readyState < 2) {
        this.droppedFrames += 1;
      }
      this.drawFrameAt(tSec);
      if (this.renderedFrames % 2 === 0) {
        void this.renderCaptionAt(tSec);
      }
      this.callbacks.onTimeUpdate?.(tSec);
      this.rafId = requestAnimationFrame(step);
    };
    this.rafId = requestAnimationFrame(step);
    this.emitStatus();
  }

  pause() {
    this.playing = false;
    if (this.rafId !== null) {
      cancelAnimationFrame(this.rafId);
      this.rafId = null;
    }
    if (this.watchdogId !== null) {
      clearInterval(this.watchdogId);
      this.watchdogId = null;
    }
    this.vPool[0].pause();
    this.vPool[1].pause();
    this.emitStatus();
  }

  destroy() {
    this.destroyed = true;
    this.pause();
    this.jassub?.destroy().catch(() => {});
    this.jassub = null;
    this.subCanvas?.remove();
    this.vPool[0].src = "";
    this.vPool[1].src = "";
    this.audioCtx?.close().catch(() => {});
    this.audioCtx = null;
  }

  private waitSeeked(v: HTMLVideoElement, targetSec: number): Promise<void> {
    return new Promise((resolve) => {
      if (Math.abs(v.currentTime - targetSec) < 0.04 && v.readyState >= 2) {
        resolve();
        return;
      }
      const done = () => {
        v.removeEventListener("seeked", done);
        v.removeEventListener("loadeddata", done);
        resolve();
      };
      v.addEventListener("seeked", done, { once: true });
      v.addEventListener("loadeddata", done, { once: true });
      try {
        v.currentTime = targetSec;
      } catch {
        resolve();
        return;
      }
      setTimeout(done, 1500);
    });
  }

  private drawFrameAt(tSec: number) {
    const ctx = this.canvas.getContext("2d");
    if (!ctx) return;
    const t0 = performance.now();
    const { width: W, height: H } = this.canvas;
    ctx.fillStyle = "#0B0D0B";
    ctx.fillRect(0, 0, W, H);

    const v = this.vPool[this.activeSlot];
    const { segment } = findSegmentAtTime(this.segments, tSec);
    if (v && v.readyState >= 2 && v.videoWidth > 0 && v.videoHeight > 0) {
      const rect = computeFitDrawRect(
        v.videoWidth,
        v.videoHeight,
        W,
        H,
        segment?.fit || "fill"
      );
      ctx.drawImage(v, rect.sx, rect.sy, rect.sw, rect.sh, rect.dx, rect.dy, rect.dw, rect.dh);
    }

    if (this.showSafeZone) {
      ctx.save();
      ctx.strokeStyle = "#EB64B6";
      ctx.lineWidth = 2;
      ctx.setLineDash([8, 6]);
      // Safe UI bounds for Shorts/Reels/TikTok chrome
      const marginX = Math.round(W * 0.07);
      const topY = Math.round(H * 0.10);
      const botY = Math.round(H * 0.24);
      ctx.strokeRect(marginX, topY, W - marginX * 2, H - topY - botY);
      ctx.restore();
    }
    this.lastDrawMs = Math.round((performance.now() - t0) * 100) / 100;
    this.renderedFrames += 1;
  }

  private async renderCaptionAt(tSec: number) {
    if (!this.jassub || !this.jassubReady) return;
    await Promise.race([
      this.jassub
        .manualRender({
          mediaTime: tSec,
          expectedDisplayTime: performance.now(),
          width: this.canvas.width,
          height: this.canvas.height,
        })
        .catch(() => {}),
      new Promise<void>((r) => setTimeout(r, 350)),
    ]);
  }

  private emitStatus() {
    this.callbacks.onStatus?.({
      playing: this.playing,
      currentTimeSec: this.currentTimeSec,
      durationSec: this.durationSec,
      audioBlocked: Boolean(this.audioCtx && this.audioCtx.state !== "running"),
      jassubReady: this.jassubReady,
      fallbackMode: this.support.fallbackMode,
      fallbackReason: this.support.fallbackReason,
      renderedFrames: this.renderedFrames,
      droppedFrames: this.droppedFrames,
      lastDrawMs: this.lastDrawMs,
    });
  }
}
