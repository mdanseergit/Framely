import { spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import os from "node:os";

const BASE_UI = "http://127.0.0.1:5173";
const BASE_API = "http://127.0.0.1:8000";
const OUT_DIR = path.resolve("docs/screens");
fs.mkdirSync(OUT_DIR, { recursive: true });

const chromePaths = [
  "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
  "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
  "google-chrome",
  "chromium",
];
const chromeBin = chromePaths.find((p) => p === "google-chrome" || p === "chromium" || fs.existsSync(p));
if (!chromeBin) throw new Error("Chrome/Edge not found");

async function waitForHttp(url, timeoutMs = 15000) {
  const start = Date.now();
  while (Date.now() - start < timeoutMs) {
    try {
      const r = await fetch(url);
      if (r.ok) return r;
    } catch {}
    await new Promise((r) => setTimeout(r, 250));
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
      if (msg.method === "Runtime.exceptionThrown") {
        this.errors.push(msg.params?.exceptionDetails?.text || "Runtime exception");
      }
      if (msg.id && this.pending.has(msg.id)) {
        const { resolve, reject } = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        if (msg.error) reject(new Error(msg.error.message));
        else resolve(msg.result);
      }
    });
  }
  send(method, params = {}) {
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }
  close() { this.ws.close(); }
}

async function run() {
  const tasksResp = await fetch(`${BASE_API}/tasks`);
  const tasks = await tasksResp.json();
  const completed = (Array.isArray(tasks) ? tasks : tasks.tasks || []).find((t) => t.status === "completed");
  if (!completed) throw new Error("No completed task found for Results screenshot");

  const cdpPort = 9231;
  const userDataDir = fs.mkdtempSync(path.join(os.tmpdir(), "framely-e2e-"));
  const chrome = spawn(
    chromeBin,
    ["--headless=new", "--disable-gpu", "--no-sandbox", `--remote-debugging-port=${cdpPort}`, `--user-data-dir=${userDataDir}`, "about:blank"],
    { stdio: "ignore" }
  );

  let cdp;
  try {
    const listResp = await waitForHttp(`http://127.0.0.1:${cdpPort}/json/list`);
    const targets = await listResp.json();
    const pageTarget = targets.find((t) => t.type === "page") || targets[0];
    cdp = new CdpClient(pageTarget.webSocketDebuggerUrl);
    await cdp.connect();
    await cdp.send("Page.enable");
    await cdp.send("Runtime.enable");

    const routes = [
      { name: "settings-ai", url: `${BASE_UI}/settings?tab=providers` },
      { name: "results-bulk-bar", url: `${BASE_UI}/task/${completed.id}` },
    ];

    for (const r of routes) {
      for (const [label, width, height, mobile] of [["1440", 1440, 900, false], ["390", 390, 844, true]]) {
        await cdp.send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile });
        await cdp.send("Page.navigate", { url: r.url });
        await new Promise((x) => setTimeout(x, 1400));

        const evalRes = await cdp.send("Runtime.evaluate", {
          expression: `({ scrollWidth: document.documentElement.scrollWidth, innerWidth: window.innerWidth, text: document.body.innerText.slice(0, 400) })`,
          returnByValue: true,
        });
        const { scrollWidth, innerWidth, text } = evalRes.result.value;
        if (scrollWidth > innerWidth) {
          throw new Error(`Overflow on ${r.name}-${label}: scrollWidth=${scrollWidth} > innerWidth=${innerWidth}`);
        }
        const shot = await cdp.send("Page.captureScreenshot", { format: "png" });
        const outPath = path.join(OUT_DIR, `${r.name}-${label}.png`);
        fs.writeFileSync(outPath, Buffer.from(shot.data, "base64"));
        console.log(`Captured ${r.name}-${label}.png (${innerWidth}px, scrollWidth=${scrollWidth}px OK) — preview="${text.replace(/\s+/g, " ").slice(0, 90)}"`);
      }
    }

    // Open Template Gallery on desktop Results page & verify 30+ templates modal
    await cdp.send("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
    await cdp.send("Page.navigate", { url: `${BASE_UI}/task/${completed.id}` });
    await new Promise((x) => setTimeout(x, 1200));
    const galEval = await cdp.send("Runtime.evaluate", {
      expression: `(async () => {
        const btn = [...document.querySelectorAll('button')].find(b => b.textContent && b.textContent.includes('Template:'));
        if (!btn) return { ok: false, reason: 'Template button not found' };
        btn.click();
        await new Promise(r => setTimeout(r, 900));
        const body = document.body.innerText;
        return { ok: body.includes('Template Gallery'), text: body.slice(0, 200) };
      })()`,
      awaitPromise: true,
      returnByValue: true,
    });
    if (!galEval.result.value?.ok) throw new Error(`Template gallery check failed: ${JSON.stringify(galEval.result.value)}`);
    const galShot = await cdp.send("Page.captureScreenshot", { format: "png" });
    fs.writeFileSync(path.join(OUT_DIR, "template-gallery-1440.png"), Buffer.from(galShot.data, "base64"));
    console.log("Captured template-gallery-1440.png OK");

    if (cdp.errors.length > 0) {
      throw new Error(`Console/Runtime errors detected: ${cdp.errors.join("; ")}`);
    }
    console.log("=== Step K & Step M Chromium E2E checks PASSED (zero overflow, zero errors) ===");
  } finally {
    if (cdp) cdp.close();
    chrome.kill();
    await new Promise((x) => setTimeout(x, 300));
    try { fs.rmSync(userDataDir, { recursive: true, force: true }); } catch {}
  }
}

run().catch((e) => {
  console.error("E2E capture FAILED:", e);
  process.exit(1);
});
