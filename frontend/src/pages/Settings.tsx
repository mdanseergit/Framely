import { useEffect, useState } from "react";
import { Link, useSearchParams } from "react-router-dom";
import { AlertTriangle, ArrowRight, CheckCircle2, KeyRound, RefreshCw, Shield, Trash2 } from "lucide-react";
import { toast } from "sonner";
import { api, type DoctorReport, type LinkAccessSettings } from "@/lib/api";
import { Badge, Button, Card, CopyPrompt, Input, Select, Tabs } from "@/ui";

type SettingsTab = "providers" | "link-access" | "agents" | "brand-kit";

interface AgentSessionRow {
  id: string;
  client_name: string;
  scope: string;
  token_type: string;
  revoked: boolean;
  last_used_at?: string;
  created_at: string;
}

interface AgentLogRow {
  id: number;
  agent_name?: string;
  tool_name: string;
  job_id?: string;
  scope: string;
  status: string;
  created_at: string;
}

interface PlatformSupportRow {
  platform: string;
  status: string;
  ytdlp_version?: string;
  notes?: string;
  checked_at?: string;
}

export default function Settings() {
  const [searchParams, setSearchParams] = useSearchParams();
  const initialTab = (searchParams.get("tab") as SettingsTab) || "providers";
  const [tab, setTab] = useState<SettingsTab>(initialTab);

  // Providers (BYOK localStorage keys)
  const [geminiKey, setGeminiKey] = useState(() => localStorage.getItem("novaclip_gemini_key") || "");
  const [openrouterKey, setOpenrouterKey] = useState(() => localStorage.getItem("novaclip_openrouter_key") || "");
  const [deepgramKey, setDeepgramKey] = useState(() => localStorage.getItem("novaclip_deepgram_key") || "");
  const [elevenlabsKey, setElevenlabsKey] = useState(() => localStorage.getItem("novaclip_elevenlabs_key") || "");
  const [pexelsKey, setPexelsKey] = useState(() => localStorage.getItem("novaclip_pexels_key") || "");
  const [uploadpostKey, setUploadpostKey] = useState(() => localStorage.getItem("novaclip_uploadpost_key") || "");
  const [defaultStt, setDefaultStt] = useState(() => localStorage.getItem("framely_stt_provider") || "whisper");
  const [whisperModel, setWhisperModel] = useState(() => localStorage.getItem("framely_whisper_model") || "auto");
  const [sttOrder, setSttOrder] = useState(() => localStorage.getItem("framely_stt_order") || "captions_first");
  const [brainMode, setBrainMode] = useState(() => localStorage.getItem("framely_brain_mode") || "hybrid");
  const [defaultLlm, setDefaultLlm] = useState(() => localStorage.getItem("framely_llm_provider") || "openrouter/free");

  // Link Access
  const [linkAccess, setLinkAccess] = useState<LinkAccessSettings>({
    has_cookies: false,
    cookies_from_browser: "",
    pot_provider_url: "",
    ytdlp_proxy: "",
    cobalt_api_url: "",
    source_height: 1080,
    max_duration_seconds: 14400,
  });
  const [cookiesText, setCookiesText] = useState("");
  const [doctor, setDoctor] = useState<DoctorReport | null>(null);
  const [supportRows, setSupportRows] = useState<PlatformSupportRow[]>([]);

  // Connected Agents
  const [agentsList, setAgentsList] = useState<AgentSessionRow[]>([]);
  const [agentLogs, setAgentLogs] = useState<AgentLogRow[]>([]);
  const [newKeyName, setNewKeyName] = useState("");
  const [issuedKey, setIssuedKey] = useState<string | null>(null);

  // Brand Kit
  const [brandFont, setBrandFont] = useState(() => localStorage.getItem("framely_brand_font") || "THEBOLDFONT");
  const [brandCaption, setBrandCaption] = useState(() => localStorage.getItem("framely_brand_caption") || "default");
  const [brandWatermarkPos, setBrandWatermarkPos] = useState(() => localStorage.getItem("framely_watermark_pos") || "top_right");

  useEffect(() => {
    setSearchParams({ tab }, { replace: true });
  }, [tab, setSearchParams]);

  const refreshDiagnostics = async () => {
    try {
      const [la, doc, sup] = await Promise.all([
        api.getLinkAccess().catch(() => null),
        api.getDoctor().catch(() => null),
        api.getIngestSupport().catch(() => null),
      ]);
      if (la) setLinkAccess(la);
      if (doc) setDoctor(doc);
      if (sup?.platforms) setSupportRows(sup.platforms);
    } catch {}
  };

  const refreshAgents = async () => {
    try {
      const [aRes, lRes] = await Promise.all([
        api.listAgents().catch(() => ({ agents: [] })),
        api.getAgentLogs().catch(() => ({ logs: [] })),
      ]);
      setAgentsList(aRes.agents || []);
      setAgentLogs(lRes.logs || []);
    } catch {}
  };

  useEffect(() => {
    if (tab === "link-access") {
      refreshDiagnostics();
    } else if (tab === "agents") {
      refreshAgents();
    }
  }, [tab]);

  const saveProviders = (e: React.FormEvent) => {
    e.preventDefault();
    localStorage.setItem("novaclip_gemini_key", geminiKey.trim());
    localStorage.setItem("novaclip_openrouter_key", openrouterKey.trim());
    localStorage.setItem("novaclip_deepgram_key", deepgramKey.trim());
    localStorage.setItem("novaclip_elevenlabs_key", elevenlabsKey.trim());
    localStorage.setItem("novaclip_pexels_key", pexelsKey.trim());
    localStorage.setItem("novaclip_uploadpost_key", uploadpostKey.trim());
    localStorage.setItem("framely_stt_provider", defaultStt);
    localStorage.setItem("framely_whisper_model", whisperModel);
    localStorage.setItem("framely_stt_order", sttOrder);
    localStorage.setItem("framely_brain_mode", brainMode);
    localStorage.setItem("framely_llm_provider", defaultLlm);
    toast.success("Provider preferences saved");
  };

  const saveLinkAccess = async (e: React.FormEvent) => {
    e.preventDefault();
    try {
      const updated = await api.updateLinkAccess({
        ...linkAccess,
        ...(cookiesText.trim() ? { cookies_text: cookiesText } : {}),
      });
      setLinkAccess(updated);
      setCookiesText("");
      toast.success("Link access settings saved");
      refreshDiagnostics();
    } catch (err) {
      toast.error(err instanceof Error ? err.message : "Could not save link access");
    }
  };

  const saveBrandKit = (e: React.FormEvent) => {
    e.preventDefault();
    localStorage.setItem("framely_brand_font", brandFont);
    localStorage.setItem("framely_brand_caption", brandCaption);
    localStorage.setItem("framely_watermark_pos", brandWatermarkPos);
    toast.success("Brand Kit saved");
  };

  return (
    <main className="fr-container" style={{ paddingTop: "40px", paddingBottom: "80px" }}>
      <header style={{ marginBottom: "24px" }}>
        <span className="fr-eyebrow">Configuration</span>
        <h1 style={{ fontSize: "clamp(2rem, 4vw, 3rem)", marginTop: "4px" }}>Settings</h1>
      </header>

      <div style={{ marginBottom: "28px" }}>
        <Tabs
          ariaLabel="Settings tabs"
          activeId={tab}
          onChange={(t) => setTab(t as SettingsTab)}
          items={[
            { id: "providers", label: "Providers" },
            { id: "link-access", label: "Link access" },
            { id: "agents", label: "Agents" },
            { id: "brand-kit", label: "Brand Kit" },
          ]}
        />
      </div>

      {/* Tab 1: Providers */}
      {tab === "providers" && (
        <Card style={{ maxWidth: "780px" }}>
          <h2 style={{ fontSize: "1.35rem", marginBottom: "8px" }}>AI Providers (BYOK, Free-First)</h2>
          <p style={{ color: "var(--fr-ink-muted)", marginBottom: "24px" }}>
            The core flow works with zero paid keys using local Whisper/Vosk and Ollama or OpenRouter free models. Keys stay in your browser unless explicitly passed to a job.
          </p>
          <form onSubmit={saveProviders} style={{ display: "flex", flexDirection: "column", gap: "16px" }}>
            <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(240px, 1fr))", gap: "16px" }}>
              <Select
                label="Default Speech-to-Text"
                value={defaultStt}
                onChange={(e) => setDefaultStt(e.target.value)}
                options={[
                  { value: "whisper", label: "Whisper Local (Zero-key)" },
                  { value: "vosk", label: "Vosk Local (Zero-key)" },
                  { value: "deepgram", label: "Deepgram Nova-3" },
                ]}
              />
              <Select
                label="Default LLM"
                value={defaultLlm}
                onChange={(e) => setDefaultLlm(e.target.value)}
                options={[
                  { value: "openrouter/free", label: "OpenRouter Free" },
                  { value: "gemini-3.1-flash-lite", label: "Gemini 3.1 Flash-Lite" },
                  { value: "gemini-3.1-pro", label: "Gemini 3.1 Pro" },
                ]}
              />
              <Select
                label="Local Whisper model (~/.framely/models)"
                value={whisperModel}
                onChange={(e) => setWhisperModel(e.target.value)}
                options={[
                  { value: "auto", label: "Auto (hardware matched)" },
                  { value: "tiny", label: "Tiny (~75 MB, fastest)" },
                  { value: "base", label: "Base (~150 MB, balanced)" },
                  { value: "small", label: "Small (~500 MB, higher accuracy)" },
                  { value: "medium", label: "Medium (~1.5 GB)" },
                  { value: "large-v3-turbo", label: "Large-v3-Turbo (GPU)" },
                ]}
              />
              <Select
                label="Transcript source chain"
                value={sttOrder}
                onChange={(e) => setSttOrder(e.target.value)}
                options={[
                  { value: "captions_first", label: "Platform captions -> Local Whisper -> Cloud" },
                  { value: "local_first", label: "Local faster-whisper first -> Cloud" },
                  { value: "cloud_first", label: "Cloud STT -> Local Whisper" },
                ]}
              />
              <Select
                label="Brain mode (judgement & scoring)"
                value={brainMode}
                onChange={(e) => setBrainMode(e.target.value)}
                options={[
                  { value: "hybrid", label: "Hybrid (Agent via MCP or local/cloud UI)" },
                  { value: "agent", label: "Agent-only (Zero external LLM API calls)" },
                  { value: "provider", label: "Provider-only (Gemini / OpenRouter / Ollama)" },
                ]}
              />
            </div>

            <Input label="Gemini API Key" type="password" value={geminiKey} onChange={(e) => setGeminiKey(e.target.value)} placeholder="AIzaSy..." />
            <Input label="OpenRouter API Key" type="password" value={openrouterKey} onChange={(e) => setOpenrouterKey(e.target.value)} placeholder="sk-or-v1-..." />
            <Input label="Deepgram API Key" type="password" value={deepgramKey} onChange={(e) => setDeepgramKey(e.target.value)} placeholder="Optional cloud STT/TTS" />
            <Input label="ElevenLabs API Key" type="password" value={elevenlabsKey} onChange={(e) => setElevenlabsKey(e.target.value)} placeholder="Optional voiceover" />
            <Input label="Pexels API Key" type="password" value={pexelsKey} onChange={(e) => setPexelsKey(e.target.value)} placeholder="Optional stock B-roll" />
            <Input label="Upload-Post API Key" type="password" value={uploadpostKey} onChange={(e) => setUploadpostKey(e.target.value)} placeholder="Optional social publishing" />

            <div>
              <Button type="submit" variant="primary" size="lg">Save providers</Button>
            </div>
          </form>
        </Card>
      )}

      {/* Tab 2: Link access + Link support status */}
      {tab === "link-access" && (
        <div style={{ display: "flex", flexDirection: "column", gap: "24px" }}>
          <Card>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: "12px", marginBottom: "16px", flexWrap: "wrap" }}>
              <div>
                <h2 style={{ fontSize: "1.35rem" }}>Link access &amp; bot-check fallbacks</h2>
                <p style={{ color: "var(--fr-ink-muted)", marginTop: "4px" }}>
                  Configure optional cookies, PO-token provider, proxy, or self-hosted Cobalt resolver.
                </p>
              </div>
              <Button variant="secondary" size="sm" onClick={refreshDiagnostics}>
                <RefreshCw size={15} /> Refresh status
              </Button>
            </div>

            <div
              style={{
                padding: "12px 16px",
                border: "var(--fr-border-thin)",
                backgroundColor: "var(--fr-pink-soft)",
                display: "flex",
                gap: "10px",
                alignItems: "flex-start",
                marginBottom: "20px",
                fontWeight: 600,
              }}
            >
              <AlertTriangle size={18} style={{ flexShrink: 0, marginTop: "2px" }} />
              <span>
                Use a secondary account for exported cookies. Heavy automated fetching can get an account rate-limited or restricted. Cookies are stored encrypted at rest.
              </span>
            </div>

            <form onSubmit={saveLinkAccess} style={{ display: "flex", flexDirection: "column", gap: "16px" }}>
              <div>
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: "8px" }}>
                  <label htmlFor="cookies-txt" style={{ fontFamily: "var(--fr-font-heading)", fontWeight: 700, fontSize: "0.9rem" }}>
                    1. Upload or paste Netscape cookies.txt {linkAccess.has_cookies && <Badge variant="pink">Saved encrypted</Badge>}
                  </label>
                  {linkAccess.has_cookies && (
                    <Button
                      variant="ghost"
                      size="sm"
                      onClick={async () => {
                        await api.clearCookies();
                        toast.success("Cleared saved cookies");
                        refreshDiagnostics();
                      }}
                    >
                      <Trash2 size={14} /> Remove cookies
                    </Button>
                  )}
                </div>
                <textarea
                  id="cookies-txt"
                  rows={4}
                  value={cookiesText}
                  onChange={(e) => setCookiesText(e.target.value)}
                  placeholder="# Netscape HTTP Cookie File..."
                  style={{
                    width: "100%",
                    backgroundColor: "var(--fr-cream)",
                    border: "var(--fr-border)",
                    padding: "12px",
                    fontFamily: "var(--fr-font-mono)",
                    fontSize: "0.85rem",
                  }}
                />
                <input
                  type="file"
                  accept=".txt"
                  style={{ marginTop: "8px" }}
                  onChange={async (e) => {
                    const f = e.target.files?.[0];
                    if (f) setCookiesText(await f.text());
                  }}
                />
              </div>

              <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(240px, 1fr))", gap: "16px" }}>
                <Select
                  label="2. Cookies from browser (desktop only)"
                  value={linkAccess.cookies_from_browser}
                  onChange={(e) => setLinkAccess({ ...linkAccess, cookies_from_browser: e.target.value })}
                  options={[
                    { value: "", label: "Disabled" },
                    { value: "chrome", label: "Chrome" },
                    { value: "edge", label: "Edge" },
                    { value: "firefox", label: "Firefox" },
                    { value: "brave", label: "Brave" },
                  ]}
                />
                <Input
                  label="3. PO-token provider URL (bgutil)"
                  value={linkAccess.pot_provider_url}
                  onChange={(e) => setLinkAccess({ ...linkAccess, pot_provider_url: e.target.value })}
                  placeholder="http://bgutil-provider:4416"
                />
                <Input
                  label="Proxy URL (YTDLP_PROXY)"
                  value={linkAccess.ytdlp_proxy}
                  onChange={(e) => setLinkAccess({ ...linkAccess, ytdlp_proxy: e.target.value })}
                  placeholder="http://user:pass@proxy:port"
                />
                <Input
                  label="Cobalt resolver URL (optional)"
                  value={linkAccess.cobalt_api_url}
                  onChange={(e) => setLinkAccess({ ...linkAccess, cobalt_api_url: e.target.value })}
                  placeholder="https://your-cobalt-instance/"
                />
                <Select
                  label="Max download height"
                  value={String(linkAccess.source_height)}
                  onChange={(e) => setLinkAccess({ ...linkAccess, source_height: Number(e.target.value) })}
                  options={[
                    { value: "720", label: "720p (Faster)" },
                    { value: "1080", label: "1080p (Default)" },
                    { value: "2160", label: "4K (Original)" },
                  ]}
                />
              </div>

              <div>
                <Button type="submit" variant="primary" size="lg">Save link access</Button>
              </div>
            </form>
          </Card>

          {/* Doctor Status */}
          <Card variant="alt">
            <h3 style={{ fontSize: "1.15rem", marginBottom: "12px" }}>System Doctor</h3>
            {doctor ? (
              <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(220px, 1fr))", gap: "12px" }}>
                {doctor.checks.map((c) => (
                  <div key={c.name} style={{ padding: "12px", border: "var(--fr-border-thin)", backgroundColor: "var(--fr-cream)" }}>
                    <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: "6px" }}>
                      <strong>{c.name}</strong>
                      <Badge variant={c.status === "PASS" ? "pink" : c.status === "FAIL" ? "black" : "neutral"}>
                        {c.status}
                      </Badge>
                    </div>
                    <p style={{ fontSize: "0.85rem", color: "var(--fr-ink-muted)" }}>{c.detail}</p>
                    {c.fix && <p style={{ fontSize: "0.8rem", fontWeight: 600, marginTop: "4px" }}>Fix: {c.fix}</p>}
                  </div>
                ))}
              </div>
            ) : (
              <p style={{ color: "var(--fr-ink-muted)" }}>
                Run the backend server or <code>node scripts/framely-doctor.mjs</code> to view live runtime checks.
              </p>
            )}
          </Card>

          {/* Link Support Matrix */}
          <Card>
            <h3 style={{ fontSize: "1.15rem", marginBottom: "12px" }}>Link support status</h3>
            {supportRows.length > 0 ? (
              <div style={{ overflowX: "auto" }}>
                <table style={{ width: "100%", borderCollapse: "collapse", textAlign: "left" }}>
                  <thead>
                    <tr style={{ borderBottom: "var(--fr-border)" }}>
                      <th style={{ padding: "10px" }}>Platform</th>
                      <th style={{ padding: "10px" }}>Status</th>
                      <th style={{ padding: "10px" }}>yt-dlp</th>
                      <th style={{ padding: "10px" }}>Checked</th>
                    </tr>
                  </thead>
                  <tbody>
                    {supportRows.map((row) => (
                      <tr key={row.platform} style={{ borderBottom: "1px solid var(--fr-black)" }}>
                        <td style={{ padding: "10px", fontWeight: 600 }}>{row.platform}</td>
                        <td style={{ padding: "10px" }}>
                          <Badge variant={row.status === "PASS" ? "pink" : row.status === "NEEDS-COOKIES" ? "neutral" : "black"}>
                            {row.status}
                          </Badge>
                        </td>
                        <td style={{ padding: "10px", fontFamily: "var(--fr-font-mono)", fontSize: "0.85rem" }}>{row.ytdlp_version || "-"}</td>
                        <td style={{ padding: "10px", fontSize: "0.85rem" }}>{row.checked_at || "-"}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            ) : (
              <p style={{ color: "var(--fr-ink-muted)" }}>
                Platform verification matrix is stored in <code>docs/INGEST_MATRIX.md</code> and served when the backend API is running.
              </p>
            )}
          </Card>
        </div>
      )}

      {/* Tab 3: Agents (F3 small connected agents manager) */}
      {tab === "agents" && (
        <div style={{ display: "flex", flexDirection: "column", gap: "24px", maxWidth: "820px" }}>
          <Card>
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: "16px", flexWrap: "wrap", marginBottom: "20px" }}>
              <div>
                <h2 style={{ fontSize: "1.35rem" }}>Connected Agents</h2>
                <p style={{ color: "var(--fr-ink-muted)", marginTop: "4px" }}>
                  Revoke OAuth clients, create headless API keys, and inspect MCP tool calls.
                </p>
              </div>
              <div style={{ display: "flex", gap: "10px", flexWrap: "wrap" }}>
                <Button variant="secondary" size="sm" onClick={() => void refreshAgents()}>
                  <RefreshCw size={14} /> Refresh
                </Button>
                <Link to="/get-started">
                  <Button variant="primary">
                    <span>Open Get Started setup</span>
                    <ArrowRight size={16} />
                  </Button>
                </Link>
              </div>
            </div>

            <form
              onSubmit={async (e) => {
                e.preventDefault();
                if (!newKeyName.trim()) return;
                try {
                  const res = await api.createAgentKey(newKeyName.trim());
                  setIssuedKey(res.api_key || null);
                  setNewKeyName("");
                  toast.success("API key issued");
                  void refreshAgents();
                } catch {
                  toast.error("Start the Framely backend server to issue API keys");
                }
              }}
              style={{ display: "flex", gap: "12px", alignItems: "flex-end", flexWrap: "wrap", marginBottom: "20px" }}
            >
              <div style={{ flex: "1 1 240px" }}>
                <Input
                  label="Create headless API key"
                  placeholder="e.g. github-actions-clipper"
                  value={newKeyName}
                  onChange={(e) => setNewKeyName(e.target.value)}
                />
              </div>
              <Button type="submit" variant="secondary">
                <KeyRound size={15} /> Create API key
              </Button>
            </form>

            {issuedKey && (
              <div style={{ marginBottom: "20px" }}>
                <CopyPrompt label="Copy your new API key (shown once)" text={issuedKey} />
              </div>
            )}

            <div style={{ padding: "16px", border: "var(--fr-border-thin)", backgroundColor: "var(--fr-cream-2)" }}>
              <div style={{ display: "flex", alignItems: "center", gap: "8px", fontWeight: 700, marginBottom: "10px" }}>
                <Shield size={18} />
                <span>Authorized Clients &amp; Keys ({agentsList.length})</span>
              </div>
              {agentsList.length === 0 ? (
                <p style={{ fontSize: "0.9rem", color: "var(--fr-ink-muted)" }}>
                  No active remote agent sessions yet. Local MCP calls via <code>/open/mcp</code> work out of the box—see{" "}
                  <Link to="/get-started" style={{ textDecoration: "underline", fontWeight: 700 }}>/get-started</Link> for client setup.
                </p>
              ) : (
                <div style={{ display: "flex", flexDirection: "column", gap: "8px" }}>
                  {agentsList.map((ag) => (
                    <div
                      key={ag.id}
                      style={{
                        display: "flex",
                        justifyContent: "space-between",
                        alignItems: "center",
                        gap: "12px",
                        padding: "10px 12px",
                        border: "var(--fr-border-thin)",
                        backgroundColor: "var(--fr-cream)",
                      }}
                    >
                      <div>
                        <strong>{ag.client_name}</strong>{" "}
                        <Badge variant={ag.revoked ? "outline" : "pink"}>{ag.revoked ? "revoked" : ag.token_type}</Badge>
                        <div style={{ fontSize: "0.8rem", color: "var(--fr-ink-muted)" }}>
                          Scope: <code>{ag.scope}</code> • Created {ag.created_at}
                        </div>
                      </div>
                      {!ag.revoked && (
                        <Button
                          variant="ghost"
                          size="sm"
                          onClick={async () => {
                            await api.revokeAgent(ag.id);
                            toast.success(`Revoked ${ag.client_name}`);
                            void refreshAgents();
                          }}
                        >
                          <Trash2 size={14} /> Revoke
                        </Button>
                      )}
                    </div>
                  ))}
                </div>
              )}
            </div>
          </Card>

          <Card>
            <div style={{ display: "flex", alignItems: "center", gap: "8px", fontWeight: 700, marginBottom: "10px" }}>
              <CheckCircle2 size={18} />
              <span>Recent Agent Tool Activity ({agentLogs.length})</span>
            </div>
            {agentLogs.length === 0 ? (
              <p style={{ fontSize: "0.9rem", color: "var(--fr-ink-muted)" }}>
                Tool calls from connected agents will appear here with timestamp, scope, and job ID.
              </p>
            ) : (
              <div style={{ overflowX: "auto" }}>
                <table style={{ width: "100%", borderCollapse: "collapse", textAlign: "left", fontSize: "0.875rem" }}>
                  <thead>
                    <tr style={{ borderBottom: "var(--fr-border-thin)" }}>
                      <th style={{ padding: "8px" }}>Agent</th>
                      <th style={{ padding: "8px" }}>Tool</th>
                      <th style={{ padding: "8px" }}>Job</th>
                      <th style={{ padding: "8px" }}>Status</th>
                      <th style={{ padding: "8px" }}>Time</th>
                    </tr>
                  </thead>
                  <tbody>
                    {agentLogs.slice(0, 20).map((log) => (
                      <tr key={log.id} style={{ borderBottom: "1px solid var(--fr-black)" }}>
                        <td style={{ padding: "8px", fontWeight: 600 }}>{log.agent_name || "local"}</td>
                        <td style={{ padding: "8px", fontFamily: "var(--fr-font-mono)" }}>{log.tool_name}</td>
                        <td style={{ padding: "8px", fontFamily: "var(--fr-font-mono)" }}>{log.job_id || "-"}</td>
                        <td style={{ padding: "8px" }}>
                          <Badge variant={log.status === "ok" ? "pink" : "black"}>{log.status}</Badge>
                        </td>
                        <td style={{ padding: "8px" }}>{log.created_at}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
          </Card>
        </div>
      )}

      {/* Tab 4: Brand Kit */}
      {tab === "brand-kit" && (
        <Card style={{ maxWidth: "680px" }}>
          <h2 style={{ fontSize: "1.35rem", marginBottom: "16px" }}>Brand Kit &amp; Templates</h2>
          <form onSubmit={saveBrandKit} style={{ display: "flex", flexDirection: "column", gap: "16px" }}>
            <Select
              label="Default caption font"
              value={brandFont}
              onChange={(e) => setBrandFont(e.target.value)}
              options={[
                { value: "THEBOLDFONT", label: "The Bold Font" },
                { value: "TikTokSans-Bold", label: "TikTok Sans Bold" },
                { value: "TikTokSans-Regular", label: "TikTok Sans Regular" },
              ]}
            />
            <Select
              label="Saved caption preset"
              value={brandCaption}
              onChange={(e) => setBrandCaption(e.target.value)}
              options={[
                { value: "default", label: "Classic Pop" },
                { value: "bold", label: "Hormozi" },
                { value: "tiktok", label: "TikTok" },
                { value: "podcast", label: "Podcast" },
                { value: "minimal", label: "Minimal" },
              ]}
            />
            <Select
              label="Default watermark corner"
              value={brandWatermarkPos}
              onChange={(e) => setBrandWatermarkPos(e.target.value)}
              options={[
                { value: "top_right", label: "Top right" },
                { value: "top_left", label: "Top left" },
                { value: "bottom_right", label: "Bottom right" },
                { value: "bottom_left", label: "Bottom left" },
              ]}
            />
            <div>
              <Button type="submit" variant="primary" size="lg">Save Brand Kit</Button>
            </div>
          </form>
        </Card>
      )}
    </main>
  );
}
