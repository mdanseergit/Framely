import { useEffect, useMemo, useState } from "react";
import { Link } from "react-router-dom";
import { ChevronDown, ChevronRight, ExternalLink, RefreshCw, Terminal } from "lucide-react";
import { Badge, Button, Card, CopyPrompt, Tabs } from "../ui";
import { parseJsonBody } from "../lib/api";
import clientsRaw from "../data/clients.json";

interface ClientItem {
  id: string;
  name: string;
  category: string;
  shortNote: string;
  verified: boolean;
  schemaVerified: boolean;
  lastChecked: string;
  docUrl: string;
  format: string;
  rootPath: string[];
  supportsProject: boolean;
  configPaths: {
    user: Record<string, string>;
    project?: { default: string };
  };
  skillPaths: { user: string; project: string };
  transport: string;
  cliQuickCommand?: string;
}

const CLIENTS = clientsRaw as ClientItem[];

function buildManualSnippet(client: ClientItem, serverUrl: string): string {
  const clean = serverUrl.replace(/\/+$/, "");
  const mcpUrl = `${clean}/open/mcp`;
  if (client.format === "toml") {
    return `# ${client.configPaths.user.default}\n[mcp_servers.framely]\nurl = "${mcpUrl}"`;
  }
  let entry: Record<string, unknown>;
  switch (client.transport) {
    case "http":
      entry = { type: "http", url: mcpUrl };
      break;
    case "windsurf-serverUrl":
      entry = { serverUrl: mcpUrl };
      break;
    case "gemini-httpUrl":
      entry = { httpUrl: mcpUrl };
      break;
    case "opencode-remote":
      entry = { type: "remote", url: mcpUrl };
      break;
    case "opencode-local":
      entry = {
        type: "local",
        command: ["framely", "mcp", "--stdio", "--workspace", ".", "--client", "opencode"],
        enabled: true,
      };
      break;
    case "cline-streamableHttp":
      entry = { type: "streamableHttp", url: mcpUrl, disabled: false };
      break;
    case "openclaw-http":
      entry = { transport: "streamable-http", url: mcpUrl };
      break;
    case "stdio-bridge":
      entry = { command: "npx", args: ["-y", "@framely/mcp", "--server", clean], disabled: false };
      break;
    default:
      entry = { url: mcpUrl };
  }
  let root: Record<string, unknown> = { framely: entry };
  for (let i = client.rootPath.length - 1; i >= 0; i--) {
    root = { [client.rootPath[i]]: root };
  }
  const target = client.configPaths.user.default || client.configPaths.user.win32 || "config.json";
  return `// ${target}\n${JSON.stringify(root, null, 2)}`;
}

const TROUBLESHOOT_ITEMS = [
  {
    q: "My client says Framely is Disconnected or tools do not show up",
    a: "Make sure Framely is running locally on port 8000 (check the green Server chip at the top of this page), then run `npx framely-agents doctor`. If you use Gemini CLI, double-check that the config uses `httpUrl` instead of `url`.",
  },
  {
    q: "How does Framely authenticate local vs remote agents?",
    a: "On localhost, `/open/mcp` works right away with zero token setup. For remote hosts or scoped access, generate an API key in Settings -> Agents or use the built-in OAuth 2.1 + PKCE flow (`/.well-known/oauth-authorization-server`).",
  },
  {
    q: "Can agents publish clips to social accounts automatically?",
    a: "No silent publishing. `framely_publish_clip` uses a two-step confirmation token: first call returns a preview + `confirm_token`, and only a second call with that token after your explicit approval will publish.",
  },
  {
    q: "YouTube link fails during agent clipping",
    a: "Open Settings -> Link access to upload secondary-account cookies or check Deno / yt-dlp via `framely-agents doctor`.",
  },
];

