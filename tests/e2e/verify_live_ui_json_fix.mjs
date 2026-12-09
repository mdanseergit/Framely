import assert from "node:assert/strict";
import path from "node:path";
import { chromium } from "../../frontend/node_modules/playwright/index.mjs";

const BASE = "http://127.0.0.1:5173";
const ROOT = path.resolve(import.meta.dirname, "..", "..");

async function main() {
  const browser = await chromium.launch({ headless: true });
  const page = await browser.newPage({ viewport: { width: 1366, height: 900 } });

  const consoleErrors = [];
  const pageErrors = [];
  page.on("console", (m) => {
    if (m.type() === "error") consoleErrors.push(m.text());
  });
  page.on("pageerror", (e) => {
    pageErrors.push(String(e));
  });

  // 1. Load Home
  await page.goto(BASE, { waitUntil: "networkidle" });
  const heading = await page.locator("h1").first().innerText();
  console.log("1. Home loaded:", heading.replace(/\s+/g, " ").trim());

  // 2. Real YouTube link probe via live backend
  const input = page.locator('input[aria-label="Paste a video link"]').first();
  await input.fill("https://www.youtube.com/watch?v=jNQXAC9IVRw");
  await page.getByRole("button", { name: /^GENERATE$/i }).click();
  await page.waitForSelector("text=Me at the zoo", { timeout: 25000 });
  console.log("2. Live YouTube probe OK: 'Me at the zoo' rendered");
  await page.keyboard.press("Escape");

  // 3. Simulated empty 502 response must NEVER show "Unexpected end of JSON input"
  await page.route("**/api/v1/ingest/probe", (route) =>
    route.fulfill({ status: 502, statusText: "Bad Gateway", body: "" })
  );
  await input.fill("https://www.youtube.com/watch?v=9bZkp7q19f0");
  await page.getByRole("button", { name: /^GENERATE$/i }).click();
  await page.waitForSelector("text=/HTTP 502/i", { timeout: 10000 });
  const errText = await page.locator("body").innerText();
  assert.doesNotMatch(errText, /Unexpected end of JSON input/i);
  console.log("3. Simulated empty 502 handled cleanly with friendly HTTP 502 message");
  await page.unroute("**/api/v1/ingest/probe");

  // 4. Get Started live MCP check
  await page.goto(`${BASE}/get-started`, { waitUntil: "networkidle" });
  await page.waitForTimeout(800);
  const gsText = await page.locator("body").innerText();
  assert.match(gsText, /Online|Connected|MCP/i);
  console.log("4. /get-started live health & MCP check OK");

  // 5. Settings page load
  await page.goto(`${BASE}/settings`, { waitUntil: "networkidle" });
  await page.waitForTimeout(800);
  console.log("5. /settings loaded cleanly");

  // 6. Upload sample talk via Home "Upload footage" -> "Just edit this video"
  await page.goto(BASE, { waitUntil: "networkidle" });
  const samplePath = path.join(ROOT, "examples", "framely-sample-talk.mp4");
  const fileChooserPromise = page.waitForEvent("filechooser");
  await page.getByRole("button", { name: /Upload footage/i }).click();
  const fileChooser = await fileChooserPromise;
  await fileChooser.setFiles(samplePath);

  const acceptBtn = page.getByRole("button", { name: /I confirm/i });
  if (await acceptBtn.isVisible().catch(() => false)) {
    await acceptBtn.click();
  }
  await page.getByRole("button", { name: /Just edit this video/i }).click();
  await page.waitForURL(/\/task\//, { timeout: 30000 });
  const taskUrl = page.url();
  console.log("6. Uploaded sample footage & created task cleanly ->", taskUrl);
  const taskId = taskUrl.split("/task/")[1]?.split("?")[0];
  if (taskId) {
    await page.evaluate((id) => fetch(`/tasks/${id}`, { method: "DELETE" }), taskId);
  }

  assert.equal(pageErrors.length, 0, `Page errors found: ${pageErrors.join(" | ")}`);
  const unexpectedJson = consoleErrors.filter((t) => /Unexpected end of JSON input/i.test(t));
  assert.equal(unexpectedJson.length, 0, `JSON errors found: ${unexpectedJson.join(" | ")}`);

  console.log(`ALL LIVE E2E CHECKS PASSED (pageErrors=${pageErrors.length}, unexpectedJsonErrors=${unexpectedJson.length})`);
  await browser.close();
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
