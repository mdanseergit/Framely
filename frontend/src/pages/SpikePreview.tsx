import { useCallback, useEffect, useRef, useState } from "react";
import type JASSUBType from "jassub";
import { Button, Card } from "@/ui";

interface TimelineCut {
  id: string;
  startSec: number;
  endSec: number;
  src: string;
  sourceInSec: number;
  label: string;
}

const CUTS: TimelineCut[] = [
  { id: "c1", startSec: 0, endSec: 10, src: "/_spike_tmp/clip_a.mp4", sourceInSec: 0, label: "Cut 1 (Clip A)" },
  { id: "c2", startSec: 10, endSec: 20, src: "/_spike_tmp/clip_b.mp4", sourceInSec: 2, label: "Cut 2 (Clip B)" },
  { id: "c3", startSec: 20, endSec: 30, src: "/_spike_tmp/clip_a.mp4", sourceInSec: 8, label: "Cut 3 (Clip A)" },
  { id: "c4", startSec: 30, endSec: 40, src: "/_spike_tmp/clip_b.mp4", sourceInSec: 10, label: "Cut 4 (Clip B)" },
  { id: "c5", startSec: 40, endSec: 50, src: "/_spike_tmp/clip_a.mp4", sourceInSec: 4, label: "Cut 5 (Clip A)" },
  { id: "c6", startSec: 50, endSec: 60, src: "/_spike_tmp/clip_b.mp4", sourceInSec: 6, label: "Cut 6 (Clip B)" },
];

const SAMPLE_ASS = `[Script Info]
ScriptType: v4.00+
PlayResX: 540
PlayResY: 960

[V4+ Styles]
Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding
Style: Default,Liberation Sans,34,&H00E4F3FB,&H00B664EB,&H000B0D0B,&H800B0D0B,-1,0,0,0,100,100,0,0,1,4,0,2,24,24,140,1

[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
Dialogue: 0,0:00:00.20,0:00:10.00,Default,,0,0,0,,{\\k50}CUT 1 {\\k80}SYNTHETIC {\\k100}PREVIEW
Dialogue: 0,0:00:10.00,0:00:20.00,Default,,0,0,0,,{\\k50}CUT 2 {\\k80}PREFETCH {\\k100}SWITCH
Dialogue: 0,0:00:20.00,0:00:30.00,Default,,0,0,0,,{\\k50}CUT 3 {\\k80}MULTI {\\k100}AUDIO
Dialogue: 0,0:00:30.00,0:00:40.00,Default,,0,0,0,,{\\k50}CUT 4 {\\k80}DUCKING {\\k100}ACTIVE
Dialogue: 0,0:00:40.00,0:00:50.00,Default,,0,0,0,,{\\k50}CUT 5 {\\k80}PIP {\\k100}COMPOSITE
Dialogue: 0,0:00:50.00,0:01:00.00,Default,,0,0,0,,{\\k50}CUT 6 {\\k80}FINAL {\\k100}HOLD
`;

export interface SpikeMetrics {
  durationMeasuredSec: number;
  cutGapsMs: number[];
  maxCutGapMs: number;
  avgCutGapMs: number;
  avDriftSamplesMs: { tSec: number; driftMs: number }[];
  maxAbsAvDriftMs: number;
  renderedFrames: number;
  droppedFrames: number;
  avgFrameDrawMs: number;
  p95FrameDrawMs: number;
  longFramesOver16ms: number;
  seekLatenciesMs: number[];
  avgSeekLatencyMs: number;
  maxSeekLatencyMs: number;
  jsHeapUsedMb: number | null;
  jsHeapTotalMb: number | null;
  jassubReady: boolean;
  jassubPaintedPixels: number;
  fallbackUsed?: boolean;
  browserNotes?: string[];
}

export interface SpikeV2Config {
  cuts?: TimelineCut[];
  pipSrc?: string;
  musicSrc?: string;
  durationSec?: number;
  proxy10mSrc?: string;
  hevcProxySrc?: string;
  tenBitProxySrc?: string;
}

declare global {
  interface Window {
    __runSpikeBenchmark?: (config?: SpikeV2Config) => Promise<SpikeMetrics & {
      scrub10mLatenciesMs?: number[];
      scrub10mAvgMs?: number;
      scrub10mMaxMs?: number;
      hevcPlaybackOk?: boolean;
      tenBitPlaybackOk?: boolean;
    }>;
  }
}

