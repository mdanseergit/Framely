import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import readline from "node:readline";
import {
  applyBatch,
  canonicalTimelineJson,
  cloneDoc,
  computeDurationUs,
  extractErrorCode,
  redistributeCaptionWords,
} from "../../../frontend/src/timeline/ops.ts";

const ROOT = path.resolve(import.meta.dirname, "..", "..", "..");
const BIN_NAME = process.platform === "win32" ? "timeline_eval.exe" : "timeline_eval";
const RUST_BIN = path.join(ROOT, "backend", "target", "debug", BIN_NAME);
const OUT_METRICS = path.join(ROOT, "docs", "measurements", "diff_fuzz.json");
const SEEDS_COUNT = Number(process.env.FUZZ_SEEDS || 2000);

function sha256Hex(str) {
  return crypto.createHash("sha256").update(str).digest("hex");
}

function makePrng(seedNum) {
  let s = BigInt(seedNum) ^ 0x9e3779b97f4a7c15n;
  if (s === 0n) s = 1n;
  return {
    next() {
      s = (s * 6364136223846793005n + 1442695040888963407n) & ((1n << 64n) - 1n);
      return Number((s >> 16n) & 0xffffffffn);
    },
    int(min, maxInclusive) {
      return min + (this.next() % (maxInclusive - min + 1));
    },
    pick(arr) {
      return arr[this.next() % arr.length];
    },
  };
}

function makeSeedDoc(seed, rng) {
  const assetDur = rng.int(4_000_000, 180_000_000);
  const initialItemsCount = rng.int(1, 60);
  const videoItems = [];
  const audioItems = [];
  const captions = [];

  for (let i = 0; i < initialItemsCount; i++) {
    const startUs = i * 500_000;
    const durUs = rng.int(200_000, 4_000_000);
    const srcIn = rng.int(0, Math.max(0, assetDur - durUs));
    const trackChoice = i % 3 === 2 ? "a1" : "v1";
    const targetArr = trackChoice === "v1" ? videoItems : audioItems;
    targetArr.push({
      id: `init-${i}`,
      track_id: trackChoice,
      start_us: startUs,
      duration_us: durUs,
      asset_id: "asset-main",
      source_in_us: srcIn,
      source_out_us: srcIn + durUs,
      speed: 1.0,
      volume: 1.0,
      fade_in_us: 0,
      fade_out_us: 0,
      opacity: 1.0,
      transform: {
        x: 0.0,
        y: 0.0,
        scale: 1.0,
        rotation: 0.0,
        crop: { left: 0.0, top: 0.0, right: 0.0, bottom: 0.0 },
        mask: null,
        fit: "fill",
      },
      keyframes: [],
      transition_in: null,
      linked_group: trackChoice === "v1" ? `g-${i}` : null,
      flags: { ai_generated: i % 2 === 0, user_modified: i % 2 === 1 },
      text: null,
      style: null,
    });
  }

  const capCount = rng.int(1, 10);
  for (let c = 0; c < capCount; c++) {
    const cs = c * 1_200_000;
    const ce = cs + rng.int(500_000, 1_100_000);
    captions.push({
      id: `cap-${c}`,
      start_us: cs,
      end_us: ce,
      words: redistributeCaptionWords(cs, ce, `Phrase ${c} seed ${seed} test`),
      speaker: c % 2 === 0 ? "Host" : "Guest",
      style_override: null,
      flags: { ai_generated: true, user_modified: false },
    });
  }

  const doc = {
    schema_version: 1,
    id: `tl-fuzz-${seed}`,
    clip_id: `clip-fuzz-${seed}`,
    fps: 30.0,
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
        items: videoItems,
        captions: [],
      },
      {
        id: "a1",
        type: "audio",
        order: 1,
        name: "Audio",
        muted: false,
        locked: false,
        hidden: false,
        magnetic: false,
        items: audioItems,
        captions: [],
      },
      {
        id: "c1",
        type: "caption",
        order: 2,
        name: "Captions",
        muted: false,
        locked: false,
        hidden: false,
        magnetic: false,
        items: [],
        captions,
      },
    ],
    assets: [
      {
        id: "asset-main",
        kind: "video",
        path_hash: `hash-${seed}`,
        duration_us: assetDur,
        size: 102400,
        proxy: null,
        waveform: null,
        thumbs: null,
        license_note: null,
        uploaded_by_user: true,
      },
    ],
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
  doc.duration_us = computeDurationUs(doc);
  return doc;
}

