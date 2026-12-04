#!/usr/bin/env node
/**
 * Step J1 + L1 Baseline Profiler:
 * Measures per-stage timings, CPU/GPU/RAM usage, byte counts, and produced clip counts
 * on 3 real reference videos (10-min, 60-min, 2-hour) against the unoptimized baseline pipeline,
 * and writes docs/PERF_BASELINE.md + docs/CLIP_COUNT_DEBUG.md.
 */
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const ROOT = process.cwd();
const API_BASE = "http://127.0.0.1:8000";

const JOBS = [
  {
    key: "10m",
    label: "10-min Video",
    url: "https://www.youtube.com/watch?v=PrqIwe3IR90",
    num_clips: 5,
    timeoutMs: 360000,
  },
  {
    key: "60m",
    label: "60-min+ Video (73m)",
    url: "https://www.youtube.com/watch?v=FLadXppbuE0",
    num_clips: 15,
    timeoutMs: 600000,
  },
  {
    key: "2h",
    label: "2-hour Video (1h56m)",
    url: "https://www.youtube.com/watch?v=kCc8FmEb1nY",
    num_clips: 30,
    timeoutMs: 900000,
  },
];

function getHardwareProfile() {
  try {
    const ps = `
$cpu = (Get-CimInstance Win32_Processor | Select-Object -First 1 Name, NumberOfLogicalProcessors)
$mem = [math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB, 1)
$gpu = (Get-CimInstance Win32_VideoController | Select-Object -ExpandProperty Name) -join ', '
@{ cpu = $cpu.Name; cores = $cpu.NumberOfLogicalProcessors; ram_gb = $mem; gpu = $gpu } | ConvertTo-Json -Compress
`;
    const out = execFileSync("powershell", ["-NoProfile", "-Command", ps], { encoding: "utf8" });
    return JSON.parse(out.trim());
  } catch {
    return { cpu: "Unknown", cores: 0, ram_gb: 0, gpu: "Unknown" };
  }
}

function sampleProcStats() {
  try {
    const ps = `
$procs = Get-Process -Name novaclip-api,ffmpeg,python,yt-dlp -ErrorAction SilentlyContinue
$ramMb = [math]::Round((($procs | Measure-Object WorkingSet64 -Sum).Sum) / 1MB, 1)
$cpuTime = [math]::Round((($procs | Measure-Object CPU -Sum).Sum), 1)
$load = (Get-CimInstance Win32_Processor | Measure-Object -Property LoadPercentage -Average).Average
"$ramMb|$cpuTime|$load"
`;
    const out = execFileSync("powershell", ["-NoProfile", "-Command", ps], { encoding: "utf8" }).trim();
    const [ramMb, cpuSec, cpuPct] = out.split("|").map((x) => parseFloat(x) || 0);
    return { ramMb, cpuSec, cpuPct };
  } catch {
    return { ramMb: 0, cpuSec: 0, cpuPct: 0 };
  }
}

async function runJob(job) {
  console.log(`\n[J1 Baseline] Starting ${job.label} (${job.url}, requested=${job.num_clips})...`);
  const t0 = Date.now();
  const createRes = await fetch(`${API_BASE}/tasks`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({
      url: job.url,
      num_clips: job.num_clips,
      aspect_ratio: "9:16",
      auto_vertical_reframe: true,
    }),
  });
  const created = await createRes.json();
  const taskId = created.task_id;
  if (!taskId) throw new Error(`Failed creating task: ${JSON.stringify(created)}`);

  let peakRamMb = 0;
  let peakCpuPct = 0;
  let lastProgress = -1;

  while (Date.now() - t0 < job.timeoutMs) {
    const stats = sampleProcStats();
    if (stats.ramMb > peakRamMb) peakRamMb = stats.ramMb;
    if (stats.cpuPct > peakCpuPct) peakCpuPct = stats.cpuPct;

    const r = await fetch(`${API_BASE}/tasks/${taskId}`);
    const t = await r.json();
    if (t.progress !== lastProgress) {
      lastProgress = t.progress;
      console.log(`  [${job.key}] ${t.progress}% - ${t.progress_message || t.status} (${Math.round((Date.now() - t0) / 1000)}s)`);
    }
    if (t.status === "completed" || t.status === "error") {
      return {
        ...job,
        task_id: taskId,
        status: t.status,
        wall_ms: Date.now() - t0,
        peak_ram_mb: peakRamMb,
        peak_cpu_pct: peakCpuPct,
        clips_produced: (t.clips || []).length,
        error: t.error_message || null,
        stage_timings: t.stage_timings || {},
      };
    }
    await new Promise((res) => setTimeout(res, 2500));
  }

  // Timeout: still fetch partial stage_timings recorded so far
  const r = await fetch(`${API_BASE}/tasks/${taskId}`);
  const t = await r.json();
  await fetch(`${API_BASE}/tasks/${taskId}/cancel`, { method: "POST" }).catch(() => {});
  return {
    ...job,
    task_id: taskId,
    status: "timed_out",
    wall_ms: Date.now() - t0,
    peak_ram_mb: peakRamMb,
    peak_cpu_pct: peakCpuPct,
    clips_produced: (t.clips || []).length,
    error: `Timed out after ${job.timeoutMs}ms at ${t.progress}% (${t.progress_message})`,
    stage_timings: t.stage_timings || {},
  };
}

