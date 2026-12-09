import { escapeAssText } from "../ops.ts";
import type { CaptionSegment, CaptionStyle, Timeline } from "../types.ts";

export function formatAssTime(sec: number): string {
  const s = Math.max(0, sec);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const rem = s % 60;
  const remStr = rem.toFixed(2).padStart(5, "0");
  return `${h}:${String(m).padStart(2, "0")}:${remStr}`;
}

export function hexToAssColor(hex: string | undefined, fallback = "&H00FFFFFF&"): string {
  if (!hex) return fallback;
  const clean = hex.trim().replace(/^#/, "");
  if (!/^[0-9a-fA-F]{6}$/.test(clean)) return fallback;
  const r = clean.slice(0, 2);
  const g = clean.slice(2, 4);
  const b = clean.slice(4, 6);
  return `&H00${b}${g}${r}&`;
}

/**
 * Compile a Timeline's caption track into an ASS subtitle document compatible with BOTH
 * JASSUB (in-browser WASM libass preview) and backend FFmpeg libass export.
 */
export function buildAssFromTimeline(doc: Timeline, previewW = 540, previewH = 960): string {
  const scaleRatio = previewW / Math.max(360, doc.canvas.w || 1080);
  const cs: CaptionStyle = doc.caption_style_default;
  const fontSize = Math.max(18, Math.round((cs.font_size || 46) * scaleRatio));
  const primary = hexToAssColor(cs.primary_color, "&H00FFFFFF&");
  const highlight = hexToAssColor(cs.highlight_color, "&H00B664EB&");
  const outline = hexToAssColor(cs.outline_color, "&H000B0D0B&");

  const capTrack = doc.tracks.find((t) => t.type === "caption" && !t.hidden);
  const segments: CaptionSegment[] = capTrack ? [...capTrack.captions].sort((a, b) => a.start_us - b.start_us) : [];

  const yPos =
    cs.position === "top"
      ? Math.round(previewH * 0.16)
      : cs.position === "center"
        ? Math.round(previewH * 0.5)
        : Math.round(previewH * 0.78);

  const lines: string[] = [
    "[Script Info]",
    "ScriptType: v4.00+",
    `PlayResX: ${previewW}`,
    `PlayResY: ${previewH}`,
    "WrapStyle: 2",
    "ScaledBorderAndShadow: yes",
    "",
    "[V4+ Styles]",
    "Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding",
    `Style: Default,${escapeAssText(cs.font_family || "Arial")},${fontSize},${primary},&H00000000,${outline},&H800B0D0B,1,0,0,0,100,100,0,0,1,3,0,5,32,32,32,1`,
    "",
    "[Events]",
    "Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text",
  ];

  for (const seg of segments) {
    if (!seg.words || seg.words.length === 0) continue;
    const segColor =
      seg.speaker && cs.speaker_colors?.[seg.speaker]
        ? hexToAssColor(cs.speaker_colors[seg.speaker], primary)
        : primary;

    if (cs.animation && cs.animation !== "static" && cs.animation !== "slide_fade") {
      for (let i = 0; i < seg.words.length; i++) {
        const tw = seg.words[i];
        const ws = Math.max(0, tw.start_us / 1_000_000);
        const we = Math.max(ws + 0.12, tw.end_us / 1_000_000);
        const parts: string[] = [];
        for (let j = 0; j < seg.words.length; j++) {
          if (cs.animation === "typewriter" && j > i) continue;
          const wText = escapeAssText(seg.words[j].text.toUpperCase());
          if (i === j) {
            parts.push(`{\\c${highlight}\\fscx112\\fscy112}${wText}{\\r}`);
          } else {
            parts.push(`{\\c${segColor}}${wText}`);
          }
        }
        lines.push(
          `Dialogue: 0,${formatAssTime(ws)},${formatAssTime(we)},Default,,0,0,0,,{\\pos(${Math.round(previewW / 2)},${yPos})}${parts.join(" ")}`
        );
      }
    } else {
      const ls = Math.max(0, seg.start_us / 1_000_000);
      const le = Math.max(ls + 0.15, seg.end_us / 1_000_000);
      const text = seg.words.map((w) => escapeAssText(w.text)).join(" ");
      lines.push(
        `Dialogue: 0,${formatAssTime(ls)},${formatAssTime(le)},Default,,0,0,0,,{\\pos(${Math.round(previewW / 2)},${yPos})\\c${segColor}}${text}`
      );
    }
  }

  return `${lines.join("\n")}\n`;
}
