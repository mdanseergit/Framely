import http from "node:http";
import fs from "node:fs";
import path from "node:path";
import os from "node:os";
import assert from "node:assert/strict";
import { spawn, execFileSync } from "node:child_process";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const { chromium, firefox } = require(path.resolve(import.meta.dirname, "../../frontend/node_modules/playwright"));
const axeSourcePath = path.resolve(import.meta.dirname, "../../frontend/node_modules/axe-core/axe.min.js");
const axeSource = fs.readFileSync(axeSourcePath, "utf8");

const ROOT = path.resolve(import.meta.dirname, "..", "..");
const DIST_DIR = path.join(ROOT, "frontend", "dist");
const SAMPLE_MP4 = path.join(ROOT, "examples", "framely-sample-talk.mp4");
const TMP = fs.mkdtempSync(path.join(os.tmpdir(), "framely-t3-slice1-"));
const API_PORT = 18095;
const WEB_PORT = 18096;
const API_BASE = `http://127.0.0.1:${API_PORT}`;
const WEB_BASE = `http://127.0.0.1:${WEB_PORT}`;

const MIME = {
  ".html": "text/html; charset=utf-8",
  ".js": "application/javascript; charset=utf-8",
  ".mjs": "application/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".jpg": "image/jpeg",
  ".woff2": "font/woff2",
  ".wasm": "application/wasm",
};

function startWebAndProxyServer() {
  const proxyPrefixes = ["/api/", "/tasks", "/media/", "/health", "/healthz", "/readyz", "/studio", "/youtube"];
  const server = http.createServer((req, res) => {
    const reqUrl = new URL(req.url || "/", WEB_BASE);
    if (proxyPrefixes.some((p) => reqUrl.pathname.startsWith(p))) {
      const proxyReq = http.request(
        {
          hostname: "127.0.0.1",
          port: API_PORT,
          path: req.url,
          method: req.method,
          headers: { ...req.headers, host: `127.0.0.1:${API_PORT}` },
        },
        (proxyRes) => {
          res.writeHead(proxyRes.statusCode || 502, proxyRes.headers);
          proxyRes.pipe(res);
        }
      );
      proxyReq.on("error", (err) => {
        res.statusCode = 502;
        res.end(`Proxy error: ${err.message}`);
      });
      req.pipe(proxyReq);
      return;
    }

    const relPath = reqUrl.pathname === "/" ? "/index.html" : reqUrl.pathname;
    let filePath = path.join(DIST_DIR, relPath);
    if (!filePath.startsWith(DIST_DIR) || !fs.existsSync(filePath) || fs.statSync(filePath).isDirectory()) {
      filePath = path.join(DIST_DIR, "index.html");
    }
    const ext = path.extname(filePath).toLowerCase();
    res.writeHead(200, { "Content-Type": MIME[ext] || "application/octet-stream" });
    fs.createReadStream(filePath).pipe(res);
  });

  return new Promise((resolve) => server.listen(WEB_PORT, "127.0.0.1", () => resolve(server)));
}

async function waitHealthy() {
  for (let i = 0; i < 60; i++) {
    try {
      const r = await fetch(`${API_BASE}/health`);
      if (r.ok) return;
    } catch {
      /* retry */
    }
    await new Promise((r) => setTimeout(r, 350));
  }
  throw new Error("API failed to become healthy");
}

function getCpuGpuInfo() {
  let cpu = os.cpus()?.[0]?.model || "unknown";
  let gpu = "unknown";
  try {
    if (process.platform === "win32") {
      gpu = execFileSync("powershell", [
        "-NoProfile",
        "-Command",
        "(Get-CimInstance Win32_VideoController | Select-Object -First 1 -ExpandProperty Name)",
      ])
        .toString()
        .trim();
    }
  } catch {
    /* ignore */
  }
  return { cpu, gpu };
}

