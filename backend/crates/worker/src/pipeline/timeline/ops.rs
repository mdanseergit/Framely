use super::schema::{
    compute_duration_us, CaptionSegment, CaptionStyle, CaptionWord, Item, Keyframe, Marker,
    Timeline, TimelineAsset, Track, TrackType, Transform, TransitionSpec,
};
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

pub const MAX_OPS_PER_BATCH: usize = 500;
pub const MAX_TRACKS_PER_TIMELINE: usize = 20;
pub const MAX_ITEMS_PER_TIMELINE: usize = 5000;
pub const MAX_CAPTIONS_PER_TIMELINE: usize = 2000;

pub fn extract_error_code(msg: &str) -> &str {
    if let Some(rest) = msg.strip_prefix('[') {
        if let Some((code, _)) = rest.split_once(']') {
            return code;
        }
    }
    "E_UNKNOWN"
}

fn canonicalize_json(val: &Value, buf: &mut String) {
    match val {
        Value::Null => buf.push_str("null"),
        Value::Bool(b) => buf.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                buf.push_str(&i.to_string());
            } else if let Some(u) = n.as_u64() {
                buf.push_str(&u.to_string());
            } else if let Some(f) = n.as_f64() {
                if !f.is_finite() {
                    buf.push_str("null");
                } else if (f - f.trunc()).abs() < 1e-9 && f.abs() < 9.0e15 {
                    buf.push_str(&(f.trunc() as i64).to_string());
                } else {
                    let s = format!("{:.6}", f);
                    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
                    buf.push_str(trimmed);
                }
            }
        }
        Value::String(s) => {
            buf.push_str(&serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into()));
        }
        Value::Array(arr) => {
            buf.push('[');
            for (i, item) in arr.iter().enumerate() {
                if i > 0 {
                    buf.push(',');
                }
                canonicalize_json(item, buf);
            }
            buf.push(']');
        }
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            buf.push('{');
            for (i, k) in keys.iter().enumerate() {
                if i > 0 {
                    buf.push(',');
                }
                buf.push_str(&serde_json::to_string(k).unwrap_or_else(|_| "\"\"".into()));
                buf.push(':');
                canonicalize_json(&map[*k], buf);
            }
            buf.push('}');
        }
    }
}