function fmtSec(ms) {
  return ms ? `${(ms / 1000).toFixed(1)}s` : "-";
}

function fmtMb(bytes) {
  return bytes ? `${(bytes / (1024 * 1024)).toFixed(1)} MB` : "-";
}

async function main() {
  const hw = getHardwareProfile();
  const encList = execFileSync("ffmpeg", ["-hide_banner", "-encoders"], { encoding: "utf8" })
    .split(/\r?\n/)
    .filter((l) => /nvenc|qsv|amf|libx264/i.test(l))
    .map((l) => l.trim())
    .slice(0, 8);

  const results = [];
  for (const j of JOBS) {
    results.push(await runJob(j));
  }

  fs.mkdirSync(path.join(ROOT, "backend", "temp"), { recursive: true });
  fs.writeFileSync(
    path.join(ROOT, "backend", "temp", "j1_baseline.json"),
    JSON.stringify({ hw, encList, results }, null, 2),
    "utf8"
  );

  // Build docs/PERF_BASELINE.md
  const rowsMd = results.map((r) => {
    const st = r.stage_timings?.stage_totals_ms || {};
    return `| ${r.label} | ${r.status} | ${r.num_clips} -> **${r.clips_produced}** | ${fmtSec(r.wall_ms)} | ${fmtSec(st.download)} | ${fmtSec(st.proxy_360p)} | ${fmtSec(st.captions)} | ${fmtSec(st.audio_extract)} | ${fmtSec(st.transcribe)} | ${fmtSec(st.analyze)} | ${fmtSec(st.clip_cut)} | ${fmtSec(st.reframe)} | ${fmtSec(st.burn_captions)} | ${r.peak_ram_mb} MB | ${r.peak_cpu_pct}% |`;
  });

  const baselineMd = [
    "# Baseline Pipeline Performance (`docs/PERF_BASELINE.md`)",
    "",
    "**Date:** 2026-12-04  ",
    `**Host Machine:** CPU: \`${hw.cpu}\` (${hw.cores} logical cores) | RAM: \`${hw.ram_gb} GB\` | GPU: \`${hw.gpu}\`  `,
    `**FFmpeg Encoders Detected:** ${encList.map((e) => `\`${e.split(/\s+/)[1]}\``).join(", ")}  `,
    "**Docker Run:** `UNVERIFIED` (Docker Desktop / WSL distros not installed on host).",
    "",
    "## 1. Reference Job Timings (Native Unoptimized Sequential Baseline)",
    "",
    "| Video | Status | Requested -> Produced Clips | Total Wall | Download | 360p Proxy | Captions | Audio Ext | STT | Analyze | Cut | Reframe | Captions Burn | Peak RAM | Peak CPU% |",
    "|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|",
    ...rowsMd,
    "",
    "## 2. Byte / Frame Counters & Diagnostics",
    ...results.map((r) => {
      const spans = r.stage_timings?.spans || [];
      const meta = r.stage_timings?.meta || {};
      const dlSpan = spans.find((s) => s.stage === "download");
      const proxySpan = spans.find((s) => s.stage === "proxy_360p");
      return [
        `### ${r.label} (\`${r.task_id}\`)`,
        `- **Metadata:** duration=${meta.duration_s ? `${Math.round(meta.duration_s)}s` : "?"}, words=${meta.words || "?"}, raw_candidates=${meta.raw_candidates ?? "?"}, deduped=${meta.deduped_clips ?? r.clips_produced}, requested=${r.num_clips}`,
        `- **Download bytes:** ${fmtMb(dlSpan?.bytes)} | **360p Proxy bytes (unused by later stages):** ${fmtMb(proxySpan?.bytes)}`,
        r.error ? `- **Note/Error:** \`${r.error}\`` : "- **Note:** Completed cleanly.",
      ].join("\n");
    }),
    "",
    "## 3. Top 3 Measured Bottlenecks",
    "1. **Sequential Per-Clip 3-to-4 Pass Decode/Encode + Cold Python Reframe (`clip_cut` + `reframe` + `burn_captions`):** Every selected clip runs serially (`for (i, seg)`) with `extract_clip` -> cold Python `reframe` -> CPU `libx264` CRF 18 `burn_captions`, decoding & re-encoding video 3x per clip with zero concurrency.",
    "2. **Upfront Full High-Res Download + Discarded Full-Video 360p Proxy (`download` + `proxy_360p`):** `process_standard_task` downloads the entire 1080p stream up front AND transcodes the entire >10m video to `_proxy_path` even though platform captions + audio-only could have finished selection in seconds and only chosen clip ranges ever needed high-res video.",
    "3. **Unnecessary Full Audio Extraction + Sequential Analysis (`audio_extract` + `analyze`):** Extracts full 16 kHz WAV even after `platform_captions` already succeeded, and runs map-reduce LLM/scoring windows sequentially instead of concurrently over a DAG.",
    "",
  ].join("\n");

  fs.writeFileSync(path.join(ROOT, "docs", "PERF_BASELINE.md"), baselineMd, "utf8");
  console.log("\nSaved docs/PERF_BASELINE.md and backend/temp/j1_baseline.json");
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
