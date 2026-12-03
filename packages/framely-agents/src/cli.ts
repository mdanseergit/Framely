#!/usr/bin/env node
import fs from "node:fs";
import path from "node:path";
import readline from "node:readline/promises";
import { fileURLToPath } from "node:url";
import type { ClientSpec, Scope } from "./types.js";
import {
  applyClientChanges,
  detectInstalledClients,
  planClientChanges,
  removeClientChanges,
  resolveClientConfigPath,
  resolveHome,
} from "./paths.js";
import { formatAnonymizedReport, runDoctor } from "./doctor.js";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const PKG_ROOT = path.resolve(__dirname, "..");

function loadClients(): ClientSpec[] {
  return JSON.parse(fs.readFileSync(path.join(PKG_ROOT, "clients.json"), "utf8")) as ClientSpec[];
}

function loadSkillContent(): string {
  const localTemplate = path.join(PKG_ROOT, "skill-template.md");
  if (fs.existsSync(localTemplate)) return fs.readFileSync(localTemplate, "utf8");
  const repoSkill = path.resolve(PKG_ROOT, "../../skills/framely/SKILL.md");
  if (fs.existsSync(repoSkill)) return fs.readFileSync(repoSkill, "utf8");
  return `---\nname: framely\ndescription: Connect and run Framely video clipping tools via /open/mcp.\n---\n\n# Framely Skill\nConnect to Framely MCP at /open/mcp.\n`;
}

function printHelp(): void {
  console.log(`framely-agents — Connect AI assistants & editors to Framely

Usage:
  framely-agents setup [options]     Detect clients, show plan, confirm, and install MCP + Skill
  framely-agents plan [options]      Print exact planned file changes without writing
  framely-agents status [options]    Show detected clients and Framely config status
  framely-agents doctor [options]    Check server, tools, providers, and client configs
  framely-agents update [options]    Refresh existing Framely configs & SKILL.md
  framely-agents remove [options]    Cleanly remove Framely entries & skills (preserves backups)
  framely-agents clients [--json]    List all supported clients

Options:
  --client <id>       Target specific client (repeatable or comma-separated)
  --all               Select all 13 supported clients
  --all-detected      Select all auto-detected installed clients
  --server <url>      Framely server base URL (default: http://localhost:8000)
  --scope <scope>     user (default) or project
  --local             Alias for --scope project
  --dry-run           Show planned changes without writing
  --yes, -y           Apply changes without interactive prompt
  --skills-only       Install SKILL.md files only
  --mcp-only          Update MCP configs only
  --home <dir>        Override home directory
  --project-dir <dir> Override project directory
  --json              Machine-readable JSON output
  --report            With doctor: print anonymized issue-report Markdown
  --help, -h          Show this help
`);
}

interface ParsedCli {
  command: string;
  clients: string[];
  all: boolean;
  allDetected: boolean;
  serverUrl: string;
  scope: Scope;
  dryRun: boolean;
  yes: boolean;
  skillsOnly: boolean;
  mcpOnly: boolean;
  json: boolean;
  report: boolean;
  homeOverride?: string;
  projectDir: string;
}

