import { useState } from "react";
import { Link } from "react-router-dom";
import { ChevronDown, ChevronRight } from "lucide-react";
import { Badge, Button, Card } from "../ui";

const FAQS = [
  {
    q: "Does Framely require paid AI API keys?",
    a: "No. Framely supports zero-key local operation using FFmpeg, faster-whisper/whisper.cpp, Edge-TTS, and local Ollama (or free OpenRouter tiers). Paid providers like Gemini or Deepgram remain optional enhancements in Settings -> Providers.",
  },
  {
    q: "How big can uploaded video files be?",
    a: "Uploads up to 5 GB are supported using chunked resumable uploads (`/api/v1/uploads`), a fast 360p proxy for analysis, overlapping 600-second STT chunks, and streaming HTTP Range playback + chunked ZIP export.",
  },
  {
    q: "Why do I see an Unverified badge next to AI clients on /get-started?",
    a: "We follow a strict verification policy: every client's official config path and JSON/TOML schema was checked against documentation on 2026-12-02 and unit-tested against synthetic HOME folders, while clients not yet tested live inside their desktop app are labeled Unverified.",
  },
  {
    q: "Are cookies or API keys stored safely?",
    a: "Yes. Uploaded cookies and secrets are encrypted at rest with authenticated SHA-256 CTR + HMAC-SHA256 in SQLite and never written into logs.",
  },
  {
    q: "Can I undo `framely-agents setup` cleanly?",
    a: "Yes. `framely-agents` saves timestamped backups before modifying any existing config file, and `npx framely-agents remove` deletes only Framely entries & SKILL.md without touching your other MCP servers.",
  },
];

export default function Faq() {
  const [openIdx, setOpenIdx] = useState<number | null>(0);

  return (
    <main className="fr-container" style={{ paddingTop: "32px", paddingBottom: "72px", maxWidth: "860px" }}>
      <Badge variant="pink">FAQ</Badge>
      <h1 style={{ fontSize: "clamp(1.8rem, 4vw, 2.75rem)", marginTop: "8px", marginBottom: "8px" }}>
        Frequently Asked Questions
      </h1>
      <p style={{ color: "var(--fr-ink-muted)", marginBottom: "28px" }}>
        Everything about video links, local models, large files, and AI agent connections.
      </p>

      <div style={{ display: "flex", flexDirection: "column", gap: "12px", marginBottom: "32px" }}>
        {FAQS.map((item, idx) => {
          const open = openIdx === idx;
          return (
            <Card key={item.q} padding="md">
              <button
                type="button"
                aria-expanded={open}
                onClick={() => setOpenIdx(open ? null : idx)}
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
                  fontSize: "1.05rem",
                  cursor: "pointer",
                  color: "var(--fr-black)",
                  gap: "12px",
                }}
              >
                <span>{item.q}</span>
                {open ? <ChevronDown size={18} /> : <ChevronRight size={18} />}
              </button>
              {open && (
                <p style={{ marginTop: "12px", fontSize: "0.95rem", color: "var(--fr-ink-muted)", lineHeight: 1.6 }}>
                  {item.a}
                </p>
              )}
            </Card>
          );
        })}
      </div>

      <div style={{ display: "flex", flexWrap: "wrap", gap: "12px" }}>
        <Link to="/get-started"><Button variant="primary">Get Started with Agents</Button></Link>
        <Link to="/"><Button variant="secondary">Back to Home</Button></Link>
      </div>
    </main>
  );
}