export default function GetStarted() {
  const [selectedId, setSelectedId] = useState<string>(CLIENTS[0]?.id || "claude-code");
  const [connectTab, setConnectTab] = useState<string>("one-cmd");
  const [serverOnline, setServerOnline] = useState<boolean | null>(null);
  const [mcpTools, setMcpTools] = useState<number>(0);
  const [openFaq, setOpenFaq] = useState<number | null>(0);

  const serverUrl = useMemo(() => {
    if (typeof window === "undefined") return "http://localhost:8000";
    if (window.location.port === "5173") return "http://localhost:8000";
    return window.location.origin;
  }, []);

  const checkHealth = async () => {
    try {
      const r = await fetch("/healthz");
      setServerOnline(r.ok);
      const mcp = await fetch("/open/mcp", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ jsonrpc: "2.0", id: 1, method: "tools/list", params: {} }),
      });
      if (mcp.ok) {
        const d = await parseJsonBody<{ result?: { tools?: unknown[] } }>(mcp, "MCP tools check failed");
        setMcpTools(Array.isArray(d?.result?.tools) ? d.result.tools.length : 0);
      }
    } catch {
      setServerOnline(false);
    }
  };

  useEffect(() => {
    let active = true;
    (async () => {
      try {
        const r = await fetch("/healthz");
        if (active) setServerOnline(r.ok);
        const mcp = await fetch("/open/mcp", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ jsonrpc: "2.0", id: 1, method: "tools/list", params: {} }),
        });
        if (mcp.ok) {
          const d = await parseJsonBody<{ result?: { tools?: unknown[] } }>(mcp, "MCP tools check failed");
          if (active) setMcpTools(Array.isArray(d?.result?.tools) ? d.result.tools.length : 0);
        }
      } catch {
        if (active) setServerOnline(false);
      }
    })();
    return () => { active = false; };
  }, []);

  const selected = CLIENTS.find((c) => c.id === selectedId) || CLIENTS[0];
  const oneCmdText = `npx framely-agents setup --client ${selected.id} --server ${serverUrl} --yes`;
  const manualText = buildManualSnippet(selected, serverUrl);
  const sdkText = `import { FramelyClient } from "@framely/sdk";\n\nconst framely = new FramelyClient({ baseUrl: "${serverUrl}" });\nconst job = await framely.createVideo({ url: "https://youtu.be/dQw4w9WgXcQ", num_clips: 5 });\nconsole.log(job.job_id);`;

  return (
    <main className="fr-container" style={{ paddingTop: "32px", paddingBottom: "72px" }}>
      {/* Hero */}
      <section
        style={{
          border: "var(--fr-border)",
          backgroundColor: "var(--fr-cream-2)",
          padding: "32px",
          boxShadow: "var(--fr-shadow-lg)",
          marginBottom: "40px",
        }}
      >
        <div style={{ display: "flex", flexWrap: "wrap", justifyContent: "space-between", alignItems: "center", gap: "12px", marginBottom: "16px" }}>
          <Badge variant="pink">Agents + MCP + Skills</Badge>
          <div style={{ display: "inline-flex", alignItems: "center", gap: "8px" }}>
            <Badge variant={serverOnline ? "pink" : serverOnline === false ? "black" : "neutral"}>
              {serverOnline === null
                ? "Checking server..."
                : serverOnline
                ? `Server online${mcpTools ? ` • ${mcpTools} MCP tools` : ""}`
                : "Server offline (run Docker or cargo)"}
            </Badge>
            <Button variant="ghost" size="sm" onClick={() => void checkHealth()} aria-label="Refresh server status">
              <RefreshCw size={14} />
            </Button>
          </div>
        </div>
        <h1 style={{ fontSize: "clamp(1.9rem, 4vw, 3rem)", marginBottom: "12px" }}>
          Connect your AI assistant to Framely
        </h1>
        <p style={{ maxWidth: "70ch", fontSize: "1.05rem", color: "var(--fr-ink-muted)", marginBottom: "20px" }}>
          Paste one command or copy the exact config for Claude Code, Cursor, Codex, Antigravity, Gemini CLI, and 8 more clients. Every schema below is checked against official client docs (<code>2026-12-02</code>).
        </p>
        <div style={{ display: "flex", flexWrap: "wrap", gap: "12px" }}>
          <a href="#step-2">
            <Button variant="primary">Jump to setup</Button>
          </a>
          <Link to="/showcases">
            <Button variant="secondary">See showcases</Button>
          </Link>
          <Link to="/guides">
            <Button variant="ghost">Read guides</Button>
          </Link>
        </div>
      </section>

      <div className="fr-gs-layout">
        {/* Sticky TOC */}
        <aside aria-label="On this page" className="fr-gs-toc">
          <Card padding="sm">
            <p className="fr-eyebrow" style={{ marginBottom: "10px" }}>Steps</p>
            <nav style={{ display: "flex", flexDirection: "column", gap: "8px", fontSize: "0.9rem", fontWeight: 700 }}>
              <a href="#step-1">1. Start Framely</a>
              <a href="#step-2">2. Pick your client</a>
              <a href="#step-3">3. Run first workflow</a>
              <a href="#step-4">4. Everyday workflows</a>
              <a href="#step-5">5. CLI reference</a>
              <a href="#step-6">6. Troubleshooting</a>
            </nav>
          </Card>
        </aside>

        {/* Main 4+ step walkthrough */}
        <div style={{ display: "flex", flexDirection: "column", gap: "40px", minWidth: 0 }}>
          <section id="step-1">
            <div style={{ display: "flex", alignItems: "center", gap: "10px", marginBottom: "12px" }}>
              <Badge variant="black">Step 1</Badge>
              <h2 style={{ fontSize: "1.6rem" }}>Make sure Framely is running</h2>
            </div>
            <p style={{ color: "var(--fr-ink-muted)", marginBottom: "16px" }}>
              Framely runs 100% locally with Docker Compose (or native API + frontend). Verify the <code>/open/mcp</code> endpoint is alive:
            </p>
            <CopyPrompt
              label="Start Framely & run environment check"
              text={`docker compose up -d\nnpx framely-agents doctor --server ${serverUrl}`}
            />
          </section>

          <section id="step-2">
            <div style={{ display: "flex", alignItems: "center", gap: "10px", marginBottom: "12px" }}>
              <Badge variant="black">Step 2</Badge>
              <h2 style={{ fontSize: "1.6rem" }}>Connect your AI client ({CLIENTS.length} supported)</h2>
            </div>
            <p style={{ color: "var(--fr-ink-muted)", marginBottom: "16px" }}>
              Select a client to inspect its verified config format and skill install path. Clients not yet live-tested inside their desktop binary carry an explicit Unverified badge.
            </p>

            <div className="fr-gs-client-grid" style={{ marginBottom: "24px" }}>
              {CLIENTS.map((client) => {
                const isSelected = client.id === selected.id;
                return (
                  <button
                    key={client.id}
                    type="button"
                    onClick={() => setSelectedId(client.id)}
                    aria-pressed={isSelected}
                    style={{
                      textAlign: "left",
                      padding: "14px",
                      border: "var(--fr-border)",
                      backgroundColor: isSelected ? "var(--fr-pink)" : "var(--fr-cream)",
                      color: "var(--fr-black)",
                      boxShadow: isSelected ? "var(--fr-shadow-sm)" : "var(--fr-shadow-none)",
                      cursor: "pointer",
                      display: "flex",
                      flexDirection: "column",
                      gap: "6px",
                    }}
                  >
                    <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: "6px" }}>
                      <strong style={{ fontFamily: "var(--fr-font-heading)", fontSize: "1rem" }}>{client.name}</strong>
                      <Badge variant={client.verified ? "pink" : "outline"}>
                        {client.verified ? "Verified" : "Unverified"}
                      </Badge>
                    </div>
                    <span style={{ fontSize: "0.8rem", fontWeight: 600 }}>{client.shortNote}</span>
                  </button>
                );
              })}
            </div>

            <Card padding="md">
              <div style={{ display: "flex", flexWrap: "wrap", justifyContent: "space-between", alignItems: "center", gap: "12px", marginBottom: "16px" }}>
                <div>
                  <h3 style={{ fontSize: "1.25rem" }}>{selected.name} setup</h3>
                  <p style={{ fontSize: "0.85rem", color: "var(--fr-ink-muted)" }}>
                    Skill path: <code>{selected.skillPaths.user}</code> • Docs checked {selected.lastChecked}
                  </p>
                </div>
                <a
                  href={selected.docUrl}
                  target="_blank"
                  rel="noreferrer"
                  style={{ display: "inline-flex", alignItems: "center", gap: "6px", fontWeight: 700, fontSize: "0.875rem", textDecoration: "underline" }}
                >
                  Official docs <ExternalLink size={14} />
                </a>
              </div>

              <div style={{ marginBottom: "16px" }}>
                <Tabs
                  ariaLabel="Connection method"
                  activeId={connectTab}
                  onChange={setConnectTab}
                  items={[
                    { id: "one-cmd", label: "One command" },
                    { id: "workspace", label: "Use inside your coding workspace" },
                    { id: "manual", label: "Manual config" },
                    { id: "sdk", label: "SDK / HTTP" },
                  ]}
                />
              </div>

              {connectTab === "one-cmd" && (
                <div style={{ display: "flex", flexDirection: "column", gap: "12px" }}>
                  <CopyPrompt label="Run in your terminal (backs up existing files first)" text={oneCmdText} />
                  {selected.cliQuickCommand && (
                    <CopyPrompt
                      label={`Or use ${selected.name}'s native CLI`}
                      text={selected.cliQuickCommand.replace("<SERVER>", serverUrl)}
                    />
                  )}
                </div>
              )}

              {connectTab === "workspace" && (
                <div style={{ display: "flex", flexDirection: "column", gap: "12px" }}>
                  <p style={{ fontSize: "0.9rem", color: "var(--fr-ink-muted)" }}>
                    Zero LLM API keys required: your coding agent acts as the brain via stdio MCP and writes vertical 1080x1920 Shorts + SRT + thumbnails directly into <code>framely-exports/</code>.
                  </p>
                  <CopyPrompt
                    label="1. Initialize project workspace & install skill/commands"
                    text={`framely init --yes\nnpx framely-agents setup --client ${selected.id} --scope project --yes`}
                  />
                  <CopyPrompt
                    label="2. Ask your coding agent (e.g. OpenCode /clips command)"
                    text={`Turn https://www.youtube.com/watch?v=... into 5 viral Shorts in framely-exports/`}
                  />
                </div>
              )}

              {connectTab === "manual" && (
                <CopyPrompt label={`Paste into ${selected.name} config`} text={manualText} />
              )}

              {connectTab === "sdk" && (
                <CopyPrompt label="Direct REST API v1 (@framely/sdk)" text={sdkText} />
              )}
            </Card>
          </section>

          <section id="step-3">
            <div style={{ display: "flex", alignItems: "center", gap: "10px", marginBottom: "12px" }}>
              <Badge variant="black">Step 3</Badge>
              <h2 style={{ fontSize: "1.6rem" }}>Try your first workflow with the sample talk</h2>
            </div>
            <p style={{ color: "var(--fr-ink-muted)", marginBottom: "16px" }}>
              We generated an offline 3-minute sample video at <code>examples/framely-sample-talk.mp4</code> (and you can also paste any public YouTube link). Ask your agent:
            </p>
            <CopyPrompt
              label="Prompt to paste into your AI assistant"
              text={`Use Framely to clip examples/framely-sample-talk.mp4 into 4 vertical 9:16 clips with bold captions, wait for completion, and give me the download ZIP link plus each clip's Viral Score.`}
            />
            <Card padding="sm" style={{ marginTop: "16px", backgroundColor: "var(--fr-cream-2)" }}>
              <p className="fr-eyebrow" style={{ marginBottom: "6px" }}>Expected MCP tool sequence</p>
              <p style={{ fontFamily: "var(--fr-font-mono)", fontSize: "0.85rem" }}>
                framely_create_clips → framely_wait_for_job → framely_list_clips → framely_export_clips
              </p>
            </Card>
          </section>

          <section id="step-4">
            <div style={{ display: "flex", alignItems: "center", gap: "10px", marginBottom: "12px" }}>
              <Badge variant="black">Step 4</Badge>
              <h2 style={{ fontSize: "1.6rem" }}>Everyday workflows & cookbooks</h2>
            </div>
            <div className="fr-gs-two-col">
              <Card padding="md">
                <h3 style={{ fontSize: "1.1rem", marginBottom: "6px" }}>Podcast to 5 Shorts</h3>
                <p style={{ fontSize: "0.9rem", color: "var(--fr-ink-muted)", marginBottom: "12px" }}>
                  Turn a multi-hour interview into ranked vertical clips with speaker-switch layout.
                </p>
                <Link to="/guides"><Button variant="ghost" size="sm">Open guide</Button></Link>
              </Card>
              <Card padding="md">
                <h3 style={{ fontSize: "1.1rem", marginBottom: "6px" }}>Find Moments & Chat</h3>
                <p style={{ fontSize: "0.9rem", color: "var(--fr-ink-muted)", marginBottom: "12px" }}>
                  Search exact quotes, extract study notes & mind maps without watching the full video.
                </p>
                <Link to="/showcases"><Button variant="ghost" size="sm">See showcases</Button></Link>
              </Card>
            </div>
          </section>

          <section id="step-5">
            <div style={{ display: "flex", alignItems: "center", gap: "10px", marginBottom: "12px" }}>
              <Terminal size={20} />
              <h2 style={{ fontSize: "1.6rem" }}>CLI & Discovery Reference</h2>
            </div>
            <CopyPrompt
              label="framely-agents subcommands"
              text={`npx framely-agents setup          # Interactive plan + confirm + install\nnpx framely-agents plan           # Dry-run preview (writes nothing)\nnpx framely-agents doctor --json  # Machine-readable health diagnostics\nnpx framely-agents doctor --report# Anonymized Markdown issue report\nnpx framely-agents status         # Check which clients are configured\nnpx framely-agents remove         # Cleanly remove Framely entries`}
            />
            <p style={{ marginTop: "12px", fontSize: "0.9rem", color: "var(--fr-ink-muted)" }}>
              Agent discovery endpoints: <a href="/llms.txt" style={{ textDecoration: "underline" }}>/llms.txt</a> ·{" "}
              <a href="/agent-manifest.json" style={{ textDecoration: "underline" }}>/agent-manifest.json</a> ·{" "}
              <a href="/install-plugin" style={{ textDecoration: "underline" }}>/install-plugin</a> ·{" "}
              <a href="/api/v1/openapi.json" style={{ textDecoration: "underline" }}>OpenAPI 3.1</a>
            </p>
          </section>

          <section id="step-6">
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: "12px", marginBottom: "12px" }}>
              <h2 style={{ fontSize: "1.6rem" }}>Troubleshooting</h2>
              <Link to="/faq"><Button variant="ghost" size="sm">Full FAQ</Button></Link>
            </div>
            <div style={{ display: "flex", flexDirection: "column", gap: "10px" }}>
              {TROUBLESHOOT_ITEMS.map((item, idx) => {
                const open = openFaq === idx;
                return (
                  <Card key={item.q} padding="sm">
                    <button
                      type="button"
                      aria-expanded={open}
                      onClick={() => setOpenFaq(open ? null : idx)}
                      style={{
                        width: "100%",
                        display: "flex",
                        justifyContent: "space-between",
                        alignItems: "center",
                        textAlign: "left",
                        background: "none",
                        border: "none",
                        fontFamily: "var(--fr-font-heading)",
                        fontWeight: 700,
                        fontSize: "1rem",
                        cursor: "pointer",
                        color: "var(--fr-black)",
                        gap: "12px",
                      }}
                    >
                      <span>{item.q}</span>
                      {open ? <ChevronDown size={18} /> : <ChevronRight size={18} />}
                    </button>
                    {open && (
                      <p style={{ marginTop: "10px", fontSize: "0.92rem", color: "var(--fr-ink-muted)", lineHeight: 1.5 }}>
                        {item.a}
                      </p>
                    )}
                  </Card>
                );
              })}
            </div>
          </section>
        </div>
      </div>

      <style>{`
        .fr-gs-layout {
          display: grid;
          grid-template-columns: 220px minmax(0, 1fr);
          gap: 32px;
          align-items: start;
        }
        .fr-gs-toc {
          position: sticky;
          top: 92px;
        }
        .fr-gs-client-grid {
          display: grid;
          grid-template-columns: repeat(auto-fill, minmax(210px, 1fr));
          gap: 12px;
        }
        .fr-gs-two-col {
          display: grid;
          grid-template-columns: repeat(2, minmax(0, 1fr));
          gap: 16px;
        }
        @media (max-width: 900px) {
          .fr-gs-layout {
            grid-template-columns: 1fr;
          }
          .fr-gs-toc {
            position: static;
          }
          .fr-gs-two-col {
            grid-template-columns: 1fr;
          }
        }
      `}</style>
    </main>
  );
}
