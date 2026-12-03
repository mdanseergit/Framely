#!/usr/bin/env node
/**
 * Step F4 verification suite for framely-agents & Get Started data parity:
 * - Parity between packages/framely-agents/clients.json and frontend/src/data/clients.json
 * - Fake-HOME adapter tests across all 13 clients (JSON, JSONC comments, TOML)
 * - Paths with spaces + non-ASCII characters (Windows/Unix safe)
 * - Plan dry-run writes nothing
 * - Backup creation + idempotency + duplicate-entry detection + malformed JSON guard
 * - Clean remove without disturbing other servers
 * - Live mock HTTP `doctor --json` ("healthy": true) & `doctor --report` anonymization
 */
import assert from "node:assert/strict";
import { execFile, execFileSync } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);

const ROOT = process.cwd();
const CLI = path.join(ROOT, "packages/framely-agents/dist/cli.js");

function runCli(args) {
  return execFileSync(process.execPath, [CLI, ...args], {
    encoding: "utf8",
    timeout: 15000,
    env: { ...process.env, FRAMELY_HOME: "" },
  });
}

async function runCliAsync(args) {
  const { stdout } = await execFileAsync(process.execPath, [CLI, ...args], {
    encoding: "utf8",
    timeout: 15000,
    env: { ...process.env, FRAMELY_HOME: "" },
  });
  return stdout;
}

function testParityAndDocs() {
  const pkgClients = fs.readFileSync(path.join(ROOT, "packages/framely-agents/clients.json"), "utf8");
  const webClients = fs.readFileSync(path.join(ROOT, "frontend/src/data/clients.json"), "utf8");
  assert.deepEqual(JSON.parse(pkgClients), JSON.parse(webClients), "clients.json out of sync with frontend");

  const parsed = JSON.parse(pkgClients);
  assert.equal(parsed.length, 13, "Expected all 13 documented clients");
  const matrix = fs.readFileSync(path.join(ROOT, "docs/CLIENT_MATRIX.md"), "utf8");
  for (const c of parsed) {
    assert.ok(matrix.includes(c.id), `docs/CLIENT_MATRIX.md missing client ${c.id}`);
  }
  console.log("[PASS] clients.json parity & CLIENT_MATRIX.md (13 clients)");
}