pub fn canonical_timeline_hash(doc: &Timeline) -> String {
    let mut clone = doc.clone();
    clone.revision = 0;
    let val = serde_json::to_value(&clone).unwrap_or(Value::Null);
    let mut s = String::with_capacity(4096);
    canonicalize_json(&val, &mut s);
    let mut h = Sha256::new();
    h.update(s.as_bytes());
    h.finalize().iter().map(|b| format!("{:02x}", b)).collect()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum TimelineOp {
    AddItem {
        track_id: String,
        item: Item,
    },
    MoveItem {
        item_id: String,
        to_track_id: String,
        new_start_us: i64,
        #[serde(default)]
        mark_user_modified: Option<bool>,
    },
    TrimItem {
        item_id: String,
        new_start_us: i64,
        new_duration_us: i64,
        new_source_in_us: i64,
        new_source_out_us: i64,
        #[serde(default)]
        sync_captions: bool,
        #[serde(default)]
        mark_user_modified: Option<bool>,
    },
    SplitItem {
        item_id: String,
        split_us: i64,
        new_right_id: String,
    },
    DeleteItem {
        item_id: String,
        #[serde(default)]
        ripple: bool,
    },
    DuplicateItem {
        item_id: String,
        new_item_id: String,
        offset_us: i64,
    },
    SetItemProps {
        item_id: String,
        #[serde(default)]
        opacity: Option<f64>,
        #[serde(default)]
        transform: Option<Transform>,
        #[serde(default)]
        text: Option<Option<String>>,
        #[serde(default)]
        style: Option<Option<Value>>,
        #[serde(default)]
        mark_user_modified: Option<bool>,
    },
    SetSpeed {
        item_id: String,
        speed: f64,
        #[serde(default)]
        new_duration_us: Option<i64>,
        #[serde(default)]
        mark_user_modified: Option<bool>,
    },
    SetVolume {
        item_id: String,
        volume: f64,
        fade_in_us: i64,
        fade_out_us: i64,
        #[serde(default)]
        mark_user_modified: Option<bool>,
    },
    AddTrack {
        track: Track,
        #[serde(default)]
        index: Option<usize>,
    },
    RemoveTrack {
        track_id: String,
    },
    ReorderTrack {
        track_id: String,
        new_order: i32,
    },
    ToggleTrack {
        track_id: String,
        #[serde(default)]
        muted: Option<bool>,
        #[serde(default)]
        locked: Option<bool>,
        #[serde(default)]
        hidden: Option<bool>,
        #[serde(default)]
        magnetic: Option<bool>,
    },
    AddCaptionSegment {
        track_id: String,
        segment: CaptionSegment,
    },
    DeleteCaptionSegment {
        track_id: String,
        segment_id: String,
    },
    ReplaceCaptionSegment {
        track_id: String,
        segment: CaptionSegment,
    },
    EditCaptionText {
        track_id: String,
        segment_id: String,
        new_text: String,
    },
    RetimeCaption {
        track_id: String,
        segment_id: String,
        new_start_us: i64,
        new_end_us: i64,
    },
    SplitCaption {
        track_id: String,
        segment_id: String,
        word_index: usize,
        new_segment_id: String,
    },
    MergeCaption {
        track_id: String,
        segment_id: String,
        next_segment_id: String,
    },
    SetCaptionStyle {
        scope: String, // all | segment | speaker
        #[serde(default)]
        track_id: Option<String>,
        #[serde(default)]
        segment_id: Option<String>,
        #[serde(default)]
        speaker: Option<String>,
        style: Value,
        #[serde(default)]
        mark_user_modified: Option<bool>,
    },
    AddAsset {
        asset: TimelineAsset,
    },
    RemoveAsset {
        asset_id: String,
    },
    ReplaceAsset {
        item_id: String,
        new_asset_id: Option<String>,
        #[serde(default)]
        preserve_user_modified: Option<bool>,
    },
    AddTransition {
        item_id: String,
        transition_in: Option<TransitionSpec>,
        #[serde(default)]
        mark_user_modified: Option<bool>,
    },
    SetKeyframes {
        item_id: String,
        keyframes: Vec<Keyframe>,
        #[serde(default)]
        preserve_user_modified: Option<bool>,
    },
    AddMarker {
        marker: Marker,
    },
    RemoveMarker {
        marker_id: String,
    },
    LinkAudio {
        item_ids: Vec<String>,
        linked_group: Option<String>,
    },
    UnlinkAudio {
        item_ids: Vec<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppliedBatch {
    pub revision: i64,
    pub inverse_ops: Vec<TimelineOp>,
}

/// Redistribute words evenly by character weight across [start_us, end_us] using integer i128 math
/// so Rust and TypeScript match to the exact microsecond.
pub fn redistribute_caption_words(start_us: i64, end_us: i64, new_text: &str) -> Vec<CaptionWord> {
    let tokens: Vec<&str> = new_text.split_whitespace().collect();
    if tokens.is_empty() || end_us <= start_us {
        return Vec::new();
    }
    let total_chars: i128 = tokens
        .iter()
        .map(|w| (w.chars().count().max(1)) as i128)
        .sum();
    let span = (end_us - start_us) as i128;
    let mut acc_chars = 0i128;
    let mut words = Vec::with_capacity(tokens.len());
    for (idx, tok) in tokens.iter().enumerate() {
        let w_chars = (tok.chars().count().max(1)) as i128;
        let ws = start_us + ((acc_chars * span) / total_chars) as i64;
        acc_chars += w_chars;
        let we = if idx + 1 == tokens.len() {
            end_us
        } else {
            start_us + ((acc_chars * span) / total_chars) as i64
        };
        words.push(CaptionWord {
            text: (*tok).to_string(),
            start_us: ws,
            end_us: we.max(ws),
        });
    }
    words
}

fn retime_words(
    words: &[CaptionWord],
    old_start: i64,
    old_end: i64,
    new_start: i64,
    new_end: i64,
) -> Vec<CaptionWord> {
    let old_span = (old_end - old_start).max(1) as i128;
    let new_span = (new_end - new_start).max(1) as i128;
    words
        .iter()
        .enumerate()
        .map(|(i, w)| {
            let rel_s = (w.start_us - old_start).clamp(0, old_span as i64) as i128;
            let rel_e = (w.end_us - old_start).clamp(0, old_span as i64) as i128;
            let ws = if i == 0 {
                new_start
            } else {
                new_start + ((rel_s * new_span) / old_span) as i64
            };
            let we = if i + 1 == words.len() {
                new_end
            } else {
                new_start + ((rel_e * new_span) / old_span) as i64
            };
            CaptionWord {
                text: w.text.clone(),
                start_us: ws,
                end_us: we.max(ws),
            }
        })
        .collect()
}

fn find_item_pos(doc: &Timeline, item_id: &str) -> Result<(usize, usize)> {
    for (ti, t) in doc.tracks.iter().enumerate() {
        if let Some(ii) = t.items.iter().position(|i| i.id == item_id) {
            return Ok((ti, ii));
        }
    }
    bail!("[E_ITEM_NOT_FOUND] Item '{}' not found", item_id)
}

fn find_track_idx(doc: &Timeline, track_id: &str) -> Result<usize> {
    doc.tracks
        .iter()
        .position(|t| t.id == track_id)
        .ok_or_else(|| anyhow::anyhow!("[E_TRACK_NOT_FOUND] Track '{}' not found", track_id))
}

fn ensure_unlocked(track: &Track) -> Result<()> {
    if track.locked {
        bail!("[E_TRACK_LOCKED] Track '{}' is locked", track.id);
    }
    Ok(())
}

fn total_items_count(doc: &Timeline) -> usize {
    doc.tracks.iter().map(|t| t.items.len()).sum()
}

fn total_captions_count(doc: &Timeline) -> usize {
    doc.tracks.iter().map(|t| t.captions.len()).sum()
}

/// Apply one validated op to `doc` (without bumping `revision`) and return the ordered
/// inverse operations that exactly undo it.
pub fn apply_op(doc: &mut Timeline, op: TimelineOp) -> Result<Vec<TimelineOp>> {
    let mut inv: Vec<TimelineOp> = Vec::new();
    match op {
        TimelineOp::AddItem { track_id, mut item } => {
            if item.duration_us <= 0
                || item.start_us < 0
                || item.source_in_us < 0
                || item.source_out_us < item.source_in_us
            {
                bail!("[E_INVALID_TIMING] Invalid item timing");
            }
            if total_items_count(doc) >= MAX_ITEMS_PER_TIMELINE {
                bail!(
                    "[E_LIMIT_EXCEEDED] Maximum items per timeline ({}) reached",
                    MAX_ITEMS_PER_TIMELINE
                );
            }
            let ti = find_track_idx(doc, &track_id)?;
            ensure_unlocked(&doc.tracks[ti])?;
            if doc
                .tracks
                .iter()
                .any(|t| t.items.iter().any(|x| x.id == item.id))
            {
                bail!("[E_DUPLICATE_ID] Duplicate item id '{}'", item.id);
            }
            item.track_id = track_id.clone();
            let iid = item.id.clone();
            doc.tracks[ti].items.push(item);
            doc.tracks[ti].items.sort_by_key(|x| x.start_us);
            inv.push(TimelineOp::DeleteItem {
                item_id: iid,
                ripple: false,
            });
        }
        TimelineOp::MoveItem {
            item_id,
            to_track_id,
            new_start_us,
            mark_user_modified,
        } => {
            if new_start_us < 0 {
                bail!("[E_INVALID_TIMING] new_start_us must be non-negative");
            }
            let (from_ti, from_ii) = find_item_pos(doc, &item_id)?;
            ensure_unlocked(&doc.tracks[from_ti])?;
            let to_ti = find_track_idx(doc, &to_track_id)?;
            ensure_unlocked(&doc.tracks[to_ti])?;
            let old_track_id = doc.tracks[from_ti].id.clone();
            let old_start_us = doc.tracks[from_ti].items[from_ii].start_us;
            let old_mod = doc.tracks[from_ti].items[from_ii].flags.user_modified;
            let mut moved = doc.tracks[from_ti].items.remove(from_ii);
            moved.start_us = new_start_us;
            moved.track_id = to_track_id;
            moved.flags.user_modified = mark_user_modified.unwrap_or(true);
            doc.tracks[to_ti].items.push(moved);
            doc.tracks[to_ti].items.sort_by_key(|x| x.start_us);
            inv.push(TimelineOp::MoveItem {
                item_id,
                to_track_id: old_track_id,
                new_start_us: old_start_us,
                mark_user_modified: Some(old_mod),
            });
        }
        TimelineOp::TrimItem {
            item_id,
            new_start_us,
            new_duration_us,
            new_source_in_us,
            new_source_out_us,
            sync_captions,
            mark_user_modified,
        } => {
            if new_start_us < 0 || new_duration_us <= 0 {
                bail!("[E_INVALID_TIMING] Invalid trim timing");
            }
            if new_source_in_us < 0 || new_source_out_us < new_source_in_us {
                bail!("[E_INVALID_BOUNDS] Invalid trim source bounds");
            }
            let (ti, ii) = find_item_pos(doc, &item_id)?;
            ensure_unlocked(&doc.tracks[ti])?;
            let old = doc.tracks[ti].items[ii].clone();
            if let Some(ref aid) = old.asset_id {
                if let Some(asset) = doc.assets.iter().find(|a| &a.id == aid) {
                    if (asset.kind == "video" || asset.kind == "audio")
                        && asset.duration_us > 0
                        && new_source_out_us > asset.duration_us
                    {
                        bail!(
                            "[E_INVALID_BOUNDS] Trim source_out_us exceeds source asset duration"
                        );
                    }
                }
            }
            let old_end = old.start_us + old.duration_us;
            let new_end = new_start_us + new_duration_us;
            let is_main_video =
                doc.tracks[ti].track_type == TrackType::Video && doc.tracks[ti].magnetic;

            let mut post_inv: Vec<TimelineOp> = Vec::new();
            if sync_captions && is_main_video {
                for ct in doc
                    .tracks
                    .iter_mut()
                    .filter(|t| t.track_type == TrackType::Caption && !t.locked)
                {
                    let old_caps = ct.captions.clone();
                    let mut next_caps = Vec::with_capacity(old_caps.len());
                    for cap in &old_caps {
                        if cap.end_us <= old.start_us || cap.start_us >= old_end {
                            next_caps.push(cap.clone());
                            continue;
                        }
                        let cs = cap.start_us.max(new_start_us);
                        let ce = cap.end_us.min(new_end);
                        if ce <= cs {
                            post_inv.push(TimelineOp::AddCaptionSegment {
                                track_id: ct.id.clone(),
                                segment: cap.clone(),
                            });
                        } else if cs != cap.start_us || ce != cap.end_us {
                            post_inv.push(TimelineOp::ReplaceCaptionSegment {
                                track_id: ct.id.clone(),
                                segment: cap.clone(),
                            });
                            let mut trimmed_cap = cap.clone();
                            trimmed_cap.words =
                                retime_words(&cap.words, cap.start_us, cap.end_us, cs, ce);
                            trimmed_cap.start_us = cs;
                            trimmed_cap.end_us = ce;
                            trimmed_cap.flags.user_modified = true;
                            next_caps.push(trimmed_cap);
                        } else {
                            next_caps.push(cap.clone());
                        }
                    }
                    ct.captions = next_caps;
                }
            }

            {
                let it = &mut doc.tracks[ti].items[ii];
                it.start_us = new_start_us;
                it.duration_us = new_duration_us;
                it.source_in_us = new_source_in_us;
                it.source_out_us = new_source_out_us;
                it.flags.user_modified = mark_user_modified.unwrap_or(true);
            }
            doc.tracks[ti].items.sort_by_key(|x| x.start_us);
            inv.push(TimelineOp::TrimItem {
                item_id,
                new_start_us: old.start_us,
                new_duration_us: old.duration_us,
                new_source_in_us: old.source_in_us,
                new_source_out_us: old.source_out_us,
                sync_captions: false,
                mark_user_modified: Some(old.flags.user_modified),
            });
            inv.extend(post_inv);
        }
        TimelineOp::SplitItem {
            item_id,
            split_us,
            new_right_id,
        } => {
            if doc
                .tracks
                .iter()
                .any(|t| t.items.iter().any(|x| x.id == new_right_id))
            {
                bail!(
                    "[E_DUPLICATE_ID] Duplicate right item id '{}'",
                    new_right_id
                );
            }
            if total_items_count(doc) >= MAX_ITEMS_PER_TIMELINE {
                bail!("[E_LIMIT_EXCEEDED] Maximum items per timeline reached");
            }
            let (ti, ii) = find_item_pos(doc, &item_id)?;
            ensure_unlocked(&doc.tracks[ti])?;
            let orig = doc.tracks[ti].items[ii].clone();
            if split_us <= orig.start_us || split_us >= orig.start_us + orig.duration_us {
                bail!("[E_INVALID_TIMING] split_us must fall strictly inside item range");
            }
            let left_dur = split_us - orig.start_us;
            let right_dur = orig.duration_us - left_dur;
            let src_span = (orig.source_out_us - orig.source_in_us) as i128;
            let mid_src = orig.source_in_us
                + ((left_dur as i128 * src_span) / orig.duration_us as i128) as i64;

            let mut right = orig.clone();
            right.id = new_right_id.clone();
            right.start_us = split_us;
            right.duration_us = right_dur;
            right.source_in_us = mid_src;
            right.flags.user_modified = true;

            {
                let left = &mut doc.tracks[ti].items[ii];
                left.duration_us = left_dur;
                left.source_out_us = mid_src;
                left.flags.user_modified = true;
            }
            doc.tracks[ti].items.push(right);
            doc.tracks[ti].items.sort_by_key(|x| x.start_us);

            inv.push(TimelineOp::TrimItem {
                item_id: orig.id,
                new_start_us: orig.start_us,
                new_duration_us: orig.duration_us,
                new_source_in_us: orig.source_in_us,
                new_source_out_us: orig.source_out_us,
                sync_captions: false,
                mark_user_modified: Some(orig.flags.user_modified),
            });
            inv.push(TimelineOp::DeleteItem {
                item_id: new_right_id,
                ripple: false,
            });
        }
        TimelineOp::DeleteItem { item_id, ripple } => {
            let (ti, ii) = find_item_pos(doc, &item_id)?;
            ensure_unlocked(&doc.tracks[ti])?;
            let removed = doc.tracks[ti].items.remove(ii);
            let removed_end = removed.start_us + removed.duration_us;
            let is_main_video =
                doc.tracks[ti].track_type == TrackType::Video && doc.tracks[ti].magnetic;

            let mut reverse_shifts: Vec<TimelineOp> = Vec::new();
            if ripple {
                let shift = removed.duration_us;
                let cur_track_id = doc.tracks[ti].id.clone();
                for it in &mut doc.tracks[ti].items {
                    if it.start_us >= removed_end {
                        let old_start = it.start_us;
                        let old_mod = it.flags.user_modified;
                        it.start_us -= shift;
                        reverse_shifts.push(TimelineOp::MoveItem {
                            item_id: it.id.clone(),
                            to_track_id: cur_track_id.clone(),
                            new_start_us: old_start,
                            mark_user_modified: Some(old_mod),
                        });
                    }
                }
                if is_main_video {
                    for ct in doc
                        .tracks
                        .iter_mut()
                        .filter(|t| t.track_type == TrackType::Caption && !t.locked)
                    {
                        for cap in &mut ct.captions {
                            if cap.start_us >= removed_end {
                                let old_s = cap.start_us;
                                let old_e = cap.end_us;
                                reverse_shifts.push(TimelineOp::ReplaceCaptionSegment {
                                    track_id: ct.id.clone(),
                                    segment: cap.clone(),
                                });
                                cap.words = retime_words(
                                    &cap.words,
                                    old_s,
                                    old_e,
                                    old_s - shift,
                                    old_e - shift,
                                );
                                cap.start_us -= shift;
                                cap.end_us -= shift;
                            }
                        }
                    }
                }
            }
            inv.push(TimelineOp::AddItem {
                track_id: doc.tracks[ti].id.clone(),
                item: removed,
            });
            reverse_shifts.reverse();
            inv.extend(reverse_shifts);
        }
        TimelineOp::DuplicateItem {
            item_id,
            new_item_id,
            offset_us,
        } => {
            if total_items_count(doc) >= MAX_ITEMS_PER_TIMELINE {
                bail!("[E_LIMIT_EXCEEDED] Maximum items per timeline reached");
            }
            let (ti, ii) = find_item_pos(doc, &item_id)?;
            ensure_unlocked(&doc.tracks[ti])?;
            let mut copy = doc.tracks[ti].items[ii].clone();
            let track_id = doc.tracks[ti].id.clone();
            copy.id = new_item_id.clone();
            copy.start_us = (copy.start_us + offset_us).max(0);
            copy.flags.user_modified = true;
            if doc
                .tracks
                .iter()
                .any(|t| t.items.iter().any(|x| x.id == new_item_id))
            {
                bail!("[E_DUPLICATE_ID] Duplicate item id '{}'", new_item_id);
            }
            doc.tracks[ti].items.push(copy);
            doc.tracks[ti].items.sort_by_key(|x| x.start_us);
            let _ = track_id;
            inv.push(TimelineOp::DeleteItem {
                item_id: new_item_id,
                ripple: false,
            });
        }
        TimelineOp::SetItemProps {
            item_id,
            opacity,
            transform,
            text,
            style,
            mark_user_modified,
        } => {
            let (ti, ii) = find_item_pos(doc, &item_id)?;
            ensure_unlocked(&doc.tracks[ti])?;
            let it = &mut doc.tracks[ti].items[ii];
            let prev_opacity = it.opacity;
            let prev_transform = it.transform.clone();
            let prev_text = it.text.clone();
            let prev_style = it.style.clone();
            let prev_mod = it.flags.user_modified;

            if let Some(opac) = opacity {
                if !(0.0..=1.0).contains(&opac) {
                    bail!("[E_INVALID_BOUNDS] Opacity out of bounds 0..1");
                }
                it.opacity = opac;
            }
            if let Some(tr) = transform {
                it.transform = tr;
            }
            if let Some(tx) = text {
                it.text = tx;
            }
            if let Some(st) = style {
                it.style = st;
            }
            it.flags.user_modified = mark_user_modified.unwrap_or(true);
            inv.push(TimelineOp::SetItemProps {
                item_id,
                opacity: Some(prev_opacity),
                transform: Some(prev_transform),
                text: Some(prev_text),
                style: Some(prev_style),
                mark_user_modified: Some(prev_mod),
            });
        }
        TimelineOp::SetSpeed {
            item_id,
            speed,
            new_duration_us,
            mark_user_modified,
        } => {
            if !(0.1..=16.0).contains(&speed) {
                bail!("[E_INVALID_BOUNDS] Speed out of range 0.1..16.0");
            }
            let (ti, ii) = find_item_pos(doc, &item_id)?;
            ensure_unlocked(&doc.tracks[ti])?;
            let it = &mut doc.tracks[ti].items[ii];
            let old_speed = it.speed;
            let old_dur = it.duration_us;
            let old_mod = it.flags.user_modified;
            it.speed = speed;
            if let Some(nd) = new_duration_us {
                if nd <= 0 {
                    bail!("[E_INVALID_TIMING] Duration must be positive");
                }
                it.duration_us = nd;
            } else {
                let src_span = (it.source_out_us - it.source_in_us).max(1) as f64;
                it.duration_us = ((src_span / speed).round() as i64).max(1);
            }
            it.flags.user_modified = mark_user_modified.unwrap_or(true);
            inv.push(TimelineOp::SetSpeed {
                item_id,
                speed: old_speed,
                new_duration_us: Some(old_dur),
                mark_user_modified: Some(old_mod),
            });
        }
        TimelineOp::SetVolume {
            item_id,
            volume,
            fade_in_us,
            fade_out_us,
            mark_user_modified,
        } => {
            if !(0.0..=4.0).contains(&volume) || fade_in_us < 0 || fade_out_us < 0 {
                bail!("[E_INVALID_BOUNDS] Invalid volume/fade values");
            }
            let (ti, ii) = find_item_pos(doc, &item_id)?;
            ensure_unlocked(&doc.tracks[ti])?;
            let it = &mut doc.tracks[ti].items[ii];
            let old_v = it.volume;
            let old_fi = it.fade_in_us;
            let old_fo = it.fade_out_us;
            let old_mod = it.flags.user_modified;
            it.volume = volume;
            it.fade_in_us = fade_in_us;
            it.fade_out_us = fade_out_us;
            it.flags.user_modified = mark_user_modified.unwrap_or(true);
            inv.push(TimelineOp::SetVolume {
                item_id,
                volume: old_v,
                fade_in_us: old_fi,
                fade_out_us: old_fo,
                mark_user_modified: Some(old_mod),
            });
        }
        TimelineOp::AddTrack { track, index } => {
            if doc.tracks.len() >= MAX_TRACKS_PER_TIMELINE {
                bail!(
                    "[E_LIMIT_EXCEEDED] Maximum tracks per timeline ({}) reached",
                    MAX_TRACKS_PER_TIMELINE
                );
            }
            if doc.tracks.iter().any(|t| t.id == track.id) {
                bail!("[E_DUPLICATE_ID] Duplicate track id '{}'", track.id);
            }
            if track.magnetic && doc.tracks.iter().any(|t| t.magnetic) {
                bail!("[E_MAGNETIC_CONFLICT] Only one magnetic main track permitted");
            }
            let tid = track.id.clone();
            let pos = index.unwrap_or(doc.tracks.len()).min(doc.tracks.len());
            doc.tracks.insert(pos, track);
            inv.push(TimelineOp::RemoveTrack { track_id: tid });
        }
        TimelineOp::RemoveTrack { track_id } => {
            let ti = find_track_idx(doc, &track_id)?;
            ensure_unlocked(&doc.tracks[ti])?;
            let removed = doc.tracks.remove(ti);
            inv.push(TimelineOp::AddTrack {
                track: removed,
                index: Some(ti),
            });
        }
        TimelineOp::ReorderTrack {
            track_id,
            new_order,
        } => {
            let ti = find_track_idx(doc, &track_id)?;
            let old_order = doc.tracks[ti].order;
            doc.tracks[ti].order = new_order;
            doc.tracks.sort_by_key(|t| t.order);
            inv.push(TimelineOp::ReorderTrack {
                track_id,
                new_order: old_order,
            });
        }
        TimelineOp::ToggleTrack {
            track_id,
            muted,
            locked,
            hidden,
            magnetic,
        } => {
            let ti = find_track_idx(doc, &track_id)?;
            let old_muted = doc.tracks[ti].muted;
            let old_locked = doc.tracks[ti].locked;
            let old_hidden = doc.tracks[ti].hidden;
            let old_magnetic = doc.tracks[ti].magnetic;

            let mut prev_mag_track: Option<String> = None;
            if magnetic == Some(true) {
                for t in &mut doc.tracks {
                    if t.id != track_id && t.magnetic {
                        t.magnetic = false;
                        prev_mag_track = Some(t.id.clone());
                    }
                }
            }
            if let Some(m) = muted {
                doc.tracks[ti].muted = m;
            }
            if let Some(l) = locked {
                doc.tracks[ti].locked = l;
            }
            if let Some(h) = hidden {
                doc.tracks[ti].hidden = h;
            }
            if let Some(mag) = magnetic {
                doc.tracks[ti].magnetic = mag;
            }
            inv.push(TimelineOp::ToggleTrack {
                track_id,
                muted: Some(old_muted),
                locked: Some(old_locked),
                hidden: Some(old_hidden),
                magnetic: Some(old_magnetic),
            });
            if let Some(pm) = prev_mag_track {
                inv.push(TimelineOp::ToggleTrack {
                    track_id: pm,
                    muted: None,
                    locked: None,
                    hidden: None,
                    magnetic: Some(true),
                });
            }
        }
        TimelineOp::AddCaptionSegment { track_id, segment } => {
            if segment.start_us < 0 || segment.end_us <= segment.start_us {
                bail!("[E_INVALID_TIMING] Invalid caption timing");
            }
            if total_captions_count(doc) >= MAX_CAPTIONS_PER_TIMELINE {
                bail!(
                    "[E_LIMIT_EXCEEDED] Maximum captions per timeline ({}) reached",
                    MAX_CAPTIONS_PER_TIMELINE
                );
            }
            let ti = find_track_idx(doc, &track_id)?;
            ensure_unlocked(&doc.tracks[ti])?;
            if doc.tracks[ti].captions.iter().any(|c| c.id == segment.id) {
                bail!("[E_DUPLICATE_ID] Duplicate caption id '{}'", segment.id);
            }
            let sid = segment.id.clone();
            doc.tracks[ti].captions.push(segment);
            doc.tracks[ti].captions.sort_by_key(|c| c.start_us);
            inv.push(TimelineOp::DeleteCaptionSegment {
                track_id,
                segment_id: sid,
            });
        }
        TimelineOp::DeleteCaptionSegment {
            track_id,
            segment_id,
        } => {
            let ti = find_track_idx(doc, &track_id)?;
            ensure_unlocked(&doc.tracks[ti])?;
            let ci = doc.tracks[ti]
                .captions
                .iter()
                .position(|c| c.id == segment_id)
                .ok_or_else(|| {
                    anyhow::anyhow!("[E_CAPTION_NOT_FOUND] Caption '{}' not found", segment_id)
                })?;
            let removed = doc.tracks[ti].captions.remove(ci);
            inv.push(TimelineOp::AddCaptionSegment {
                track_id,
                segment: removed,
            });
        }
        TimelineOp::ReplaceCaptionSegment { track_id, segment } => {
            let ti = find_track_idx(doc, &track_id)?;
            ensure_unlocked(&doc.tracks[ti])?;
            let ci = doc.tracks[ti]
                .captions
                .iter()
                .position(|c| c.id == segment.id)
                .ok_or_else(|| {
                    anyhow::anyhow!("[E_CAPTION_NOT_FOUND] Caption '{}' not found", segment.id)
                })?;
            let old = doc.tracks[ti].captions[ci].clone();
            doc.tracks[ti].captions[ci] = segment;
            doc.tracks[ti].captions.sort_by_key(|c| c.start_us);
            inv.push(TimelineOp::ReplaceCaptionSegment {
                track_id,
                segment: old,
            });
        }
        TimelineOp::EditCaptionText {
            track_id,
            segment_id,
            new_text,
        } => {
            let ti = find_track_idx(doc, &track_id)?;
            ensure_unlocked(&doc.tracks[ti])?;
            let ci = doc.tracks[ti]
                .captions
                .iter()
                .position(|c| c.id == segment_id)
                .ok_or_else(|| {
                    anyhow::anyhow!("[E_CAPTION_NOT_FOUND] Caption '{}' not found", segment_id)
                })?;
            let old = doc.tracks[ti].captions[ci].clone();
            let words = redistribute_caption_words(old.start_us, old.end_us, &new_text);
            doc.tracks[ti].captions[ci].words = words;
            doc.tracks[ti].captions[ci].flags.user_modified = true;
            inv.push(TimelineOp::ReplaceCaptionSegment {
                track_id,
                segment: old,
            });
        }
        TimelineOp::RetimeCaption {
            track_id,
            segment_id,
            new_start_us,
            new_end_us,
        } => {
            if new_start_us < 0 || new_end_us <= new_start_us {
                bail!("[E_INVALID_TIMING] Invalid caption retime bounds");
            }
            let ti = find_track_idx(doc, &track_id)?;
            ensure_unlocked(&doc.tracks[ti])?;
            let ci = doc.tracks[ti]
                .captions
                .iter()
                .position(|c| c.id == segment_id)
                .ok_or_else(|| {
                    anyhow::anyhow!("[E_CAPTION_NOT_FOUND] Caption '{}' not found", segment_id)
                })?;
            let old = doc.tracks[ti].captions[ci].clone();
            let new_words = retime_words(
                &old.words,
                old.start_us,
                old.end_us,
                new_start_us,
                new_end_us,
            );
            doc.tracks[ti].captions[ci].start_us = new_start_us;
            doc.tracks[ti].captions[ci].end_us = new_end_us;
            doc.tracks[ti].captions[ci].words = new_words;
            doc.tracks[ti].captions[ci].flags.user_modified = true;
            doc.tracks[ti].captions.sort_by_key(|c| c.start_us);
            inv.push(TimelineOp::ReplaceCaptionSegment {
                track_id,
                segment: old,
            });
        }
        TimelineOp::SplitCaption {
            track_id,
            segment_id,
            word_index,
            new_segment_id,
        } => {
            if total_captions_count(doc) >= MAX_CAPTIONS_PER_TIMELINE {
                bail!("[E_LIMIT_EXCEEDED] Maximum captions per timeline reached");
            }
            let ti = find_track_idx(doc, &track_id)?;
            ensure_unlocked(&doc.tracks[ti])?;
            let ci = doc.tracks[ti]
                .captions
                .iter()
                .position(|c| c.id == segment_id)
                .ok_or_else(|| {
                    anyhow::anyhow!("[E_CAPTION_NOT_FOUND] Caption '{}' not found", segment_id)
                })?;
            let old = doc.tracks[ti].captions[ci].clone();
            if word_index == 0 || word_index >= old.words.len() {
                bail!("[E_INVALID_TIMING] word_index out of bounds for split_caption");
            }
            let split_t = old.words[word_index].start_us;
            let mut left = old.clone();
            left.end_us = split_t.max(left.start_us + 1);
            left.words = old.words[..word_index].to_vec();
            left.flags.user_modified = true;

            let right = CaptionSegment {
                id: new_segment_id.clone(),
                start_us: left.end_us,
                end_us: old.end_us.max(left.end_us + 1),
                words: old.words[word_index..].to_vec(),
                speaker: old.speaker.clone(),
                style_override: old.style_override.clone(),
                flags: super::schema::ItemFlags {
                    ai_generated: old.flags.ai_generated,
                    user_modified: true,
                },
            };
            doc.tracks[ti].captions[ci] = left;
            doc.tracks[ti].captions.push(right);
            doc.tracks[ti].captions.sort_by_key(|c| c.start_us);

            inv.push(TimelineOp::ReplaceCaptionSegment {
                track_id: track_id.clone(),
                segment: old,
            });
            inv.push(TimelineOp::DeleteCaptionSegment {
                track_id,
                segment_id: new_segment_id,
            });
        }
        TimelineOp::MergeCaption {
            track_id,
            segment_id,
            next_segment_id,
        } => {
            let ti = find_track_idx(doc, &track_id)?;
            ensure_unlocked(&doc.tracks[ti])?;
            let ci = doc.tracks[ti]
                .captions
                .iter()
                .position(|c| c.id == segment_id)
                .ok_or_else(|| {
                    anyhow::anyhow!("[E_CAPTION_NOT_FOUND] Caption '{}' not found", segment_id)
                })?;
            let ni = doc.tracks[ti]
                .captions
                .iter()
                .position(|c| c.id == next_segment_id)
                .ok_or_else(|| {
                    anyhow::anyhow!(
                        "[E_CAPTION_NOT_FOUND] Next caption '{}' not found",
                        next_segment_id
                    )
                })?;
            if ci == ni {
                bail!("[E_INVALID_SCOPE] Cannot merge caption with itself");
            }
            let old_first = doc.tracks[ti].captions[ci].clone();
            let old_second = doc.tracks[ti].captions[ni].clone();
            let mut merged = old_first.clone();
            merged.start_us = old_first.start_us.min(old_second.start_us);
            merged.end_us = old_first.end_us.max(old_second.end_us);
            merged.words.extend(old_second.words.clone());
            merged.words.sort_by_key(|w| w.start_us);
            merged.flags.user_modified = true;

            doc.tracks[ti].captions[ci] = merged;
            doc.tracks[ti].captions.remove(ni);

            inv.push(TimelineOp::AddCaptionSegment {
                track_id: track_id.clone(),
                segment: old_second,
            });
            inv.push(TimelineOp::ReplaceCaptionSegment {
                track_id,
                segment: old_first,
            });
        }
        TimelineOp::SetCaptionStyle {
            scope,
            track_id,
            segment_id,
            speaker,
            style,
            mark_user_modified,
        } => match scope.as_str() {
            "all" => {
                let old_val = serde_json::to_value(&doc.caption_style_default)?;
                let updated: CaptionStyle = serde_json::from_value(style)?;
                doc.caption_style_default = updated;
                inv.push(TimelineOp::SetCaptionStyle {
                    scope: "all".into(),
                    track_id: None,
                    segment_id: None,
                    speaker: None,
                    style: old_val,
                    mark_user_modified: None,
                });
            }
            "segment" => {
                let tid = track_id
                    .ok_or_else(|| anyhow::anyhow!("[E_INVALID_SCOPE] track_id required"))?;
                let sid = segment_id
                    .ok_or_else(|| anyhow::anyhow!("[E_INVALID_SCOPE] segment_id required"))?;
                let ti = find_track_idx(doc, &tid)?;
                let ci = doc.tracks[ti]
                    .captions
                    .iter()
                    .position(|c| c.id == sid)
                    .ok_or_else(|| {
                        anyhow::anyhow!("[E_CAPTION_NOT_FOUND] Caption '{}' not found", sid)
                    })?;
                let old_ov = doc.tracks[ti].captions[ci]
                    .style_override
                    .clone()
                    .unwrap_or(Value::Null);
                let old_mod = doc.tracks[ti].captions[ci].flags.user_modified;
                doc.tracks[ti].captions[ci].style_override =
                    if style.is_null() { None } else { Some(style) };
                doc.tracks[ti].captions[ci].flags.user_modified =
                    mark_user_modified.unwrap_or(true);
                inv.push(TimelineOp::SetCaptionStyle {
                    scope: "segment".into(),
                    track_id: Some(tid),
                    segment_id: Some(sid),
                    speaker: None,
                    style: old_ov,
                    mark_user_modified: Some(old_mod),
                });
            }
            "speaker" => {
                let spk =
                    speaker.ok_or_else(|| anyhow::anyhow!("[E_INVALID_SCOPE] speaker required"))?;
                let prev = doc.caption_style_default.speaker_colors.get(&spk).cloned();
                if let Some(color) = style.as_str() {
                    doc.caption_style_default
                        .speaker_colors
                        .insert(spk.clone(), color.to_string());
                } else {
                    doc.caption_style_default.speaker_colors.remove(&spk);
                }
                inv.push(TimelineOp::SetCaptionStyle {
                    scope: "speaker".into(),
                    track_id: None,
                    segment_id: None,
                    speaker: Some(spk),
                    style: prev.map(Value::String).unwrap_or(Value::Null),
                    mark_user_modified: None,
                });
            }
            other => bail!(
                "[E_INVALID_SCOPE] Invalid set_caption_style scope '{}'",
                other
            ),
        },
        TimelineOp::AddAsset { asset } => {
            if doc.assets.iter().any(|a| a.id == asset.id) {
                bail!("[E_DUPLICATE_ID] Duplicate asset id '{}'", asset.id);
            }
            let aid = asset.id.clone();
            doc.assets.push(asset);
            inv.push(TimelineOp::RemoveAsset { asset_id: aid });
        }
        TimelineOp::RemoveAsset { asset_id } => {
            let ai = doc
                .assets
                .iter()
                .position(|a| a.id == asset_id)
                .ok_or_else(|| {
                    anyhow::anyhow!("[E_ASSET_NOT_FOUND] Asset '{}' not found", asset_id)
                })?;
            let removed = doc.assets.remove(ai);
            inv.push(TimelineOp::AddAsset { asset: removed });
        }
        TimelineOp::ReplaceAsset {
            item_id,
            new_asset_id,
            preserve_user_modified,
        } => {
            let (ti, ii) = find_item_pos(doc, &item_id)?;
            ensure_unlocked(&doc.tracks[ti])?;
            let it = &mut doc.tracks[ti].items[ii];
            let old_asset = it.asset_id.clone();
            let old_mod = it.flags.user_modified;
            it.asset_id = new_asset_id;
            it.flags.user_modified = preserve_user_modified.unwrap_or(true);
            inv.push(TimelineOp::ReplaceAsset {
                item_id,
                new_asset_id: old_asset,
                preserve_user_modified: Some(old_mod),
            });
        }
        TimelineOp::AddTransition {
            item_id,
            transition_in,
            mark_user_modified,
        } => {
            let (ti, ii) = find_item_pos(doc, &item_id)?;
            ensure_unlocked(&doc.tracks[ti])?;
            let it = &mut doc.tracks[ti].items[ii];
            let old_tr = it.transition_in.clone();
            let old_mod = it.flags.user_modified;
            it.transition_in = transition_in;
            it.flags.user_modified = mark_user_modified.unwrap_or(true);
            inv.push(TimelineOp::AddTransition {
                item_id,
                transition_in: old_tr,
                mark_user_modified: Some(old_mod),
            });
        }
        TimelineOp::SetKeyframes {
            item_id,
            keyframes,
            preserve_user_modified,
        } => {
            let (ti, ii) = find_item_pos(doc, &item_id)?;
            ensure_unlocked(&doc.tracks[ti])?;
            let it = &mut doc.tracks[ti].items[ii];
            let old_kf = it.keyframes.clone();
            let old_mod = it.flags.user_modified;
            it.keyframes = keyframes;
            it.flags.user_modified = preserve_user_modified.unwrap_or(true);
            inv.push(TimelineOp::SetKeyframes {
                item_id,
                keyframes: old_kf,
                preserve_user_modified: Some(old_mod),
            });
        }
        TimelineOp::AddMarker { marker } => {
            if marker.time_us < 0 {
                bail!("[E_INVALID_TIMING] Marker time_us must be non-negative");
            }
            if doc.markers.iter().any(|m| m.id == marker.id) {
                bail!("[E_DUPLICATE_ID] Duplicate marker id '{}'", marker.id);
            }
            let mid = marker.id.clone();
            doc.markers.push(marker);
            doc.markers.sort_by_key(|m| m.time_us);
            inv.push(TimelineOp::RemoveMarker { marker_id: mid });
        }
        TimelineOp::RemoveMarker { marker_id } => {
            let mi = doc
                .markers
                .iter()
                .position(|m| m.id == marker_id)
                .ok_or_else(|| {
                    anyhow::anyhow!("[E_MARKER_NOT_FOUND] Marker '{}' not found", marker_id)
                })?;
            let removed = doc.markers.remove(mi);
            inv.push(TimelineOp::AddMarker { marker: removed });
        }
        TimelineOp::LinkAudio {
            item_ids,
            linked_group,
        } => {
            let grp = linked_group.unwrap_or_else(|| format!("grp-{}", item_ids.join("-")));
            let mut prev_groups: Vec<(String, Option<String>)> = Vec::new();
            for iid in &item_ids {
                let (ti, ii) = find_item_pos(doc, iid)?;
                prev_groups.push((iid.clone(), doc.tracks[ti].items[ii].linked_group.clone()));
                doc.tracks[ti].items[ii].linked_group = Some(grp.clone());
            }
            for (iid, og) in prev_groups {
                if let Some(g) = og {
                    inv.push(TimelineOp::LinkAudio {
                        item_ids: vec![iid],
                        linked_group: Some(g),
                    });
                } else {
                    inv.push(TimelineOp::UnlinkAudio {
                        item_ids: vec![iid],
                    });
                }
            }
        }
        TimelineOp::UnlinkAudio { item_ids } => {
            for iid in &item_ids {
                let (ti, ii) = find_item_pos(doc, iid)?;
                if let Some(og) = doc.tracks[ti].items[ii].linked_group.take() {
                    inv.push(TimelineOp::LinkAudio {
                        item_ids: vec![iid.clone()],
                        linked_group: Some(og),
                    });
                }
            }
        }
    }
    doc.duration_us = compute_duration_us(doc);
    Ok(inv)
}

/// Atomically apply a batch of ops with optimistic concurrency check (`expected_revision`).
/// Rolls back cleanly if any op fails validation.
pub fn apply_batch(
    doc: &mut Timeline,
    expected_revision: Option<i64>,
    ops: Vec<TimelineOp>,
) -> Result<AppliedBatch> {
    if ops.len() > MAX_OPS_PER_BATCH {
        bail!(
            "[E_LIMIT_EXCEEDED] Too many ops in single request ({} > {})",
            ops.len(),
            MAX_OPS_PER_BATCH
        );
    }
    if let Some(exp) = expected_revision {
        if doc.revision != exp {
            bail!(
                "[E_REV_CONFLICT] Revision conflict: expected revision {}, current revision {}",
                exp,
                doc.revision
            );
        }
    }
    let backup = doc.clone();
    let mut all_inverses: Vec<TimelineOp> = Vec::new();
    for op in ops {
        match apply_op(doc, op) {
            Ok(mut invs) => {
                // Reverse the per-op inverses as we prepend them cleanly
                invs.reverse();
                for x in invs {
                    all_inverses.push(x);
                }
            }
            Err(e) => {
                *doc = backup;
                return Err(e);
            }
        }
    }
    all_inverses.reverse();
    doc.revision += 1;
    doc.duration_us = compute_duration_us(doc);
    Ok(AppliedBatch {
        revision: doc.revision,
        inverse_ops: all_inverses,
    })
}

/// Merge policy: "Regenerate with AI" updates only items/captions with `flags.user_modified == false`,
/// keeping every manual user edit intact.
pub fn regenerate_ai_preserving_user(doc: &mut Timeline, fresh_ai: &Timeline) -> usize {
    let mut updated = 0usize;
    for fresh_track in &fresh_ai.tracks {
        if let Some(target_track) = doc.tracks.iter_mut().find(|t| t.id == fresh_track.id) {
            target_track.items.retain(|it| it.flags.user_modified);
            for fit in &fresh_track.items {
                if !target_track.items.iter().any(|u| u.id == fit.id) {
                    target_track.items.push(fit.clone());
                    updated += 1;
                }
            }
            target_track.items.sort_by_key(|x| x.start_us);

            target_track.captions.retain(|c| c.flags.user_modified);
            for fcap in &fresh_track.captions {
                if !target_track.captions.iter().any(|u| u.id == fcap.id) {
                    target_track.captions.push(fcap.clone());
                    updated += 1;
                }
            }
            target_track.captions.sort_by_key(|c| c.start_us);
        } else {
            doc.tracks.push(fresh_track.clone());
            updated += fresh_track.items.len() + fresh_track.captions.len();
        }
    }
    doc.duration_us = compute_duration_us(doc);
    doc.revision += 1;
    updated
}

#[cfg(test)]
mod tests {
    use super::super::schema::{
        escape_ass_text, upgrade_v0_to_v1, Canvas, CaptionStyle, ItemFlags, Timeline, Track,
    };
    use super::*;

    #[derive(Deserialize)]
    struct VectorCase {
        name: String,
        initial: Timeline,
        ops: Vec<TimelineOp>,
        expected: Option<Timeline>,
        expect_error: Option<bool>,
    }

    fn content_eq(a: &Timeline, b: &Timeline) -> bool {
        let mut ca = a.clone();
        let mut cb = b.clone();
        ca.revision = 0;
        cb.revision = 0;
        ca == cb
    }

    #[test]
    fn shared_golden_vectors_pass_and_undo_cleanly() {
        let manifest_dir = env!("CARGO_MANIFEST_DIR");
        let vec_dir = std::path::Path::new(manifest_dir)
            .join("..")
            .join("..")
            .join("..")
            .join("tests")
            .join("timeline-vectors");
        if !vec_dir.exists() {
            return;
        }
        let mut count = 0usize;
        for entry in std::fs::read_dir(&vec_dir).unwrap() {
            let p = entry.unwrap().path();
            if p.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let raw = std::fs::read_to_string(&p).unwrap();
            let v: Value = serde_json::from_str(&raw).unwrap();
            if let Some(arr) = v.get("cases").and_then(|x| x.as_array()) {
                for cval in arr {
                    let case: VectorCase = serde_json::from_value(cval.clone()).unwrap();
                    count += 1;
                    let mut doc = case.initial.clone();
                    let res = apply_batch(&mut doc, Some(case.initial.revision), case.ops.clone());
                    if case.expect_error.unwrap_or(false) {
                        assert!(res.is_err(), "Vector '{}' expected error", case.name);
                        assert_eq!(doc, case.initial, "Rollback failed on '{}'", case.name);
                    } else {
                        let batch =
                            res.unwrap_or_else(|e| panic!("Vector '{}' failed: {}", case.name, e));
                        if let Some(exp) = case.expected {
                            assert!(
                                content_eq(&doc, &exp),
                                "Vector '{}' mismatch:\ngot:  {:#?}\nwant: {:#?}",
                                case.name,
                                doc,
                                exp
                            );
                        }
                        // Apply inverse ops -> must return exact initial document!
                        let cur_rev = doc.revision;
                        apply_batch(&mut doc, Some(cur_rev), batch.inverse_ops).unwrap_or_else(
                            |e| panic!("Undo vector '{}' failed: {}", case.name, e),
                        );
                        assert!(
                            content_eq(&doc, &case.initial),
                            "Undo of '{}' did not restore initial document:\ngot:  {:#?}\nwant: {:#?}",
                            case.name,
                            doc,
                            case.initial
                        );
                    }
                }
            }
            if let Some(upgrades) = v.get("upgrade_cases").and_then(|x| x.as_array()) {
                for up in upgrades {
                    let v0 = up.get("v0").unwrap().clone();
                    let expected_v1: Timeline =
                        serde_json::from_value(up.get("v1").unwrap().clone()).unwrap();
                    let got = upgrade_v0_to_v1(v0).unwrap();
                    assert_eq!(got, expected_v1);
                }
            }
        }
        assert!(count >= 1, "Expected shared golden vector cases to run");
    }

    #[test]
    fn randomized_120_op_property_undo_all_returns_exact_initial() {
        let initial = Timeline {
            schema_version: 1,
            id: "tl-prop".into(),
            clip_id: "clip-prop".into(),
            fps: 30.0,
            duration_us: 10_000_000,
            canvas: Canvas {
                w: 1080,
                h: 1920,
                ratio: "9:16".into(),
            },
            tracks: vec![
                Track {
                    id: "v1".into(),
                    track_type: TrackType::Video,
                    order: 0,
                    name: "Video".into(),
                    muted: false,
                    locked: false,
                    hidden: false,
                    magnetic: true,
                    items: vec![Item {
                        id: "item-0".into(),
                        track_id: "v1".into(),
                        start_us: 0,
                        duration_us: 10_000_000,
                        asset_id: Some("asset-1".into()),
                        source_in_us: 0,
                        source_out_us: 10_000_000,
                        speed: 1.0,
                        volume: 1.0,
                        fade_in_us: 0,
                        fade_out_us: 0,
                        opacity: 1.0,
                        transform: Transform::default(),
                        keyframes: Vec::new(),
                        transition_in: None,
                        linked_group: Some("g1".into()),
                        flags: ItemFlags {
                            ai_generated: true,
                            user_modified: false,
                        },
                        text: None,
                        style: None,
                    }],
                    captions: Vec::new(),
                },
                Track {
                    id: "c1".into(),
                    track_type: TrackType::Caption,
                    order: 1,
                    name: "Captions".into(),
                    muted: false,
                    locked: false,
                    hidden: false,
                    magnetic: false,
                    items: Vec::new(),
                    captions: vec![CaptionSegment {
                        id: "cap-0".into(),
                        start_us: 0,
                        end_us: 2_000_000,
                        words: redistribute_caption_words(
                            0,
                            2_000_000,
                            "Hello framely timeline world",
                        ),
                        speaker: Some("S1".into()),
                        style_override: None,
                        flags: ItemFlags {
                            ai_generated: true,
                            user_modified: false,
                        },
                    }],
                },
            ],
            assets: vec![TimelineAsset {
                id: "asset-1".into(),
                kind: "video".into(),
                path_hash: "abc".into(),
                duration_us: 10_000_000,
                size: 1024,
                proxy: None,
                waveform: None,
                thumbs: None,
                license_note: None,
                uploaded_by_user: true,
            }],
            markers: Vec::new(),
            caption_style_default: CaptionStyle::default(),
            revision: 1,
        };

        let mut doc = initial.clone();
        let mut history: Vec<Vec<TimelineOp>> = Vec::new();
        let mut seed: u64 = 0x5EED_CAFE_BABE;
        let mut next_u64 = || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            seed >> 16
        };

        for step in 0..120 {
            let pick = next_u64() % 7;
            let op = match pick {
                0 => TimelineOp::AddMarker {
                    marker: Marker {
                        id: format!("m-{}", step),
                        time_us: (next_u64() % 9_000_000) as i64,
                        label: format!("Beat {}", step),
                        color: None,
                    },
                },
                1 => {
                    let existing_items: Vec<Item> = doc.tracks[0].items.clone();
                    let chosen = &existing_items[(next_u64() as usize) % existing_items.len()];
                    TimelineOp::SetVolume {
                        item_id: chosen.id.clone(),
                        volume: 0.25 + ((next_u64() % 10) as f64) * 0.1,
                        fade_in_us: (next_u64() % 500_000) as i64,
                        fade_out_us: (next_u64() % 500_000) as i64,
                        mark_user_modified: None,
                    }
                }
                2 => {
                    let chosen = &doc.tracks[0].items[0];
                    TimelineOp::DuplicateItem {
                        item_id: chosen.id.clone(),
                        new_item_id: format!("dup-{}", step),
                        offset_us: 100_000,
                    }
                }
                3 => TimelineOp::EditCaptionText {
                    track_id: "c1".into(),
                    segment_id: "cap-0".into(),
                    new_text: format!("Edited line {} words here", step),
                },
                4 => TimelineOp::RetimeCaption {
                    track_id: "c1".into(),
                    segment_id: "cap-0".into(),
                    new_start_us: 100_000 + ((next_u64() % 400_000) as i64),
                    new_end_us: 1_500_000 + ((next_u64() % 500_000) as i64),
                },
                5 => TimelineOp::ToggleTrack {
                    track_id: "c1".into(),
                    muted: Some(step % 2 == 0),
                    locked: None,
                    hidden: Some(step % 3 == 0),
                    magnetic: None,
                },
                _ => {
                    let mut st = serde_json::to_value(&doc.caption_style_default).unwrap();
                    st["font_size"] = Value::from(36 + (step % 20));
                    TimelineOp::SetCaptionStyle {
                        scope: "all".into(),
                        track_id: None,
                        segment_id: None,
                        speaker: None,
                        style: st,
                        mark_user_modified: None,
                    }
                }
            };
            let rev_before = doc.revision;
            let batch = apply_batch(&mut doc, Some(rev_before), vec![op]).unwrap();
            history.push(batch.inverse_ops);
        }

        assert_eq!(doc.revision, 121);
        while let Some(invs) = history.pop() {
            let cur_rev = doc.revision;
            apply_batch(&mut doc, Some(cur_rev), invs).unwrap();
        }
        assert!(
            content_eq(&doc, &initial),
            "Undo-all 120 ops failed to match initial document"
        );
    }

    #[test]
    fn fuzz_ass_escaping_never_leaves_unescaped_braces_or_backslashes() {
        let mut seed: u64 = 0x1234_5678_9ABC_DEF0;
        for i in 0..500 {
            let mut raw = String::new();
            for _ in 0..32 {
                seed = seed
                    .wrapping_mul(2862933555777941757)
                    .wrapping_add(3037000493);
                let idx = (seed >> 24) as usize;
                let choices = [
                    'a', ' ', '{', '}', '\\', '\n', '\r', '\0', '}', 'i', '1', '"', '\'',
                ];
                raw.push(choices[idx % choices.len()]);
            }
            if i == 0 {
                raw = "{\\i1\\pos(0,0)}Injected\\N\0{}".to_string();
            }
            let esc = escape_ass_text(&raw);
            assert!(!esc.contains('{'), "Unescaped '{{' survived in {}", esc);
            assert!(!esc.contains('}'), "Unescaped '}}' survived in {}", esc);
            assert!(!esc.contains('\0'), "Null byte survived in {}", esc);
            assert!(
                !esc.contains('\r') && !esc.contains('\n'),
                "Raw newline survived in {}",
                esc
            );
            // Any backslash allowed is ONLY exact `\N` linebreak
            let without_nl = esc.replace("\\N", "");
            assert!(
                !without_nl.contains('\\'),
                "Unescaped backslash survived in {}",
                esc
            );
        }
    }
}
