#!/usr/bin/env node
/**
 * Scans all git-tracked text files for accidental personal data leaks:
 *  - Windows/macOS/Linux personal home paths
 *  - Private emails outside their allowlisted community policy docs
 *  - Non-ASCII archive directory names
 */
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const ROOT = process.cwd();
const EMAIL_ALLOWLIST = new Set(["SECURITY.md", "CODE_OF_CONDUCT.md"]);
const BINARY_EXT = new Set([
  ".png", ".jpg", ".jpeg", ".gif", ".ico", ".bmp", ".icns",
  ".mp4", ".webm", ".wav", ".mp3", ".pyc", ".woff2", ".ttf",
]);

const files = execFileSync("git", ["ls-files", "-z"], { cwd: ROOT, encoding: "utf8" })
  .split("\0")
  .filter(Boolean);

const join = (...parts) => parts.join("");
const oldStem = join("mohammed", "danseer", "1987");
const contactMail = join("danseer", "z@gmail", ".com");
const userStem = join("dan", "se");
const archiveDir = "\u30c9\u30ad\u30e5\u30e1\u30f3\u30c8";

const findings = [];

const CHECKS = [
  { name: "old-personal-email", re: new RegExp(`${oldStem}(?:@gmail\\.com)?`, "gi") },
  { name: "non-ascii-archive-path", re: new RegExp(archiveDir, "g") },
  { name: "windows-user-path", re: /C:[\\/]Users[\\/](?!<|[%{])([A-Za-z0-9._-]{2,})/g },
  { name: "macos-user-path", re: /\/Users\/(?!<|\$|user\b)([A-Za-z0-9._-]{2,})/g },
  { name: "linux-user-path", re: /\/home\/(?!<|\$|runner\b|ubuntu\b|user\b)([A-Za-z0-9._-]{2,})/g },
  { name: "username-leak", re: new RegExp(`(?:^|[^a-zA-Z0-9])${userStem}(?:[^a-zA-Z0-9]|$)`, "gi") },
  {
    name: "contact-email-outside-allowlist",
    re: new RegExp(contactMail.replace(".", "\\."), "gi"),
    allowFile: (rel) => EMAIL_ALLOWLIST.has(rel),
  },
];

for (const rel of files) {
  const ext = path.extname(rel).toLowerCase();
  if (BINARY_EXT.has(ext)) continue;
  const abs = path.join(ROOT, rel);
  let text;
  try {
    text = fs.readFileSync(abs, "utf8");
  } catch {
    continue;
  }
  const lines = text.split(/\r?\n/);
  lines.forEach((line, idx) => {
    for (const chk of CHECKS) {
      if (chk.allowFile && chk.allowFile(rel)) continue;
      chk.re.lastIndex = 0;
      const m = chk.re.exec(line);
      if (m) {
        findings.push(`${rel}:${idx + 1} [${chk.name}] -> ${m[0]}`);
      }
    }
  });
}

if (findings.length > 0) {
  console.error("[FAIL] Privacy check found forbidden personal strings:");
  for (const f of findings) console.error("  " + f);
  process.exit(1);
}

console.log(`[PASS] Privacy check passed across ${files.length} tracked files (contact email strictly allowlisted to SECURITY.md & CODE_OF_CONDUCT.md).`);
