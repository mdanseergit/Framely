import { Link } from "react-router-dom";
import { AlertTriangle, ArrowRight } from "lucide-react";
import { Badge, Button, Card } from "@/ui";

const LAB_TOOLS = [
  {
    title: "Nova Studio (AI Video & B-Roll)",
    desc: "Generate faceless Stock B-Roll, WaveSpeed Seedance AI B-Roll, or AI Shorts ads from a script.",
    to: "/studio",
    tag: "Prototype",
  },
  {
    title: "Nova Edit (Agentic Editor)",
    desc: "Upload raw footage and a brief; Director plans cuts for approval before rendering.",
    to: "/novaedit",
    tag: "Prototype",
  },
  {
    title: "YouTube Packaging Studio",
    desc: "Generate AI thumbnails, viral titles, and chaptered SEO descriptions.",
    to: "/youtube",
    tag: "Prototype",
  },
  {
    title: "Legacy Repurpose Campaign",
    desc: "Full campaign copy + PDF export across social channels.",
    to: "/repurpose",
    tag: "Beta",
  },
];

export default function Labs() {
  return (
    <main className="fr-container" style={{ paddingTop: "40px", paddingBottom: "80px" }}>
      <header style={{ marginBottom: "32px" }}>
        <Badge variant="black">Labs</Badge>
        <h1 style={{ fontSize: "clamp(2rem, 4vw, 3rem)", marginTop: "12px", marginBottom: "12px" }}>
          Experimental Tools
        </h1>
        <div
          style={{
            padding: "14px 16px",
            border: "var(--fr-border-thin)",
            backgroundColor: "var(--fr-cream-2)",
            display: "flex",
            gap: "10px",
            alignItems: "center",
            maxWidth: "740px",
          }}
        >
          <AlertTriangle size={18} style={{ flexShrink: 0 }} />
          <span>
            Prototype modes from NovaClip live here so the core clipping flow stays fast and reliable.
          </span>
        </div>
      </header>

      <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(280px, 1fr))", gap: "24px" }}>
        {LAB_TOOLS.map((item) => (
          <Card key={item.to} variant="interactive" style={{ display: "flex", flexDirection: "column", justifyContent: "space-between", gap: "16px" }}>
            <div>
              <Badge variant="neutral">{item.tag}</Badge>
              <h2 style={{ fontSize: "1.25rem", marginTop: "12px", marginBottom: "8px" }}>{item.title}</h2>
              <p style={{ color: "var(--fr-ink-muted)" }}>{item.desc}</p>
            </div>
            <Link to={item.to}>
              <Button variant="secondary" fullWidth>
                <span>Open</span>
                <ArrowRight size={16} />
              </Button>
            </Link>
          </Card>
        ))}
      </div>
    </main>
  );
}
