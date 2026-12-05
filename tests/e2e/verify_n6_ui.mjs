import { spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";

const BASE_UI = "http://127.0.0.1:5173";
const BASE_API = "http://127.0.0.1:8000";
const OUT_DIR = path.resolve("docs/screens");
fs.mkdirSync(OUT_DIR, { recursive: true });

const chromePaths = [
  "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
  "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
];
const chromeBin = chromePaths.find((p) => fs.existsSync(p));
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

async function setSize(cdp, width, height) {
  await cdp.send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: width < 600 });
}

async function snap(cdp, url, outPath, width, height, waitMs = 1400, scriptAfter = null) {
  await setSize(cdp, width, height);
  await cdp.send("Page.navigate", { url });
  await new Promise((r) => setTimeout(r, waitMs));
  const check = await cdp.send("Runtime.evaluate", {
    expression: `(() => {
      const text = document.body.innerText || "";
      const overflow = document.documentElement.scrollWidth > window.innerWidth + 2;
      return { overflow, len: text.length, preview: text.slice(0, 300) };
    })()`,
    returnByValue: true,
  });
  let extra = null;
  if (scriptAfter) {
    extra = await cdp.send("Runtime.evaluate", { expression: scriptAfter, returnByValue: true, awaitPromise: true });
  }
  const shot = await cdp.send("Page.captureScreenshot", { format: "png" });
  fs.writeFileSync(outPath, Buffer.from(shot.data, "base64"));
  return { check: check.result?.value, extra: extra?.result?.value };
}

async function main() {
  const runs = JSON.parse(fs.readFileSync(path.resolve("docs/measurements/n6_runs.json"), "utf8"));
  const interviewRun = runs.find((r) => r.id.includes("interview")) || runs[0];
  const taskId = interviewRun.taskId;
  const taskData = await (await fetch(`${BASE_API}/tasks/${taskId}`)).json();
  const clipId = taskData.clips?.[0]?.id;
  if (!clipId) throw new Error("No clip found in interview N6 task");

  // Start brief local static server for docs/clip-review.html & eval-report.html check
  const server = http.createServer((req, res) => {
    const cleanUrl = (req.url || "/").split("?")[0];
    const target = path.resolve(path.join(".", decodeURIComponent(cleanUrl)));
    if (!fs.existsSync(target) || fs.statSync(target).isDirectory()) {
      res.writeHead(404); res.end("Not found"); return;
    }
    const ext = path.extname(target).toLowerCase();
    const ct = ext === ".html" ? "text/html" : ext === ".json" ? "application/json" : ext === ".mp4" ? "video/mp4" : "application/octet-stream";
    res.writeHead(200, { "Content-Type": ct });
    fs.createReadStream(target).pipe(res);
  });
  await new Promise((r) => server.listen(8789, "127.0.0.1", r));

  const cdpPort = 9232;
  const userDataDir = fs.mkdtempSync(path.join(os.tmpdir(), "framely-n6-ui-"));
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

    const r1440 = await snap(
      cdp,
      `${BASE_UI}/task/${taskId}`,
      path.join(OUT_DIR, "results-story-card-1440.png"),
      1440,
      1100,
      2000,
      `(() => {
        const text = document.body.innerText.toLowerCase();
        const hasHook = text.includes("hook");
        const hasBody = text.includes("body");
        const hasOutro = text.includes("outro");
        const hasWhy = text.includes("opens with") || text.includes("backed by") || text.includes("resolves");
        const goodBtn = document.querySelector('button[aria-label="Thumbs up"]');
        const badBtn = document.querySelector('button[aria-label="Thumbs down"]');
        const hasFeedback = Boolean(goodBtn && badBtn);
        const cardClip = badBtn ? badBtn.getBoundingClientRect().right > badBtn.closest(".fr-card, [class*=card], div[style*=border]")?.getBoundingClientRect()?.right : false;
        if (goodBtn) goodBtn.click();
        return { hasHook, hasBody, hasOutro, hasWhy, hasFeedback, badBtnRightClipped: cardClip };
      })()`
    );
    const r390 = await snap(cdp, `${BASE_UI}/task/${taskId}`, path.join(OUT_DIR, "results-story-card-390.png"), 390, 844, 1600);
    const ed = await snap(
      cdp,
      `${BASE_UI}/task/${taskId}/edit/${clipId}`,
      path.join(OUT_DIR, "clip-editor-story-1440.png"),
      1440,
      980,
      1800,
      `(async () => {
        const hookTab = [...document.querySelectorAll("button")].find(b => b.textContent?.trim() === "Hook");
        if (hookTab) hookTab.click();
        await new Promise(r => setTimeout(r, 250));
        const text = document.body.innerText;
        return {
          hasChangeHook: text.includes("Change hook"),
          hasChangeEnding: text.includes("Change ending"),
          hasEndCard: text.includes("End card"),
        };
      })()`
    );
    const rev = await snap(
      cdp,
      `http://127.0.0.1:8789/docs/clip-review.html`,
      path.join(OUT_DIR, "clip-review-1440.png"),
      1440,
      1000,
      1800,
      `(() => ({ cards: document.querySelectorAll(".card").length, countPill: document.getElementById("count-pill")?.textContent }))()`
    );

    console.log(JSON.stringify({
      task_1440: r1440,
      task_390: r390,
      clip_editor: ed,
      clip_review: rev,
      runtime_errors: cdp.errors,
    }, null, 2));
    if (cdp.errors.length > 0) process.exitCode = 1;
  } finally {
    try { cdp?.close(); } catch {}
    chrome.kill("SIGKILL");
    server.close();
  }
}

main().catch((e) => { console.error(e); process.exit(1); });
