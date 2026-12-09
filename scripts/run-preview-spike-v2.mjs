import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import os from "node:os";
import { createRequire } from "node:module";

const ROOT = path.resolve(import.meta.dirname, "..");
const requireFromFrontend = createRequire(path.join(ROOT, "frontend", "package.json"));
const { chromium, firefox } = requireFromFrontend("playwright");

const PORT = 5179;
const TMP_PUBLIC = path.join(ROOT, "frontend", "public", "_spike_tmp");
const OUT_JSON = path.join(ROOT, "docs", "measurements", "preview_spike_v2.json");

function detectHardware() {
  try {
    const cpu = execFileSync("powershell", ["-NoProfile", "-Command", "(Get-CimInstance Win32_Processor | Select-Object -First 1 -ExpandProperty Name)"], { encoding: "utf8" }).trim();
    const gpu = execFileSync("powershell", ["-NoProfile", "-Command", "(Get-CimInstance Win32_VideoController | Select-Object -First 1 -ExpandProperty Name)"], { encoding: "utf8" }).trim();
    return { cpu, gpu };
  } catch {
    return { cpu: os.cpus()[0]?.model || "unknown", gpu: "unknown" };
  }
}

async function waitForHttp(url, timeoutMs = 25000) {
  const start = Date.now();
  while (Date.now() - start < timeoutMs) {
    try {
      const r = await fetch(url);
      if (r.ok) return;
    } catch {}
    await new Promise((r) => setTimeout(r, 250));
  }
  throw new Error(`Timed out waiting for ${url}`);
}

function runFfmpeg(args) {
  execFileSync("ffmpeg", ["-protocol_whitelist", "file,pipe", "-nostdin", "-y", ...args], {
    stdio: "ignore",
  });
}

