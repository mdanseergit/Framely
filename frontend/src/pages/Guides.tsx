import { Link } from "react-router-dom";
import { Badge, Button, Card } from "../ui";

const GUIDES = [
  {
    badge: "Core Flow",
    title: "First clip in under 3 clicks",
    steps: [
      "Paste any public video link (YouTube, Twitch, TikTok, Vimeo, Loom, direct MP4) or click Upload a file.",
      "Review the instant link preview chip (duration + title), keep smart defaults, and press Generate clips.",
      "Watch clips stream into Results as each one finishes, then click Download or Download all (ZIP).",
    ],
  },
  {
    badge: "Zero-Key Local",
    title: "Run 100% offline with Whisper + Ollama",
    steps: [
      "Open Settings -> Providers and leave cloud API keys empty (or point Ollama Base URL to http://localhost:11434).",
      "Framely uses local faster-whisper / whisper.cpp for word-level captions and Ollama for viral moment scoring.",
      "Verify readiness anytime via `npx framely-agents doctor`.",
    ],
  },
  {
    badge: "Link Access",
    title: "Fix flagged or bot-checked YouTube links",
    steps: [
      "Open Settings -> Link access -> Cookies file and export Netscape `cookies.txt` from a secondary browser profile.",
      "Or enable the optional `bgutil-provider` Docker profile for automatic PO-token generation.",
      "YouTube player clients fall back through `backend/config/youtube_clients.json` automatically.",
    ],
  },
  {
    badge: "Editor & Branding",
    title: "Customize layout, hooks, and Brand Kit",
    steps: [
      "Click any clip card in Results to open the 3-zone Clip Editor (preview, timeline trim, and tool panels).",
      "Switch reframing between Full, Fit, Split, Trio, Grid, or PiP in one click.",
      "Save fonts, brand colors, watermark, and outro CTA once under Settings -> Brand Kit.",
    ],
  },
];

export default function Guides() {
  return (
    <main className="fr-container" style={{ paddingTop: "32px", paddingBottom: "72px" }}>
      <div style={{ display: "flex", flexWrap: "wrap", justifyContent: "space-between", alignItems: "flex-end", gap: "16px", marginBottom: "32px" }}>
        <div>
          <Badge variant="pink">Guides</Badge>
          <h1 style={{ fontSize: "clamp(1.8rem, 4vw, 2.75rem)", marginTop: "8px" }}>
            Framely Cookbooks & Workflows
          </h1>
          <p style={{ color: "var(--fr-ink-muted)", maxWidth: "65ch", marginTop: "8px" }}>
            Short, practical recipes for creators and developers running Framely locally.
          </p>
        </div>
        <div style={{ display: "flex", gap: "10px" }}>
          <Link to="/get-started"><Button variant="primary">Agent setup</Button></Link>
          <Link to="/faq"><Button variant="secondary">Read FAQ</Button></Link>
        </div>
      </div>

      <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(290px, 1fr))", gap: "24px" }}>
        {GUIDES.map((g) => (
          <Card key={g.title} padding="md">
            <Badge variant="black">{g.badge}</Badge>
            <h2 style={{ fontSize: "1.25rem", marginTop: "12px", marginBottom: "14px" }}>{g.title}</h2>
            <ol style={{ paddingLeft: "20px", display: "flex", flexDirection: "column", gap: "10px", fontSize: "0.95rem", lineHeight: 1.5 }}>
              {g.steps.map((st) => (
                <li key={st}>{st}</li>
              ))}
            </ol>
          </Card>
        ))}
      </div>
    </main>
  );
}
