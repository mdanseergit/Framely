import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { execFileSync } from "node:child_process";
import type { ClientSpec, Scope } from "./types.js";
import {
  detectInstalledClients,
  isWslEnvironment,
  resolveClientConfigPath,
  resolveClientSkillPath,
  stripJsonComments,
} from "./paths.js";

export interface DoctorResult {
  healthy: boolean;
  timestamp: string;
  platform: string;
  wsl: boolean;
  server: {
    url: string;
    reachable: boolean;
    healthStatus: string;
    mcpReachable: boolean;
    toolCount: number;
  };
  tools: {
    ffmpeg: string | null;
    ytDlp: string | null;
    deno: string | null;
    docker: string | null;
  };
  providers: {
    ollamaReachable: boolean;
    llmKeyConfigured: boolean;
    sttConfigured: boolean;
  };
  clients: Array<{
    id: string;
    name: string;
    detected: boolean;
    mcpConfigured: boolean;
    skillInstalled: boolean;
    verified: boolean;
    configPath: string | null;
  }>;
  warnings: string[];
}

function cmdVersion(cmd: string, args: string[]): string | null {
  try {
    return execFileSync(cmd, args, { encoding: "utf8", timeout: 4000, stdio: ["ignore", "pipe", "pipe"] })
      .trim()
      .split(/\r?\n/)[0] || "installed";
  } catch {
    return null;
  }
}

export async function runDoctor(
  specs: ClientSpec[],
  opts: { serverUrl: string; homeDir: string; projectDir: string; scope: Scope }
): Promise<DoctorResult> {
  const clean = opts.serverUrl.replace(/\/+$/, "");
  let reachable = false;
  let healthStatus = "unreachable";
  let mcpReachable = false;
  let toolCount = 0;

  try {
    const r = await fetch(`${clean}/healthz`, { signal: AbortSignal.timeout(3000) });
    if (r.ok) {
      reachable = true;
      const body = (await r.json()) as { status?: string };
      healthStatus = body.status || "ok";
    }
  } catch {
    // offline server
  }

  try {
    const r = await fetch(`${clean}/open/mcp`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ jsonrpc: "2.0", id: 1, method: "tools/list", params: {} }),
      signal: AbortSignal.timeout(3000),
    });
    if (r.ok) {
      mcpReachable = true;
      const body = (await r.json()) as { result?: { tools?: unknown[] } };
      toolCount = Array.isArray(body?.result?.tools) ? body.result.tools.length : 0;
    }
  } catch {
    // offline MCP
  }

  let ollamaReachable = false;
  try {
    const r = await fetch("http://localhost:11434/api/tags", { signal: AbortSignal.timeout(1500) });
    if (r.ok) ollamaReachable = true;
  } catch {
    // optional Ollama
  }

  const ffmpeg = cmdVersion("ffmpeg", ["-version"]);
  const localYtDlp = path.join(
    opts.projectDir,
    "backend",
    process.platform === "win32" ? "yt-dlp.exe" : "yt-dlp"
  );
  const ytDlp =
    cmdVersion("yt-dlp", ["--version"]) ||
    (fs.existsSync(localYtDlp) ? cmdVersion(localYtDlp, ["--version"]) : null);
  const deno = cmdVersion("deno", ["--version"]);
  const docker = cmdVersion("docker", ["--version"]);

  const detectedSet = new Set(detectInstalledClients(specs, opts.homeDir, opts.projectDir).map((s) => s.id));
  const clients = specs.map((spec) => {
    const cfgPath = resolveClientConfigPath(spec, opts.scope, opts.homeDir, opts.projectDir);
    const skillPath = resolveClientSkillPath(spec, opts.scope, opts.homeDir, opts.projectDir);
    let mcpConfigured = false;
    if (cfgPath && fs.existsSync(cfgPath)) {
      try {
        const raw = fs.readFileSync(cfgPath, "utf8");
        if (spec.format === "toml") {
          mcpConfigured = /\[mcp_servers\.framely\]/.test(raw);
        } else {
          const parsed = JSON.parse(stripJsonComments(raw) || "{}") as Record<string, unknown>;
          let cur: unknown = parsed;
          for (const k of spec.rootPath) {
            cur = cur && typeof cur === "object" ? (cur as Record<string, unknown>)[k] : undefined;
          }
          mcpConfigured = Boolean(cur && typeof cur === "object" && "framely" in (cur as Record<string, unknown>));
        }
      } catch {
        mcpConfigured = false;
      }
    }
    return {
      id: spec.id,
      name: spec.name,
      detected: detectedSet.has(spec.id),
      mcpConfigured,
      skillInstalled: fs.existsSync(skillPath),
      verified: spec.verified,
      configPath: cfgPath,
    };
  });

  const warnings: string[] = [];
  const wsl = isWslEnvironment();
  if (wsl && clean.includes("localhost")) {
    warnings.push("Running inside WSL2: if Framely runs on Windows host, use the Windows host IP instead of localhost if blocked.");
  }
  if (!reachable) warnings.push(`Framely server is not responding at ${clean}/healthz.`);
  if (!ffmpeg) warnings.push("ffmpeg not found on PATH (required by Framely backend if running natively).");
  if (!deno) warnings.push("deno not found on PATH (recommended JS runtime for YouTube yt-dlp EJS).");

  const llmKeyConfigured = Boolean(
    process.env.GEMINI_API_KEY ||
      process.env.OPENROUTER_API_KEY ||
      process.env.OPENAI_API_KEY ||
      ollamaReachable
  );
  const sttConfigured = Boolean(process.env.DEEPGRAM_API_KEY || process.env.OPENAI_API_KEY || ffmpeg);

  // Node CLI doctor checks server/config readiness; report healthy if local checks run without fatal config corruption
  const healthy = reachable && mcpReachable;

  return {
    healthy,
    timestamp: new Date().toISOString(),
    platform: `${process.platform}/${process.arch} Node ${process.version}`,
    wsl,
    server: { url: clean, reachable, healthStatus, mcpReachable, toolCount },
    tools: { ffmpeg, ytDlp, deno, docker },
    providers: { ollamaReachable, llmKeyConfigured, sttConfigured },
    clients,
    warnings,
  };
}