function generateSpikeMedia() {
  fs.mkdirSync(TMP_PUBLIC, { recursive: true });
  const userPhonePath = ["C:/data/eval-media/phone.mp4", path.join(ROOT, "data", "eval-media", "phone.mp4")].find((p) =>
    fs.existsSync(p)
  );

  let sourceNote;
  if (userPhonePath) {
    sourceNote = `User-provided phone clip at ${userPhonePath}`;
    // Transcode two proxy segments from user phone clip
    runFfmpeg([
      "-t", "20", "-i", userPhonePath,
      "-vf", "fps=30,scale='if(gte(iw,ih),-2,540)':'if(gte(iw,ih),540,-2)':flags=bilinear,format=yuv420p",
      "-c:v", "libx264", "-preset", "ultrafast", "-crf", "24", "-g", "15", "-keyint_min", "15",
      "-c:a", "aac", "-b:a", "128k", "-ar", "48000", "-movflags", "+faststart",
      path.join(TMP_PUBLIC, "clip_a.mp4"),
    ]);
    fs.copyFileSync(path.join(TMP_PUBLIC, "clip_a.mp4"), path.join(TMP_PUBLIC, "clip_b.mp4"));
  } else {
    sourceNote = "Synthetic high-motion multi-pattern footage (/data/eval-media/phone.mp4 missing)";
    // High-motion synthetic proxy A & B (540x960, 30fps, -g 15)
    runFfmpeg([
      "-f", "lavfi", "-i", "testsrc2=size=540x960:rate=30:duration=22",
      "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=44100:duration=22",
      "-c:v", "libx264", "-preset", "ultrafast", "-crf", "24", "-g", "15", "-keyint_min", "15",
      "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "128k", "-ar", "48000", "-movflags", "+faststart",
      path.join(TMP_PUBLIC, "clip_a.mp4"),
    ]);
    runFfmpeg([
      "-f", "lavfi", "-i", "smptebars=size=540x960:rate=30:duration=22",
      "-f", "lavfi", "-i", "sine=frequency=587:sample_rate=44100:duration=22",
      "-vf", "drawbox=x='mod(t*240,480)':y=200:w=60:h=60:color=#EB64B6:t=fill",
      "-c:v", "libx264", "-preset", "ultrafast", "-crf", "24", "-g", "15", "-keyint_min", "15",
      "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "128k", "-ar", "48000", "-movflags", "+faststart",
      path.join(TMP_PUBLIC, "clip_b.mp4"),
    ]);
  }

  // PiP overlay (60s) & music bed (60s)
  runFfmpeg([
    "-f", "lavfi", "-i", "color=c=#FBF3E4:s=270x480:r=15:d=60",
    "-vf", "drawbox=x='mod(t*120,210)':y=60:w=48:h=48:color=#EB64B6:t=fill",
    "-c:v", "libx264", "-preset", "ultrafast", "-crf", "28", "-g", "15", "-pix_fmt", "yuv420p", "-an",
    "-movflags", "+faststart",
    path.join(TMP_PUBLIC, "pip.mp4"),
  ]);
  runFfmpeg([
    "-f", "lavfi", "-i", "sine=frequency=196:sample_rate=44100:duration=60",
    "-c:a", "aac", "-b:a", "96k",
    path.join(TMP_PUBLIC, "music_bed.m4a"),
  ]);

  // 10-minute (600s) 540p short-GOP proxy for random scrub testing
  runFfmpeg([
    "-f", "lavfi", "-i", "color=c=#0B0D0B:s=540x960:r=15:d=600",
    "-vf", "drawbox=x='mod(t*180,480)':y=300:w=60:h=60:color=#EB64B6:t=fill",
    "-r", "30", "-c:v", "libx264", "-preset", "ultrafast", "-crf", "32", "-g", "15", "-keyint_min", "15",
    "-pix_fmt", "yuv420p", "-an", "-movflags", "+faststart",
    path.join(TMP_PUBLIC, "proxy_10m.mp4"),
  ]);

  // HEVC source -> transcoded through Framely's 540p proxy step
  const hevcRaw = path.join(TMP_PUBLIC, "_raw_hevc.mp4");
  runFfmpeg([
    "-f", "lavfi", "-i", "testsrc2=size=960x540:rate=30:duration=3",
    "-c:v", "libx265", "-preset", "ultrafast", "-crf", "28", "-pix_fmt", "yuv420p",
    hevcRaw,
  ]);
  runFfmpeg([
    "-i", hevcRaw, "-map_metadata", "-1",
    "-vf", "fps=30,scale='if(gte(iw,ih),-2,540)':'if(gte(iw,ih),540,-2)':flags=bilinear,format=yuv420p",
    "-c:v", "libx264", "-preset", "ultrafast", "-crf", "24", "-g", "15", "-keyint_min", "15", "-movflags", "+faststart",
    path.join(TMP_PUBLIC, "hevc_proxy.mp4"),
  ]);
  fs.rmSync(hevcRaw, { force: true });

  // 10-bit HDR-like yuv420p10le source -> transcoded through Framely's SDR tone-map proxy step
  const tenBitRaw = path.join(TMP_PUBLIC, "_raw_10bit.mp4");
  runFfmpeg([
    "-f", "lavfi", "-i", "testsrc2=size=960x540:rate=30:duration=3",
    "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p10le",
    tenBitRaw,
  ]);
  runFfmpeg([
    "-i", tenBitRaw, "-map_metadata", "-1",
    "-vf", "fps=30,scale='if(gte(iw,ih),-2,540)':'if(gte(iw,ih),540,-2)':flags=bilinear,eq=contrast=1.04:saturation=1.08,format=yuv420p",
    "-c:v", "libx264", "-preset", "ultrafast", "-crf", "24", "-g", "15", "-keyint_min", "15",
    "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-movflags", "+faststart",
    path.join(TMP_PUBLIC, "tenbit_proxy.mp4"),
  ]);
  fs.rmSync(tenBitRaw, { force: true });

  return { sourceNote };
}

