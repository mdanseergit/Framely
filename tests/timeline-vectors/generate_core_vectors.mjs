import fs from "node:fs";
import path from "node:path";
import { applyBatch, cloneDoc, redistributeCaptionWords } from "../../frontend/src/timeline/ops.ts";

const OUT = path.join(import.meta.dirname, "core_ops.json");

function makeBaseDoc(opts = {}) {
  return {
    schema_version: 1,
    id: opts.id || "tl-golden",
    clip_id: opts.clip_id || "clip-golden",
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
        locked: Boolean(opts.lockV1),
        hidden: false,
        magnetic: true,
        items: [
          {
            id: "v-0",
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
            linked_group: "av-0",
            flags: { ai_generated: true, user_modified: false },
            text: null,
            style: null,
          },
        ],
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
        items: [
          {
            id: "a-0",
            track_id: "a1",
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
            linked_group: "av-0",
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
        order: 2,
        name: "Captions",
        muted: false,
        locked: Boolean(opts.lockC1),
        hidden: false,
        magnetic: false,
        items: [],
        captions: [
          {
            id: "cap-0",
            start_us: 0,
            end_us: 3_000_000,
            words: redistributeCaptionWords(0, 3_000_000, "Hello world test"),
            speaker: "Host",
            style_override: null,
            flags: { ai_generated: true, user_modified: false },
          },
          {
            id: "cap-1",
            start_us: 5_000_000,
            end_us: 8_000_000,
            words: redistributeCaptionWords(5_000_000, 8_000_000, "Keep shipping fast"),
            speaker: "Guest",
            style_override: null,
            flags: { ai_generated: true, user_modified: false },
          },
        ],
      },
    ],
    assets: [
      {
        id: "asset-1",
        kind: "video",
        path_hash: "deadbeef",
        duration_us: 10_000_000,
        size: 4096,
        proxy: null,
        waveform: null,
        thumbs: null,
        license_note: null,
        uploaded_by_user: true,
      },
    ],
    markers: [{ id: "m-init", time_us: 2_000_000, label: "Hook", color: "#EB64B6" }],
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
}

function makeCase(name, description, initial, ops, expectError = false) {
  const doc = cloneDoc(initial);
  if (expectError) {
    return { name, description, initial, ops, expect_error: true };
  }
  applyBatch(doc, initial.revision, ops);
  return { name, description, initial, ops, expected: doc };
}

function extraItem(id, trackId, startUs, durUs) {
  return {
    id,
    track_id: trackId,
    start_us: startUs,
    duration_us: durUs,
    asset_id: "asset-1",
    source_in_us: 0,
    source_out_us: durUs,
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
    linked_group: null,
    flags: { ai_generated: false, user_modified: true },
    text: null,
    style: null,
  };
}

const cases = [];

// 1-2: add_item
cases.push(makeCase("add_item_valid_overlay", "Adds new item onto audio track and recomputes duration", makeBaseDoc(), [{ op: "add_item", track_id: "a1", item: extraItem("a-new", "a1", 10_000_000, 2_500_000) }]));
cases.push(makeCase("add_item_rejects_duplicate", "Rejects duplicate item ID across tracks", makeBaseDoc(), [{ op: "add_item", track_id: "a1", item: extraItem("v-0", "a1", 0, 1_000_000) }], true));

// 3-4: move_item
cases.push(makeCase("move_item_valid_shift", "Moves existing audio item forward in timeline", makeBaseDoc(), [{ op: "move_item", item_id: "a-0", to_track_id: "a1", new_start_us: 1_250_000 }]));
cases.push(makeCase("move_item_rejects_negative", "Rejects negative start time on move_item", makeBaseDoc(), [{ op: "move_item", item_id: "a-0", to_track_id: "a1", new_start_us: -10 }], true));

// 5-6: trim_item
cases.push(makeCase("trim_item_with_caption_sync", "Trims main magnetic video item with sync_captions trimming edge captions", makeBaseDoc(), [{ op: "trim_item", item_id: "v-0", new_start_us: 1_000_000, new_duration_us: 6_000_000, new_source_in_us: 1_000_000, new_source_out_us: 7_000_000, sync_captions: true }]));
cases.push(makeCase("trim_item_rejects_past_source_bounds", "Rejects trim extending past referenced source asset duration", makeBaseDoc(), [{ op: "trim_item", item_id: "v-0", new_start_us: 0, new_duration_us: 12_000_000, new_source_in_us: 0, new_source_out_us: 12_000_000, sync_captions: false }], true));

// 7-8: split_item
cases.push(makeCase("split_item_midpoint", "Splits video item cleanly at 4s preserving source_in/source_out", makeBaseDoc(), [{ op: "split_item", item_id: "v-0", split_us: 4_000_000, new_right_id: "v-right" }]));
cases.push(makeCase("split_item_rejects_boundary", "Rejects split_us equal to start_us", makeBaseDoc(), [{ op: "split_item", item_id: "v-0", split_us: 0, new_right_id: "v-bad" }], true));

// 9-10: delete_item
cases.push(makeCase("delete_item_ripple_shifts_captions", "Splits then ripples delete v-0 so later video item and cap-1 shift left", makeBaseDoc(), [{ op: "split_item", item_id: "v-0", split_us: 4_000_000, new_right_id: "v-1" }, { op: "delete_item", item_id: "v-0", ripple: true }]));
cases.push(makeCase("delete_item_rejects_locked_track", "Rejects deleting item from a locked track", makeBaseDoc({ lockV1: true }), [{ op: "delete_item", item_id: "v-0", ripple: false }], true));

// 11-12: duplicate_item
cases.push(makeCase("duplicate_item_with_offset", "Duplicates audio clip at offset 500ms", makeBaseDoc(), [{ op: "duplicate_item", item_id: "a-0", new_item_id: "a-dup", offset_us: 500_000 }]));
cases.push(makeCase("duplicate_item_rejects_dup_id", "Rejects duplicating with an already-existing item id", makeBaseDoc(), [{ op: "duplicate_item", item_id: "a-0", new_item_id: "a-0", offset_us: 0 }], true));

// 13-14: set_item_props
cases.push(makeCase("set_item_props_opacity_and_crop", "Sets opacity=0.75 and crop fit=fit on v-0", makeBaseDoc(), [{ op: "set_item_props", item_id: "v-0", opacity: 0.75, transform: { x: 12, y: -8, scale: 1.2, rotation: 5, crop: { left: 0.1, top: 0, right: 0.1, bottom: 0 }, mask: null, fit: "fit" }, text: "Intro" }]));
cases.push(makeCase("set_item_props_rejects_bad_opacity", "Rejects opacity > 1.0", makeBaseDoc(), [{ op: "set_item_props", item_id: "v-0", opacity: 1.5 }], true));

// 15-16: set_speed
cases.push(makeCase("set_speed_2x_halves_duration", "Doubling speed reduces item duration from 10s to 5s", makeBaseDoc(), [{ op: "set_speed", item_id: "a-0", speed: 2.0 }]));
cases.push(makeCase("set_speed_rejects_too_fast", "Rejects speed > 16.0x", makeBaseDoc(), [{ op: "set_speed", item_id: "a-0", speed: 32.0 }], true));

// 17-18: set_volume
cases.push(makeCase("set_volume_with_fades", "Updates gain=0.6 with 300ms fade in/out", makeBaseDoc(), [{ op: "set_volume", item_id: "a-0", volume: 0.6, fade_in_us: 300_000, fade_out_us: 300_000 }]));
cases.push(makeCase("set_volume_rejects_negative_fade", "Rejects negative fade_in_us", makeBaseDoc(), [{ op: "set_volume", item_id: "a-0", volume: 1.0, fade_in_us: -1, fade_out_us: 0 }], true));

// 19-20: add_track
cases.push(makeCase("add_track_overlay", "Inserts new non-magnetic overlay track", makeBaseDoc(), [{ op: "add_track", track: { id: "o1", type: "overlay", order: 3, name: "Overlay", muted: false, locked: false, hidden: false, magnetic: false, items: [], captions: [] } }]));
cases.push(makeCase("add_track_rejects_second_magnetic", "Rejects adding a second magnetic track", makeBaseDoc(), [{ op: "add_track", track: { id: "v2", type: "video", order: 3, name: "Main 2", muted: false, locked: false, hidden: false, magnetic: true, items: [], captions: [] } }], true));

// 21-22: remove_track
cases.push(makeCase("remove_track_audio", "Removes unlocked track a1", makeBaseDoc(), [{ op: "remove_track", track_id: "a1" }]));
cases.push(makeCase("remove_track_rejects_locked", "Rejects removing a locked track", makeBaseDoc({ lockC1: true }), [{ op: "remove_track", track_id: "c1" }], true));

// 23-24: reorder_track
cases.push(makeCase("reorder_track_c1_first", "Reorders c1 ahead of v1 by setting order=-1", makeBaseDoc(), [{ op: "reorder_track", track_id: "c1", new_order: -1 }]));
cases.push(makeCase("reorder_track_missing", "Rejects reordering missing track", makeBaseDoc(), [{ op: "reorder_track", track_id: "nope", new_order: 5 }], true));

// 25-26: toggle_track
cases.push(makeCase("toggle_track_mute_hide", "Toggles muted and hidden flags on a1", makeBaseDoc(), [{ op: "toggle_track", track_id: "a1", muted: true, hidden: true }]));
cases.push(makeCase("toggle_track_switches_magnetic", "Moves magnetic flag cleanly from v1 to a1", makeBaseDoc(), [{ op: "toggle_track", track_id: "a1", magnetic: true }]));

// 27-28: add_caption_segment
cases.push(makeCase("add_caption_segment_valid", "Adds third caption segment at 8.2s..9.8s", makeBaseDoc(), [{ op: "add_caption_segment", track_id: "c1", segment: { id: "cap-2", start_us: 8_200_000, end_us: 9_800_000, words: redistributeCaptionWords(8_200_000, 9_800_000, "Final outro"), speaker: "Host", style_override: null, flags: { ai_generated: false, user_modified: true } } }]));
cases.push(makeCase("add_caption_segment_rejects_zero_len", "Rejects zero-length caption end <= start", makeBaseDoc(), [{ op: "add_caption_segment", track_id: "c1", segment: { id: "cap-zero", start_us: 1000, end_us: 1000, words: [], flags: { ai_generated: false, user_modified: true } } }], true));

// 29-30: delete_caption_segment
cases.push(makeCase("delete_caption_segment_valid", "Deletes cap-0 cleanly", makeBaseDoc(), [{ op: "delete_caption_segment", track_id: "c1", segment_id: "cap-0" }]));
cases.push(makeCase("delete_caption_segment_missing", "Rejects deleting unknown caption id", makeBaseDoc(), [{ op: "delete_caption_segment", track_id: "c1", segment_id: "missing" }], true));

// 31-32: edit_caption_text
cases.push(makeCase("edit_caption_text_redistributes_words", "Redistributes proportional word times within existing [0, 3s] bounds", makeBaseDoc(), [{ op: "edit_caption_text", track_id: "c1", segment_id: "cap-0", new_text: "A longer phrase here" }]));
cases.push(makeCase("edit_caption_text_whitespace_clears_words", "Handles empty/whitespace text cleanly producing zero words", makeBaseDoc(), [{ op: "edit_caption_text", track_id: "c1", segment_id: "cap-0", new_text: "   " }]));

// 33-34: retime_caption
cases.push(makeCase("retime_caption_proportional", "Shifts and stretches caption cap-0 into odd non-multiple bounds [333333, 4111111]", makeBaseDoc(), [{ op: "retime_caption", track_id: "c1", segment_id: "cap-0", new_start_us: 333_333, new_end_us: 4_111_111 }]));
cases.push(makeCase("retime_caption_rejects_inverted", "Rejects new_end_us <= new_start_us", makeBaseDoc(), [{ op: "retime_caption", track_id: "c1", segment_id: "cap-0", new_start_us: 5_000, new_end_us: 4_000 }], true));

// 35-36: split_caption
cases.push(makeCase("split_caption_word1", "Splits cap-0 at word_index 1 into two segments", makeBaseDoc(), [{ op: "split_caption", track_id: "c1", segment_id: "cap-0", word_index: 1, new_segment_id: "cap-split" }]));
cases.push(makeCase("split_caption_rejects_word0", "Rejects splitting at word_index 0", makeBaseDoc(), [{ op: "split_caption", track_id: "c1", segment_id: "cap-0", word_index: 0, new_segment_id: "cap-split-bad" }], true));

// 37-38: merge_caption
cases.push(makeCase("merge_caption_adjacent", "Merges cap-0 and cap-1 into one sorted segment", makeBaseDoc(), [{ op: "merge_caption", track_id: "c1", segment_id: "cap-0", next_segment_id: "cap-1" }]));
cases.push(makeCase("merge_caption_rejects_self", "Rejects merging segment with itself", makeBaseDoc(), [{ op: "merge_caption", track_id: "c1", segment_id: "cap-0", next_segment_id: "cap-0" }], true));

// 39-41: set_caption_style (all, segment, speaker + error)
cases.push(makeCase("set_caption_style_all", "Replaces timeline default caption style", makeBaseDoc(), [{ op: "set_caption_style", scope: "all", style: { template_id: "mrbeast-punch", font_family: "THEBOLDFONT", font_size: 56, primary_color: "#FFFFFF", highlight_color: "#EB64B6", outline_color: "#0B0D0B", position: "middle", animation: "bounce", max_words_per_line: 3, speaker_colors: {} } }]));
cases.push(makeCase("set_caption_style_speaker", "Assigns speaker color to Host", makeBaseDoc(), [{ op: "set_caption_style", scope: "speaker", speaker: "Host", style: "#F8C9E3" }]));
cases.push(makeCase("set_caption_style_segment", "Overrides style on single caption cap-0", makeBaseDoc(), [{ op: "set_caption_style", scope: "segment", track_id: "c1", segment_id: "cap-0", style: { position: "top" } }]));

// 42-43: add_asset / remove_asset
cases.push(makeCase("add_asset_valid", "Registers uploaded music asset", makeBaseDoc(), [{ op: "add_asset", asset: { id: "bgm-1", kind: "audio", path_hash: "beefcafe", duration_us: 60_000_000, size: 123456, proxy: null, waveform: null, thumbs: null, license_note: null, uploaded_by_user: true } }]));
cases.push(makeCase("remove_asset_missing", "Rejects removing unknown asset", makeBaseDoc(), [{ op: "remove_asset", asset_id: "unknown" }], true));

// 44-45: replace_asset
cases.push(makeCase("replace_asset_valid", "Adds new asset and swaps v-0 asset reference", makeBaseDoc(), [{ op: "add_asset", asset: { id: "v-new-asset", kind: "video", path_hash: "112233", duration_us: 15_000_000, size: 8192, proxy: null, waveform: null, thumbs: null, license_note: null, uploaded_by_user: true } }, { op: "replace_asset", item_id: "v-0", new_asset_id: "v-new-asset" }]));
cases.push(makeCase("replace_asset_clear", "Clears asset_id reference on a-0 cleanly", makeBaseDoc(), [{ op: "replace_asset", item_id: "a-0", new_asset_id: null }]));

// 46-47: add_transition
cases.push(makeCase("add_transition_dissolve", "Sets cross-dissolve transition_in on v-0", makeBaseDoc(), [{ op: "add_transition", item_id: "v-0", transition_in: { kind: "dissolve", duration_us: 250_000 } }]));
cases.push(makeCase("add_transition_clear", "Clears transition_in back to null cleanly", makeBaseDoc(), [{ op: "add_transition", item_id: "v-0", transition_in: { kind: "wipe", duration_us: 200_000 } }, { op: "add_transition", item_id: "v-0", transition_in: null }]));

// 48-49: set_keyframes
cases.push(makeCase("set_keyframes_zoom_punch", "Applies animated punch-in keyframes on v-0", makeBaseDoc(), [{ op: "set_keyframes", item_id: "v-0", keyframes: [{ time_us: 0, prop: "scale", value: 1.0, easing: "linear" }, { time_us: 500_000, prop: "scale", value: 1.15, easing: "ease_out" }] }]));
cases.push(makeCase("set_keyframes_clear", "Clears keyframes back to empty", makeBaseDoc(), [{ op: "set_keyframes", item_id: "v-0", keyframes: [{ time_us: 0, prop: "opacity", value: 0.5 }] }, { op: "set_keyframes", item_id: "v-0", keyframes: [] }]));

// 50-51: add_marker / remove_marker
cases.push(makeCase("add_marker_sorted", "Adds earlier marker m-0 sorting ahead of m-init", makeBaseDoc(), [{ op: "add_marker", marker: { id: "m-0", time_us: 500_000, label: "Cold Open", color: null } }]));
cases.push(makeCase("remove_marker_init", "Removes m-init marker cleanly", makeBaseDoc(), [{ op: "remove_marker", marker_id: "m-init" }]));

// 52-55: link_audio / unlink_audio
cases.push(makeCase("unlink_audio_group", "Unlinks video and audio items cleanly", makeBaseDoc(), [{ op: "unlink_audio", item_ids: ["v-0", "a-0"] }]));
cases.push(makeCase("link_audio_regroup", "Unlinks then relinks with new group id", makeBaseDoc(), [{ op: "unlink_audio", item_ids: ["v-0", "a-0"] }, { op: "link_audio", item_ids: ["v-0", "a-0"], linked_group: "av-custom" }]));

// 54-56: replace_caption_segment + safety limit / overlapping items edge cases
cases.push(makeCase("replace_caption_segment_direct", "Replaces cap-1 directly updating speaker & end time", makeBaseDoc(), [{ op: "replace_caption_segment", track_id: "c1", segment: { id: "cap-1", start_us: 5_000_000, end_us: 9_000_000, words: redistributeCaptionWords(5_000_000, 9_000_000, "Updated line"), speaker: "Host", style_override: null, flags: { ai_generated: true, user_modified: true } } }]));
cases.push(makeCase("overlapping_items_allowed_on_move", "Overlapping two items on same video track is permitted and sorted cleanly by start_us", makeBaseDoc(), [{ op: "add_item", track_id: "v1", item: extraItem("v-overlap", "v1", 2_000_000, 3_000_000) }, { op: "move_item", item_id: "v-overlap", to_track_id: "v1", new_start_us: 0 }]));
cases.push(makeCase("speed_and_trim_combined", "Applies 1.5x speed then trims within asset bounds", makeBaseDoc(), [{ op: "set_speed", item_id: "v-0", speed: 1.5 }, { op: "trim_item", item_id: "v-0", new_start_us: 0, new_duration_us: 4_000_000, new_source_in_us: 0, new_source_out_us: 6_000_000, sync_captions: true }]));
cases.push(makeCase("marker_rejects_negative_time", "Rejects marker with negative timestamp", makeBaseDoc(), [{ op: "add_marker", marker: { id: "m-neg", time_us: -5, label: "Bad" } }], true));
cases.push(makeCase("remove_asset_twice_rejects", "Rejects removing already removed asset", makeBaseDoc(), [{ op: "remove_asset", asset_id: "asset-1" }, { op: "remove_asset", asset_id: "asset-1" }], true));
cases.push(makeCase("replace_asset_rejects_unknown_item", "Rejects replacing asset on missing item", makeBaseDoc(), [{ op: "replace_asset", item_id: "missing-item", new_asset_id: null }], true));
cases.push(makeCase("link_audio_rejects_unknown_item", "Rejects linking missing item", makeBaseDoc(), [{ op: "link_audio", item_ids: ["nope"], linked_group: "g" }], true));

const upgrade_cases = [
  {
    v0: {
      id: "legacy-1",
      clip_id: "c-legacy",
      duration_seconds: 3.5,
      tracks: [
        {
          id: "v1",
          type: "video",
          name: "Main",
          magnetic: true,
          items: [{ id: "i1", start: 0.0, duration: 3.5, asset_id: "a0" }],
        },
      ],
    },
    v1: {
      schema_version: 1,
      id: "legacy-1",
      clip_id: "c-legacy",
      fps: 30.0,
      duration_us: 3_500_000,
      canvas: { w: 1080, h: 1920, ratio: "9:16" },
      tracks: [
        {
          id: "v1",
          type: "video",
          order: 0,
          name: "Main",
          muted: false,
          locked: false,
          hidden: false,
          magnetic: true,
          items: [
            {
              id: "i1",
              track_id: "v1",
              start_us: 0,
              duration_us: 3_500_000,
              asset_id: "a0",
              source_in_us: 0,
              source_out_us: 3_500_000,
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
              linked_group: null,
              flags: { ai_generated: true, user_modified: false },
              text: null,
              style: null,
            },
          ],
          captions: [],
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
    },
  },
];

fs.writeFileSync(OUT, JSON.stringify({ cases, upgrade_cases }, null, 2));
console.log(`Generated ${cases.length} golden vectors + ${upgrade_cases.length} upgrade cases -> ${OUT}`);