function generateValidOps(initialDoc, count, rng) {
  const sim = cloneDoc(initialDoc);
  const ops = [];
  let seq = 0;

  for (let i = 0; i < count; i++) {
    const allItems = sim.tracks.flatMap((t) => t.items);
    const caps = sim.tracks.find((t) => t.id === "c1")?.captions || [];
    const choice = rng.int(0, 12);
    let op = null;

    if (choice === 0) {
      const tr = rng.pick(sim.tracks.filter((t) => t.type !== "caption"));
      const d = rng.int(200_000, 1_500_000);
      const id = `add-${++seq}`;
      op = {
        op: "add_item",
        track_id: tr.id,
        item: {
          id,
          track_id: tr.id,
          start_us: rng.int(0, 8_000_000),
          duration_us: d,
          asset_id: "asset-main",
          source_in_us: 0,
          source_out_us: d,
          speed: 1.0,
          volume: 1.0,
          fade_in_us: 0,
          fade_out_us: 0,
          opacity: 1.0,
          transform: {
            x: 0.0,
            y: 0.0,
            scale: 1.0,
            rotation: 0.0,
            crop: { left: 0.0, top: 0.0, right: 0.0, bottom: 0.0 },
            mask: null,
            fit: rng.pick(["fill", "fit", "blur"]),
          },
          keyframes: [],
          transition_in: null,
          linked_group: null,
          flags: { ai_generated: false, user_modified: true },
          text: null,
          style: null,
        },
      };
    } else if (choice === 1 && allItems.length > 0) {
      const it = rng.pick(allItems);
      op = {
        op: "move_item",
        item_id: it.id,
        to_track_id: rng.pick(["v1", "a1"]),
        new_start_us: rng.int(0, 15_000_000),
      };
    } else if (choice === 2 && allItems.length > 0) {
      const it = rng.pick(allItems);
      const assetDur = sim.assets[0].duration_us;
      const newDur = Math.max(100_000, Math.min(it.duration_us, rng.int(100_000, 2_000_000)));
      const maxIn = Math.max(0, assetDur - newDur);
      const newIn = rng.int(0, maxIn);
      op = {
        op: "trim_item",
        item_id: it.id,
        new_start_us: rng.int(0, 5_000_000),
        new_duration_us: newDur,
        new_source_in_us: newIn,
        new_source_out_us: newIn + newDur,
        sync_captions: it.track_id === "v1",
      };
    } else if (choice === 3 && allItems.length > 0) {
      const candidates = allItems.filter((x) => x.duration_us >= 100_000);
      if (candidates.length > 0) {
        const it = rng.pick(candidates);
        const splitUs = it.start_us + rng.int(10_000, it.duration_us - 10_000);
        op = {
          op: "split_item",
          item_id: it.id,
          split_us: splitUs,
          new_right_id: `split-${++seq}`,
        };
      }
    } else if (choice === 4 && allItems.length > 1) {
      const it = rng.pick(allItems);
      op = { op: "delete_item", item_id: it.id, ripple: rng.int(0, 1) === 1 };
    } else if (choice === 5 && allItems.length > 0) {
      const it = rng.pick(allItems);
      op = {
        op: "duplicate_item",
        item_id: it.id,
        new_item_id: `dup-${++seq}`,
        offset_us: rng.int(0, 1_000_000),
      };
    } else if (choice === 6 && allItems.length > 0) {
      const it = rng.pick(allItems);
      op = {
        op: "set_speed",
        item_id: it.id,
        speed: rng.pick([0.5, 0.75, 1.0, 1.25, 1.5, 2.0]),
      };
    } else if (choice === 7 && allItems.length > 0) {
      const it = rng.pick(allItems);
      op = {
        op: "set_volume",
        item_id: it.id,
        volume: rng.int(0, 20) * 0.1,
        fade_in_us: rng.int(0, 300_000),
        fade_out_us: rng.int(0, 300_000),
      };
    } else if (choice === 8 && caps.length > 0) {
      const c = rng.pick(caps);
      op = {
        op: "edit_caption_text",
        track_id: "c1",
        segment_id: c.id,
        new_text: rng.pick(["A", "Two words", "Odd proportional rounding test!", "One more"]),
      };
    } else if (choice === 9 && caps.length > 0) {
      const c = rng.pick(caps);
      const ns = rng.int(0, 4_000_000);
      op = {
        op: "retime_caption",
        track_id: "c1",
        segment_id: c.id,
        new_start_us: ns,
        new_end_us: ns + rng.int(111_111, 2_777_777),
      };
    } else if (choice === 10 && caps.length > 0) {
      const multi = caps.filter((c) => c.words.length >= 2);
      if (multi.length > 0) {
        const c = rng.pick(multi);
        op = {
          op: "split_caption",
          track_id: "c1",
          segment_id: c.id,
          word_index: rng.int(1, c.words.length - 1),
          new_segment_id: `csplit-${++seq}`,
        };
      }
    } else if (choice === 11) {
      op = {
        op: "add_marker",
        marker: {
          id: `mk-${++seq}`,
          time_us: rng.int(0, 9_000_000),
          label: `Beat ${seq}`,
          color: null,
        },
      };
    } else {
      op = {
        op: "set_caption_style",
        scope: "speaker",
        speaker: rng.pick(["Host", "Guest"]),
        style: rng.pick(["#EB64B6", "#0B0D0B", null]),
      };
    }

    if (!op) continue;
    try {
      applyBatch(sim, sim.revision, [op]);
      ops.push(op);
    } catch {
      /* skip rare incompatible pick */
    }
  }
  return ops;
}

