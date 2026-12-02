#!/usr/bin/env node
/**
 * Real-network ingest verification suite (marked slow; excluded from default CI).
 * Probes and downloads the first 20 seconds of real public URLs per platform,
 * writes backend/data/ingest_matrix.json and docs/INGEST_MATRIX.md.
 */
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import os from "node:os";

const repoRoot = path.resolve(import.meta.dirname, "../..");
const tempDir = path.join(repoRoot, "backend", "temp", "ingest_matrix");
fs.mkdirSync(tempDir, { recursive: true });
fs.mkdirSync(path.join(repoRoot, "backend", "data"), { recursive: true });

function findYtdlp() {
  const winBin = path.join(repoRoot, "backend", "yt-dlp.exe");
  if (process.platform === "win32" && fs.existsSync(winBin)) return winBin;
  return "yt-dlp";
}

function findDeno() {
  if (process.platform === "win32" && process.env.LOCALAPPDATA) {
    const wg = path.join(process.env.LOCALAPPDATA, "Microsoft", "WinGet", "Links", "deno.exe");
    if (fs.existsSync(wg)) return `deno:${wg}`;
  }
  const homeDeno = path.join(os.homedir(), ".deno", "bin", process.platform === "win32" ? "deno.exe" : "deno");
  if (fs.existsSync(homeDeno)) return `deno:${homeDeno}`;
  return "deno:deno";
}

const ytdlp = findYtdlp();
const jsRuntime = findDeno();
const ytdlpVersion = (spawnSync(ytdlp, ["--version"], { encoding: "utf8" }).stdout || "unknown").trim();

function runYtdlp(args, timeoutMs = 45000, cwd = repoRoot) {
  return spawnSync(ytdlp, args, {
    cwd,
    encoding: "utf8",
    timeout: timeoutMs,
    maxBuffer: 32 * 1024 * 1024,
    env: { ...process.env, PYTHONIOENCODING: "utf-8", PYTHONUTF8: "1" },
  });
}

function classifyFailure(stderr) {
  const s = (stderr || "").toLowerCase();
  if (
    s.includes("login required") ||
    s.includes("log in") ||
    s.includes("cookies") ||
    s.includes("sign in to confirm you're not a bot") ||
    s.includes("registered users") ||
    s.includes("requires authentication") ||
    s.includes("http error 401") ||
    s.includes("http error 403")
  ) {
    return "NEEDS-COOKIES";
  }
  return "FAIL";
}

async function discoverDynamicUrls() {
  const found = {};
  for (const sub of ["videos", "Unexpected", "blender"]) {
    if (found.reddit) break;
    try {
      const r = await fetch(`https://www.reddit.com/r/${sub}/hot.json?limit=30`, {
        headers: { "User-Agent": "framely-ingest-test/1.0" },
        signal: AbortSignal.timeout(10000),
      });
      if (r.ok) {
        const data = await r.json();
        const post = (data?.data?.children || []).find((c) => c?.data?.is_video);
        if (post) found.reddit = `https://www.reddit.com${post.data.permalink}`;
      }
    } catch {}
  }

  try {
    const r = await fetch("https://feeds.npr.org/510289/podcast.xml", {
      signal: AbortSignal.timeout(10000),
    });
    if (r.ok) {
      const xml = await r.text();
      const m = /enclosure[^>]+url="([^"]+)"/.exec(xml);
      if (m) found.podcast_audio = m[1];
    }
  } catch {}

  try {
    const tw = runYtdlp(
      ["--flat-playlist", "--playlist-items", "1", "--print", "%(webpage_url)s", "https://www.twitch.tv/nasa/videos"],
      20000
    );
    if (tw.status === 0 && tw.stdout.trim()) {
      found.twitch_vod = tw.stdout.trim().split(/\r?\n/)[0];
    }
  } catch {}

  return found;
}