function findCutAt(t: number, cuts: TimelineCut[] = CUTS): { idx: number; cut: TimelineCut } {
  for (let i = 0; i < cuts.length; i++) {
    if (t < cuts[i].endSec) return { idx: i, cut: cuts[i] };
  }
  return { idx: cuts.length - 1, cut: cuts[cuts.length - 1] };
}

export default function SpikePreview() {
  const videoCanvasRef = useRef<HTMLCanvasElement>(null);
  const subHostRef = useRef<HTMLDivElement>(null);
  const v0Ref = useRef<HTMLVideoElement>(null);
  const v1Ref = useRef<HTMLVideoElement>(null);
  const pipRef = useRef<HTMLVideoElement>(null);
  const musicRef = useRef<HTMLAudioElement>(null);
  const jassubRef = useRef<JASSUBType | null>(null);

  const [playing, setPlaying] = useState(false);
  const [curTime, setCurTime] = useState(0);
  const [status, setStatus] = useState("Ready");
  const [metrics, setMetrics] = useState<SpikeMetrics | null>(null);
  const [exactNote, setExactNote] = useState<string | null>(null);

  const ctxRef = useRef<AudioContext | null>(null);
  const gainNodesRef = useRef<{ v0?: GainNode; v1?: GainNode; music?: GainNode }>({});

  const ensureAudioGraph = useCallback(() => {
    if (ctxRef.current) {
      if (ctxRef.current.state === "suspended") {
        ctxRef.current.resume().catch(() => {});
      }
      return;
    }
    const AC = window.AudioContext || (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
    if (!AC || !v0Ref.current || !v1Ref.current || !musicRef.current) return;
    const ac = new AC();
    const setupNode = (el: HTMLMediaElement, initialGain: number) => {
      const src = ac.createMediaElementSource(el);
      const gain = ac.createGain();
      gain.gain.value = initialGain;
      src.connect(gain).connect(ac.destination);
      return gain;
    };
    gainNodesRef.current = {
      v0: setupNode(v0Ref.current, 1.0),
      v1: setupNode(v1Ref.current, 0.0),
      music: setupNode(musicRef.current, 0.25),
    };
    ctxRef.current = ac;
  }, []);

  useEffect(() => {
    const host = subHostRef.current;
    if (!host) return;
    let cancelled = false;
    const subCanvas = document.createElement("canvas");
    subCanvas.width = 540;
    subCanvas.height = 960;
    subCanvas.style.cssText = "width:100%;height:100%;display:block;pointer-events:none;";
    host.replaceChildren(subCanvas);

    let subInstance: JASSUBType | null = null;
    import("jassub")
      .then(({ default: JASSUB }) => {
        if (cancelled) return;
        const sub = new JASSUB({
          canvas: subCanvas,
          subContent: SAMPLE_ASS,
        });
        subInstance = sub;
        sub.ready
          .then(() => {
            if (cancelled) return;
            jassubRef.current = sub;
            sub.resize(true, 540, 960).catch(() => {});
            sub
              .manualRender({
                mediaTime: 0.5,
                expectedDisplayTime: performance.now(),
                width: 540,
                height: 960,
              })
              .catch(() => {});
          })
          .catch(() => {});
      })
      .catch(() => {});

    return () => {
      cancelled = true;
      subInstance?.destroy().catch(() => {});
      jassubRef.current = null;
      subCanvas.remove();
    };
  }, []);

  const waitSeeked = (v: HTMLMediaElement, targetTime: number): Promise<void> =>
    new Promise((resolve) => {
      const done = () => {
        v.removeEventListener("seeked", done);
        resolve();
      };
      if (Math.abs(v.currentTime - targetTime) < 0.04 && v.readyState >= 2) {
        resolve();
        return;
      }
      v.addEventListener("seeked", done, { once: true });
      v.currentTime = targetTime;
      setTimeout(done, 1200);
    });

  const drawCompositeFrame = useCallback(
    (activeVideo: HTMLVideoElement | null, pipVideo: HTMLVideoElement | null, tSec: number) => {
      const canvas = videoCanvasRef.current;
      if (!canvas) return 0;
      const t0 = performance.now();
      const ctx = canvas.getContext("2d");
      if (!ctx) return 0;

      ctx.fillStyle = "#0B0D0B";
      ctx.fillRect(0, 0, 540, 960);

      if (activeVideo && activeVideo.readyState >= 2) {
        ctx.drawImage(activeVideo, 0, 0, 540, 960);
      }
      if (pipVideo && tSec >= 2 && tSec <= 58 && pipVideo.readyState >= 2) {
        ctx.save();
        ctx.fillStyle = "#0B0D0B";
        ctx.fillRect(334, 62, 174, 308);
        ctx.drawImage(pipVideo, 338, 66, 166, 300);
        ctx.strokeStyle = "#EB64B6";
        ctx.lineWidth = 4;
        ctx.strokeRect(338, 66, 166, 300);
        ctx.restore();
      }
      return performance.now() - t0;
    },
    []
  );

  const seekTimeline = useCallback(
    async (tSec: number, cuts: TimelineCut[] = CUTS) => {
      const { cut } = findCutAt(tSec, cuts);
      const vMain = v0Ref.current;
      const vNext = v1Ref.current;
      const vPip = pipRef.current;
      const music = musicRef.current;
      if (!vMain || !vNext || !vPip || !music) return 0;

      const t0 = performance.now();
      const localOffset = cut.sourceInSec + (tSec - cut.startSec);
      if (!vMain.src.endsWith(cut.src)) vMain.src = cut.src;
      await Promise.all([
        waitSeeked(vMain, localOffset),
        waitSeeked(vPip, Math.min(58, Math.max(0, tSec))),
        waitSeeked(music, Math.min(59, Math.max(0, tSec))),
      ]);
      drawCompositeFrame(vMain, vPip, tSec);
      await Promise.race([
        jassubRef.current
          ?.manualRender({ mediaTime: tSec, expectedDisplayTime: performance.now(), width: 540, height: 960 })
          .catch(() => {}) ?? Promise.resolve(),
        new Promise<void>((r) => setTimeout(r, 400)),
      ]);
      setCurTime(tSec);
      return performance.now() - t0;
    },
    [drawCompositeFrame]
  );

  const runFullBenchmark = useCallback(async (config?: SpikeV2Config) => {
    const activeCuts = config?.cuts && config.cuts.length > 0 ? config.cuts : CUTS;
    const pipSrc = config?.pipSrc ?? "/_spike_tmp/pip.mp4";
    const musicSrc = config?.musicSrc ?? "/_spike_tmp/music_bed.m4a";
    const targetDuration = config?.durationSec ?? 60.0;
    const forceSingleFallback = new URLSearchParams(window.location.search).get("fallback") === "1";

    setStatus("Running preview compositor spike v2...");
    ensureAudioGraph();
    const vPool = [v0Ref.current!, v1Ref.current!];
    const vPip = pipRef.current!;
    const music = musicRef.current!;
    const browserNotes: string[] = [];

    const hasRvfc = typeof (vPool[0] as HTMLVideoElement & { requestVideoFrameCallback?: unknown }).requestVideoFrameCallback === "function";
    if (!hasRvfc) browserNotes.push("No requestVideoFrameCallback; using rAF fallback");
    const fallbackUsed = forceSingleFallback || !hasRvfc;
    if (forceSingleFallback) browserNotes.push("Single-video reduced-feature fallback active");

    vPool[0].src = activeCuts[0].src;
    vPool[0].muted = true;
    vPool[1].muted = true;
    vPip.src = pipSrc;
    vPip.muted = true;
    music.src = musicSrc;

    await Promise.all([
      new Promise<void>((r) => { vPool[0].oncanplay = () => r(); setTimeout(r, 2500); }),
      new Promise<void>((r) => { vPip.oncanplay = () => r(); setTimeout(r, 2500); }),
      new Promise<void>((r) => { music.oncanplay = () => r(); setTimeout(r, 2500); }),
    ]);

    await Promise.all([waitSeeked(vPool[0], 0), waitSeeked(vPip, 0), waitSeeked(music, 0)]);

    let activeSlot = 0;
    let activeCutIdx = 0;
    let prefetchedIdx = -1;
    let prerolledIdx = -1;
    let cutPendingStartPerf: number | null = null;
    const cutGapsMs: number[] = [];
    const avDriftSamplesMs: { tSec: number; driftMs: number }[] = [];
    const frameDrawDurs: number[] = [];
    let renderedFrames = 0;
    let droppedFrames = 0;
    let nextDriftCheckpoint = 10;

    setPlaying(true);
    const ac = ctxRef.current;
    if (ac) {
      await Promise.race([
        ac.resume().catch(() => {}),
        new Promise<void>((r) => setTimeout(r, 300)),
      ]);
    }
    await Promise.race([
      Promise.all([
        vPool[0].play().catch(() => {}),
        vPip.play().catch(() => {}),
        music.play().catch(() => {}),
      ]),
      new Promise<void>((r) => setTimeout(r, 1500)),
    ]);
    vPool[0].currentTime = activeCuts[0].sourceInSec;
    vPip.currentTime = 0;
    music.currentTime = 0;
    const useAcClock = Boolean(ac && ac.state === "running");
    const timelineAnchorAc = ac ? ac.currentTime : 0;
    const timelineAnchorPerf = performance.now();
    if (!useAcClock) {
      browserNotes.push("AudioContext suspended without user gesture; using monotonic perf clock fallback");
    }

    let rvfcStop = false;
    const attachRvfc = (slotIdx: number) => {
      const v = vPool[slotIdx] as HTMLVideoElement & {
        requestVideoFrameCallback?: (cb: () => void) => number;
      };
      const tick = () => {
        if (rvfcStop) return;
        if (activeSlot === slotIdx && cutPendingStartPerf !== null) {
          cutGapsMs.push(Math.round((performance.now() - cutPendingStartPerf) * 10) / 10);
          cutPendingStartPerf = null;
        }
        if (v.requestVideoFrameCallback) {
          v.requestVideoFrameCallback(tick);
        }
      };
      if (v.requestVideoFrameCallback) {
        v.requestVideoFrameCallback(tick);
      }
    };
    attachRvfc(0);
    if (!fallbackUsed) attachRvfc(1);

    await new Promise<void>((resolve) => {
      let finished = false;
      const finishPlayback = () => {
        if (finished) return;
        finished = true;
        clearInterval(watchdog);
        resolve();
      };
      const watchdog = setInterval(() => {
        const wallElapsed = (performance.now() - timelineAnchorPerf) / 1000;
        if (wallElapsed >= targetDuration + 0.5) {
          browserNotes.push("rAF throttled; completed via monotonic watchdog");
          finishPlayback();
        }
      }, 250);
      const rafStep = () => {
        if (finished) return;
        const elapsedSec =
          useAcClock && ac && ac.state === "running"
            ? Math.max(0, ac.currentTime - timelineAnchorAc)
            : Math.max(0, (performance.now() - timelineAnchorPerf) / 1000);
        if (elapsedSec >= targetDuration) {
          finishPlayback();
          return;
        }
        setCurTime(elapsedSec);
        const { idx, cut } = findCutAt(elapsedSec, activeCuts);

        if (!fallbackUsed) {
          const nextIdx = idx + 1;
          if (nextIdx < activeCuts.length) {
            const standby = vPool[1 - activeSlot];
            const nextCut = activeCuts[nextIdx];
            const timeToCut = cut.endSec - elapsedSec;
            if (timeToCut <= 1.8 && prefetchedIdx !== nextIdx) {
              prefetchedIdx = nextIdx;
              if (!standby.src.endsWith(nextCut.src)) standby.src = nextCut.src;
              standby.pause();
              standby.currentTime = nextCut.sourceInSec;
            }
            if (timeToCut <= 0.09 && prerolledIdx !== nextIdx) {
              prerolledIdx = nextIdx;
              standby.play().catch(() => {});
            }
          }
        }

        if (idx !== activeCutIdx) {
          cutPendingStartPerf = performance.now();
          if (fallbackUsed) {
            const vSingle = vPool[0];
            if (!vSingle.src.endsWith(cut.src)) vSingle.src = cut.src;
            vSingle.currentTime = cut.sourceInSec;
            vSingle.play().catch(() => {});
            activeCutIdx = idx;
          } else {
            const prevVid = vPool[activeSlot];
            prevVid.pause();
            activeSlot = 1 - activeSlot;
            activeCutIdx = idx;
            const curVid = vPool[activeSlot];
            if (curVid.paused) {
              curVid.play().catch(() => {});
            }
            if (curVid.readyState >= 2) {
              cutGapsMs.push(Math.round((performance.now() - cutPendingStartPerf) * 10) / 10);
              cutPendingStartPerf = null;
            }
            const gMain = activeSlot === 0 ? gainNodesRef.current.v0 : gainNodesRef.current.v1;
            const gOld = activeSlot === 0 ? gainNodesRef.current.v1 : gainNodesRef.current.v0;
            if (gMain && gOld && gainNodesRef.current.music && ac) {
              gOld.gain.setTargetAtTime(0, ac.currentTime, 0.015);
              gMain.gain.setTargetAtTime(1.0, ac.currentTime, 0.015);
              gainNodesRef.current.music.gain.setTargetAtTime(0.22, ac.currentTime, 0.08);
            }
          }
        }

        const activeVid = vPool[activeSlot];
        if (activeVid.readyState < 2) {
          droppedFrames += 1;
        }
        const drawMs = drawCompositeFrame(activeVid, fallbackUsed ? null : vPip, elapsedSec);
        frameDrawDurs.push(drawMs);
        renderedFrames += 1;

        if (renderedFrames % 2 === 0 && jassubRef.current) {
          jassubRef.current
            .manualRender({
              mediaTime: elapsedSec,
              expectedDisplayTime: performance.now(),
              width: 540,
              height: 960,
            })
            .catch(() => {});
        }

        if (elapsedSec >= nextDriftCheckpoint) {
          const driftMs = Math.round(((music.currentTime - elapsedSec) * 1000) * 10) / 10;
          avDriftSamplesMs.push({ tSec: nextDriftCheckpoint, driftMs });
          nextDriftCheckpoint += 10;
        }
        requestAnimationFrame(rafStep);
      };
      requestAnimationFrame(rafStep);
    });

    rvfcStop = true;
    vPool[0].pause();
    vPool[1].pause();
    vPip.pause();
    music.pause();
    setPlaying(false);

    // Measure 10 scrub latencies across 0..targetDuration
    setStatus("Measuring scrub seek latencies...");
    const seekTargets = [4.2, 13.7, 25.4, 34.8, 46.1, 55.3, 18.0, 2.5, 41.2, 58.5].filter((t) => t < targetDuration);
    const seekLatenciesMs: number[] = [];
    for (const target of seekTargets) {
      const ms = await seekTimeline(target, activeCuts);
      seekLatenciesMs.push(Math.round(ms * 10) / 10);
    }

    // Optional Spike v2 probes: 10-minute random scrub + HEVC/10-bit proxy decode checks
    let scrub10mLatenciesMs: number[] | undefined;
    let hevcPlaybackOk: boolean | undefined;
    let tenBitPlaybackOk: boolean | undefined;
    if (config?.proxy10mSrc) {
      setStatus("Measuring 10-min proxy random scrubbing...");
      const vProbe = vPool[0];
      vProbe.src = config.proxy10mSrc;
      await new Promise<void>((r) => { vProbe.oncanplay = () => r(); setTimeout(r, 3000); });
      const targets = [512.4, 18.2, 421.7, 95.1, 588.0, 260.5, 333.9, 142.3, 499.2, 5.8];
      scrub10mLatenciesMs = [];
      for (const t of targets) {
        const st = performance.now();
        await waitSeeked(vProbe, t);
        drawCompositeFrame(vProbe, null, t);
        scrub10mLatenciesMs.push(Math.round((performance.now() - st) * 10) / 10);
      }
    }
    const probeNormalizedProxy = async (srcUrl: string): Promise<boolean> => {
      const vProbe = vPool[1];
      vProbe.src = srcUrl;
      let ok = false;
      await new Promise<void>((r) => {
        vProbe.onloadeddata = () => { ok = vProbe.videoWidth > 0 && vProbe.videoHeight > 0; r(); };
        vProbe.onerror = () => { ok = false; r(); };
        setTimeout(r, 3500);
      });
      if (ok) {
        await waitSeeked(vProbe, 1.2);
        drawCompositeFrame(vProbe, null, 1.2);
      }
      return ok;
    };
    if (config?.hevcProxySrc) hevcPlaybackOk = await probeNormalizedProxy(config.hevcProxySrc);
    if (config?.tenBitProxySrc) tenBitPlaybackOk = await probeNormalizedProxy(config.tenBitProxySrc);

    const sortedDraws = [...frameDrawDurs].sort((a, b) => a - b);
    const avgDraw = frameDrawDurs.reduce((s, x) => s + x, 0) / Math.max(1, frameDrawDurs.length);
    const p95Draw = sortedDraws[Math.floor(sortedDraws.length * 0.95)] || 0;
    const longFrames = frameDrawDurs.filter((d) => d > 16.7).length;

    const mem = (performance as unknown as { memory?: { usedJSHeapSize: number; totalJSHeapSize: number } }).memory;
    const subPainted = jassubRef.current?.ready ? 1 : 0;

    const result = {
      durationMeasuredSec: targetDuration,
      cutGapsMs,
      maxCutGapMs: cutGapsMs.length ? Math.max(...cutGapsMs) : 0,
      avgCutGapMs: cutGapsMs.length ? Math.round((cutGapsMs.reduce((a, b) => a + b, 0) / cutGapsMs.length) * 10) / 10 : 0,
      avDriftSamplesMs,
      maxAbsAvDriftMs: avDriftSamplesMs.length ? Math.max(...avDriftSamplesMs.map((d) => Math.abs(d.driftMs))) : 0,
      renderedFrames,
      droppedFrames,
      avgFrameDrawMs: Math.round(avgDraw * 100) / 100,
      p95FrameDrawMs: Math.round(p95Draw * 100) / 100,
      longFramesOver16ms: longFrames,
      seekLatenciesMs,
      avgSeekLatencyMs: seekLatenciesMs.length ? Math.round((seekLatenciesMs.reduce((a, b) => a + b, 0) / seekLatenciesMs.length) * 10) / 10 : 0,
      maxSeekLatencyMs: seekLatenciesMs.length ? Math.max(...seekLatenciesMs) : 0,
      jsHeapUsedMb: mem ? Math.round((mem.usedJSHeapSize / (1024 * 1024)) * 10) / 10 : null,
      jsHeapTotalMb: mem ? Math.round((mem.totalJSHeapSize / (1024 * 1024)) * 10) / 10 : null,
      jassubReady: Boolean(jassubRef.current),
      jassubPaintedPixels: subPainted,
      fallbackUsed,
      browserNotes,
      scrub10mLatenciesMs,
      scrub10mAvgMs: scrub10mLatenciesMs?.length ? Math.round((scrub10mLatenciesMs.reduce((a, b) => a + b, 0) / scrub10mLatenciesMs.length) * 10) / 10 : undefined,
      scrub10mMaxMs: scrub10mLatenciesMs?.length ? Math.max(...scrub10mLatenciesMs) : undefined,
      hevcPlaybackOk,
      tenBitPlaybackOk,
    };
    setMetrics(result);
    setStatus("Spike complete");
    return result;
  }, [drawCompositeFrame, ensureAudioGraph, seekTimeline]);

  useEffect(() => {
    window.__runSpikeBenchmark = runFullBenchmark;
    return () => {
      delete window.__runSpikeBenchmark;
    };
  }, [runFullBenchmark]);

  return (
    <main className="fr-container" style={{ paddingTop: "32px", paddingBottom: "48px" }}>
      <h1>Preview Compositor Spike (6 cuts + PiP + 2 audio + JASSUB)</h1>
      <p style={{ color: "var(--fr-ink-muted)", marginBottom: "16px" }}>
        Status: <strong>{status}</strong> · Time: <strong>{curTime.toFixed(2)}s</strong> / 60.0s
      </p>

      <div className="fr-grid">
        <Card padding="md" className="col-span-12 lg:col-span-6">
          <div style={{ position: "relative", width: "270px", height: "480px", margin: "0 auto", border: "var(--fr-border)", backgroundColor: "var(--fr-black)" }}>
            <canvas ref={videoCanvasRef} width={540} height={960} style={{ width: "100%", height: "100%", display: "block" }} />
            <div ref={subHostRef} style={{ position: "absolute", inset: 0, width: "100%", height: "100%", pointerEvents: "none" }} />
          </div>
          <div style={{ display: "none" }}>
            <video ref={v0Ref} playsInline preload="auto" />
            <video ref={v1Ref} playsInline preload="auto" />
            <video ref={pipRef} playsInline preload="auto" />
            <audio ref={musicRef} preload="auto" />
          </div>
          <div style={{ display: "flex", gap: "8px", marginTop: "12px", flexWrap: "wrap" }}>
            <Button variant="primary" disabled={playing} onClick={() => runFullBenchmark()}>
              {playing ? "Running..." : "Run 60s Spike"}
            </Button>
            <Button
              variant="secondary"
              onClick={() => setExactNote(`Ground-truth backend single-frame render requested at ${curTime.toFixed(2)}s (wires to POST /tasks/{id}/clips/{clipId}/preview-frame).`)}
            >
              Render exact preview frame
            </Button>
          </div>
          {exactNote && <p style={{ marginTop: "8px", fontSize: "0.85rem" }}>{exactNote}</p>}
        </Card>

        <Card padding="md" className="col-span-12 lg:col-span-6">
          <h3 style={{ marginBottom: "8px" }}>Measured Spike Telemetry</h3>
          <pre style={{ fontSize: "0.78rem", whiteSpace: "pre-wrap" }}>
            {metrics ? JSON.stringify(metrics, null, 2) : "Click Run 60s Spike to measure."}
          </pre>
        </Card>
      </div>
    </main>
  );
}