function buildInvalidCases() {
  const baseRng = makePrng(42);
  const doc = makeSeedDoc(42, baseRng);
  const invalidOps = [
    ["zero_length_item", [{ op: "trim_item", item_id: "init-0", new_start_us: 0, new_duration_us: 0, new_source_in_us: 0, new_source_out_us: 0, sync_captions: false }]],
    ["trim_past_source_bounds", [{ op: "trim_item", item_id: "init-0", new_start_us: 0, new_duration_us: 1000, new_source_in_us: 0, new_source_out_us: doc.assets[0].duration_us + 5000, sync_captions: false }]],
    ["zero_length_caption", [{ op: "retime_caption", track_id: "c1", segment_id: "cap-0", new_start_us: 5000, new_end_us: 5000 }]],
    ["duplicate_item", [{ op: "duplicate_item", item_id: "init-0", new_item_id: "init-0", offset_us: 0 }]],
    ["bad_speed", [{ op: "set_speed", item_id: "init-0", speed: 99.0 }]],
    ["second_magnetic_track", [{ op: "add_track", track: { id: "v2", type: "video", order: 9, name: "M2", muted: false, locked: false, hidden: false, magnetic: true, items: [], captions: [] } }]],
    ["missing_item_delete", [{ op: "delete_item", item_id: "missing-x", ripple: true }]],
    ["negative_marker", [{ op: "add_marker", marker: { id: "m-bad", time_us: -1, label: "neg" } }]],
    ["bad_caption_split_idx", [{ op: "split_caption", track_id: "c1", segment_id: "cap-0", word_index: 0, new_segment_id: "x" }]],
    ["over_500_ops_batch", Array.from({ length: 505 }, (_, i) => ({ op: "add_marker", marker: { id: `m-${i}`, time_us: i, label: "m" } }))],
  ];
  return invalidOps.map(([name, ops]) => ({ name, initial: doc, ops }));
}