async function testPlatform(item) {
  const outTemplate = `${item.id}.%(ext)s`;
  const commonFlags = [
    "--js-runtimes", jsRuntime,
    "--remote-components", "ejs:github",
    "--no-warnings",
    "--encoding", "utf-8",
  ];
  if (process.env.YTDLP_COOKIES_FILE && fs.existsSync(process.env.YTDLP_COOKIES_FILE)) {
    commonFlags.push("--cookies", process.env.YTDLP_COOKIES_FILE);
  }

  // 1. Probe metadata (45s timeout for slow extractors; --flat-playlist avoids fetching full playlist)
  const probeArgs = [
    "--dump-single-json",
    "--no-download",
    "--flat-playlist",
    "--playlist-items", "1",
    ...commonFlags,
    item.url,
  ];
  const probeRes = runYtdlp(probeArgs, 45000, tempDir);
  if (probeRes.status !== 0) {
    const errText = probeRes.stderr || probeRes.error?.message || "probe failed";
    const status = classifyFailure(errText);
    const reason = errText.split(/\r?\n/).find((l) => l.includes("ERROR")) || errText.slice(0, 140);
    return {
      ...item,
      status,
      probe_ok: false,
      download_ok: false,
      title: null,
      duration: null,
      notes: reason.trim(),
    };
  }

  let meta = {};
  try {
    const raw = JSON.parse(probeRes.stdout.trim());
    meta = Array.isArray(raw.entries) && raw.entries[0] ? raw.entries[0] : raw;
  } catch {}

  // 2. Download first 20 seconds (cwd=tempDir avoids non-ASCII Windows path issues in ffmpeg child args)
  const dlArgs = [
    "--format", "best[height<=720]/bestvideo[height<=720]+bestaudio/best",
    "--merge-output-format", "mp4",
    "--download-sections", "*0:00-0:20",
    "--playlist-items", "1",
    "--retries", "2",
    "--output", outTemplate,
    ...commonFlags,
    item.url,
  ];
  let dlRes = runYtdlp(dlArgs, 90000, tempDir);

  // Fallback without --download-sections for extractors/direct streams that reject section ranges
  if (dlRes.status !== 0) {
    const fallbackArgs = [
      "--format", "best[height<=720]/best",
      "--playlist-items", "1",
      "--max-filesize", "15M",
      "--output", outTemplate,
      ...commonFlags,
      item.url,
    ];
    dlRes = runYtdlp(fallbackArgs, 90000, tempDir);
  }

  const produced = fs.readdirSync(tempDir).find((f) => f.startsWith(`${item.id}.`) && !f.endsWith(".part"));
  let fileBytes = 0;
  if (produced) {
    const full = path.join(tempDir, produced);
    fileBytes = fs.statSync(full).size;
    fs.rmSync(full, { force: true });
  }

  if (dlRes.status === 0 && fileBytes > 0) {
    return {
      ...item,
      status: "PASS",
      probe_ok: true,
      download_ok: true,
      title: meta.title || null,
      duration: meta.duration ?? null,
      notes: `Downloaded ${(fileBytes / 1024).toFixed(0)} KB`,
    };
  }

  const errText = dlRes.stderr || dlRes.error?.message || "download failed";
  const status = classifyFailure(errText);
  const reason = errText.split(/\r?\n/).find((l) => l.includes("ERROR")) || errText.slice(0, 140);
  return {
    ...item,
    status,
    probe_ok: true,
    download_ok: false,
    title: meta.title || null,
    duration: meta.duration ?? null,
    notes: `Probe OK; ${reason.trim()}`,
  };
}