function parseCli(argv: string[]): ParsedCli {
  const args = argv.slice(2);
  let command = "setup";
  const commands = new Set(["setup", "plan", "status", "doctor", "update", "remove", "clients", "help"]);
  if (args[0] && !args[0].startsWith("-") && commands.has(args[0])) {
    command = args.shift()!;
  } else if (args.includes("--help") || args.includes("-h")) {
    command = "help";
  }

  const out: ParsedCli = {
    command,
    clients: [],
    all: false,
    allDetected: false,
    serverUrl: process.env.FRAMELY_URL || "http://localhost:8000",
    scope: "user",
    dryRun: false,
    yes: false,
    skillsOnly: false,
    mcpOnly: false,
    json: false,
    report: false,
    projectDir: process.cwd(),
  };

  for (let i = 0; i < args.length; i++) {
    const a = args[i];
    if (a === "--client" && args[i + 1]) {
      out.clients.push(...args[++i].split(",").map((s) => s.trim()).filter(Boolean));
    } else if (a.startsWith("--client=")) {
      out.clients.push(...a.slice("--client=".length).split(",").map((s) => s.trim()).filter(Boolean));
    } else if (a === "--all") out.all = true;
    else if (a === "--all-detected") out.allDetected = true;
    else if (a === "--server" && args[i + 1]) out.serverUrl = args[++i];
    else if (a.startsWith("--server=")) out.serverUrl = a.slice("--server=".length);
    else if (a === "--scope" && args[i + 1]) out.scope = args[++i] === "project" ? "project" : "user";
    else if (a === "--local") out.scope = "project";
    else if (a === "--dry-run") out.dryRun = true;
    else if (a === "--yes" || a === "-y") out.yes = true;
    else if (a === "--skills-only") out.skillsOnly = true;
    else if (a === "--mcp-only") out.mcpOnly = true;
    else if (a === "--json") out.json = true;
    else if (a === "--report") out.report = true;
    else if (a === "--home" && args[i + 1]) out.homeOverride = args[++i];
    else if (a.startsWith("--home=")) out.homeOverride = a.slice("--home=".length);
    else if (a === "--project-dir" && args[i + 1]) out.projectDir = path.resolve(args[++i]);
    else if (a === "--help" || a === "-h") out.command = "help";
  }
  return out;
}

function selectClients(allSpecs: ClientSpec[], parsed: ParsedCli, homeDir: string): ClientSpec[] {
  if (parsed.all) return allSpecs;
  if (parsed.clients.length > 0) {
    const wanted = new Set(parsed.clients);
    const matched = allSpecs.filter((c) => wanted.has(c.id));
    const unknown = parsed.clients.filter((id) => !allSpecs.some((c) => c.id === id));
    if (unknown.length > 0) {
      console.error(`Unknown client(s): ${unknown.join(", ")}. Run "framely-agents clients" to list valid IDs.`);
      process.exitCode = 1;
    }
    return matched;
  }
  const detected = detectInstalledClients(allSpecs, homeDir, parsed.projectDir);
  if (parsed.allDetected) return detected;
  return detected.length > 0 ? detected : allSpecs.slice(0, 3);
}