function testFakeHomeAdapters() {
  const tmpBase = fs.mkdtempSync(path.join(os.tmpdir(), "framely test 日本語-"));
  const fakeHome = path.join(tmpBase, "home");
  const fakeProj = path.join(tmpBase, "proj folder 日本語");
  fs.mkdirSync(fakeHome, { recursive: true });
  fs.mkdirSync(fakeProj, { recursive: true });

  // Pre-seed JSONC commented Cursor config & existing Claude Code server & Codex config
  const cursorPath = path.join(fakeHome, ".cursor", "mcp.json");
  fs.mkdirSync(path.dirname(cursorPath), { recursive: true });
  fs.writeFileSync(
    cursorPath,
    `{\n  // User comment should parse cleanly\n  "mcpServers": {\n    "keep-me": { "command": "node", "args": ["foo.js"] }\n  }\n}\n`,
    "utf8"
  );

  const codexPath = path.join(fakeHome, ".codex", "config.toml");
  fs.mkdirSync(path.dirname(codexPath), { recursive: true });
  fs.writeFileSync(codexPath, `[mcp_servers.other]\ncommand = "echo"\n`, "utf8");

  try {
    // 1. Plan must NOT write new files
    const planOut = runCli(["plan", "--all", "--home", fakeHome, "--project-dir", fakeProj, "--json"]);
    const planItems = JSON.parse(planOut);
    assert.equal(planItems.length, 26, "13 clients x (mcp + skill)");
    assert.equal(fs.existsSync(path.join(fakeHome, ".claude.json")), false, "plan must not write files");

    // 2. Setup all 13 clients in fake HOME
    runCli(["setup", "--all", "--yes", "--home", fakeHome, "--project-dir", fakeProj]);

    // Check cursor backup + keep-me preservation + framely entry
    const cursorBackups = fs.readdirSync(path.dirname(cursorPath)).filter((f) => f.startsWith("mcp.json.framely-bak-"));
    assert.equal(cursorBackups.length, 1, "Expected timestamped backup for existing cursor config");
    const cursorData = JSON.parse(fs.readFileSync(cursorPath, "utf8"));
    assert.ok(cursorData.mcpServers["keep-me"], "Existing keep-me server must be preserved");
    assert.equal(cursorData.mcpServers.framely.url, "http://localhost:8000/open/mcp");

    // Check gotcha schemas across clients
    const geminiData = JSON.parse(fs.readFileSync(path.join(fakeHome, ".gemini", "settings.json"), "utf8"));
    assert.equal(geminiData.mcpServers.framely.httpUrl, "http://localhost:8000/open/mcp");
    assert.equal(geminiData.mcpServers.framely.url, undefined, "Gemini CLI must use httpUrl, not url");

    const claudeData = JSON.parse(fs.readFileSync(path.join(fakeHome, ".claude.json"), "utf8"));
    assert.equal(claudeData.mcpServers.framely.type, "http");
    assert.equal(claudeData.mcpServers.framely.url, "http://localhost:8000/open/mcp");

    const windsurfData = JSON.parse(fs.readFileSync(path.join(fakeHome, ".codeium", "windsurf", "mcp_config.json"), "utf8"));
    assert.equal(windsurfData.mcpServers.framely.serverUrl, "http://localhost:8000/open/mcp");

    const openCodeData = JSON.parse(fs.readFileSync(path.join(fakeHome, ".config", "opencode", "opencode.json"), "utf8"));
    assert.equal(openCodeData.mcp.framely.type, "local");
    assert.deepEqual(openCodeData.mcp.framely.command, ["framely", "mcp", "--stdio", "--workspace", ".", "--client", "opencode"]);

    const zedPath =
      process.platform === "win32"
        ? path.join(fakeHome, "AppData", "Roaming", "Zed", "settings.json")
        : path.join(fakeHome, ".config", "zed", "settings.json");
    const zedData = JSON.parse(fs.readFileSync(zedPath, "utf8"));
    assert.equal(zedData.context_servers.framely.url, "http://localhost:8000/open/mcp");

    const codexRaw = fs.readFileSync(codexPath, "utf8");
    assert.ok(codexRaw.includes("[mcp_servers.other]"), "Existing Codex server must stay");
    assert.ok(codexRaw.includes("[mcp_servers.framely]"), "Codex framely block must be added");

    // Check skill installation
    assert.ok(fs.existsSync(path.join(fakeHome, ".gemini", "config", "skills", "framely", "SKILL.md")));

    // 3. Idempotency: re-run setup and assert Codex has exactly 1 [mcp_servers.framely]
    runCli(["setup", "--all", "--yes", "--home", fakeHome, "--project-dir", fakeProj]);
    const codexAfter = fs.readFileSync(codexPath, "utf8");
    assert.equal(codexAfter.match(/\[mcp_servers\.framely\]/g)?.length, 1, "Idempotency check failed on Codex");

    // 4. Duplicate-entry warning check
    const curDup = JSON.parse(fs.readFileSync(cursorPath, "utf8"));
    curDup.mcpServers["alias-framely"] = { url: "http://localhost:8000/open/mcp" };
    fs.writeFileSync(cursorPath, JSON.stringify(curDup, null, 2), "utf8");
    const dupPlan = JSON.parse(runCli(["plan", "--client", "cursor", "--home", fakeHome, "--json"]));
    assert.equal(dupPlan[0].operation, "duplicate-warning");

    // 5. Malformed JSON guard (must report error instead of clobbering)
    const clinePath = path.join(fakeHome, ".cline", "data", "settings", "cline_mcp_settings.json");
    fs.writeFileSync(clinePath, "{ bad json !!!", "utf8");
    const badPlan = JSON.parse(runCli(["plan", "--client", "cline", "--home", fakeHome, "--json"]));
    assert.equal(badPlan[0].operation, "error");
    assert.equal(fs.readFileSync(clinePath, "utf8"), "{ bad json !!!", "Malformed file must not be overwritten");

    // 6. Clean remove preserves keep-me and other codex entries
    runCli(["remove", "--all", "--yes", "--home", fakeHome, "--project-dir", fakeProj]);
    const cursorRemoved = JSON.parse(fs.readFileSync(cursorPath, "utf8"));
    assert.equal(cursorRemoved.mcpServers.framely, undefined, "framely entry should be removed");
    assert.ok(cursorRemoved.mcpServers["keep-me"], "keep-me must survive remove");
    const codexRemoved = fs.readFileSync(codexPath, "utf8");
    assert.equal(codexRemoved.includes("[mcp_servers.framely]"), false);
    assert.ok(codexRemoved.includes("[mcp_servers.other]"));

    console.log("[PASS] Fake-HOME 13-client setup, schemas, backups, idempotency, dup guard, corrupt guard, remove");
  } finally {
    fs.rmSync(tmpBase, { recursive: true, force: true });
  }
}

async function testDoctorWithMockServer() {
  const server = http.createServer((req, res) => {
    if (req.url === "/healthz") {
      res.setHeader("Content-Type", "application/json");
      res.end(JSON.stringify({ status: "ok", healthy: true }));
      return;
    }
    if (req.url === "/open/mcp" && req.method === "POST") {
      res.setHeader("Content-Type", "application/json");
      res.end(
        JSON.stringify({
          jsonrpc: "2.0",
          id: 1,
          result: { tools: Array.from({ length: 32 }, (_, i) => ({ name: `framely_t${i}` })) },
        })
      );
      return;
    }
    res.statusCode = 404;
    res.end();
  });

  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  const { port } = server.address();
  const baseUrl = `http://127.0.0.1:${port}`;
  const fakeHome = fs.mkdtempSync(path.join(os.tmpdir(), "framely-doc-"));

  try {
    const jsonOut = await runCliAsync(["doctor", "--json", "--server", baseUrl, "--home", fakeHome]);
    const doc = JSON.parse(jsonOut);
    assert.equal(doc.healthy, true, "doctor --json must return healthy: true when server + mcp up");
    assert.equal(doc.server.toolCount, 32);

    const reportOut = await runCliAsync(["doctor", "--report", "--server", baseUrl, "--home", fakeHome]);
    assert.ok(reportOut.includes("Framely Agents Diagnostic Report"));
    assert.equal(reportOut.includes(fakeHome), false, "--report must anonymize HOME path");
    console.log("[PASS] doctor --json (healthy: true) & doctor --report anonymization");
  } finally {
    fs.rmSync(fakeHome, { recursive: true, force: true });
    server.close();
  }
}

testParityAndDocs();
testFakeHomeAdapters();
await testDoctorWithMockServer();
console.log("ALL STEP F CLI TESTS PASSED");
