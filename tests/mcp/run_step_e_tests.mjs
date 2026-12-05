#!/usr/bin/env node
/**
 * Step E verification tests:
 * 1. Migration 015 syntax & table coverage
 * 2. SKILL.md format & safety guidance
 * 3. open_mcp.rs tool catalog contract (>=25 tools, annotations, compact descriptions, two-step publish confirmation)
 * 4. oauth.rs RFC 8414/9728/7591/PKCE S256 checks
 * 5. Live integration test of packages/mcp-stdio/bin/framely-mcp.mjs against mock HTTP /open/mcp server
 * 6. Live integration test of sdk/typescript & sdk/python against mock HTTP /api/v1 server
 */
import assert from "node:assert/strict";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { spawn } from "node:child_process";

const ROOT = process.cwd();

function testMigrationsAndSkill() {
  const mig = fs.readFileSync(
    path.join(ROOT, "backend/migrations/015_agents_oauth_webhooks.sql"),
    "utf8"
  );
  for (const tbl of [
    "oauth_clients",
    "oauth_codes",
    "agent_tokens",
    "agent_activity_logs",
    "webhooks",
    "publish_confirmations",
  ]) {
    assert.ok(mig.includes(`CREATE TABLE IF NOT EXISTS ${tbl}`), `Missing table ${tbl}`);
  }

  const skill = fs.readFileSync(path.join(ROOT, "skills/framely/SKILL.md"), "utf8");
  assert.ok(skill.startsWith("---"), "SKILL.md missing YAML frontmatter");
  assert.ok(skill.includes("name: framely"), "SKILL.md missing name: framely");
  assert.ok(skill.includes("confirm_token") || skill.includes("publish"), "SKILL.md should explain publish safety");
  console.log("[PASS] Migration 015 + SKILL.md");
}

function testOpenMcpCatalogAndOAuth() {
  const mcpSrc = fs.readFileSync(
    path.join(ROOT, "backend/crates/api/src/routes/open_mcp.rs"),
    "utf8"
  );
  const brainSrc = fs.readFileSync(
    path.join(ROOT, "backend/crates/api/src/routes/brain_mcp.rs"),
    "utf8"
  );
  const openMatches = [...mcpSrc.matchAll(/"name":"(framely_[a-z0-9_]+)","description":"([^"]+)"/g)];
  const brainMatches = [...brainSrc.matchAll(/"name":"(framely_[a-z0-9_]+)","description":"([^"]+)"/g)];
  assert.ok(openMatches.length >= 25, `Expected >=25 open_mcp framely_* tools, found ${openMatches.length}`);
  assert.ok(brainMatches.length >= 20, `Expected >=20 brain_mcp framely_* tools, found ${brainMatches.length}`);

  const matches = [...openMatches, ...brainMatches];
  const names = new Set();
  for (const [, name, desc] of matches) {
    assert.ok(!names.has(name), `Duplicate tool name: ${name}`);
    names.add(name);
    assert.ok(desc.length <= 220, `Description too long (${desc.length} chars) for ${name}`);
  }
  for (const n4Tool of [
    "framely_get_digest",
    "framely_get_sentences",
    "framely_story_prepare",
    "framely_story_commit",
    "framely_critic_prepare",
    "framely_critic_commit",
  ]) {
    assert.ok(names.has(n4Tool), `Missing Step N4 MCP tool in brain_mcp.rs: ${n4Tool}`);
  }
  assert.ok(mcpSrc.includes('"annotations":ro') && mcpSrc.includes('"annotations":wr') && mcpSrc.includes('"annotations":del'));
  assert.ok(mcpSrc.includes("confirm_token") && mcpSrc.includes("publish_confirmations"));
  assert.ok(mcpSrc.includes("offset_lines") && mcpSrc.includes("limit_lines"));

  const oauthSrc = fs.readFileSync(
    path.join(ROOT, "backend/crates/api/src/routes/oauth.rs"),
    "utf8"
  );
  for (const needle of [
    "/.well-known/oauth-authorization-server",
    "/.well-known/oauth-protected-resource",
    "/oauth/register",
    "/oauth/authorize",
    "/oauth/token",
    "/oauth/device/code",
    "S256",
    "code_challenge",
    "code_verifier",
  ]) {
    assert.ok(oauthSrc.includes(needle), `oauth.rs missing ${needle}`);
  }

  const apiSrc = fs.readFileSync(
    path.join(ROOT, "backend/crates/api/src/routes/api_v1.rs"),
    "utf8"
  );
  for (const needle of [
    "/api/v1/openapi.json",
    "/api/v1/videos",
    "/find-moments",
    "/summarize",
    "/notes",
    "/mind-map",
    "/chat",
    "/transcript",
    "/enhance",
    "/install-plugin",
    "/llms.txt",
    "/agent-manifest.json",
  ]) {
    assert.ok(apiSrc.includes(needle), `api_v1.rs missing ${needle}`);
  }
  console.log(`[PASS] Open MCP contract (${matches.length} tools: ${openMatches.length} open + ${brainMatches.length} agent-brain), OAuth 2.1/PKCE, /api/v1 routes`);
}

