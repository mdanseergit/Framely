#!/usr/bin/env node
/**
 * @framely/mcp - Local stdio OR Streamable-HTTP MCP bridge for Framely.
 *
 * Modes:
 *   framely-mcp --stdio [--workspace .] [--client opencode]  (spawns local `framely mcp --stdio`)
 *   framely-mcp [--server http://localhost:8000] [--token ...]  (forwards to remote /open/mcp)
 */
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import readline from "node:readline";

function findLocalFramelyBin() {
  const candidates = [
    process.env.FRAMELY_BIN,
    path.join(os.homedir(), ".framely", "bin", process.platform === "win32" ? "framely.exe" : "framely"),
    "%USERPROFILE%\\.framely-target\\debug\\framely.exe",
    process.platform === "win32" ? "framely.exe" : "framely",
  ].filter(Boolean);
  for (const c of candidates) {
    if (c.includes(path.sep) || c.includes("/")) {
      if (fs.existsSync(c)) return c;
    } else {
      return c;
    }
  }
  return null;
}

function parseArgs(argv) {
  let server = process.env.FRAMELY_URL || "http://localhost:8000";
  let token = process.env.FRAMELY_API_KEY || process.env.FRAMELY_TOKEN || "";
  let stdioLocal = false;
  let explicitServer = false;
  let workspace = process.cwd();
  let client = "mcp-stdio";

  for (let i = 2; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--stdio") {
      stdioLocal = true;
    } else if ((a === "--workspace" || a === "-w") && argv[i + 1]) {
      workspace = argv[++i];
    } else if ((a === "--client" || a === "-c") && argv[i + 1]) {
      client = argv[++i];
    } else if ((a === "--server" || a === "-s") && argv[i + 1]) {
      server = argv[++i];
      explicitServer = true;
    } else if (a.startsWith("--server=")) {
      server = a.slice("--server=".length);
      explicitServer = true;
    } else if ((a === "--token" || a === "-t") && argv[i + 1]) {
      token = argv[++i];
    } else if (a.startsWith("--token=")) {
      token = a.slice("--token=".length);
    } else if (a === "--help" || a === "-h") {
      process.stderr.write(
        "Usage: framely-mcp [--stdio --workspace . --client opencode] | [--server http://localhost:8000 --token fr_...]\n"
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
  return { server: server.replace(/\/+$/, ""), token, stdioLocal, explicitServer, workspace, client };
}

const opts = parseArgs(process.argv);

if (opts.stdioLocal && !opts.explicitServer) {
  const bin = findLocalFramelyBin();
  if (!bin) {
    process.stderr.write("framely binary not found. Install Framely or pass --server <url>.\n");
    process.exit(1);
  }
  const child = spawn(bin, ["mcp", "--stdio", "--workspace", opts.workspace, "--client", opts.client], {
    stdio: "inherit",
    env: process.env,
  });
  child.on("exit", (code) => process.exit(code ?? 0));
  child.on("error", (err) => {
    process.stderr.write(`Failed to start local framely mcp: ${err.message}\n`);
    process.exit(1);
  });
} else {
  const mcpEndpoint = `${opts.server}/open/mcp`;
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
    if (opts.token) headers["Authorization"] = `Bearer ${opts.token}`;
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

    const text = await res.text();
    if (!text.trim()) return;

    for (const line of text.split(/\r?\n/)) {
      const cleaned = line.startsWith("data:") ? line.slice(5).trim() : line.trim();
      if (!cleaned || cleaned === "[DONE]") continue;
      try {
        JSON.parse(cleaned);
        process.stdout.write(cleaned + "\n");
      } catch {
        // Ignore non-JSON SSE event names
      }
    }
  }

  const rl = readline.createInterface({ input: process.stdin, crlfDelay: Infinity });
  rl.on("line", (line) => {
    const trimmed = line.trim();
    if (trimmed) void forwardJsonRpc(trimmed);
  });
}
