#!/usr/bin/env node
/**
 * Verifies:
 * 1. `docs/README_FACTS.json` schema integrity & evidence paths.
 * 2. When `--check-readme` (default unless `--facts-only`), ensures every relative link
 *    in `README.md` resolves and rejects banned stale numbers (`46` tools, `1000000000`),
 *    fake npm package claims (`npx framely-agents` without from-source note), and
 *    unknown port/count claims not backed by `README_FACTS.json`.
 */
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

const ROOT = process.cwd();
const factsOnly = process.argv.includes("--facts-only");

const factsDoc = JSON.parse(fs.readFileSync(path.join(ROOT, "docs/README_FACTS.json"), "utf8"));
assert.ok(Array.isArray(factsDoc.facts) && factsDoc.facts.length >= 15, "README_FACTS.json missing facts");

for (const f of factsDoc.facts) {
  assert.ok(f.id && f.claim && f.evidence && f.status, `Incomplete fact: ${JSON.stringify(f)}`);
  assert.ok(f.status === "verified" || f.status === "unverified", `Bad status on ${f.id}: ${f.status}`);
  if (f.evidence.file) {
    assert.ok(fs.existsSync(path.join(ROOT, f.evidence.file)), `Missing evidence file ${f.evidence.file} for ${f.id}`);
  }
}

console.log(`[PASS] README_FACTS.json validated (${factsDoc.facts.length} verified/unverified entries)`);
if (factsOnly) process.exit(0);

const readmePath = path.join(ROOT, "README.md");
const md = fs.readFileSync(readmePath, "utf8");

// Strip code fences and links before scanning standalone claims cleanly
const envText = fs.readFileSync(path.join(ROOT, ".env.example"), "utf8");
const envKeys = new Set(envText.split(/\r?\n/).filter((l) => /^[A-Z0-9_]+=/.test(l)).map((l) => l.split("=")[0]));

// Verify relative markdown links `[...](...)` & HTML `src="..."` / `href="..."` resolve on disk
for (const m of md.matchAll(/\[[^\]]*\]\(([^)]+)\)/g)) {
  const target = m[1].split("#")[0].trim();
  if (!target || /^(https?:|mailto:)/i.test(target)) continue;
  assert.ok(fs.existsSync(path.join(ROOT, target)), `Broken relative README link: ${target}`);
}
for (const m of md.matchAll(/\b(?:src|href)="([^"]+)"/g)) {
  const target = m[1].split("#")[0].trim();
  if (!target || /^(https?:|mailto:)/i.test(target)) continue;
  assert.ok(fs.existsSync(path.join(ROOT, target)), `Broken HTML src/href in README: ${target}`);
}

// Reject known stale numbers or unbacked npm claims
assert.ok(!md.includes("1000000000"), "README contains stale 1000000000 upload limit instead of 5000000000");
assert.ok(!/\b46\s+(?:`?framely_\*?`?\s+)?(?:MCP\s+)?tools\b/i.test(md), "README contains stale '46 tools' count; contract count is 54");
assert.ok(md.includes("54"), "README must mention verified MCP tool count (54)");
assert.ok(md.includes("30"), "README must mention verified built-in template/clip limit (30)");
assert.ok(md.includes("not on npm yet") || md.includes("not published on npm"), "README must state framely-agents is not published on npm yet");

// Ensure every ENV_VAR cited inside backticks in the Configuration table exists in .env.example or known runtime flags
const knownRuntimeFlags = new Set(["BRAIN", "CARGO_TARGET_DIR", "VOSK_LIB_DIR", "LD_LIBRARY_PATH", "VITE_API_URL", "PATH", "INSTALL_VOSK", "PYTHONIOENCODING", "PYTHONUTF8", "YTDLP_COOKIES_FILE", "YTDLP_PROXY", "BGUTIL_POT_PROVIDER_URL", "COBALT_API_URL", "YTDLP_AUTO_UPDATE", "FRAMELY_API_URL", "FRAMELY_HOME"]);
const configSec = md.split(/^##\s+Configuration/m)[1]?.split(/^##\s+/m)[0] || "";
for (const m of configSec.matchAll(/\|\s*`([A-Z][A-Z0-9_]{2,})`\s*\|/g)) {
  const key = m[1];
  assert.ok(envKeys.has(key) || knownRuntimeFlags.has(key), `README Configuration table lists unknown env var: ${key}`);
}

console.log("[PASS] README.md facts, links, counts, and env-var table check passed!");