async function main() {
  const dyn = await discoverDynamicUrls();
  const cases = [
    { id: "youtube_short", platform: "YouTube (short video)", url: "https://www.youtube.com/watch?v=jNQXAC9IVRw" },
    { id: "youtube_60m", platform: "YouTube (60+ min video)", url: "https://www.youtube.com/watch?v=FLadXppbuE0" },
    { id: "youtube_shorts", platform: "YouTube Shorts", url: "https://www.youtube.com/shorts/k5Z7sFwFF7Q" },
    { id: "youtube_playlist", platform: "YouTube Playlist", url: "https://www.youtube.com/playlist?list=PLPwp-pBJMQ8M" },
    { id: "tiktok", platform: "TikTok", url: "https://www.tiktok.com/@tiktok/video/7106594312292453678" },
    { id: "instagram", platform: "Instagram", url: "https://www.instagram.com/nasa/reels/" },
    { id: "facebook", platform: "Facebook", url: "https://www.facebook.com/watch/?v=10153231379946729" },
    { id: "x", platform: "X / Twitter", url: "https://x.com/NASA/status/1845880513667428559" },
    { id: "twitch", platform: "Twitch VOD", url: dyn.twitch_vod || "https://www.twitch.tv/nasa/videos" },
    { id: "kick", platform: "Kick", url: "https://kick.com/kick" },
    { id: "rumble", platform: "Rumble", url: "https://rumble.com/v3l0vj1-how-does-an-electric-motor-work-dc-motor.html" },
    { id: "vimeo", platform: "Vimeo", url: "https://vimeo.com/76979871" },
    { id: "dailymotion", platform: "Dailymotion", url: "https://www.dailymotion.com/video/x93n0ra" },
    { id: "linkedin", platform: "LinkedIn", url: "https://www.linkedin.com/company/linkedin/" },
    { id: "reddit", platform: "Reddit", url: dyn.reddit || "https://www.reddit.com/r/videos/" },
    { id: "pinterest", platform: "Pinterest", url: "https://www.pinterest.com/pin/99360735500167749/" },
    { id: "snapchat", platform: "Snapchat Spotlight", url: "https://www.snapchat.com/spotlight" },
    { id: "threads", platform: "Threads", url: "https://www.threads.net/@nasa" },
    { id: "bilibili", platform: "Bilibili", url: "https://www.bilibili.com/video/BV1GJ411x7h7" },
    { id: "odysee", platform: "Odysee", url: "https://odysee.com/@3DAnimation:5/how-to-make-animal-fountain-crossing-animation-in-blender-part-2:9" },
    { id: "loom", platform: "Loom", url: "https://www.loom.com/" },
    { id: "streamable", platform: "Streamable", url: "https://streamable.com/moo" },
    { id: "medal", platform: "Medal", url: "https://medal.tv/" },
    { id: "gdrive", platform: "Google Drive", url: "https://drive.google.com/" },
    { id: "dropbox", platform: "Dropbox", url: "https://www.dropbox.com/" },
    { id: "onedrive", platform: "OneDrive", url: "https://onedrive.live.com/" },
    { id: "direct_mp4", platform: "Direct MP4", url: "https://www.w3schools.com/html/mov_bbb.mp4" },
    { id: "direct_m3u8", platform: "Direct M3U8 (HLS)", url: "https://test-streams.mux.dev/x36xhzz/x36xhzz.m3u8" },
    { id: "podcast_audio", platform: "Podcast / Audio URL", url: dyn.podcast_audio || "https://feeds.npr.org/510289/podcast.xml" },
  ];

  const today = new Date().toISOString().slice(0, 10);
  const results = [];
  for (const c of cases) {
    const res = await testPlatform(c);
    results.push({ ...res, checked_at: today, ytdlp_version: ytdlpVersion });
    console.log(`[${res.status}] ${res.platform} — ${res.notes}`);
  }

  fs.rmSync(tempDir, { recursive: true, force: true });

  const jsonOut = {
    checked_at: today,
    ytdlp_version: ytdlpVersion,
    js_runtime: jsRuntime,
    platforms: results,
  };
  fs.writeFileSync(path.join(repoRoot, "backend", "data", "ingest_matrix.json"), JSON.stringify(jsonOut, null, 2));

  const lines = [
    "# Ingest Platform Verification Matrix (`docs/INGEST_MATRIX.md`)",
    "",
    `**Verified on:** ${today}  `,
    `**yt-dlp version:** \`${ytdlpVersion}\`  `,
    `**JS runtime:** \`${jsRuntime}\`  `,
    "**Test method:** Real metadata probe + download of first 20 seconds via `tests/ingest/run_ingest_matrix.mjs` (unauthenticated unless `YTDLP_COOKIES_FILE` is set).",
    "",
    "| Platform | Sample URL | Result | Date | yt-dlp Version | Notes |",
    "|---|---|---|---|---|---|",
    ...results.map((r) => {
      const safeNotes = (r.notes || "").replace(/\|/g, "\\|").replace(/\r?\n/g, " ").slice(0, 140);
      return `| ${r.platform} | \`${r.url}\` | **${r.status}** | ${r.checked_at} | \`${r.ytdlp_version}\` | ${safeNotes} |`;
    }),
    "",
    "> **DRM-protected services** (Spotify, Netflix, Disney+, Prime Video, Hulu, Max, Apple TV+) are intentionally rejected upfront with a clear `drm` error message.",
  ];
  fs.writeFileSync(path.join(repoRoot, "docs", "INGEST_MATRIX.md"), lines.join("\n"));

  const ytPass = results.filter((r) => r.id.startsWith("youtube")).every((r) => r.status === "PASS");
  console.log(`\nYouTube 4/4 PASS: ${ytPass}`);
  process.exit(ytPass ? 0 : 1);
}

main();
