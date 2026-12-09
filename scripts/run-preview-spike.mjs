#!/usr/bin/env node
/**
 * Runs the live Chromium headless Preview Compositor Spike (60s playback across
 * 6 cuts + PiP + 2 Web Audio tracks + JASSUB WASM + 10 random scrubs) and writes raw metrics JSON.
 */
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const ROOT = process.cwd();
const PORT = 5178;
const OUT_PATH = path.join(ROOT, "docs/measurements/preview_spike.json");

const chromeBin = [
  "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
  "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
].find((p) => fs.existsSync(p));
if (!chromeBin) throw new Error("Chrome/Edge not found");

async function waitForHttp(url, timeoutMs = 30000) {
  const t0 = Date.now();
  while (Date.now() - t0 < timeoutMs) {
    try {
      const r = await fetch(url);
      if (r.ok) return;
    } catch {}
    await new Promise((r) => setTimeout(r, 300));
  }
  throw new Error(`Timeout waiting for ${url}`);
}

class Cdp {
  constructor(wsUrl) {
    this.ws = new WebSocket(wsUrl);
    this.id = 1;
    this.pending = new Map();
  }
  async connect() {
    await new Promise((res, rej) => {
      this.ws.addEventListener("open", res, { once: true });
      this.ws.addEventListener("error", rej, { once: true });
    });
    this.ws.addEventListener("message", (ev) => {
      const m = JSON.parse(String(ev.data));
      if (m.id && this.pending.has(m.id)) {
        const p = this.pending.get(m.id);
        this.pending.delete(m.id);
        if (m.error) p.rej(new Error(m.error.message));
        else p.res(m.result);
      }
    });
  }
  send(method, params = {}) {
    const id = this.id++;
    return new Promise((res, rej) => {
      this.pending.set(id, { res, rej });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }
  close() {
    this.ws.close();
  }
}

async function main() {
  const viteBin = path.join(ROOT, "frontend/node_modules/vite/bin/vite.js");
  const viteProc = spawn(
    process.execPath,
    [viteBin, "--host", "127.0.0.1", "--port", String(PORT)],
    { cwd: path.join(ROOT, "frontend"), stdio: ["ignore", "pipe", "pipe"] }
  );
  let viteErr = "";
  viteProc.stderr.on("data", (d) => { viteErr += d.toString(); });

  const userDataDir = fs.mkdtempSync(path.join(os.tmpdir(), "framely-spike-"));
  const debugPort = 9335;
  const chromeProc = spawn(
    chromeBin,
    [
      "--headless=new",
      "--disable-gpu-sandbox",
      `--remote-debugging-port=${debugPort}`,
      `--user-data-dir=${userDataDir}`,
      "--autoplay-policy=no-user-gesture-required",
      "--enable-precise-memory-info",
      "about:blank",
    ],
    { stdio: "ignore" }
  );

  try {
    await waitForHttp(`http://127.0.0.1:${PORT}/spike-preview`, 25000).catch((e) => {
      throw new Error(`${e.message} (vite stderr: ${viteErr})`);
    });
    await waitForHttp(`http://127.0.0.1:${debugPort}/json`, 15000);
    const targets = await (await fetch(`http://127.0.0.1:${debugPort}/json`)).json();
    const pageTarget = targets.find((t) => t.type === "page");
    const cdp = new Cdp(pageTarget.webSocketDebuggerUrl);
    await cdp.connect();
    await cdp.send("Page.enable");
    await cdp.send("Runtime.enable");
    await cdp.send("Performance.enable");
    await cdp.send("Emulation.setDeviceMetricsOverride", {
      width: 1440,
      height: 900,
      deviceScaleFactor: 1,
      mobile: false,
    });
    const pageErrors = [];
    cdp.ws.addEventListener("message", (ev) => {
      const msg = JSON.parse(String(ev.data));
      if (msg.method === "Runtime.exceptionThrown") {
        const d = msg.params?.exceptionDetails;
        pageErrors.push(d?.exception?.description || d?.text || JSON.stringify(d));
      }
      if (msg.method === "Runtime.consoleAPICalled" && msg.params?.type === "error") {
        pageErrors.push(msg.params.args?.map((a) => a.value || a.description).join(" "));
      }
    });
    await cdp.send("Page.navigate", { url: `http://127.0.0.1:${PORT}/spike-preview` });
    const tReady = Date.now();
    let fnReady = false;
    while (Date.now() - tReady < 15000) {
      const probe = await cdp.send("Runtime.evaluate", {
        expression: "typeof window.__runSpikeBenchmark === 'function'",
        returnByValue: true,
      });
      if (probe?.result?.value === true) { fnReady = true; break; }
      await new Promise((r) => setTimeout(r, 300));
    }
    if (!fnReady) throw new Error(`Page did not mount __runSpikeBenchmark; errors: ${pageErrors.join(" | ")}`);

    const evalRes = await cdp.send("Runtime.evaluate", {
      expression: "window.__runSpikeBenchmark()",
      awaitPromise: true,
      returnByValue: true,
    });
    const metrics = evalRes?.result?.value;
    if (!metrics) throw new Error(`Benchmark returned no metrics: ${JSON.stringify(evalRes)}`);

    const perfMetrics = await cdp.send("Performance.getMetrics");
    const getM = (n) => perfMetrics.metrics.find((m) => m.name === n)?.value ?? null;
    const out = {
      measured_at: new Date().toISOString(),
      browser: "Chromium headless (Chrome)",
      ...metrics,
      cdp_script_duration_s: getM("ScriptDuration"),
      cdp_task_duration_s: getM("TaskDuration"),
      cdp_js_heap_used_mb: getM("JSHeapUsedSize") ? Math.round((getM("JSHeapUsedSize") / (1024 * 1024)) * 10) / 10 : null,
    };

    fs.mkdirSync(path.dirname(OUT_PATH), { recursive: true });
    fs.writeFileSync(OUT_PATH, JSON.stringify(out, null, 2));
    console.log(JSON.stringify(out, null, 2));
    cdp.close();
  } finally {
    try { chromeProc.kill("SIGKILL"); } catch {}
    try { viteProc.kill("SIGKILL"); } catch {}
    if (process.platform === "win32") {
      try { spawn("taskkill", ["/pid", String(chromeProc.pid), "/T", "/F"], { stdio: "ignore" }); } catch {}
      try { spawn("taskkill", ["/pid", String(viteProc.pid), "/T", "/F"], { stdio: "ignore" }); } catch {}
    }
    await new Promise((r) => setTimeout(r, 500));
    try { fs.rmSync(userDataDir, { recursive: true, force: true }); } catch {}
  }
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
