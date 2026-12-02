#!/usr/bin/env node
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import os from "node:os";

const jsonMode = process.argv.includes("--json");
const repoRoot = path.resolve(import.meta.dirname, "..");

function runCmd(cmd, args, timeoutMs = 5000) {
  const res = spawnSync(cmd, args, { encoding: "utf8", timeout: timeoutMs });
  return {
    ok: res.status === 0,
    stdout: (res.stdout || "").trim(),
    stderr: (res.stderr || "").trim(),
  };
}

function findYtdlp() {
  const candidates = [
    path.join(repoRoot, "backend", process.platform === "win32" ? "yt-dlp.exe" : "yt-dlp"),
    path.join(repoRoot, "backend", "novaclip_reframe", "venv", process.platform === "win32" ? "Scripts/yt-dlp.exe" : "bin/yt-dlp"),
    "yt-dlp",
  ];
  for (const c of candidates) {
    if (c === "yt-dlp" || fs.existsSync(c)) {
      const probe = runCmd(c, ["--version"]);
      if (probe.ok) return { cmd: c, version: probe.stdout };
    }
  }
  return null;
}

function findJsRuntime() {
  const candidates = [];
  if (process.platform === "win32") {
    if (process.env.LOCALAPPDATA) {
      candidates.push(["deno", path.join(process.env.LOCALAPPDATA, "Microsoft", "WinGet", "Links", "deno.exe")]);
    }
    candidates.push(["deno", path.join(os.homedir(), ".deno", "bin", "deno.exe")]);
  } else {
    candidates.push(["deno", "/usr/local/bin/deno"]);
    candidates.push(["deno", path.join(os.homedir(), ".deno", "bin", "deno")]);
  }
  candidates.push(["deno", "deno"], ["node", "node"], ["bun", "bun"], ["qjs", "qjs"]);

  for (const [runtime, bin] of candidates) {
    if (bin !== runtime && !fs.existsSync(bin)) continue;
    const probe = runCmd(bin, ["--version"]);
    if (probe.ok) {
      return {
        runtime,
        path: bin,
        version: probe.stdout.split(/\r?\n/)[0].trim(),
      };
    }
  }
  return null;
}

function ytdlpAgeDays(ver) {
  const m = /^(\d{4})\.(\d{2})\.(\d{2})/.exec(ver || "");
  if (!m) return null;
  const d = new Date(`${m[1]}-${m[2]}-${m[3]}T00:00:00Z`);
  if (Number.isNaN(d.getTime())) return null;
  return Math.max(0, Math.floor((Date.now() - d.getTime()) / 86400000));
}

async function main() {
  const checks = [];
  const ffmpegOk = runCmd("ffmpeg", ["-version"]).ok && runCmd("ffprobe", ["-version"]).ok;
  checks.push({
    name: "ffmpeg",
    status: ffmpegOk ? "PASS" : "FAIL",
    detail: ffmpegOk ? "ffmpeg and ffprobe reachable" : "ffmpeg or ffprobe missing from PATH",
    fix: ffmpegOk ? null : "Install FFmpeg and add to PATH",
  });

  const ytdlp = findYtdlp();
  const ageDays = ytdlp ? ytdlpAgeDays(ytdlp.version) : null;
  const ytdlpStatus = !ytdlp ? "FAIL" : ageDays !== null && ageDays > 30 ? "WARN" : "PASS";
  checks.push({
    name: "yt-dlp",
    status: ytdlpStatus,
    detail: ytdlp ? `${ytdlp.version} (${ytdlp.cmd}, age: ${ageDays ?? "unknown"}d)` : "yt-dlp not found",
    fix: ytdlpStatus === "PASS" ? null : "Run yt-dlp -U",
  });

  const jsRuntime = findJsRuntime();
  checks.push({
    name: "js_runtime",
    status: jsRuntime ? "PASS" : "FAIL",
    detail: jsRuntime ? `${jsRuntime.runtime} (${jsRuntime.version})` : "No Deno/Node/Bun/QuickJS runtime found",
    fix: jsRuntime ? null : "Install Deno 2.3+ (winget install DenoLand.Deno)",
  });

  const ejsSolver = Boolean(ytdlp && jsRuntime);
  checks.push({
    name: "ejs_solver",
    status: ejsSolver ? "PASS" : "WARN",
    detail: ejsSolver ? "yt-dlp + JS runtime ready (--remote-components ejs:github)" : "EJS solver unavailable without yt-dlp and JS runtime",
    fix: ejsSolver ? null : "Install yt-dlp[default] and Deno 2.3+",
  });

  const cookiesPresent = Boolean(process.env.YTDLP_COOKIES_FILE && fs.existsSync(process.env.YTDLP_COOKIES_FILE));
  checks.push({
    name: "cookies",
    status: cookiesPresent ? "PASS" : "WARN",
    detail: cookiesPresent ? `Cookies file present (${process.env.YTDLP_COOKIES_FILE})` : "No cookies configured (optional; needed for Instagram/flagged IPs)",
    fix: cookiesPresent ? null : "Upload secondary-account cookies.txt in Settings -> Link access",
  });

  const potUrl = process.env.BGUTIL_POT_PROVIDER_URL || "";
  let potReachable = null;
  if (potUrl) {
    try {
      const resp = await fetch(potUrl, { signal: AbortSignal.timeout(3000) });
      potReachable = resp.ok || resp.status < 500;
    } catch {
      potReachable = false;
    }
    checks.push({
      name: "pot_provider",
      status: potReachable ? "PASS" : "WARN",
      detail: `${potUrl} (${potReachable ? "reachable" : "unreachable"})`,
      fix: potReachable ? null : "Start bgutil-provider service (docker compose --profile pot up)",
    });
  } else {
    checks.push({
      name: "pot_provider",
      status: "WARN",
      detail: "Not configured (optional for flagged IPs)",
      fix: "Run docker compose --profile pot up",
    });
  }

  const healthy = ffmpegOk && Boolean(ytdlp) && Boolean(jsRuntime);
  const report = {
    healthy,
    ytdlp_version: ytdlp?.version ?? null,
    ytdlp_age_days: ageDays,
    js_runtime: jsRuntime,
    ejs_solver: ejsSolver,
    ffmpeg_ok: ffmpegOk,
    cookies_present: cookiesPresent,
    pot_provider_reachable: potReachable,
    checks,
  };

  if (jsonMode) {
    console.log(JSON.stringify(report, null, 2));
  } else {
    console.log(`Framely Doctor: ${healthy ? "HEALTHY" : "NEEDS ATTENTION"}`);
    for (const c of checks) {
      console.log(`  [${c.status}] ${c.name}: ${c.detail}`);
      if (c.fix) console.log(`         fix: ${c.fix}`);
    }
  }
  process.exit(healthy ? 0 : 1);
}

main();
