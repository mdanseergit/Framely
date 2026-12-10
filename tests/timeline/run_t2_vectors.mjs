import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import {
  applyBatch,
  cloneDoc,
  escapeAssText,
  redistributeCaptionWords,
} from "../../frontend/src/timeline/ops.ts";

const ROOT = path.resolve(import.meta.dirname, "..", "..");
const VEC_DIR = path.join(ROOT, "tests", "timeline-vectors");

function contentWithoutRevision(doc) {
  const c = cloneDoc(doc);
  c.revision = 0;
  return c;
}

function runSharedVectors() {
  const files = fs.readdirSync(VEC_DIR).filter((f) => f.endsWith(".json"));
  let ran = 0;
  for (const file of files) {
    const raw = JSON.parse(fs.readFileSync(path.join(VEC_DIR, file), "utf8"));
    for (const c of raw.cases || []) {
      ran++;
      const doc = cloneDoc(c.initial);
      if (c.expect_error) {
        assert.throws(() => applyBatch(doc, c.initial.revision, c.ops), `Vector '${c.name}' should fail`);
        assert.deepEqual(doc, c.initial, `Rollback failed on '${c.name}'`);
      } else {
        const batch = applyBatch(doc, c.initial.revision, c.ops);
        if (c.expected) {
          assert.deepEqual(
            contentWithoutRevision(doc),
            contentWithoutRevision(c.expected),
            `TS output mismatch on vector '${c.name}'`
          );
        }
        applyBatch(doc, doc.revision, batch.inverse_ops);
        assert.deepEqual(
          contentWithoutRevision(doc),
          contentWithoutRevision(c.initial),
          `TS undo did not restore exact initial document on '${c.name}'`
        );
      }
    }
  }
  assert.ok(ran >= 1, "Expected shared golden vector cases");
  return ran;
}

function runProperty120Steps() {
  const initial = {
    schema_version: 1,
    id: "tl-prop-ts",
    clip_id: "clip-prop-ts",
    fps: 30,
    duration_us: 10_000_000,
    canvas: { w: 1080, h: 1920, ratio: "9:16" },
    tracks: [
      {
        id: "v1",
        type: "video",
        order: 0,
        name: "Video",
        muted: false,
        locked: false,
        hidden: false,
        magnetic: true,
        items: [
          {
            id: "item-0",
            track_id: "v1",
            start_us: 0,
            duration_us: 10_000_000,
            asset_id: "asset-1",
            source_in_us: 0,
            source_out_us: 10_000_000,
            speed: 1.0,
            volume: 1.0,
            fade_in_us: 0,
            fade_out_us: 0,
            opacity: 1.0,
            transform: {
              x: 0,
              y: 0,
              scale: 1,
              rotation: 0,
              crop: { left: 0, top: 0, right: 0, bottom: 0 },
              mask: null,
              fit: "fill",
            },
            keyframes: [],
            transition_in: null,
            linked_group: "g1",
            flags: { ai_generated: true, user_modified: false },
            text: null,
            style: null,
          },
        ],
        captions: [],
      },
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
            start_us: 0,
            end_us: 2_000_000,
            words: redistributeCaptionWords(0, 2_000_000, "Hello framely timeline world"),
            speaker: "S1",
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
  };

  const doc = cloneDoc(initial);
  const history = [];
  let seed = 0x5eedcafebaben;
  const nextBig = () => {
    seed = (seed * 6364136223846793005n + 1442695040888963407n) & ((1n << 64n) - 1n);
    return Number((seed >> 16n) & 0xffffffffn);
  };

  for (let step = 0; step < 120; step++) {
    const pick = nextBig() % 7;
    let op;
    if (pick === 0) {
      op = {
        op: "add_marker",
        marker: { id: `m-${step}`, time_us: nextBig() % 9_000_000, label: `Beat ${step}`, color: null },
      };
    } else if (pick === 1) {
      const items = doc.tracks[0].items;
      const chosen = items[nextBig() % items.length];
      op = {
        op: "set_volume",
        item_id: chosen.id,
        volume: 0.25 + (nextBig() % 10) * 0.1,
        fade_in_us: nextBig() % 500_000,
        fade_out_us: nextBig() % 500_000,
      };
    } else if (pick === 2) {
      op = {
        op: "duplicate_item",
        item_id: doc.tracks[0].items[0].id,
        new_item_id: `dup-${step}`,
        offset_us: 100_000,
      };
    } else if (pick === 3) {
      op = {
        op: "edit_caption_text",
        track_id: "c1",
        segment_id: "cap-0",
        new_text: `Edited line ${step} words here`,
      };
    } else if (pick === 4) {
      op = {
        op: "retime_caption",
        track_id: "c1",
        segment_id: "cap-0",
        new_start_us: 100_000 + (nextBig() % 400_000),
        new_end_us: 1_500_000 + (nextBig() % 500_000),
      };
    } else if (pick === 5) {
      op = {
        op: "toggle_track",
        track_id: "c1",
        muted: step % 2 === 0,
        hidden: step % 3 === 0,
      };
    } else {
      const st = structuredClone(doc.caption_style_default);
      st.font_size = 36 + (step % 20);
      op = { op: "set_caption_style", scope: "all", style: st };
    }
    const batch = applyBatch(doc, doc.revision, [op]);
    history.push(batch.inverse_ops);
  }

  assert.equal(doc.revision, 121);
  while (history.length > 0) {
    applyBatch(doc, doc.revision, history.pop());
  }
  assert.deepEqual(
    contentWithoutRevision(doc),
    contentWithoutRevision(initial),
    "120-step property undo-all failed in TS"
  );
  return 120;
}

function runAssFuzz() {
  const alphabet = ["a", " ", "{", "}", "\\", "\n", "\r", "\0", "i", "1", '"', "'"];
  let seed = 0x123456789abcdef0n;
  for (let i = 0; i < 500; i++) {
    let raw = "";
    for (let j = 0; j < 32; j++) {
      seed = (seed * 2862933555777941757n + 3037000493n) & ((1n << 64n) - 1n);
      raw += alphabet[Number((seed >> 24n) & 0xffffffffn) % alphabet.length];
    }
    if (i === 0) raw = "{\\i1\\pos(0,0)}Injected\\N\0{}";
    const esc = escapeAssText(raw);
    assert.ok(!esc.includes("{"), `Unescaped '{' in ${esc}`);
    assert.ok(!esc.includes("}"), `Unescaped '}' in ${esc}`);
    assert.ok(!esc.includes("\0"), `Null byte in ${esc}`);
    assert.ok(!esc.includes("\r") && !esc.includes("\n"), `Newline in ${esc}`);
    const noNl = esc.replaceAll("\\N", "");
    assert.ok(!noNl.includes("\\"), `Unescaped backslash in ${esc}`);
  }
  return 500;
}

const vecCount = runSharedVectors();
const propSteps = runProperty120Steps();
const fuzzRuns = runAssFuzz();
console.log(
  `TS T2 VECTOR & PROPERTY TESTS PASSED: vectors=${vecCount}, property_undo_all=${propSteps} steps, ass_escape_fuzz=${fuzzRuns} cases`
);