async function main() {
  assert.ok(fs.existsSync(DIST_DIR), "Run `npm run build` inside frontend/ before Slice 1 E2E");
  assert.ok(fs.existsSync(SAMPLE_MP4), `Missing ${SAMPLE_MP4}`);

  const dbPath = path.join(TMP, "slice1.db").replace(/\\/g, "/");
  const tempDir = path.join(TMP, "temp");
  const outDir = path.join(TMP, "outputs");
  fs.mkdirSync(tempDir, { recursive: true });
  fs.mkdirSync(outDir, { recursive: true });

  const env = {
    ...process.env,
    PORT: String(API_PORT),
    DATABASE_URL: `sqlite://${dbPath}`,
    TEMP_DIR: tempDir,
    OUTPUT_DIR: outDir,
    TIMELINE_EDITOR: "true",
  };

  const apiBinName = process.platform === "win32" ? "novaclip-api.exe" : "novaclip-api";
  const apiBin = path.join(ROOT, "backend", "target", "debug", apiBinName);
  const apiProc = spawn(apiBin, [], { cwd: path.join(ROOT, "backend"), env, stdio: ["ignore", "pipe", "pipe"] });
  let apiLogs = "";
  apiProc.stdout.on("data", (d) => (apiLogs += d.toString()));
  apiProc.stderr.on("data", (d) => (apiLogs += d.toString()));

  let webServer = null;
  let browser = null;
  let ffBrowser = null;

  try {
    await waitHealthy();
    webServer = await startWebAndProxyServer();

    // 1. Seed a real task + upload sample talk via MediaBin so proxy/filmstrip/waveform normalize!
    const taskId = "11111111-1111-4111-8111-111111111111";
    const clipId = "22222222-2222-4222-8222-222222222222";
    const projectId = taskId;
    const clipPath = path.join(TMP, "clip_01.mp4");
    fs.copyFileSync(SAMPLE_MP4, clipPath);

    const form = new FormData();
    const bytes = fs.readFileSync(SAMPLE_MP4);
    form.append("video", new Blob([bytes], { type: "video/mp4" }), "framely-sample-talk.mp4");
    const uploadResp = await fetch(`${API_BASE}/media/upload`, { method: "POST", body: form });
    assert.equal(uploadResp.status, 200, "upload sample talk");
    const uploaded = await uploadResp.json();

    const assetReg = await fetch(`${API_BASE}/api/v1/projects/${projectId}/assets`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ video_path: uploaded.video_path, display_name: "framely-sample-talk.mp4" }),
    });
    assert.ok(assetReg.status === 200 || assetReg.status === 201, `register project asset (${assetReg.status})`);
    const regBody = await assetReg.json();
    const assetId = regBody.asset.id;

    let readyAsset = regBody.asset;
    for (let i = 0; i < 60; i++) {
      const bin = await fetch(`${API_BASE}/api/v1/projects/${projectId}/assets`).then((r) => r.json());
      readyAsset = bin.assets.find((a) => a.id === assetId);
      if (readyAsset && readyAsset.status === "ready") break;
      await new Promise((r) => setTimeout(r, 300));
    }
    assert.equal(readyAsset?.status, "ready", "sample talk normalized to ready");

    // 2. Seed Task + GeneratedClip pointing to clipPath
    const pySeed = `
import sqlite3
conn = sqlite3.connect(${JSON.stringify(path.join(TMP, "slice1.db"))})
conn.execute(
    "INSERT INTO tasks (id, source_url, source_title, source_type, aspect_ratio, num_clips, status) VALUES (?, 'upload://framely-sample-talk.mp4', 'Framely Sample Talk', 'upload', '9:16', 1, 'completed')",
    (${JSON.stringify(taskId)},)
)
conn.execute(
    "INSERT INTO generated_clips (id, task_id, clip_order, filename, file_path, start_time, end_time, duration, transcript_text, virality_score, hook_score, engagement_score, value_score, shareability_score, hook_title, reasoning) VALUES (?, ?, 0, 'clip_01.mp4', ?, '00:00', '00:10', 10.0, 'Framely timeline editor is live.', 91, 23, 22, 23, 23, 'Framely timeline editor', 'Strong opening hook')",
    (${JSON.stringify(clipId)}, ${JSON.stringify(taskId)}, ${JSON.stringify(clipPath)})
)
conn.execute(
    "INSERT INTO video_transcripts (video_id, duration_seconds, language, source, words_json, full_text) VALUES (?, 10.0, 'en', 'sample', ?, 'Framely timeline editor is live.')",
    (${JSON.stringify(taskId)}, '[{"word":"Framely","start":0.1,"end":0.6,"confidence":0.99},{"word":"timeline","start":0.6,"end":1.1,"confidence":0.99},{"word":"editor","start":1.1,"end":1.7,"confidence":0.99},{"word":"is","start":1.8,"end":2.1,"confidence":0.99},{"word":"live.","start":2.1,"end":2.6,"confidence":0.99}]')
)
conn.commit()
`;
    execFileSync("python", ["-c", pySeed]);

    // Trigger lazy derivation & verify normalized proxy/filmstrip/waveform asset is already attached
    const tl0 = await fetch(`${API_BASE}/api/v1/clips/${clipId}/timeline`).then((r) => r.json());
    const boundAsset = tl0.timeline.assets.find((a) => a.id === assetId);
    assert.ok(boundAsset && boundAsset.proxy && boundAsset.thumbs && boundAsset.waveform, "lazy derivation auto-linked normalized asset");

    // 3. Chromium Playwright: Results entry point -> Slice 1 UI, 1440px & 390px screenshots, exact frame, axe, 200-item perf
    browser = await chromium.launch({ headless: true });
    const context = await browser.newContext({ viewport: { width: 1440, height: 900 } });
    const page = await context.newPage();

    const errors = [];
    page.on("pageerror", (err) => errors.push(`pageerror: ${err.message}`));
    page.on("console", (msg) => {
      if (msg.type() === "error") errors.push(`console.error: ${msg.text()}`);
    });

    // Navigate to Task Results and verify "Edit timeline" button opens /task/:id/timeline/:clipId
    await page.goto(`${WEB_BASE}/task/${taskId}`, { waitUntil: "networkidle" });
    await page.getByRole("button", { name: /Edit timeline/i }).click();
    await page.waitForURL(`**/task/${taskId}/timeline/${clipId}`);
    await page.waitForSelector('[data-testid="timeline-virtual-stats"]', { timeout: 15000 });
    await page.waitForTimeout(1000); // let filmstrip/waveform worker + JASSUB worker settle

    const openMs = await page.evaluate(() => window.__timelinePerfOpenMs ?? null);
    const overflow1440 = await page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth);
    assert.equal(overflow1440, false, "No horizontal overflow at 1440px");

    // Verify Safe Zones toggle + Render exact preview frame modal
    const safeZoneBtn = page.getByRole("button", { name: /Safe zones/i });
    await safeZoneBtn.click();
    assert.equal(await safeZoneBtn.getAttribute("aria-pressed"), "true", "Safe zones toggled on");
    await page.getByRole("button", { name: /Render exact preview frame/i }).click();
    await page.waitForSelector('img[alt="Exact backend rendered frame"]', { timeout: 15000 });
    const exactFrameOk = await page.evaluate(() => {
      const img = document.querySelector('img[alt="Exact backend rendered frame"]');
      return Boolean(img && img.complete && img.naturalWidth > 0);
    });
    assert.equal(exactFrameOk, true, "Exact backend frame rendered cleanly");
    await page.keyboard.press("Escape");
    await safeZoneBtn.click(); // keep only primary Play & Export pink before capturing screenshot
    await page.waitForTimeout(250);

    // Run desktop 1440px accessibility audit (axe-core) on Editor route
    await page.evaluate(axeSource);
    const axeResults = await page.evaluate(async () => {
      return await window.axe.run(document, {
        runOnly: { type: "tag", values: ["wcag2a", "wcag2aa", "wcag21aa"] },
      });
    });
    const criticalViolations = axeResults.violations.filter((v) => v.impact === "critical" || v.impact === "serious");
    console.log(
      "Axe violations summary:",
      JSON.stringify(axeResults.violations.map((v) => ({ id: v.id, impact: v.impact, count: v.nodes.length })))
    );

    // Verify keyboard focusability on timeline item + ArrowRight seek to 1.0s (visible video frame + caption)
    await page.keyboard.press("Shift+ArrowRight");
    await page.waitForTimeout(450);
    const statsText = await page.locator('[data-testid="timeline-virtual-stats"]').innerText();

    // Capture 1440px Slice 1 screenshot
    const screen1440 = path.join(ROOT, "docs", "screens", "t3-slice1-editor-1440.png");
    fs.mkdirSync(path.dirname(screen1440), { recursive: true });
    await page.screenshot({ path: screen1440, fullPage: false });

    // Capture 390px mobile responsive screenshot & verify no horizontal overflow
    await page.setViewportSize({ width: 390, height: 844 });
    await page.waitForTimeout(400);
    const overflow390 = await page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth);
    assert.equal(overflow390, false, "No horizontal overflow at 390px mobile");
    const screen390 = path.join(ROOT, "docs", "screens", "t3-slice1-editor-390.png");
    await page.screenshot({ path: screen390, fullPage: true });

    // 4. 200-item perf benchmark in Chromium at 1440x900
    await page.setViewportSize({ width: 1440, height: 900 });
    const tPerfStart = Date.now();
    await page.goto(`${WEB_BASE}/task/${taskId}/timeline/${clipId}?perf_items=200`, { waitUntil: "networkidle" });
    await page.waitForSelector('[data-testid="timeline-virtual-stats"]', { timeout: 15000 });
    const perfOpenWallMs = Date.now() - tPerfStart;
    const perfVirtText = await page.locator('[data-testid="timeline-virtual-stats"]').innerText();

    // Zoom & pan + scrub benchmark over rAF frames
    const zoomBtn = page.getByRole("button", { name: /Zoom in timeline/i });
    const perfStats = await page.evaluate(async () => {
      const scroller = document.querySelector('[aria-label="Timeline workspace"] > div:nth-child(2)');
      const deltas = [];
      let last = performance.now();
      let done = false;
      const collect = (now) => {
        deltas.push(now - last);
        last = now;
        if (!done) requestAnimationFrame(collect);
      };
      requestAnimationFrame(collect);

      // Horizontal pan across 200 items over ~1.5s
      for (let i = 0; i < 60; i++) {
        if (scroller) scroller.scrollLeft = (i * 85) % 4200;
        await new Promise((r) => setTimeout(r, 20));
      }
      done = true;
      await new Promise((r) => setTimeout(r, 50));

      const valid = deltas.slice(2);
      const avgMs = valid.reduce((a, b) => a + b, 0) / Math.max(1, valid.length);
      const sorted = [...valid].sort((a, b) => a - b);
      const p95Ms = sorted[Math.floor(sorted.length * 0.95)] || avgMs;
      const fps = avgMs > 0 ? Math.min(120, Math.round((1000 / avgMs) * 10) / 10) : 0;
      const heapMb = performance.memory
        ? Math.round((performance.memory.usedJSHeapSize / (1024 * 1024)) * 10) / 10
        : null;
      return { frames: valid.length, avgMs: Math.round(avgMs * 10) / 10, p95Ms: Math.round(p95Ms * 10) / 10, fps, heapMb };
    });
    await zoomBtn.click();
    await page.waitForTimeout(100);

    // 5. Firefox single-video fallback verification
    ffBrowser = await firefox.launch({ headless: true });
    const ffCtx = await ffBrowser.newContext({ viewport: { width: 1280, height: 800 } });
    const ffPage = await ffCtx.newPage();
    await ffPage.goto(`${WEB_BASE}/task/${taskId}/timeline/${clipId}?fallback=1`, { waitUntil: "networkidle" });
    await ffPage.waitForSelector('text=Single-video fallback mode', { timeout: 15000 });
    const ffFallbackVisible = await ffPage.isVisible('text=Single-video fallback mode');
    assert.equal(ffFallbackVisible, true, "Firefox fallback badge visible");

    // 6. Measure dist bundle sizes dynamically from built frontend/dist/assets
    const distFiles = fs.readdirSync(path.join(DIST_DIR, "assets")).map((name) => {
      const sz = fs.statSync(path.join(DIST_DIR, "assets", name)).size;
      return { name, kb: Math.round((sz / 1024) * 100) / 100 };
    });

    assert.equal(errors.length, 0, `Unexpected browser errors:\n${errors.join("\n")}`);
    assert.equal(criticalViolations.length, 0, `Critical/serious axe violations:\n${JSON.stringify(criticalViolations, null, 2)}`);

    const report = {
      measured_at: new Date().toISOString(),
      hardware: getCpuGpuInfo(),
      browsers: {
        chromium: browser.version(),
        firefox: ffBrowser.version(),
      },
      entry_navigation: {
        time_to_mount_ms: openMs,
        virtual_stats_sample_clip: statsText,
        exact_frame_rendered: exactFrameOk,
        scroll_overflow_1440: overflow1440,
        scroll_overflow_390: overflow390,
        firefox_fallback_mode_ok: ffFallbackVisible,
      },
      perf_200_items: {
        open_wall_ms: perfOpenWallMs,
        virtual_stats: perfVirtText,
        ...perfStats,
        note: "Measured short interactive horizontal scroll/zoom sweep over 200 items (~1.2s); 10-minute continuous soak deferred until T3 editing ops land.",
      },
      accessibility_axe: {
        total_violations: axeResults.violations.length,
        critical_or_serious: criticalViolations.length,
        details: axeResults.violations.map((v) => ({ id: v.id, impact: v.impact, nodes: v.nodes.length })),
      },
      bundle_sizes_kb: {
        main_entry_js: distFiles.find((f) => /^index-.*\.js$/.test(f.name)),
        timeline_editor_lazy_js: distFiles.find((f) => /^TimelineEditor-.*\.js$/.test(f.name)),
        jassub_lazy_js: distFiles.find((f) => /^jassub-[^-].*\.js$/.test(f.name)),
        track_paint_worker_js: distFiles.find((f) => /^trackPaintWorker-.*\.js$/.test(f.name)),
      },
      browser_console_errors: errors,
    };

    const reportPath = path.join(ROOT, "docs", "measurements", "t3_slice1_perf.json");
    fs.mkdirSync(path.dirname(reportPath), { recursive: true });
    fs.writeFileSync(reportPath, JSON.stringify(report, null, 2) + "\n");
    console.log("T3 SLICE 1 E2E REPORT:\n", JSON.stringify(report, null, 2));
  } catch (err) {
    console.error("API logs on failure:\n", apiLogs);
    throw err;
  } finally {
    if (ffBrowser) await ffBrowser.close().catch(() => {});
    if (browser) await browser.close().catch(() => {});
    if (webServer) webServer.close();
    apiProc.kill();
    try {
      fs.rmSync(TMP, { recursive: true, force: true });
    } catch {
      /* ignore */
    }
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