async function testStdioBridgeAndSdks() {
  let receivedHeaders = null;
  let callCount = 0;

  const server = http.createServer(async (req, res) => {
    const chunks = [];
    for await (const chunk of req) chunks.push(chunk);
    const bodyText = Buffer.concat(chunks).toString("utf8");
    const body = bodyText ? JSON.parse(bodyText) : {};

    if (req.url === "/open/mcp" && req.method === "POST") {
      callCount++;
      receivedHeaders = req.headers;
      res.setHeader("Content-Type", "application/json");
      res.setHeader("Mcp-Session-Id", "sess-test-123");
      if (body.method === "initialize") {
        res.end(JSON.stringify({ jsonrpc: "2.0", id: body.id, result: { protocolVersion: "2025-03-26", serverInfo: { name: "framely-mcp" } } }));
        return;
      }
      if (body.method === "tools/list") {
        res.end(JSON.stringify({ jsonrpc: "2.0", id: body.id, result: { tools: [{ name: "framely_get_credits" }] } }));
        return;
      }
      res.end(JSON.stringify({ jsonrpc: "2.0", id: body.id, result: { content: [{ type: "text", text: "ok" }] } }));
      return;
    }

    if (req.url === "/healthz") {
      res.setHeader("Content-Type", "application/json");
      res.end(JSON.stringify({ status: "ok", healthy: true }));
      return;
    }
    if (req.url === "/api/v1/videos" && req.method === "POST") {
      res.setHeader("Content-Type", "application/json");
      res.end(JSON.stringify({ job_id: "job-1", video_id: "job-1", status: "queued" }));
      return;
    }
    res.statusCode = 404;
    res.end(JSON.stringify({ error: "not found" }));
  });

  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  const addr = server.address();
  const baseUrl = `http://127.0.0.1:${addr.port}`;

  try {
    // 1) Test @framely/mcp stdio bridge
    const bridgeOut = await new Promise((resolve, reject) => {
      const child = spawn(
        process.execPath,
        [path.join(ROOT, "packages/mcp-stdio/bin/framely-mcp.mjs"), "--server", baseUrl, "--token", "fr_test_tok"],
        { stdio: ["pipe", "pipe", "pipe"] }
      );
      let out = "";
      let err = "";
      child.stdout.on("data", (d) => (out += d.toString()));
      child.stderr.on("data", (d) => (err += d.toString()));
      child.on("close", (code) => {
        if (code !== 0) reject(new Error(`stdio bridge exited ${code}: ${err}`));
        else resolve(out);
      });
      child.stdin.write(JSON.stringify({ jsonrpc: "2.0", id: 1, method: "initialize" }) + "\n");
      setTimeout(() => {
        child.stdin.write(JSON.stringify({ jsonrpc: "2.0", id: 2, method: "tools/list" }) + "\n");
        setTimeout(() => child.stdin.end(), 150);
      }, 150);
    });

    const lines = bridgeOut.trim().split(/\r?\n/).map((l) => JSON.parse(l));
    assert.equal(lines.length, 2, `Expected 2 JSON-RPC responses from stdio bridge, got: ${bridgeOut}`);
    assert.ok(lines[0].result, `Expected result on initialize, got: ${JSON.stringify(lines[0])}`);
    assert.equal(lines[0].result.serverInfo.name, "framely-mcp");
    assert.equal(lines[1].result.tools[0].name, "framely_get_credits");
    assert.equal(receivedHeaders.authorization, "Bearer fr_test_tok");
    assert.equal(receivedHeaders["mcp-session-id"], "sess-test-123");
    assert.equal(callCount, 2);

    // 2) Test TypeScript/ESM SDK
    const { FramelyClient } = await import(
      "file:///" + path.join(ROOT, "sdk/typescript/index.mjs").replace(/\\/g, "/")
    );
    const tsClient = new FramelyClient({ baseUrl, apiKey: "fr_test_tok" });
    const h = await tsClient.health();
    assert.equal(h.healthy, true);
    const v = await tsClient.createVideo({ url: "https://youtu.be/dQw4w9WgXcQ" });
    assert.equal(v.job_id, "job-1");

    // 3) Test Python SDK
    const pyOut = await new Promise((resolve, reject) => {
      const py = spawn(
        "python",
        [
          "-c",
          `import sys; sys.path.insert(0, r'${path.join(ROOT, "sdk/python")}'); from framely import FramelyClient; c = FramelyClient('${baseUrl}', 'fr_test_tok'); print(c.health()['status'], c.create_video('https://youtu.be/dQw4w9WgXcQ')['job_id'])`,
        ],
        { stdio: ["ignore", "pipe", "pipe"] }
      );
      let out = "";
      let err = "";
      py.stdout.on("data", (d) => (out += d.toString()));
      py.stderr.on("data", (d) => (err += d.toString()));
      py.on("close", (code) => {
        if (code !== 0) reject(new Error(`python SDK failed ${code}: ${err}`));
        else resolve(out.trim());
      });
    });
    assert.equal(pyOut, "ok job-1");

    console.log("[PASS] @framely/mcp stdio bridge + TS SDK + Python SDK live mock roundtrips");
  } finally {
    server.close();
  }
}

testMigrationsAndSkill();
testOpenMcpCatalogAndOAuth();
await testStdioBridgeAndSdks();
console.log("ALL STEP E TESTS PASSED");
