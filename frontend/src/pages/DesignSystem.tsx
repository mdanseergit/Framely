import { useState } from "react";
import { AlertCircle, Download, Sparkles } from "lucide-react";
import { toast } from "sonner";
import {
  Badge,
  Button,
  Card,
  CopyPrompt,
  Drawer,
  EmptyState,
  Input,
  Modal,
  ProgressBar,
  ScoreBadge,
  Select,
  Skeleton,
  Tabs,
  Tooltip,
} from "@/ui";

export default function DesignSystem() {
  const [tab, setTab] = useState("overview");
  const [modalOpen, setModalOpen] = useState(false);
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [ratio, setRatio] = useState("9:16");

  return (
    <main className="fr-container" style={{ paddingTop: "40px", paddingBottom: "80px" }}>
      <header style={{ marginBottom: "40px", borderBottom: "var(--fr-border)", paddingBottom: "24px" }}>
        <span className="fr-eyebrow">Framely UI Kit (Dev Route)</span>
        <h1 style={{ marginTop: "8px", marginBottom: "16px" }}>Cream, Black &amp; Pink Brutalism</h1>
        <p style={{ maxWidth: "680px", color: "var(--fr-ink-muted)", fontSize: "1.0625rem" }}>
          Flat fills, 3px solid black borders, hard offset shadows, Space Grotesk headings, and Inter body text.
          Pink is reserved exclusively for primary actions, selected states, and high Viral Scores (&ge; 80).
        </p>
      </header>

      <div style={{ display: "flex", flexDirection: "column", gap: "32px" }}>
        {/* Palette & Tokens */}
        <Card>
          <span className="fr-eyebrow">Brand &amp; Tokens</span>
          <h2 style={{ marginTop: "8px", marginBottom: "24px" }}>Logo Assets &amp; Swatches</h2>
          <div style={{ display: "flex", flexWrap: "wrap", gap: "24px", alignItems: "center", marginBottom: "24px" }}>
            <img src="/brand/logo-full.png" alt="Framely full logo" style={{ height: "64px", width: "auto" }} />
            <img src="/brand/mark.svg" alt="Framely mark" style={{ height: "48px", width: "48px" }} />
          </div>
          <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(160px, 1fr))", gap: "16px" }}>
            {[
              { label: "Cream (--fr-cream)", bg: "var(--fr-cream)", fg: "var(--fr-black)" },
              { label: "Cream 2 (--fr-cream-2)", bg: "var(--fr-cream-2)", fg: "var(--fr-black)" },
              { label: "Black (--fr-black)", bg: "var(--fr-black)", fg: "var(--fr-cream)" },
              { label: "Pink (--fr-pink)", bg: "var(--fr-pink)", fg: "var(--fr-black)" },
              { label: "Pink Soft (--fr-pink-soft)", bg: "var(--fr-pink-soft)", fg: "var(--fr-black)" },
              { label: "Muted (--fr-ink-muted)", bg: "var(--fr-ink-muted)", fg: "var(--fr-cream)" },
            ].map((s) => (
              <div
                key={s.label}
                style={{
                  backgroundColor: s.bg,
                  color: s.fg,
                  border: "var(--fr-border)",
                  padding: "16px",
                  fontFamily: "var(--fr-font-heading)",
                  fontWeight: 700,
                  fontSize: "0.85rem",
                }}
              >
                {s.label}
              </div>
            ))}
          </div>
        </Card>

        {/* Buttons & Badges */}
        <Card>
          <span className="fr-eyebrow">Actions &amp; Status</span>
          <h2 style={{ marginTop: "8px", marginBottom: "24px" }}>Buttons, Badges &amp; ScoreBadge</h2>
          <div style={{ display: "flex", flexWrap: "wrap", gap: "16px", alignItems: "center", marginBottom: "24px" }}>
            <Button variant="primary" size="lg" onClick={() => toast("Primary action triggered")}>
              <Sparkles size={18} /> Generate clips
            </Button>
            <Button variant="secondary" onClick={() => setModalOpen(true)}>
              Open Modal
            </Button>
            <Button variant="secondary" onClick={() => setDrawerOpen(true)}>
              Open Drawer
            </Button>
            <Button variant="ghost" onClick={() => toast("Ghost button clicked")}>
              Ghost action
            </Button>
            <Tooltip content="Download MP4 clip">
              <Button variant="secondary" size="sm">
                <Download size={16} /> Download
              </Button>
            </Tooltip>
          </div>

          <div style={{ display: "flex", flexWrap: "wrap", gap: "12px", alignItems: "center", marginBottom: "24px" }}>
            <Badge variant="pink">Selected</Badge>
            <Badge variant="neutral">YouTube</Badge>
            <Badge variant="black">Processing</Badge>
            <Badge variant="outline">9:16 Vertical</Badge>
            <ScoreBadge score={92} />
            <ScoreBadge score={68} />
            <ScoreBadge score={41} />
          </div>

          <div className="fr-error-block" style={{ display: "flex", alignItems: "center", gap: "12px" }}>
            <AlertCircle size={20} style={{ flexShrink: 0 }} />
            <div>
              <strong>Error treatment:</strong> Black block, cream text, and a pink left stripe — zero extra status colors.
            </div>
          </div>
        </Card>

        {/* Form Controls & Tabs */}
        <Card>
          <span className="fr-eyebrow">Inputs &amp; Navigation</span>
          <h2 style={{ marginTop: "8px", marginBottom: "24px" }}>Input, Select, Tabs &amp; CopyPrompt</h2>
          <div style={{ display: "flex", flexDirection: "column", gap: "24px" }}>
            <Tabs
              activeId={tab}
              onChange={setTab}
              items={[
                { id: "overview", label: "Clips", count: 8 },
                { id: "transcript", label: "Transcript" },
                { id: "summary", label: "Summary" },
              ]}
            />
            <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(260px, 1fr))", gap: "24px" }}>
              <Input label="Video link" inputSize="lg" placeholder="Paste a video link..." hint="Supports YouTube, TikTok, Twitch, MP4" />
              <Select
                label="Aspect ratio"
                value={ratio}
                onChange={(e) => setRatio(e.target.value)}
                options={[
                  { value: "9:16", label: "9:16 Vertical" },
                  { value: "1:1", label: "1:1 Square" },
                  { value: "4:5", label: "4:5 Portrait" },
                  { value: "16:9", label: "16:9 Landscape" },
                ]}
              />
            </div>
            <CopyPrompt
              label="CopyPrompt Component"
              text="npx framely-agents@latest setup --client cursor"
            />
          </div>
        </Card>

        {/* Progress, Skeleton, EmptyState */}
        <Card>
          <span className="fr-eyebrow">Feedback States</span>
          <h2 style={{ marginTop: "8px", marginBottom: "24px" }}>ProgressBar, Skeleton &amp; EmptyState</h2>
          <div style={{ display: "flex", flexDirection: "column", gap: "24px" }}>
            <ProgressBar percent={67} label="Finding the best moments" />
            <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(220px, 1fr))", gap: "16px" }}>
              <Card variant="alt" padding="sm">
                <Skeleton height="120px" />
                <div style={{ marginTop: "12px", display: "flex", flexDirection: "column", gap: "8px" }}>
                  <Skeleton height="18px" width="75%" />
                  <Skeleton height="14px" width="50%" />
                </div>
              </Card>
              <EmptyState
                title="No clips yet"
                description="Paste a link or upload a video file above to generate ranked short clips."
                action={<Button variant="primary">Paste a link</Button>}
              />
            </div>
          </div>
        </Card>
      </div>

      <Modal open={modalOpen} onClose={() => setModalOpen(false)} title="Brutalist Modal Example">
        <p style={{ marginBottom: "16px" }}>Hard borders, cream surface, Escape key closes.</p>
        <Button variant="primary" onClick={() => setModalOpen(false)}>Confirm</Button>
      </Modal>

      <Drawer open={drawerOpen} onClose={() => setDrawerOpen(false)} title="Brutalist Drawer Example">
        <p style={{ marginBottom: "16px" }}>Side drawer panel for clip settings or mobile sheets.</p>
        <Button variant="secondary" onClick={() => setDrawerOpen(false)}>Close drawer</Button>
      </Drawer>
    </main>
  );
}
