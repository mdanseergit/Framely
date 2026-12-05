import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";

const ROOT = process.cwd();
const OUT_DIR = path.join(ROOT, "docs/branding-check");
fs.mkdirSync(OUT_DIR, { recursive: true });

const svgPath = path.join(ROOT, "assets/branding/framely-banner-animated.svg");
const svgText = fs.readFileSync(svgPath, "utf8");
const svgBytes = fs.statSync(svgPath).size;

// 1. Static SVG safety & budget checks
assert.ok(svgBytes <= 80 * 1024, `Animated banner too large: ${svgBytes} bytes (> 80 KB)`);
assert.ok(!/<script\b/i.test(svgText), "Animated banner contains forbidden <script> tag");
assert.ok(!/\bhref\s*=\s*["']https?:/i.test(svgText), "Animated banner contains external URL href");
assert.ok(svgText.includes("@media (prefers-reduced-motion: reduce)"), "Missing prefers-reduced-motion block");
assert.ok(svgText.includes("viewBox=\"0 0 1280 360\""), "Expected 1280x360 viewBox");

// Verify all static SVGs exist & have no script/external refs
for (const name of ["framely-mark.svg", "framely-wordmark.svg", "framely-logo.svg", "favicon.svg"]) {
  const p = path.join(ROOT, "assets/branding", name);
  const txt = fs.readFileSync(p, "utf8");
  assert.ok(!/<script\b/i.test(txt) && !/\bhref\s*=\s*["']https?:/i.test(txt), `Unsafe ref in ${name}`);
}

const chromeBin = [
  "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
  "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
].find((p) => fs.existsSync(p));
assert.ok(chromeBin, "Chrome/Edge required to verify SVG rendering in <img> tag");

async function waitForHttp(url, timeoutMs = 10000) {
  const t0 = Date.now();
  while (Date.now() - t0 < timeoutMs) {
    try { const r = await fetch(url); if (r.ok) return r; } catch {}
    await new Promise((r) => setTimeout(r, 200));
  }
  throw new Error(`Timed out waiting for ${url}`);
}

class CdpClient {
  constructor(wsUrl) {
    this.ws = new WebSocket(wsUrl);
    this.nextId = 1;
    this.pending = new Map();
    this.errors = [];
  }
  async connect() {
    await new Promise((resolve, reject) => {
      this.ws.addEventListener("open", resolve, { once: true });
      this.ws.addEventListener("error", reject, { once: true });
    });
    this.ws.addEventListener("message", (ev) => {
      const msg = JSON.parse(String(ev.data));
      if (msg.method === "Runtime.exceptionThrown") this.errors.push(msg.params?.exceptionDetails?.text || "Runtime exception");
      if (msg.id && this.pending.has(msg.id)) {
        const entry = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        if (msg.error) entry.reject(new Error(`${entry.method}: ${msg.error.message}`));
        else entry.resolve(msg.result);
      }
    });
  }
  send(method, params = {}) {
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject, method });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }
  close() { this.ws.close(); }
}

async function main() {
  // Serve tiny HTML host embedding framely-banner-animated.svg inside an <img> tag (same as GitHub README)
  const server = http.createServer((req, res) => {
    const u = (req.url || "/").split("?")[0];
    if (u === "/test.html") {
      res.writeHead(200, { "Content-Type": "text/html" });
      res.end(`<!doctype html><html><body style="margin:0;overflow:hidden;background:#FBF3E4"><img id="hero" src="/assets/branding/framely-banner-animated.svg" width="1280" height="360" style="display:block" /></body></html>`);
      return;
    }
    const target = path.resolve(path.join(ROOT, decodeURIComponent(u)));
    if (!fs.existsSync(target) || fs.statSync(target).isDirectory()) { res.writeHead(404); res.end(); return; }
    res.writeHead(200, { "Content-Type": target.endsWith(".svg") ? "image/svg+xml" : "application/octet-stream" });
    fs.createReadStream(target).pipe(res);
  });
  await new Promise((r) => server.listen(8791, "127.0.0.1", r));

  const cdpPort = 9246;
  const userDataDir = fs.mkdtempSync(path.join(os.tmpdir(), "framely-brand-"));
  const chrome = spawn(
    chromeBin,
    ["--headless=new", "--disable-gpu", "--no-sandbox", `--remote-debugging-port=${cdpPort}`, `--user-data-dir=${userDataDir}`, "about:blank"],
    { stdio: "ignore" }
  );

  let cdp;
  try {
    const targets = await (await waitForHttp(`http://127.0.0.1:${cdpPort}/json/list`)).json();
    console.log("CDP targets:", targets.map(t => ({ id: t.id, type: t.type, url: t.url })));
    const page = targets.find((t) => t.type === "page") || targets[0];
    assert.ok(page?.webSocketDebuggerUrl, `No CDP page target found in ${JSON.stringify(targets)}`);
    cdp = new CdpClient(page.webSocketDebuggerUrl);
    await cdp.connect();
    await cdp.send("Page.enable");
    await cdp.send("Runtime.enable");
    await cdp.send("Emulation.setDeviceMetricsOverride", { width: 1280, height: 360, deviceScaleFactor: 1, mobile: false });

    const times = [0.1, 0.5, 1.0, 1.5, 2.5, 5.0];
    await cdp.send("Page.navigate", { url: "http://127.0.0.1:8791/test.html" });
    const startWall = Date.now();
    await new Promise((r) => setTimeout(r, 120));

    for (const t of times) {
      const targetMs = startWall + t * 1000;
      const wait = Math.max(0, targetMs - Date.now());
      if (wait > 0) await new Promise((r) => setTimeout(r, wait));
      const shot = await cdp.send("Page.captureScreenshot", { format: "png" });
      const fname = t === 0.1 ? "banner-t0.png" : `banner-t${String(t).replace(".", "_")}.png`;
      fs.writeFileSync(path.join(OUT_DIR, fname), Buffer.from(shot.data, "base64"));
    }

    const imgCheck = await cdp.send("Runtime.evaluate", {
      expression: `(() => { const el = document.getElementById("hero"); return { complete: el.complete, naturalWidth: el.naturalWidth, naturalHeight: el.naturalHeight }; })()`,
      returnByValue: true,
    });
    const imgInfo = imgCheck.result?.value;
    assert.ok(imgInfo?.complete && imgInfo?.naturalWidth === 1280 && imgInfo?.naturalHeight === 360, `Bad <img> load: ${JSON.stringify(imgInfo)}`);
    assert.equal(cdp.errors.length, 0, `Runtime errors: ${cdp.errors.join("; ")}`);

    console.log(`[PASS] Animated SVG verified in Chromium <img> (${svgBytes} bytes, 1280x360), frames saved in docs/branding-check/`);
  } finally {
    try { cdp?.close(); } catch {}
    chrome.kill("SIGKILL");
    server.closeAllConnections?.();
    server.close();
  }
}

main().then(() => process.exit(0)).catch((e) => { console.error(e); process.exit(1); });
