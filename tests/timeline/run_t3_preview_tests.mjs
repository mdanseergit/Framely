import assert from "node:assert/strict";
import {
  computeFitDrawRect,
  detectBrowserSupport,
  findSegmentAtTime,
} from "../../frontend/src/timeline/preview/PreviewCompositor.ts";
import { buildAssFromTimeline, formatAssTime, hexToAssColor } from "../../frontend/src/timeline/preview/assBuilder.ts";

// 1. Segment lookup boundary precision tests
{
  const segs = [
    { id: "v0", timelineStartSec: 0, timelineEndSec: 5, src: "/a.mp4", sourceInSec: 2, speed: 1, volume: 1, fit: "fill" },
    { id: "v1", timelineStartSec: 5, timelineEndSec: 12, src: "/b.mp4", sourceInSec: 0, speed: 1.25, volume: 0.9, fit: "fit" },
  ];
  assert.equal(findSegmentAtTime(segs, 0).segment.id, "v0");
  assert.equal(findSegmentAtTime(segs, 4.999).segment.id, "v0");
  assert.equal(findSegmentAtTime(segs, 5.0).segment.id, "v1");
  assert.equal(findSegmentAtTime(segs, 99).segment.id, "v1");
  assert.equal(findSegmentAtTime([], 1.0).index, -1);
}

// 2. Aspect-ratio Fill / Fit crop math
{
  const rFill = computeFitDrawRect(1920, 1080, 540, 960, "fill");
  assert.equal(Math.round(rFill.sw), 608);
  assert.equal(rFill.sh, 1080);
  assert.equal(rFill.dx, 0);
  assert.equal(rFill.dw, 540);

  const rFit = computeFitDrawRect(1920, 1080, 540, 960, "fit");
  assert.equal(rFit.sw, 1920);
  assert.equal(Math.round(rFit.dh), 304);
  assert.ok(rFit.dy > 300);
}

// 3. ASS builder & injection escaping parity check
{
  assert.equal(formatAssTime(65.43), "0:01:05.43");
  assert.equal(hexToAssColor("#EB64B6"), "&H00B664EB&");
  const ass = buildAssFromTimeline({
    schema_version: 1,
    id: "tl-1",
    clip_id: "clip-1",
    fps: 30,
    duration_us: 4_000_000,
    canvas: { w: 1080, h: 1920, ratio: "9:16" },
    tracks: [
      {
        id: "c1",
        type: "caption",
        order: 1,
        name: "Captions",
        muted: false,
        locked: false,
        hidden: false,
        magnetic: false,
        items: [],
        captions: [
          {
            id: "cap-0",
            start_us: 200_000,
            end_us: 2_000_000,
            words: [
              { text: "Hello", start_us: 200_000, end_us: 900_000 },
              { text: "{\\fad(0,0)}World", start_us: 900_000, end_us: 2_000_000 },
            ],
            speaker: "S0",
            style_override: null,
            flags: { ai_generated: true, user_modified: false },
          },
        ],
      },
    ],
    assets: [],
    markers: [],
    caption_style_default: {
      template_id: "default",
      font_family: "THEBOLDFONT",
      font_size: 46,
      primary_color: "#FFFFFF",
      highlight_color: "#EB64B6",
      outline_color: "#0B0D0B",
      position: "bottom",
      animation: "karaoke_pop",
      max_words_per_line: 4,
      speaker_colors: {},
    },
    revision: 1,
  });
  assert.ok(ass.includes("PlayResX: 540"));
  assert.ok(!ass.includes("{\\fad(0,0)}"));
  assert.ok(ass.includes("HELLO"));
}

// 4. Browser capability & single-video fallback flag detection
{
  const forced = detectBrowserSupport(true);
  assert.equal(forced.fallbackMode, true);
  assert.ok(forced.fallbackReason.includes("Single-video compatibility mode"));

  const nodeEnv = detectBrowserSupport(false);
  assert.equal(nodeEnv.hasRvfc, false);
  assert.equal(nodeEnv.fallbackMode, true);
}

console.log("T3 SLICE 1 PREVIEW COMPOSITOR UNIT TESTS PASSED!");
