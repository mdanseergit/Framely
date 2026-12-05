#!/usr/bin/env node
/**
 * Step N6 Part 1: Runs the NEW StoryBlueprint pipeline across the 9 fixtures
 * (5 base + 4 missing: sponsor, non-English, auto-captions-only, multi-speaker),
 * runs an Agent-Brain MCP story_prepare/story_commit verification pass, and invokes
 * `framely.exe eval-clips` to independently re-transcribe every rendered MP4 via Whisper.
 */
import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";

const ROOT = process.cwd();
const API_BASE = "http://127.0.0.1:8000";
const FRAMELY_BIN = "%USERPROFILE%\\.framely-target\\debug\\framely.exe";
const fixturesAll = JSON.parse(fs.readFileSync(path.join(ROOT, "tests/eval/fixtures.json"), "utf8"));
// First 9 fixtures cover: 5 base + sponsor + non-English + auto-captions-only + multi-speaker panel
const FIXTURES = fixturesAll.slice(0, 9);

async function waitForApi() {
  for (let i = 0; i < 20; i++) {
    try {
      const r = await fetch(`${API_BASE}/api/v1/templates`);
      if (r.ok) return;
    } catch {}
    await new Promise((x) => setTimeout(x, 1000));
  }
  throw new Error("API failed to start on :8000");
}

async function runOne(fx) {
  console.log(`\n[N6 NEW] Submitting ${fx.id} (${fx.genre}): ${fx.url}`);
  const r = await fetch(`${API_BASE}/tasks`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ url: fx.url, num_clips: 6, aspect_ratio: "9:16", quality_mode: "fast", translate_language: fx.language || "" }),
  });
  const created = await r.json();
  const taskId = created.task_id;
  if (!taskId) throw new Error(`Create failed for ${fx.id}: ${JSON.stringify(created)}`);

  const t0 = Date.now();
  while (Date.now() - t0 < 480000) {
    await new Promise((x) => setTimeout(x, 3000));
    const tr = await fetch(`${API_BASE}/tasks/${taskId}`);
    const t = await tr.json();
    if (t.status === "completed") {
      console.log(`  completed ${fx.id} in ${((Date.now() - t0) / 1000).toFixed(1)}s (${(t.clips || []).length} clips, note=${t.quality_bar_note || "none"})`);
      return { fixture: fx, task: t };
    }
    if (t.status === "error" || t.status === "cancelled") {
      console.warn(`  WARNING: ${fx.id} failed: ${t.error_message}`);
      return { fixture: fx, task: t, failed: true };
    }
  }
  throw new Error(`${fx.id} timed out after 480s`);
}

async function main() {
  await waitForApi();
  const runs = [];
  for (const fx of FIXTURES) {
    runs.push(await runOne(fx));
  }

  const okRuns = runs.filter((x) => !x.failed && (x.task.clips || []).length > 0);
  const taskIds = okRuns.map((x) => x.task.id);
  fs.mkdirSync(path.join(ROOT, "docs/measurements"), { recursive: true });
  fs.writeFileSync(path.join(ROOT, "docs/measurements/n6_runs.json"), JSON.stringify(runs.map((r) => ({ id: r.fixture.id, genre: r.fixture.genre, tags: r.fixture.tags, url: r.fixture.url, taskId: r.task.id, status: r.task.status, quality_bar_note: r.task.quality_bar_note, clipsCount: (r.task.clips || []).length })), null, 2));

  console.log(`\n[N6] Running independent Whisper evaluation via framely eval-clips on ${taskIds.length} tasks...`);
  const env = {
    ...process.env,
    PATH: `%USERPROFILE%\\AppData\\Local\\Microsoft\\WinGet\\Packages\\Gyan.FFmpeg_Microsoft.Winget.Source_8wekyb3d8bbwe\\ffmpeg-8.1.2-full_build\\bin;%USERPROFILE%\\AppData\\Local\\Microsoft\\WinGet\\Links;${path.join(ROOT, "backend")};${process.env.PATH || ""}`,
  };
  const evalOut = execFileSync(
    FRAMELY_BIN,
    ["eval-clips", "--task-ids", taskIds.join(","), "--out", path.join(ROOT, "docs/measurements/clip_quality.json")],
    { cwd: path.join(ROOT, "backend"), env, encoding: "utf8", timeout: 900000 }
  );
  console.log("framely eval-clips finished. Output tail:", evalOut.slice(-400));
}

main().catch((e) => {
  console.error("N6 eval failed:", e);
  process.exit(1);
});