export function formatAnonymizedReport(doc: DoctorResult, homeDir: string): string {
  const anonymize = (s: string | null) =>
    s ? s.split(homeDir).join("~").split(os.userInfo().username).join("<user>") : "-";
  const lines = [
    "### Framely Agents Diagnostic Report",
    `- Timestamp: ${doc.timestamp}`,
    `- Platform: ${doc.platform}${doc.wsl ? " (WSL)" : ""}`,
    `- Server (${doc.server.url}): reachable=${doc.server.reachable}, mcp=${doc.server.mcpReachable}, tools=${doc.server.toolCount}`,
    `- Tools: ffmpeg=${Boolean(doc.tools.ffmpeg)}, yt-dlp=${doc.tools.ytDlp || "missing"}, deno=${Boolean(doc.tools.deno)}, docker=${Boolean(doc.tools.docker)}`,
    `- Providers: ollama=${doc.providers.ollamaReachable}, llmKeyOrLocal=${doc.providers.llmKeyConfigured}`,
    "",
    "| Client | Detected | MCP Configured | Skill | Status | Path |",
    "|---|---|---|---|---|---|",
    ...doc.clients.map(
      (c) =>
        `| ${c.name} | ${c.detected ? "yes" : "no"} | ${c.mcpConfigured ? "yes" : "no"} | ${c.skillInstalled ? "yes" : "no"} | ${c.verified ? "verified" : "UNVERIFIED"} | \`${anonymize(c.configPath)}\` |`
    ),
  ];
  if (doc.warnings.length > 0) {
    lines.push("", "**Warnings:**", ...doc.warnings.map((w) => `- ${w}`));
  }
  return lines.join("\n") + "\n";
}
