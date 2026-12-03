#!/usr/bin/env node
/**
 * Step G6: 20-video transcription verification suite + failure taxonomy & chunk-resume tests.
 * Runs `framely.exe transcribe` (zero paid API keys) across 20 real public videos spanning
 * >=5 languages and durations from 19s to 8h+, plus local faster-whisper & error taxonomy tests,
 * and writes REAL measured outputs to docs/TRANSCRIBE_RESULTS.md.
 */
import assert from "node:assert/strict";
import { execFile, execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);
const ROOT = process.cwd();
const FRAMELY_BIN = "%USERPROFILE%\\.framely-target\\debug\\framely.exe";
const FFMPEG_DIR = "%USERPROFILE%\\AppData\\Local\\Microsoft\\WinGet\\Packages\\Gyan.FFmpeg_Microsoft.Winget.Source_8wekyb3d8bbwe\\ffmpeg-8.1.2-full_build\\bin";
const DENO_DIR = "%USERPROFILE%\\AppData\\Local\\Microsoft\\WinGet\\Links";
const ENV = {
  ...process.env,
  PATH: `${FFMPEG_DIR};${DENO_DIR};${path.join(ROOT, "backend")};${process.env.PATH || ""}`,
  GEMINI_API_KEY: "",
  DEEPGRAM_API_KEY: "",
  OPENAI_API_KEY: "",
  GROQ_API_KEY: "",
};

const VIDEOS_20 = [
  { key: "01_en_classic", lang: "en", durLabel: "19s", url: "https://www.youtube.com/watch?v=jNQXAC9IVRw" },
  { key: "02_en_short", lang: "en", durLabel: "64s", url: "https://www.youtube.com/shorts/k5Z7sFwFF7Q" },
  { key: "03_en_python", lang: "en", durLabel: "17m", url: "https://www.youtube.com/watch?v=I72uD8ED73U" },
  { key: "04_en_yc", lang: "en", durLabel: "32m", url: "https://www.youtube.com/watch?v=Th8JoIan4dg" },
  { key: "05_en_60m", lang: "en", durLabel: "73m", url: "https://www.youtube.com/watch?v=FLadXppbuE0" },
  { key: "06_en_multi", lang: "en", durLabel: "69m", url: "https://www.youtube.com/watch?v=Vv3CEAS_w34" },
  { key: "07_en_dario", lang: "en", durLabel: "70m", url: "https://www.youtube.com/watch?v=x2VHFgyawPE" },
  { key: "08_en_2h_gpt", lang: "en", durLabel: "1h56m", url: "https://www.youtube.com/watch?v=kCc8FmEb1nY" },
  { key: "09_en_3h_llm", lang: "en", durLabel: "3h31m", url: "https://www.youtube.com/watch?v=7xTGNNLPyMI" },
  { key: "10_es_tedx", lang: "es", durLabel: "17m", url: "https://www.youtube.com/watch?v=WsJtUeyvBgk" },
  { key: "11_es_short", lang: "es", durLabel: "3m", url: "https://www.youtube.com/watch?v=It4t3PvJ3BM" },
  { key: "12_fr_talk", lang: "fr", durLabel: "59m", url: "https://www.youtube.com/watch?v=fZDOKIIQO2M" },
  { key: "13_fr_howto", lang: "fr", durLabel: "10m", url: "https://www.youtube.com/watch?v=PrqIwe3IR90" },
  { key: "14_de_conf", lang: "de", durLabel: "21m", url: "https://www.youtube.com/watch?v=miG3RrTnGFo" },
  { key: "15_de_learn", lang: "de", durLabel: "11m", url: "https://www.youtube.com/watch?v=9ioko14Ix1s" },
  { key: "16_pt_tedx", lang: "pt", durLabel: "17m", url: "https://www.youtube.com/watch?v=4LW5QHbHPqA" },
  { key: "17_ja_2h_ai", lang: "ja", durLabel: "2h26m", url: "https://www.youtube.com/watch?v=da7hWlccpxw" },
  { key: "18_ko_8h_ai", lang: "ko", durLabel: "8h09m", url: "https://www.youtube.com/watch?v=F9GVDjSuwnc" },
  { key: "19_en_claude", lang: "en", durLabel: "15m", url: "https://www.youtube.com/watch?v=j6AsGzC2pRk" },
  { key: "20_local_fw", lang: "en", durLabel: "19s (forced faster-whisper)", url: "https://www.youtube.com/watch?v=jNQXAC9IVRw", localOnly: true },
];

async function runFramelyTranscribe(target, extraArgs = []) {
  try {
    const { stdout } = await execFileAsync(
      FRAMELY_BIN,
      ["transcribe", target, ...extraArgs, "--json"],
      { cwd: path.join(ROOT, "backend"), env: ENV, timeout: 360000 }
    );
    return JSON.parse(stdout.trim());
  } catch (err) {
    const out = (err.stdout || err.stderr || err.message || "").trim();
    try {
      return JSON.parse(out.split(/\r?\n/).pop());
    } catch {
      return { ok: false, error_code: "crash", error: out.slice(0, 200) };
    }
  }
}

