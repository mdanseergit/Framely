import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const ROOT = process.cwd();
const BASE_UI = "http://127.0.0.1:5173";
const BASE_API = "http://127.0.0.1:8000";
const OUT_DIR = path.join(ROOT, "docs/screens");
fs.mkdirSync(OUT_DIR, { recursive: true });

const chromeBin = [
  "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
  "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
].find((p) => fs.existsSync(p));
if (!chromeBin) throw new Error("Chrome/Edge not found");

async function waitForHttp(url, timeoutMs = 30000) {
  const t0 = Date.now();
  while (Date.now() - t0 < timeoutMs) {
    try { const r = await fetch(url); if (r.ok) return r; } catch {}
    await new Promise((r) => setTimeout(r, 300));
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
        const e = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        if (msg.error) e.reject(new Error(`${e.method}: ${msg.error.message}`));
        else e.resolve(msg.result);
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

async function runSampleTask() {
  const samplePath = path.join(ROOT, "examples/framely-sample-talk.mp4");
  const r = await fetch(`${BASE_API}/tasks`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({
      url: samplePath,
      source_title: "Framely Sample Talk — Hook, Framing & Zero-Key Workflow",
      num_clips: 4,
      aspect_ratio: "9:16",
      quality_mode: "fast",
    }),
  });
  const created = await r.json();
  if (!created.task_id) throw new Error(`Create failed: ${JSON.stringify(created)}`);
  console.log("Sample task created:", created.task_id);
  const t0 = Date.now();
  while (Date.now() - t0 < 240000) {
    await new Promise((x) => setTimeout(x, 2000));
    const t = await (await fetch(`${BASE_API}/tasks/${created.task_id}`)).json();
    if (t.status === "completed") {
      console.log(`Sample task completed in ${((Date.now() - t0) / 1000).toFixed(1)}s (${(t.clips || []).length} clips)`);
      return t;
    }
    if (t.status === "error") throw new Error(`Sample task error: ${t.error_message}`);
  }
  throw new Error("Sample task timed out");
}

async function main() {
  await waitForHttp(`${BASE_API}/healthz`);
  await waitForHttp(BASE_UI);
  const task = await runSampleTask();
  const clipId = task.clips?.[0]?.id;
  if (!clipId) throw new Error("Sample task produced 0 clips");

  const cdpPort = 9248;
  const userDataDir = fs.mkdtempSync(path.join(os.tmpdir(), "framely-sample-ui-"));
  const chrome = spawn(
    chromeBin,
    ["--headless=new", "--disable-gpu", "--no-sandbox", `--remote-debugging-port=${cdpPort}`, `--user-data-dir=${userDataDir}`, "about:blank"],
    { stdio: "ignore" }
  );

  let cdp;
  try {
    const targets = await (await waitForHttp(`http://127.0.0.1:${cdpPort}/json/list`)).json();
    const page = targets.find((t) => t.type === "page") || targets[0];
    cdp = new CdpClient(page.webSocketDebuggerUrl);
    await cdp.connect();
    await cdp.send("Page.enable");
    await cdp.send("Runtime.enable");
    await cdp.send("Emulation.setDeviceMetricsOverride", { width: 1440, height: 960, deviceScaleFactor: 1, mobile: false });

    const snap = async (url, fname, afterJs = null) => {
      await cdp.send("Page.navigate", { url });
      await new Promise((r) => setTimeout(r, 1800));
      if (afterJs) {
        await cdp.send("Runtime.evaluate", { expression: afterJs, awaitPromise: true });
        await new Promise((r) => setTimeout(r, 600));
      }
      const shot = await cdp.send("Page.captureScreenshot", { format: "png" });
      const outPath = path.join(OUT_DIR, fname);
      fs.writeFileSync(outPath, Buffer.from(shot.data, "base64"));
      console.log(`Captured ${fname}: ${(fs.statSync(outPath).size / 1024).toFixed(1)} KB`);
    };

    await snap(`${BASE_UI}/`, "home-1440.png");
    await snap(
      `${BASE_UI}/`,
      "setup-1440.png",
      `(async () => {
        const inp = document.querySelector('input[placeholder*="Paste"], input[type="url"], input');
        if (inp) {
          const setter = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value').set;
          setter.call(inp, 'examples/framely-sample-talk.mp4');
          inp.dispatchEvent(new Event('input', { bubbles: true }));
        }
        const gen = [...document.querySelectorAll('button')].find(b => /generate/i.test(b.textContent || ''));
        if (gen) gen.click();
      })()`
    );
    await snap(`${BASE_UI}/task/${task.id}`, "results-sample-1440.png");
    await snap(`${BASE_UI}/task/${task.id}/edit/${clipId}`, "editor-sample-1440.png");

    if (cdp.errors.length) throw new Error(`UI runtime errors: ${cdp.errors.join("; ")}`);
  } finally {
    try { cdp?.close(); } catch {}
    chrome.kill("SIGKILL");
  }
}

main().then(() => process.exit(0)).catch((e) => { console.error(e); process.exit(1); });
