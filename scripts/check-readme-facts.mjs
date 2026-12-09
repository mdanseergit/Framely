#!/usr/bin/env node
/**
 * Verifies:
 * 1. `docs/README_FACTS.json` schema integrity & evidence paths.
 * 2. When checking docs (default unless `--facts-only`), ensures every relative link
 *    and `#anchor` in `README.md`, top-level policy docs, and `docs/*.md` resolves on disk,
 *    and rejects banned stale numbers (`46` tools, `1000000000`) or unbacked claims.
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

function slugify(heading) {
  return heading
    .toLowerCase()
    .trim()
    .replace(/`([^`]+)`/g, "$1")
    .replace(/[^\w\s-]/g, "")
    .replace(/\s/g, "-");
}

function getAnchors(mdText) {
  const anchors = new Set();
  const counts = {};
  for (const line of mdText.split(/\r?\n/)) {
    const m = /^#{1,6}\s+(.+)$/.exec(line);
    if (!m) continue;
    const base = slugify(m[1]);
    counts[base] = (counts[base] || 0) + 1;
    anchors.add(counts[base] > 1 ? `${base}-${counts[base] - 1}` : base);
  }
  return anchors;
}

const readmePath = path.join(ROOT, "README.md");
const md = fs.readFileSync(readmePath, "utf8");
const envText = fs.readFileSync(path.join(ROOT, ".env.example"), "utf8");
const envKeys = new Set(envText.split(/\r?\n/).filter((l) => /^[A-Z0-9_]+=/.test(l)).map((l) => l.split("=")[0]));

const docsToCheck = [
  "README.md",
  "CONTRIBUTING.md",
  "SECURITY.md",
  "CODE_OF_CONDUCT.md",
  ...fs.readdirSync(path.join(ROOT, "docs")).filter((f) => f.endsWith(".md")).map((f) => path.posix.join("docs", f)),
];

const broken = [];
for (const rel of docsToCheck) {
  const text = fs.readFileSync(path.join(ROOT, rel), "utf8");
  const baseDir = path.dirname(rel);
  const selfAnchors = getAnchors(text);
  const stripped = text.replace(/```[\s\S]*?```/g, "");
  for (const m of stripped.matchAll(/(?:\[[^\]]*\]\(([^)]+)\)|\b(?:src|href)="([^"]+)")/g)) {
    const raw = (m[1] || m[2]).trim();
    if (!raw || /^(https?:|mailto:|#?$)/i.test(raw)) continue;
    const [target, anchor] = raw.split("#");
    if (!target && anchor) {
      if (!selfAnchors.has(anchor)) broken.push(`${rel}: missing anchor #${anchor}`);
      continue;
    }
    const resolved = path.join(ROOT, baseDir, target);
    if (!fs.existsSync(resolved)) {
      broken.push(`${rel}: broken relative link ${raw}`);
    } else if (anchor && resolved.endsWith(".md")) {
      const targetAnchors = getAnchors(fs.readFileSync(resolved, "utf8"));
      if (!targetAnchors.has(anchor)) broken.push(`${rel}: missing anchor #${anchor} in ${target}`);
    }
  }
}
assert.deepEqual(broken, [], `Broken links/anchors found:\n${broken.join("\n")}`);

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

// Prevent Dockerfile <-> README/facts drift (builder image and pinned Python deps)
const dockerfile = fs.readFileSync(path.join(ROOT, "backend/Dockerfile"), "utf8");
const rustBaseMatch = /^FROM\s+([^\s]+)\s+AS\s+builder/m.exec(dockerfile);
assert.ok(rustBaseMatch, "backend/Dockerfile missing builder base image");
const rustBaseImage = rustBaseMatch[1];
const rustFact = factsDoc.facts.find((f) => f.id === "stack_backend_rust");
assert.ok(
  rustFact && rustFact.claim.includes(rustBaseImage),
  `docs/README_FACTS.json stack_backend_rust disagrees with backend/Dockerfile base image (${rustBaseImage})`
);
const mpMatch = /"(mediapipe[^"]+)"/.exec(dockerfile) || /\b(mediapipe==[^\s\\]+)/.exec(dockerfile);
if (mpMatch) {
  const expectedMp = mpMatch[1];
  assert.ok(
    md.includes(expectedMp),
    `README.md pip install disagrees with backend/Dockerfile (${expectedMp})`
  );
}

console.log(`[PASS] README & ${docsToCheck.length} Markdown docs links, anchors, facts, counts, Dockerfile sync, and env-var table passed!`);