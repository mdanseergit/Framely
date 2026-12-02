#!/usr/bin/env node
/**
 * @framely/mcp - Stdio-to-Streamable-HTTP MCP bridge for Framely.
 *
 * Reads newline-delimited JSON-RPC 2.0 messages from stdin, forwards them to
 * <server>/open/mcp with optional Bearer auth, and prints responses to stdout.
 */
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import readline from "node:readline";

function parseArgs(argv) {
  let server = process.env.FRAMELY_URL || "http://localhost:8000";
  let token = process.env.FRAMELY_API_KEY || process.env.FRAMELY_TOKEN || "";
  for (let i = 2; i < argv.length; i++) {
    const a = argv[i];
    if ((a === "--server" || a === "-s") && argv[i + 1]) {
      server = argv[++i];
    } else if (a.startsWith("--server=")) {
      server = a.slice("--server=".length);
    } else if ((a === "--token" || a === "-t") && argv[i + 1]) {
      token = argv[++i];
    } else if (a.startsWith("--token=")) {
      token = a.slice("--token=".length);
    } else if (a === "--help" || a === "-h") {
      process.stderr.write(
        "Usage: framely-mcp [--server http://localhost:8000] [--token fr_...]\n"
      );
      process.exit(0);
    }
  }
  if (!token) {
    try {
      const credPath = path.join(os.homedir(), ".framely", "credentials.json");
      if (fs.existsSync(credPath)) {
        const creds = JSON.parse(fs.readFileSync(credPath, "utf8"));
        token = creds[server]?.access_token || creds.default_token || "";
      }
    } catch {
      // Ignore malformed optional credentials file
    }
  }
  return { server: server.replace(/\/+$/, ""), token };
}

const { server, token } = parseArgs(process.argv);
const mcpEndpoint = `${server}/open/mcp`;
let sessionId = null;

async function forwardJsonRpc(rawLine) {
  let msg;
  try {
    msg = JSON.parse(rawLine);
  } catch (err) {
    process.stdout.write(
      JSON.stringify({
        jsonrpc: "2.0",
        id: null,
        error: { code: -32700, message: `Parse error: ${err.message}` },
      }) + "\n"
    );
    return;
  }

  const headers = {
    "Content-Type": "application/json",
    Accept: "application/json, text/event-stream",
  };
  if (token) headers["Authorization"] = `Bearer ${token}`;
  if (sessionId) headers["Mcp-Session-Id"] = sessionId;

  let res;
  try {
    res = await fetch(mcpEndpoint, {
      method: "POST",
      headers,
      body: JSON.stringify(msg),
    });
  } catch (err) {
    if (msg.id !== undefined && msg.id !== null) {
      process.stdout.write(
        JSON.stringify({
          jsonrpc: "2.0",
          id: msg.id,
          error: {
            code: -32000,
            message: `Cannot reach Framely MCP server at ${mcpEndpoint}: ${err.message}. Is Framely running?`,
          },
        }) + "\n"
      );
    }
    return;
  }

  const nextSid = res.headers.get("mcp-session-id");
  if (nextSid) sessionId = nextSid;

  // Notifications without an id may return 202/204 with empty body
  const text = await res.text();
  if (!text.trim()) return;

  const contentType = res.headers.get("content-type") || "";
  if (contentType.includes("text/event-stream")) {
    for (const line of text.split(/\r?\n/)) {
      if (line.startsWith("data:")) {
        const data = line.slice(5).trim();
        if (data) process.stdout.write(data + "\n");
      }
    }
    return;
  }

  try {
    const parsed = JSON.parse(text);
    process.stdout.write(JSON.stringify(parsed) + "\n");
  } catch {
    if (msg.id !== undefined && msg.id !== null) {
      process.stdout.write(
        JSON.stringify({
          jsonrpc: "2.0",
          id: msg.id,
          error: { code: -32603, message: `Invalid server response (${res.status}): ${text.slice(0, 200)}` },
        }) + "\n"
      );
    }
  }
}

const rl = readline.createInterface({ input: process.stdin, crlfDelay: Infinity });
let pending = Promise.resolve();
rl.on("line", (line) => {
  const trimmed = line.trim();
  if (!trimmed) return;
  pending = pending.then(() => forwardJsonRpc(trimmed));
});
rl.on("close", () => {
  void pending.then(() => process.exit(0));
});