async function runBrowserSuite(name, launcherFn, urlQuery = "", durationSec = 60.0) {
  let browser;
  const pageErrors = [];
  let headed = true;
  try {
    browser = await launcherFn(true);
  } catch {
    headed = false;
    browser = await launcherFn(false);
  }
  try {
    const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
    const page = await context.newPage();
    await page.bringToFront().catch(() => {});
    page.on("pageerror", (e) => pageErrors.push(e.message));
    page.on("console", (msg) => {
      if (msg.type() === "error") pageErrors.push(msg.text());
    });
    await page.goto(`http://127.0.0.1:${PORT}/spike-preview${urlQuery}`, { waitUntil: "domcontentloaded" });
    await page.waitForFunction(() => typeof window.__runSpikeBenchmark === "function", { timeout: 25000 });
    await page.evaluate(() => new Promise((r) => setTimeout(r, 350)));

    const config = {
      durationSec,
      proxy10mSrc: "/_spike_tmp/proxy_10m.mp4",
      hevcProxySrc: "/_spike_tmp/hevc_proxy.mp4",
      tenBitProxySrc: "/_spike_tmp/tenbit_proxy.mp4",
    };
    const metrics = await page.evaluate((cfg) => window.__runSpikeBenchmark(cfg), config);
    await context.close();
    return { name, headed, passed: true, pageErrors, metrics };
  } catch (err) {
    return { name, headed, passed: false, error: err?.message || String(err), pageErrors };
  } finally {
    await browser?.close().catch(() => {});
  }
}

async function main() {
  const hw = detectHardware();
  console.log("Generating Spike v2 media...");
  const { sourceNote } = generateSpikeMedia();

  const viteBin = path.join(ROOT, "frontend", "node_modules", "vite", "bin", "vite.js");
  const viteProc = spawn(process.execPath, [viteBin, "--host", "127.0.0.1", "--port", String(PORT)], {
    cwd: path.join(ROOT, "frontend"),
    stdio: ["ignore", "pipe", "pipe"],
  });

  try {
    await waitForHttp(`http://127.0.0.1:${PORT}/spike-preview`, 25000);
    console.log("Running Chrome Spike v2 (60s + 10m scrub + HEVC + 10-bit)...");
    const chromeRes = await runBrowserSuite(
      "Chrome (real machine)",
      (headed) =>
        chromium.launch({
          channel: "chrome",
          headless: !headed,
          args: ["--autoplay-policy=no-user-gesture-required", "--enable-precise-memory-info"],
        }),
      "",
      60.0
    );

    console.log("Running Firefox Spike v2 (60s + 10m scrub + HEVC + 10-bit)...");
    const firefoxRes = await runBrowserSuite(
      "Firefox (Playwright 159)",
      (headed) =>
        firefox.launch({
          headless: !headed,
          firefoxUserPrefs: { "media.autoplay.default": 0 },
        }),
      "",
      60.0
    );

    console.log("Running Firefox Single-Video Fallback verify (15s)...");
    const firefoxFallbackRes = await runBrowserSuite(
      "Firefox Fallback Mode",
      (headed) =>
        firefox.launch({
          headless: !headed,
          firefoxUserPrefs: { "media.autoplay.default": 0 },
        }),
      "?fallback=1",
      15.0
    );

    const report = {
      measured_at: new Date().toISOString(),
      hardware: hw,
      source_note: sourceNote,
      results: [chromeRes, firefoxRes, firefoxFallbackRes],
    };
    fs.mkdirSync(path.dirname(OUT_JSON), { recursive: true });
    fs.writeFileSync(OUT_JSON, JSON.stringify(report, null, 2));
    console.log(JSON.stringify(report, null, 2));
  } finally {
    try { viteProc.kill("SIGKILL"); } catch {}
    if (process.platform === "win32") {
      try { execFileSync("taskkill", ["/pid", String(viteProc.pid), "/T", "/F"], { stdio: "ignore" }); } catch {}
    }
    await new Promise((r) => setTimeout(r, 400));
    fs.rmSync(TMP_PUBLIC, { recursive: true, force: true });
  }
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