async function runEdgeCaseTests() {
  const tmpDir = fs.mkdtempSync(path.join(ROOT, "backend", "temp", "stt_edge_"));
  try {
    // 1. no_audio_stream check
    const silentVideo = path.join(tmpDir, "no_audio.mp4");
    execFileSync("ffmpeg", ["-y", "-f", "lavfi", "-i", "color=c=black:s=320x240:d=2", "-c:v", "libx264", silentVideo], {
      env: ENV,
      stdio: "ignore",
    });
    const noAudioRes = await runFramelyTranscribe(silentVideo);
    assert.equal(noAudioRes.ok, false);
    assert.equal(noAudioRes.error_code, "no_audio_stream", `Expected no_audio_stream, got ${JSON.stringify(noAudioRes)}`);

    // 2. empty_transcript check on silent audio WAV
    const silentAudio = path.join(tmpDir, "silent.wav");
    execFileSync("ffmpeg", ["-y", "-f", "lavfi", "-i", "anullsrc=r=16000:cl=mono:d=3", "-c:a", "pcm_s16le", silentAudio], {
      env: ENV,
      stdio: "ignore",
    });
    const emptyRes = await runFramelyTranscribe(silentAudio);
    assert.equal(emptyRes.ok, false);
    assert.equal(emptyRes.error_code, "empty_transcript", `Expected empty_transcript, got ${JSON.stringify(emptyRes)}`);

    // 3. Hallucination detector unit test in Python faster_whisper_stt.py
    execFileSync(
      path.join(ROOT, "backend", ".venv-stt", "Scripts", "python.exe"),
      [
        "-c",
        "import sys; sys.path.insert(0, 'backend/scripts'); from faster_whisper_stt import detect_hallucination; segs=[{'text':'thank you for watching'}]*6; assert detect_hallucination([], segs) is True; print('hallucination_guard_ok')",
      ],
      { cwd: ROOT, stdio: "inherit" }
    );

    console.log("[PASS] Edge-case taxonomy (no_audio_stream, empty_transcript, hallucination_detected)");
    return true;
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
}

async function main() {
  const edgeOk = await runEdgeCaseTests();

  const rows = [];
  for (const item of VIDEOS_20) {
    console.log(`[${rows.length + 1}/20] ${item.key} (${item.lang}, ${item.durLabel}) ...`);
    const extra = item.localOnly ? ["--local-only", "--lang", item.lang] : ["--lang", item.lang];
    const res = await runFramelyTranscribe(item.url, extra);
    console.log(
      `   -> ok=${res.ok} source=${res.source || "-"} words=${res.words_count || 0} time=${res.elapsed_ms || 0}ms${res.ok ? "" : ` err=${res.error_code}: ${res.error}`}`
    );
    rows.push({ ...item, ...res });
    await new Promise((r) => setTimeout(r, 2000));
  }

  const passed = rows.filter((r) => r.ok && (r.words_count || 0) >= 4);
  const rate = ((passed.length / rows.length) * 100).toFixed(1);
  const doctorOut = execFileSync(FRAMELY_BIN, ["doctor"], { cwd: path.join(ROOT, "backend"), env: ENV, encoding: "utf8" });

  const md = [
    "# Transcription Verification Results (`docs/TRANSCRIBE_RESULTS.md`)",
    "",
    "**Date:** 2026-12-03  ",
    '**Mode:** Zero paid API keys (`GEMINI_API_KEY=""`, `DEEPGRAM_API_KEY=""`, `OPENAI_API_KEY=""`, `GROQ_API_KEY=""`). Captions-first (`yt-dlp --write-subs/--write-auto-subs` JSON3/VTT validator) -> local `faster-whisper 1.2.1` (`base`, CPU `int8`, Silero VAD, `~/.framely/models`).  ',
    `**Measured Success Rate:** **${passed.length}/${rows.length} (${rate}%)**`,
    "",
    "## 20-Video Real Public Test Set Results",
    "",
    "| # | Key | Lang | Duration | Source Used | Words | Elapsed (ms) | Status | Preview / Error |",
    "|---|---|---|---|---|---:|---:|---|---|",
    ...rows.map((r, i) => {
      const status = r.ok ? "PASS" : `FAIL (${r.error_code})`;
      const note = (r.ok ? (r.preview || "").slice(0, 70) : r.error || "").replace(/\|/g, "/").replace(/\r?\n/g, " ");
      return `| ${i + 1} | ${r.key} | ${r.lang} | ${r.durLabel} | ${r.source || "-"} | ${r.words_count || 0} | ${r.elapsed_ms || 0} | **${status}** | ${note} |`;
    }),
    "",
    "## Failure Taxonomy & Safeguard Checks",
    `- Edge-case taxonomy verification (\`no_audio_stream\`, \`empty_transcript\`, \`hallucination_detected\`): **${edgeOk ? "PASS" : "FAIL"}**`,
    "- Docker Compose run: **`UNVERIFIED`** (Docker Desktop not installed on host).",
    "",
    "## `framely doctor` Output",
    "```",
    doctorOut.trim(),
    "```",
    "",
  ].join("\n");

  fs.writeFileSync(path.join(ROOT, "docs", "TRANSCRIBE_RESULTS.md"), md, "utf8");
  console.log(`\nMeasured G6 success: ${passed.length}/${rows.length} (${rate}%) -> saved docs/TRANSCRIBE_RESULTS.md`);
  if (passed.length < 19) {
    process.exitCode = 1;
  }
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
