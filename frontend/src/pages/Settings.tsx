import { useEffect, useState } from "react";
import { Link, useSearchParams } from "react-router-dom";
import { AlertTriangle, ArrowRight, CheckCircle2, RefreshCw, Shield, Trash2 } from "lucide-react";
import { toast } from "sonner";
import { api, type DoctorReport, type LinkAccessSettings } from "@/lib/api";
import { Badge, Button, Card, Input, Select, Tabs } from "@/ui";

type SettingsTab = "providers" | "link-access" | "agents" | "brand-kit";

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

  useEffect(() => {
    if (tab === "link-access") {
      refreshDiagnostics();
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
        <Card style={{ maxWidth: "780px" }}>
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: "16px", flexWrap: "wrap", marginBottom: "20px" }}>
            <div>
              <h2 style={{ fontSize: "1.35rem" }}>Connected Agents</h2>
              <p style={{ color: "var(--fr-ink-muted)", marginTop: "4px" }}>
                Manage OAuth sessions, headless API keys, and recent agent tool calls.
              </p>
            </div>
            <Link to="/get-started">
              <Button variant="primary">
                <span>Open Get Started setup</span>
                <ArrowRight size={16} />
              </Button>
            </Link>
          </div>

          <div style={{ padding: "16px", border: "var(--fr-border-thin)", backgroundColor: "var(--fr-cream-2)", marginBottom: "16px" }}>
            <div style={{ display: "flex", alignItems: "center", gap: "8px", fontWeight: 700, marginBottom: "6px" }}>
              <Shield size={18} />
              <span>MCP Endpoint &amp; OAuth Status</span>
            </div>
            <p style={{ fontSize: "0.9rem", color: "var(--fr-ink-muted)" }}>
              No active remote agent sessions yet. Visit <Link to="/get-started" style={{ textDecoration: "underline", fontWeight: 700 }}>/get-started</Link> to connect Claude Code, Codex, Cursor, OpenCode, or Gemini CLI.
            </p>
          </div>

          <div style={{ padding: "16px", border: "var(--fr-border-thin)", backgroundColor: "var(--fr-cream)" }}>
            <div style={{ display: "flex", alignItems: "center", gap: "8px", fontWeight: 700, marginBottom: "6px" }}>
              <CheckCircle2 size={18} />
              <span>Agent Tool Activity Log</span>
            </div>
            <p style={{ fontSize: "0.9rem", color: "var(--fr-ink-muted)" }}>
              Tool calls from connected agents appear here with timestamp, scope, and job ID.
            </p>
          </div>
        </Card>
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