async function main() {
  if (!fs.existsSync(RUST_BIN)) {
    throw new Error(`Missing ${RUST_BIN} — run cargo build -p novaclip-worker --bin timeline_eval --no-default-features`);
  }

  const proc = spawn(RUST_BIN, [], { cwd: ROOT, stdio: ["pipe", "pipe", "pipe"] });
  const rl = readline.createInterface({ input: proc.stdout });
  const lineQueue = [];
  let lineResolver = null;
  rl.on("line", (line) => {
    if (lineResolver) {
      const r = lineResolver;
      lineResolver = null;
      r(line);
    } else {
      lineQueue.push(line);
    }
  });
  const nextLine = () => {
    if (lineQueue.length > 0) return Promise.resolve(lineQueue.shift());
    return new Promise((res) => {
      lineResolver = res;
    });
  };

  let totalOpsEvaluated = 0;
  let maxItemsSeen = 0;
  const startTime = Date.now();

  try {
    // Part 1: 2,000 seeds x 30-80 random valid ops
    for (let seed = 1; seed <= SEEDS_COUNT; seed++) {
      const rng = makePrng(seed);
      const initial = makeSeedDoc(seed, rng);
      maxItemsSeen = Math.max(
        maxItemsSeen,
        initial.tracks.reduce((a, t) => a + t.items.length, 0)
      );
      const opsCount = rng.int(30, 80);
      const ops = generateValidOps(initial, opsCount, rng);

      // Run TS op-by-op + undo-all
      const tsDoc = cloneDoc(initial);
      const tsHashes = [];
      const tsInvStack = [];
      for (const op of ops) {
        const batch = applyBatch(tsDoc, tsDoc.revision, [op]);
        tsHashes.push(sha256Hex(canonicalTimelineJson(tsDoc)));
        tsInvStack.push(batch.inverse_ops);
      }
      const initialHash = sha256Hex(canonicalTimelineJson(initial));
      while (tsInvStack.length > 0) {
        applyBatch(tsDoc, tsDoc.revision, tsInvStack.pop());
      }
      const tsUndoHash = sha256Hex(canonicalTimelineJson(tsDoc));
      if (tsUndoHash !== initialHash) {
        const failPath = path.join(import.meta.dirname, `failing_seed_${seed}.json`);
        fs.writeFileSync(failPath, JSON.stringify({ seed, initial, afterUndo: tsDoc, ops }, null, 2));
      }
      assert.equal(tsUndoHash, initialHash, `TS undo-all mismatch at seed ${seed}`);

      // Send exact same scenario to Rust timeline_eval
      proc.stdin.write(
        JSON.stringify({
          initial,
          ops,
          expected_revision: initial.revision,
          undo_after: true,
        }) + "\n"
      );
      const rustResp = JSON.parse(await nextLine());

      if (!rustResp.ok) {
        const failPath = path.join(import.meta.dirname, `failing_seed_${seed}.json`);
        fs.writeFileSync(failPath, JSON.stringify({ seed, initial, ops, rustResp }, null, 2));
        throw new Error(`Rust rejected valid sequence at seed ${seed} (${rustResp.err_msg}); saved ${failPath}`);
      }

      assert.equal(
        rustResp.per_op_hashes.length,
        tsHashes.length,
        `Op count mismatch on seed ${seed}`
      );
      for (let oi = 0; oi < tsHashes.length; oi++) {
        if (rustResp.per_op_hashes[oi] !== tsHashes[oi]) {
          const failPath = path.join(import.meta.dirname, `failing_seed_${seed}_op_${oi}.json`);
          fs.writeFileSync(failPath, JSON.stringify({ seed, failedAtOp: oi, initial, ops: ops.slice(0, oi + 1), rustResp }, null, 2));
          throw new Error(`Differential hash mismatch at seed=${seed}, op=${oi}; saved ${failPath}`);
        }
      }
      assert.equal(rustResp.undo_hash, initialHash, `Rust undo-all mismatch on seed ${seed}`);
      totalOpsEvaluated += ops.length;
      if (seed % 250 === 0) {
        console.log(`  fuzz progress: ${seed}/${SEEDS_COUNT} seeds (${totalOpsEvaluated} ops, ${Date.now() - startTime} ms)`);
      }
    }

    // Part 2: Invalid ops must fail with identical error codes in BOTH Rust & TS
    const invalidCases = buildInvalidCases();
    for (const ic of invalidCases) {
      let tsCode = null;
      try {
        const d = cloneDoc(ic.initial);
        applyBatch(d, ic.initial.revision, ic.ops);
      } catch (e) {
        tsCode = extractErrorCode(e);
      }
      assert.ok(tsCode && tsCode !== "E_UNKNOWN", `TS should reject ${ic.name} with E_* code, got ${tsCode}`);

      proc.stdin.write(
        JSON.stringify({
          initial: ic.initial,
          ops: ic.ops,
          expected_revision: ic.initial.revision,
          undo_after: false,
        }) + "\n"
      );
      const rResp = JSON.parse(await nextLine());
      assert.equal(rResp.ok, false, `Rust must reject invalid case ${ic.name}`);
      assert.equal(
        rResp.err_code,
        tsCode,
        `Error code mismatch on ${ic.name}: Rust=${rResp.err_code}, TS=${tsCode}`
      );
    }

    const elapsedMs = Date.now() - startTime;
    const summary = {
      measured_at: new Date().toISOString(),
      seeds: SEEDS_COUNT,
      total_valid_ops: totalOpsEvaluated,
      invalid_cases_matched: invalidCases.length,
      max_initial_items: maxItemsSeen,
      elapsed_ms: elapsedMs,
      mismatches: 0,
    };
    if (SEEDS_COUNT >= 2000 || process.env.WRITE_METRICS === "1") {
      fs.mkdirSync(path.dirname(OUT_METRICS), { recursive: true });
      fs.writeFileSync(OUT_METRICS, JSON.stringify(summary, null, 2));
    }
    console.log(
      `DIFFERENTIAL FUZZ PASSED: ${SEEDS_COUNT} seeds, ${totalOpsEvaluated} valid ops (per-op + undo-all SHA-256 identical), ${invalidCases.length}/${invalidCases.length} error codes matched in ${elapsedMs} ms`
    );
  } finally {
    proc.stdin.end();
    proc.kill();
  }
}

main();
