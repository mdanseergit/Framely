import { useState } from "react";
import { useNavigate, useParams, useSearchParams } from "react-router-dom";
import { toast } from "sonner";
import { api } from "@/lib/api";
import { Badge, Button, Card, Input, Select } from "@/ui";

const TOOL_META: Record<string, { title: string; subtitle: string; cta: string; badge: string }> = {
  "find-moments": {
    title: "Find Moments",
    subtitle: "Search any long video with plain English and jump straight to the matching clips.",
    cta: "Find moments",
    badge: "Search",
  },
  "game-clips": {
    title: "Game Clips",
    subtitle: "Spot audio spikes, hype reactions, and highlight plays in gaming VODs.",
    cta: "Generate game clips",
    badge: "Gaming",
  },
  reframe: {
    title: "AI Reframe",
    subtitle: "Track active speakers and reframe 16:9 footage into 9:16, 1:1, or 4:5.",
    cta: "Reframe video",
    badge: "Reframe",
  },
  captions: {
    title: "Captions & Translate",
    subtitle: "Burn animated word-level captions and translate into 100+ languages.",
    cta: "Generate captions",
    badge: "Captions",
  },
  enhance: {
    title: "Speech & Video Enhance",
    subtitle: "Clean background noise, normalize loudness, and sharpen compression artifacts.",
    cta: "Enhance video",
    badge: "Enhance",
  },
  repurpose: {
    title: "Repurpose",
    subtitle: "Turn one source video into platform-sized cuts for TikTok, Reels, Shorts, and X.",
    cta: "Repurpose video",
    badge: "Repurpose",
  },
};

export default function Tools() {
  const { tool = "find-moments" } = useParams<{ tool: string }>();
  const [searchParams] = useSearchParams();
  const navigate = useNavigate();

  const meta = TOOL_META[tool] || TOOL_META["find-moments"];
  const [url, setUrl] = useState(() => searchParams.get("url") || "");
  const [queryOrNote, setQueryOrNote] = useState("");
  const [aspectRatio, setAspectRatio] = useState("9:16");
  const [language, setLanguage] = useState("");
  const [submitting, setSubmitting] = useState(false);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!url.trim()) {
      toast.error("Paste a video link first.");
      return;
    }
    setSubmitting(true);
    try {
      const task = await api.createTask({
        url: url.trim(),
        aspect_ratio: aspectRatio,
        num_clips: tool === "game-clips" ? 10 : 6,
        auto_vertical_reframe: tool === "reframe" || aspectRatio === "9:16",
        reframe_preset: tool === "game-clips" ? "sports" : "talking_head",
        translate_language: language,
        caption_template: tool === "game-clips" ? "vibrant" : "default",
        filtered_words: queryOrNote
          ? queryOrNote.split(",").map((s) => s.trim()).filter(Boolean)
          : [],
      });
      navigate(`/task/${task.task_id}`);
    } catch (err) {
      toast.error(err instanceof Error ? err.message : "Could not start tool job");
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <main className="fr-container" style={{ paddingTop: "48px", paddingBottom: "80px" }}>
      <section style={{ maxWidth: "760px", margin: "0 auto" }}>
        <Badge variant="pink">{meta.badge}</Badge>
        <h1 style={{ fontSize: "clamp(2rem, 4.5vw, 3.25rem)", marginTop: "12px", marginBottom: "12px" }}>
          {meta.title}
        </h1>
        <p style={{ fontSize: "1.0625rem", color: "var(--fr-ink-muted)", marginBottom: "32px" }}>
          {meta.subtitle}
        </p>

        <Card>
          <form onSubmit={handleSubmit} style={{ display: "flex", flexDirection: "column", gap: "16px" }}>
            <Input
              label="Video link"
              inputSize="lg"
              placeholder="Paste a video link..."
              value={url}
              onChange={(e) => setUrl(e.target.value)}
            />

            {(tool === "find-moments" || tool === "game-clips") && (
              <Input
                label={tool === "find-moments" ? "What moments should Framely look for?" : "Highlight keywords (optional)"}
                placeholder={tool === "find-moments" ? "e.g. pricing discussion, funniest reactions" : "e.g. clutch, ace, boss fight"}
                value={queryOrNote}
                onChange={(e) => setQueryOrNote(e.target.value)}
              />
            )}

            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "16px" }}>
              <Select
                label="Output ratio"
                value={aspectRatio}
                onChange={(e) => setAspectRatio(e.target.value)}
                options={[
                  { value: "9:16", label: "9:16 Vertical" },
                  { value: "1:1", label: "1:1 Square" },
                  { value: "4:5", label: "4:5 Portrait" },
                  { value: "16:9", label: "16:9 Original/Wide" },
                ]}
              />
              <Select
                label="Caption language"
                value={language}
                onChange={(e) => setLanguage(e.target.value)}
                options={[
                  { value: "", label: "Original (Auto)" },
                  { value: "en", label: "English" },
                  { value: "es", label: "Spanish" },
                  { value: "fr", label: "French" },
                  { value: "ja", label: "Japanese" },
                ]}
              />
            </div>

            <Button type="submit" variant="primary" size="lg" disabled={submitting}>
              {submitting ? "Starting..." : meta.cta}
            </Button>
          </form>
        </Card>
      </section>
    </main>
  );
}
