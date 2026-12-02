#!/usr/bin/env node
/**
 * Start Vite dev server + headless Chrome with CDP Emulation.setDeviceMetricsOverride
 * to capture exact 1440x900 and 390x844 screenshots into docs/screens/ and assert
 * zero horizontal overflow on every route.
 */
import { spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import os from "node:os";

const repoRoot = path.resolve(import.meta.dirname, "..");
const frontendDir = path.join(repoRoot, "frontend");
const outDir = path.join(repoRoot, "docs", "screens");
fs.mkdirSync(outDir, { recursive: true });

const chromePaths = [
  "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
  "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
  "google-chrome",
  "chromium",
];
const chromeBin = chromePaths.find((p) => p === "google-chrome" || p === "chromium" || fs.existsSync(p));
if (!chromeBin) {
  console.error("Chrome/Edge not found.");
  process.exit(1);
}

const ROUTES = [
  { name: "home", route: "/" },
  { name: "design", route: "/design" },
  { name: "projects", route: "/projects" },
  { name: "publish", route: "/publish" },
  { name: "settings", route: "/settings" },
  { name: "settings-agents", route: "/settings?tab=agents" },
  { name: "tools-find-moments", route: "/tools/find-moments" },
  { name: "labs", route: "/labs" },
  { name: "get-started", route: "/get-started" },
  { name: "showcases", route: "/showcases" },
  { name: "guides", route: "/guides" },
  { name: "faq", route: "/faq" },
];

async function waitForHttp(url, timeoutMs = 20000) {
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
  }
  async connect() {
    await new Promise((resolve, reject) => {
      this.ws.addEventListener("open", resolve, { once: true });
      this.ws.addEventListener("error", reject, { once: true });
    });
    this.ws.addEventListener("message", (ev) => {
      const msg = JSON.parse(String(ev.data));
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
  close() {
    this.ws.close();
  }
}

async function main() {
  const vitePort = 5179;
  const cdpPort = 9229;
  const userDataDir = fs.mkdtempSync(path.join(os.tmpdir(), "framely-chrome-"));
  const viteBin = path.join(frontendDir, "node_modules", "vite", "bin", "vite.js");

  const vite = spawn(process.execPath, [viteBin, "--port", String(vitePort), "--strictPort", "--host", "127.0.0.1"], {
    cwd: frontendDir,
    stdio: "ignore",
  });

  const chrome = spawn(
    chromeBin,
    [
      "--headless=new",
      "--disable-gpu",
      "--no-sandbox",
      `--remote-debugging-port=${cdpPort}`,
      `--user-data-dir=${userDataDir}`,
      "about:blank",
    ],
    { stdio: "ignore" }
  );

  let cdp;
  try {
    const baseUrl = `http://127.0.0.1:${vitePort}`;
    await waitForHttp(baseUrl);
    const listResp = await waitForHttp(`http://127.0.0.1:${cdpPort}/json/list`);
    const targets = await listResp.json();
    const pageTarget = targets.find((t) => t.type === "page") || targets[0];
    cdp = new CdpClient(pageTarget.webSocketDebuggerUrl);
    await cdp.connect();
    await cdp.send("Page.enable");
    await cdp.send("Runtime.enable");

    let overflowFailures = 0;

    for (const r of ROUTES) {
      for (const [label, width, height, mobile] of [
        ["1440", 1440, 900, false],
        ["390", 390, 844, true],
      ]) {
        await cdp.send("Emulation.setDeviceMetricsOverride", {
          width,
          height,
          deviceScaleFactor: 1,
          mobile,
        });
        await cdp.send("Page.navigate", { url: `${baseUrl}${r.route}` });
        await new Promise((res) => setTimeout(res, 1200));

        const evalRes = await cdp.send("Runtime.evaluate", {
          expression: `({ scrollWidth: document.documentElement.scrollWidth, innerWidth: window.innerWidth })`,
          returnByValue: true,
        });
        const { scrollWidth, innerWidth } = evalRes.result.value;
        const shot = await cdp.send("Page.captureScreenshot", { format: "png" });
        const outFile = path.join(outDir, `${r.name}-${label}.png`);
        fs.writeFileSync(outFile, Buffer.from(shot.data, "base64"));

        const overflow = scrollWidth > innerWidth;
        if (overflow) overflowFailures++;
        console.log(
          `Captured ${path.relative(repoRoot, outFile)} (${innerWidth}px, scrollWidth=${scrollWidth}px${overflow ? " OVERFLOW" : " OK"})`
        );
      }
    }

    if (overflowFailures > 0) {
      throw new Error(`${overflowFailures} viewport(s) had horizontal overflow`);
    }

    // Interactive check on /get-started: 13 clients, client switch, ArrowRight keyboard tab switch
    await cdp.send("Emulation.setDeviceMetricsOverride", {
      width: 1440,
      height: 900,
      deviceScaleFactor: 1,
      mobile: false,
    });
    await cdp.send("Page.navigate", { url: `${baseUrl}/get-started` });
    await new Promise((res) => setTimeout(res, 1000));
    const interactive = await cdp.send("Runtime.evaluate", {
      expression: `(async () => {
        const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
        const cards = [...document.querySelectorAll('button[aria-pressed]')];
        const geminiBtn = cards.find(b => b.textContent && b.textContent.includes('Gemini CLI'));
        if (!geminiBtn) return { ok: false, reason: 'Gemini CLI card missing', count: cards.length };
        geminiBtn.click();
        await sleep(60);
        const manualTab = [...document.querySelectorAll('button[role="tab"]')].find(t => t.textContent?.includes('Manual'));
        if (!manualTab) return { ok: false, reason: 'Manual tab missing' };
        manualTab.click();
        await sleep(60);
        const preText = [...document.querySelectorAll('pre')].map(p => p.textContent).join('\\n');
        const hasHttpUrl = preText.includes('"httpUrl"');
        manualTab.focus();
        manualTab.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true }));
        await sleep(60);
        const selectedTab = document.querySelector('button[role="tab"][aria-selected="true"]')?.textContent || '';
        return { ok: cards.length === 13 && hasHttpUrl && selectedTab.includes('SDK'), count: cards.length, hasHttpUrl, selectedTab };
      })()`,
      awaitPromise: true,
      returnByValue: true,
    });
    console.log("Interactive /get-started check:", JSON.stringify(interactive.result.value));
    if (!interactive.result.value?.ok) {
      throw new Error(`Interactive /get-started check failed: ${JSON.stringify(interactive.result.value)}`);
    }
  } finally {
    if (cdp) cdp.close();
    chrome.kill();
    vite.kill();
    await new Promise((res) => setTimeout(res, 300));
    try { fs.rmSync(userDataDir, { recursive: true, force: true }); } catch {}
  }
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
