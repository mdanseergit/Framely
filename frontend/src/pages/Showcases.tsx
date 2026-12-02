import { Link } from "react-router-dom";
import { ArrowRight } from "lucide-react";
import { Badge, Button, Card, CopyPrompt } from "../ui";

const SHOWCASES = [
  {
    tag: "Podcast -> Shorts",
    title: "Turn a 2-hour founder podcast into 8 vertical clips with speaker switching",
    tools: "framely_create_clips -> framely_edit_clip -> framely_export_clips",
    prompt: "Download https://youtu.be/... and generate 8 vertical 9:16 clips with active-speaker layout, Hook subtitles, and return the top 3 sorted by Viral Score.",
  },
  {
    tag: "Gaming",
    title: "Extract multi-kill & clutch highlights cleanly with bold gaming captions",
    tools: "framely_game_clips -> framely_list_clips",
    prompt: "Run framely_game_clips on my 45-minute Twitch VOD, focus on high-energy reactions, and return a ZIP bundle of the top 6 highlights.",
  },
  {
    tag: "Research",
    title: "Search a 3-hour conference keynote for pricing & benchmark timestamps",
    tools: "framely_find_moments -> framely_chat_with_video -> framely_make_notes",
    prompt: "Find every moment where the speaker compares latency or pricing, then build structured markdown study notes with exact timestamps.",
  },
  {
    tag: "Localization",
    title: "Translate top clips into Spanish & Japanese without re-uploading",
    tools: "framely_translate -> framely_export_clips",
    prompt: "Take my top 3 clips from job <id>, translate captions into Spanish, and output signed MP4 and SRT URLs.",
  },
];

export default function Showcases() {
  return (
    <main className="fr-container" style={{ paddingTop: "32px", paddingBottom: "72px" }}>
      <div style={{ display: "flex", flexWrap: "wrap", justifyContent: "space-between", alignItems: "flex-end", gap: "16px", marginBottom: "32px" }}>
        <div>
          <Badge variant="pink">Showcases</Badge>
          <h1 style={{ fontSize: "clamp(1.8rem, 4vw, 2.75rem)", marginTop: "8px" }}>
            What people build with Framely + Agents
          </h1>
          <p style={{ color: "var(--fr-ink-muted)", maxWidth: "65ch", marginTop: "8px" }}>
            Copy any prompt into Claude Code, Cursor, Codex, or Antigravity after completing setup.
          </p>
        </div>
        <Link to="/get-started">
          <Button variant="primary">Connect an agent <ArrowRight size={16} /></Button>
        </Link>
      </div>

      <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(300px, 1fr))", gap: "24px" }}>
        {SHOWCASES.map((s) => (
          <Card key={s.title} padding="md" style={{ display: "flex", flexDirection: "column", justifyContent: "space-between", gap: "16px" }}>
            <div>
              <Badge variant="black">{s.tag}</Badge>
              <h2 style={{ fontSize: "1.25rem", marginTop: "12px", marginBottom: "8px" }}>{s.title}</h2>
              <p style={{ fontFamily: "var(--fr-font-mono)", fontSize: "0.8rem", color: "var(--fr-ink-muted)" }}>
                {s.tools}
              </p>
            </div>
            <CopyPrompt label="Prompt" text={s.prompt} />
          </Card>
        ))}
      </div>
    </main>
  );
}