async function main(): Promise<void> {
  const parsed = parseCli(process.argv);
  if (parsed.command === "help") {
    printHelp();
    return;
  }

  const allSpecs = loadClients();
  const homeDir = resolveHome(parsed.homeOverride);
  const includeMcp = !parsed.skillsOnly;
  const includeSkills = !parsed.mcpOnly;

  if (parsed.command === "clients") {
    if (parsed.json) {
      console.log(JSON.stringify(allSpecs, null, 2));
    } else {
      for (const c of allSpecs) {
        const badge = c.verified ? "VERIFIED" : "UNVERIFIED";
        console.log(`${c.id.padEnd(16)} ${c.name.padEnd(16)} [${badge}]  ${c.shortNote}`);
      }
    }
    return;
  }

  if (parsed.command === "doctor") {
    const doc = await runDoctor(allSpecs, {
      serverUrl: parsed.serverUrl,
      homeDir,
      projectDir: parsed.projectDir,
      scope: parsed.scope,
    });
    if (parsed.json) {
      console.log(JSON.stringify(doc, null, 2));
    } else if (parsed.report) {
      console.log(formatAnonymizedReport(doc, homeDir));
    } else {
      console.log(`Framely Agents Doctor — ${doc.healthy ? "HEALTHY" : "ISSUES FOUND"}`);
      console.log(`Server: ${doc.server.url} (reachable=${doc.server.reachable}, mcp=${doc.server.mcpReachable}, tools=${doc.server.toolCount})`);
      console.log(`Tools:  ffmpeg=${doc.tools.ffmpeg ? "ok" : "missing"}, yt-dlp=${doc.tools.ytDlp || "missing"}, deno=${doc.tools.deno ? "ok" : "missing"}`);
      for (const c of doc.clients) {
        if (c.detected || c.mcpConfigured || c.skillInstalled) {
          console.log(`  - ${c.name} (${c.id}): mcp=${c.mcpConfigured ? "yes" : "no"}, skill=${c.skillInstalled ? "yes" : "no"}, status=${c.verified ? "VERIFIED" : "UNVERIFIED"}`);
        }
      }
      if (doc.warnings.length > 0) {
        console.log("Warnings:");
        for (const w of doc.warnings) console.log(`  ! ${w}`);
      }
    }
    return;
  }

  if (parsed.command === "status") {
    const detected = detectInstalledClients(allSpecs, homeDir, parsed.projectDir);
    const items = allSpecs.map((spec) => {
      const cfgPath = resolveClientConfigPath(spec, parsed.scope, homeDir, parsed.projectDir);
      const exists = Boolean(cfgPath && fs.existsSync(cfgPath));
      return {
        id: spec.id,
        name: spec.name,
        detected: detected.some((d) => d.id === spec.id),
        configExists: exists,
        configPath: cfgPath,
        verified: spec.verified,
      };
    });
    if (parsed.json) {
      console.log(JSON.stringify(items, null, 2));
    } else {
      for (const it of items) {
        console.log(
          `${it.id.padEnd(16)} detected=${String(it.detected).padEnd(6)} config=${it.configExists ? "present" : "missing"}`
        );
      }
    }
    return;
  }

  const chosen = selectClients(allSpecs, parsed, homeDir);
  if (chosen.length === 0) return;

  if (parsed.command === "remove") {
    if (!parsed.yes) {
      const rl = readline.createInterface({ input: process.stdin, output: process.stdout });
      const ans = await rl.question(`Remove Framely MCP/skill entries for ${chosen.map((c) => c.id).join(", ")}? [y/N] `);
      rl.close();
      if (!/^y(es)?$/i.test(ans.trim())) {
        console.log("Cancelled.");
        return;
      }
    }
    const res = removeClientChanges(chosen, {
      scope: parsed.scope,
      homeDir,
      projectDir: parsed.projectDir,
    });
    console.log("Removed:", res.removed.length);
    for (const r of res.removed) console.log(`  - ${r}`);
    for (const r of res.restored) console.log(`  * ${r}`);
    return;
  }

  const plan = planClientChanges(chosen, {
    serverUrl: parsed.serverUrl,
    scope: parsed.scope,
    homeDir,
    projectDir: parsed.projectDir,
    includeMcp,
    includeSkills,
  });

  if (parsed.command === "plan" || parsed.dryRun) {
    if (parsed.json) {
      console.log(JSON.stringify(plan, null, 2));
    } else {
      console.log("Planned changes (dry-run, nothing written):");
      for (const a of plan) {
        console.log(`  [${a.operation}] ${a.clientId} (${a.kind}) -> ${a.targetPath} :: ${a.detail}`);
      }
    }
    return;
  }

  // setup or update
  console.log(`Framely Agents (${parsed.command}) targeting: ${chosen.map((c) => c.id).join(", ")}`);
  for (const a of plan) {
    console.log(`  [${a.operation}] ${a.clientName} (${a.kind}): ${a.targetPath}`);
  }

  if (!parsed.yes) {
    const rl = readline.createInterface({ input: process.stdin, output: process.stdout });
    const ans = await rl.question("\nApply these changes (backups saved automatically)? [y/N] ");
    rl.close();
    if (!/^y(es)?$/i.test(ans.trim())) {
      console.log("Cancelled without writing any files.");
      return;
    }
  }

  const skillContent = loadSkillContent();
  const { applied, errors } = applyClientChanges(chosen, {
    serverUrl: parsed.serverUrl,
    scope: parsed.scope,
    homeDir,
    projectDir: parsed.projectDir,
    includeMcp,
    includeSkills,
    skillContent,
  });

  for (const a of applied) {
    console.log(`  ✓ ${a.clientId} (${a.kind}) [${a.operation}] -> ${a.targetPath}`);
  }
  if (errors.length > 0) {
    console.error("Errors encountered:");
    for (const e of errors) console.error(`  ! ${e}`);
    process.exitCode = 1;
  }
}

void main();
