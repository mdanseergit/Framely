import type {
  AppliedBatch,
  CaptionSegment,
  CaptionStyle,
  CaptionWord,
  Timeline,
  TimelineOp,
  Track,
} from "./types.ts";

export const MAX_OPS_PER_BATCH = 500;
export const MAX_TRACKS_PER_TIMELINE = 20;
export const MAX_ITEMS_PER_TIMELINE = 5000;
export const MAX_CAPTIONS_PER_TIMELINE = 2000;

export function extractErrorCode(err: unknown): string {
  const msg = err instanceof Error ? err.message : String(err);
  const m = msg.match(/^\[(E_[A-Z0-9_]+)\]/);
  return m ? m[1] : "E_UNKNOWN";
}

function canonicalizeValue(val: unknown): string {
  if (val === null || val === undefined) return "null";
  if (typeof val === "boolean") return val ? "true" : "false";
  if (typeof val === "number") {
    if (!Number.isFinite(val)) return "null";
    if (Math.abs(val - Math.trunc(val)) < 1e-9 && Math.abs(val) < 9e15) {
      return String(Math.trunc(val));
    }
    return val.toFixed(6).replace(/\.?0+$/, "");
  }
  if (typeof val === "string") return JSON.stringify(val);
  if (Array.isArray(val)) {
    return `[${val.map((v) => canonicalizeValue(v)).join(",")}]`;
  }
  if (typeof val === "object") {
    const obj = val as Record<string, unknown>;
    const keys = Object.keys(obj).sort();
    return `{${keys.map((k) => `${JSON.stringify(k)}:${canonicalizeValue(obj[k])}`).join(",")}}`;
  }
  return "null";
}

export function canonicalTimelineJson(doc: Timeline): string {
  const c = cloneDoc(doc);
  c.revision = 0;
  return canonicalizeValue(c);
}

export function cloneDoc(doc: Timeline): Timeline {
  return structuredClone(doc);
}

export function computeDurationUs(doc: Timeline): number {
  let maxEnd = 0;
  for (const t of doc.tracks) {
    for (const it of t.items) {
      maxEnd = Math.max(maxEnd, it.start_us + it.duration_us);
    }
    for (const cap of t.captions) {
      maxEnd = Math.max(maxEnd, cap.end_us);
    }
  }
  return Math.max(0, maxEnd);
}

export function escapeAssText(raw: string): string {
  const cleaned = raw.replace(/\r\n/g, "\n").replace(/\r/g, "\n");
  let out = "";
  for (const ch of cleaned) {
    const code = ch.charCodeAt(0);
    if (ch === "\0" || (code < 32 && ch !== "\n")) continue;
    if (ch === "\n") out += "\\N";
    else if (ch === "\\") out += "\u2216";
    else if (ch === "{") out += "\uFF5B";
    else if (ch === "}") out += "\uFF5D";
    else out += ch;
  }
  return out;
}

export function redistributeCaptionWords(
  startUs: number,
  endUs: number,
  newText: string
): CaptionWord[] {
  const tokens = newText.trim().split(/\s+/).filter(Boolean);
  if (tokens.length === 0 || endUs <= startUs) return [];
  const totalChars = BigInt(
    tokens.reduce((sum, w) => sum + Math.max(1, Array.from(w).length), 0)
  );
  const span = BigInt(endUs - startUs);
  let acc = 0n;
  const words: CaptionWord[] = [];
  for (let i = 0; i < tokens.length; i++) {
    const tok = tokens[i];
    const wChars = BigInt(Math.max(1, Array.from(tok).length));
    const ws = startUs + Number((acc * span) / totalChars);
    acc += wChars;
    const we =
      i + 1 === tokens.length ? endUs : startUs + Number((acc * span) / totalChars);
    words.push({
      text: tok,
      start_us: ws,
      end_us: Math.max(ws, we),
    });
  }
  return words;
}

function retimeWords(
  words: CaptionWord[],
  oldStart: number,
  oldEnd: number,
  newStart: number,
  newEnd: number
): CaptionWord[] {
  const oldSpanNum = Math.max(1, oldEnd - oldStart);
  const oldSpan = BigInt(oldSpanNum);
  const newSpan = BigInt(Math.max(1, newEnd - newStart));
  return words.map((w, i) => {
    const relS = BigInt(Math.max(0, Math.min(oldSpanNum, w.start_us - oldStart)));
    const relE = BigInt(Math.max(0, Math.min(oldSpanNum, w.end_us - oldStart)));
    const ws = i === 0 ? newStart : newStart + Number((relS * newSpan) / oldSpan);
    const we =
      i + 1 === words.length ? newEnd : newStart + Number((relE * newSpan) / oldSpan);
    return {
      text: w.text,
      start_us: ws,
      end_us: Math.max(ws, we),
    };
  });
}

function findItemPos(doc: Timeline, itemId: string): [number, number] {
  for (let ti = 0; ti < doc.tracks.length; ti++) {
    const ii = doc.tracks[ti].items.findIndex((x) => x.id === itemId);
    if (ii !== -1) return [ti, ii];
  }
  throw new Error(`[E_ITEM_NOT_FOUND] Item '${itemId}' not found`);
}

function findTrackIdx(doc: Timeline, trackId: string): number {
  const idx = doc.tracks.findIndex((t) => t.id === trackId);
  if (idx === -1) throw new Error(`[E_TRACK_NOT_FOUND] Track '${trackId}' not found`);
  return idx;
}

function ensureUnlocked(track: Track) {
  if (track.locked) throw new Error(`[E_TRACK_LOCKED] Track '${track.id}' is locked`);
}

function totalItemsCount(doc: Timeline): number {
  return doc.tracks.reduce((acc, t) => acc + t.items.length, 0);
}

function totalCaptionsCount(doc: Timeline): number {
  return doc.tracks.reduce((acc, t) => acc + t.captions.length, 0);
}

export function applyOp(doc: Timeline, op: TimelineOp): TimelineOp[] {
  const inv: TimelineOp[] = [];
  switch (op.op) {
    case "add_item": {
      if (op.item.duration_us <= 0 || op.item.start_us < 0 || op.item.source_in_us < 0 || op.item.source_out_us < op.item.source_in_us) {
        throw new Error("[E_INVALID_TIMING] Invalid item timing");
      }
      if (totalItemsCount(doc) >= MAX_ITEMS_PER_TIMELINE) {
        throw new Error(`[E_LIMIT_EXCEEDED] Maximum items per timeline (${MAX_ITEMS_PER_TIMELINE}) reached`);
      }
      const ti = findTrackIdx(doc, op.track_id);
      ensureUnlocked(doc.tracks[ti]);
      if (doc.tracks.some((t) => t.items.some((x) => x.id === op.item.id))) {
        throw new Error(`[E_DUPLICATE_ID] Duplicate item id '${op.item.id}'`);
      }
      const item = { ...structuredClone(op.item), track_id: op.track_id };
      doc.tracks[ti].items.push(item);
      doc.tracks[ti].items.sort((a, b) => a.start_us - b.start_us);
      inv.push({ op: "delete_item", item_id: item.id, ripple: false });
      break;
    }
    case "move_item": {
      if (op.new_start_us < 0) throw new Error("[E_INVALID_TIMING] new_start_us must be non-negative");
      const [fromTi, fromIi] = findItemPos(doc, op.item_id);
      ensureUnlocked(doc.tracks[fromTi]);
      const toTi = findTrackIdx(doc, op.to_track_id);
      ensureUnlocked(doc.tracks[toTi]);
      const oldTrackId = doc.tracks[fromTi].id;
      const oldStartUs = doc.tracks[fromTi].items[fromIi].start_us;
      const oldMod = doc.tracks[fromTi].items[fromIi].flags.user_modified;
      const [moved] = doc.tracks[fromTi].items.splice(fromIi, 1);
      moved.start_us = op.new_start_us;
      moved.track_id = op.to_track_id;
      moved.flags.user_modified =
        op.mark_user_modified !== undefined && op.mark_user_modified !== null
          ? op.mark_user_modified
          : true;
      doc.tracks[toTi].items.push(moved);
      doc.tracks[toTi].items.sort((a, b) => a.start_us - b.start_us);
      inv.push({
        op: "move_item",
        item_id: op.item_id,
        to_track_id: oldTrackId,
        new_start_us: oldStartUs,
        mark_user_modified: oldMod,
      });
      break;
    }
    case "trim_item": {
      if (op.new_start_us < 0 || op.new_duration_us <= 0) {
        throw new Error("[E_INVALID_TIMING] Invalid trim timing");
      }
      if (op.new_source_in_us < 0 || op.new_source_out_us < op.new_source_in_us) {
        throw new Error("[E_INVALID_BOUNDS] Invalid trim source bounds");
      }
      const [ti, ii] = findItemPos(doc, op.item_id);
      ensureUnlocked(doc.tracks[ti]);
      const old = structuredClone(doc.tracks[ti].items[ii]);
      if (old.asset_id) {
        const asset = doc.assets.find((a) => a.id === old.asset_id);
        if (asset && (asset.kind === "video" || asset.kind === "audio") && asset.duration_us > 0 && op.new_source_out_us > asset.duration_us) {
          throw new Error("[E_INVALID_BOUNDS] Trim source_out_us exceeds source asset duration");
        }
      }
      const oldEnd = old.start_us + old.duration_us;
      const newEnd = op.new_start_us + op.new_duration_us;
      const isMainVideo = doc.tracks[ti].type === "video" && doc.tracks[ti].magnetic;

      const postInv: TimelineOp[] = [];
      if (op.sync_captions && isMainVideo) {
        for (const ct of doc.tracks) {
          if (ct.type !== "caption" || ct.locked) continue;
          const nextCaps: CaptionSegment[] = [];
          for (const cap of ct.captions) {
            if (cap.end_us <= old.start_us || cap.start_us >= oldEnd) {
              nextCaps.push(cap);
              continue;
            }
            const cs = Math.max(cap.start_us, op.new_start_us);
            const ce = Math.min(cap.end_us, newEnd);
            if (ce <= cs) {
              postInv.push({
                op: "add_caption_segment",
                track_id: ct.id,
                segment: structuredClone(cap),
              });
            } else if (cs !== cap.start_us || ce !== cap.end_us) {
              postInv.push({
                op: "replace_caption_segment",
                track_id: ct.id,
                segment: structuredClone(cap),
              });
              const trimmedCap = structuredClone(cap);
              trimmedCap.words = retimeWords(cap.words, cap.start_us, cap.end_us, cs, ce);
              trimmedCap.start_us = cs;
              trimmedCap.end_us = ce;
              trimmedCap.flags.user_modified = true;
              nextCaps.push(trimmedCap);
            } else {
              nextCaps.push(cap);
            }
          }
          ct.captions = nextCaps;
        }
      }

      const it = doc.tracks[ti].items[ii];
      it.start_us = op.new_start_us;
      it.duration_us = op.new_duration_us;
      it.source_in_us = op.new_source_in_us;
      it.source_out_us = op.new_source_out_us;
      it.flags.user_modified =
        op.mark_user_modified !== undefined && op.mark_user_modified !== null
          ? op.mark_user_modified
          : true;
      doc.tracks[ti].items.sort((a, b) => a.start_us - b.start_us);

      inv.push({
        op: "trim_item",
        item_id: op.item_id,
        new_start_us: old.start_us,
        new_duration_us: old.duration_us,
        new_source_in_us: old.source_in_us,
        new_source_out_us: old.source_out_us,
        sync_captions: false,
        mark_user_modified: old.flags.user_modified,
      });
      inv.push(...postInv);
      break;
    }
    case "split_item": {
      if (doc.tracks.some((t) => t.items.some((x) => x.id === op.new_right_id))) {
        throw new Error(`[E_DUPLICATE_ID] Duplicate right item id '${op.new_right_id}'`);
      }
      if (totalItemsCount(doc) >= MAX_ITEMS_PER_TIMELINE) {
        throw new Error("[E_LIMIT_EXCEEDED] Maximum items per timeline reached");
      }
      const [ti, ii] = findItemPos(doc, op.item_id);
      ensureUnlocked(doc.tracks[ti]);
      const orig = structuredClone(doc.tracks[ti].items[ii]);
      if (op.split_us <= orig.start_us || op.split_us >= orig.start_us + orig.duration_us) {
        throw new Error("[E_INVALID_TIMING] split_us must fall strictly inside item range");
      }
      const leftDur = op.split_us - orig.start_us;
      const rightDur = orig.duration_us - leftDur;
      const srcSpan = BigInt(orig.source_out_us - orig.source_in_us);
      const midSrc =
        orig.source_in_us + Number((BigInt(leftDur) * srcSpan) / BigInt(orig.duration_us));

      const right = structuredClone(orig);
      right.id = op.new_right_id;
      right.start_us = op.split_us;
      right.duration_us = rightDur;
      right.source_in_us = midSrc;
      right.flags.user_modified = true;

      const left = doc.tracks[ti].items[ii];
      left.duration_us = leftDur;
      left.source_out_us = midSrc;
      left.flags.user_modified = true;

      doc.tracks[ti].items.push(right);
      doc.tracks[ti].items.sort((a, b) => a.start_us - b.start_us);

      inv.push({
        op: "trim_item",
        item_id: orig.id,
        new_start_us: orig.start_us,
        new_duration_us: orig.duration_us,
        new_source_in_us: orig.source_in_us,
        new_source_out_us: orig.source_out_us,
        sync_captions: false,
        mark_user_modified: orig.flags.user_modified,
      });
      inv.push({ op: "delete_item", item_id: op.new_right_id, ripple: false });
      break;
    }
    case "delete_item": {
      const [ti, ii] = findItemPos(doc, op.item_id);
      ensureUnlocked(doc.tracks[ti]);
      const [removed] = doc.tracks[ti].items.splice(ii, 1);
      const removedEnd = removed.start_us + removed.duration_us;
      const isMainVideo = doc.tracks[ti].type === "video" && doc.tracks[ti].magnetic;

      const reverseShifts: TimelineOp[] = [];
      if (op.ripple) {
        const shift = removed.duration_us;
        for (const it of doc.tracks[ti].items) {
          if (it.start_us >= removedEnd) {
            const oldStart = it.start_us;
            const oldMod = it.flags.user_modified;
            it.start_us -= shift;
            reverseShifts.push({
              op: "move_item",
              item_id: it.id,
              to_track_id: doc.tracks[ti].id,
              new_start_us: oldStart,
              mark_user_modified: oldMod,
            });
          }
        }
        if (isMainVideo) {
          for (const ct of doc.tracks) {
            if (ct.type !== "caption" || ct.locked) continue;
            for (const cap of ct.captions) {
              if (cap.start_us >= removedEnd) {
                const oldS = cap.start_us;
                const oldE = cap.end_us;
                reverseShifts.push({
                  op: "replace_caption_segment",
                  track_id: ct.id,
                  segment: structuredClone(cap),
                });
                cap.words = retimeWords(
                  cap.words,
                  oldS,
                  oldE,
                  oldS - shift,
                  oldE - shift
                );
                cap.start_us -= shift;
                cap.end_us -= shift;
              }
            }
          }
        }
      }
      inv.push({
        op: "add_item",
        track_id: doc.tracks[ti].id,
        item: removed,
      });
      reverseShifts.reverse();
      inv.push(...reverseShifts);
      break;
    }
    case "duplicate_item": {
      if (totalItemsCount(doc) >= MAX_ITEMS_PER_TIMELINE) {
        throw new Error("[E_LIMIT_EXCEEDED] Maximum items per timeline reached");
      }
      const [ti, ii] = findItemPos(doc, op.item_id);
      ensureUnlocked(doc.tracks[ti]);
      if (doc.tracks.some((t) => t.items.some((x) => x.id === op.new_item_id))) {
        throw new Error(`[E_DUPLICATE_ID] Duplicate item id '${op.new_item_id}'`);
      }
      const copy = structuredClone(doc.tracks[ti].items[ii]);
      copy.id = op.new_item_id;
      copy.start_us = Math.max(0, copy.start_us + op.offset_us);
      copy.flags.user_modified = true;
      doc.tracks[ti].items.push(copy);
      doc.tracks[ti].items.sort((a, b) => a.start_us - b.start_us);
      inv.push({ op: "delete_item", item_id: op.new_item_id, ripple: false });
      break;
    }
    case "set_item_props": {
      const [ti, ii] = findItemPos(doc, op.item_id);
      ensureUnlocked(doc.tracks[ti]);
      const it = doc.tracks[ti].items[ii];
      const prevOpacity = it.opacity;
      const prevTransform = structuredClone(it.transform);
      const prevText = it.text ?? null;
      const prevStyle = it.style ? structuredClone(it.style) : null;
      const prevMod = it.flags.user_modified;

      if (op.opacity !== undefined && op.opacity !== null) {
        if (op.opacity < 0 || op.opacity > 1) throw new Error("[E_INVALID_BOUNDS] Opacity out of bounds 0..1");
        it.opacity = op.opacity;
      }
      if (op.transform !== undefined && op.transform !== null) {
        it.transform = structuredClone(op.transform);
      }
      if ("text" in op && op.text !== undefined) {
        it.text = op.text;
      }
      if ("style" in op && op.style !== undefined) {
        it.style = op.style ? structuredClone(op.style) : null;
      }
      it.flags.user_modified =
        op.mark_user_modified !== undefined && op.mark_user_modified !== null
          ? op.mark_user_modified
          : true;
      inv.push({
        op: "set_item_props",
        item_id: op.item_id,
        opacity: prevOpacity,
        transform: prevTransform,
        text: prevText,
        style: prevStyle,
        mark_user_modified: prevMod,
      });
      break;
    }
    case "set_speed": {
      if (op.speed < 0.1 || op.speed > 16.0) throw new Error("[E_INVALID_BOUNDS] Speed out of range 0.1..16.0");
      const [ti, ii] = findItemPos(doc, op.item_id);
      ensureUnlocked(doc.tracks[ti]);
      const it = doc.tracks[ti].items[ii];
      const oldSpeed = it.speed;
      const oldDur = it.duration_us;
      const oldMod = it.flags.user_modified;
      it.speed = op.speed;
      if (op.new_duration_us !== undefined && op.new_duration_us !== null) {
        if (op.new_duration_us <= 0) throw new Error("[E_INVALID_TIMING] Duration must be positive");
        it.duration_us = op.new_duration_us;
      } else {
        const srcSpan = Math.max(1, it.source_out_us - it.source_in_us);
        it.duration_us = Math.max(1, Math.round(srcSpan / op.speed));
      }
      it.flags.user_modified =
        op.mark_user_modified !== undefined && op.mark_user_modified !== null
          ? op.mark_user_modified
          : true;
      inv.push({
        op: "set_speed",
        item_id: op.item_id,
        speed: oldSpeed,
        new_duration_us: oldDur,
        mark_user_modified: oldMod,
      });
      break;
    }
    case "set_volume": {
      if (op.volume < 0 || op.volume > 4.0 || op.fade_in_us < 0 || op.fade_out_us < 0) {
        throw new Error("[E_INVALID_BOUNDS] Invalid volume/fade values");
      }
      const [ti, ii] = findItemPos(doc, op.item_id);
      ensureUnlocked(doc.tracks[ti]);
      const it = doc.tracks[ti].items[ii];
      const oldV = it.volume;
      const oldFi = it.fade_in_us;
      const oldFo = it.fade_out_us;
      const oldMod = it.flags.user_modified;
      it.volume = op.volume;
      it.fade_in_us = op.fade_in_us;
      it.fade_out_us = op.fade_out_us;
      it.flags.user_modified =
        op.mark_user_modified !== undefined && op.mark_user_modified !== null
          ? op.mark_user_modified
          : true;
      inv.push({
        op: "set_volume",
        item_id: op.item_id,
        volume: oldV,
        fade_in_us: oldFi,
        fade_out_us: oldFo,
        mark_user_modified: oldMod,
      });
      break;
    }
    case "add_track": {
      if (doc.tracks.length >= MAX_TRACKS_PER_TIMELINE) {
        throw new Error(`[E_LIMIT_EXCEEDED] Maximum tracks per timeline (${MAX_TRACKS_PER_TIMELINE}) reached`);
      }
      if (doc.tracks.some((t) => t.id === op.track.id)) {
        throw new Error(`[E_DUPLICATE_ID] Duplicate track id '${op.track.id}'`);
      }
      if (op.track.magnetic && doc.tracks.some((t) => t.magnetic)) {
        throw new Error("[E_MAGNETIC_CONFLICT] Only one magnetic main track permitted");
      }
      const pos = Math.min(op.index ?? doc.tracks.length, doc.tracks.length);
      doc.tracks.splice(pos, 0, structuredClone(op.track));
      inv.push({ op: "remove_track", track_id: op.track.id });
      break;
    }
    case "remove_track": {
      const ti = findTrackIdx(doc, op.track_id);
      ensureUnlocked(doc.tracks[ti]);
      const [removed] = doc.tracks.splice(ti, 1);
      inv.push({ op: "add_track", track: removed, index: ti });
      break;
    }
    case "reorder_track": {
      const ti = findTrackIdx(doc, op.track_id);
      const oldOrder = doc.tracks[ti].order;
      doc.tracks[ti].order = op.new_order;
      doc.tracks.sort((a, b) => a.order - b.order);
      inv.push({ op: "reorder_track", track_id: op.track_id, new_order: oldOrder });
      break;
    }
    case "toggle_track": {
      const ti = findTrackIdx(doc, op.track_id);
      const oldMuted = doc.tracks[ti].muted;
      const oldLocked = doc.tracks[ti].locked;
      const oldHidden = doc.tracks[ti].hidden;
      const oldMagnetic = doc.tracks[ti].magnetic;

      let prevMagTrack: string | null = null;
      if (op.magnetic === true) {
        for (const t of doc.tracks) {
          if (t.id !== op.track_id && t.magnetic) {
            t.magnetic = false;
            prevMagTrack = t.id;
          }
        }
      }
      if (op.muted !== undefined && op.muted !== null) doc.tracks[ti].muted = op.muted;
      if (op.locked !== undefined && op.locked !== null) doc.tracks[ti].locked = op.locked;
      if (op.hidden !== undefined && op.hidden !== null) doc.tracks[ti].hidden = op.hidden;
      if (op.magnetic !== undefined && op.magnetic !== null)
        doc.tracks[ti].magnetic = op.magnetic;

      inv.push({
        op: "toggle_track",
        track_id: op.track_id,
        muted: oldMuted,
        locked: oldLocked,
        hidden: oldHidden,
        magnetic: oldMagnetic,
      });
      if (prevMagTrack) {
        inv.push({
          op: "toggle_track",
          track_id: prevMagTrack,
          magnetic: true,
        });
      }
      break;
    }
    case "add_caption_segment": {
      if (op.segment.start_us < 0 || op.segment.end_us <= op.segment.start_us) {
        throw new Error("[E_INVALID_TIMING] Invalid caption timing");
      }
      if (totalCaptionsCount(doc) >= MAX_CAPTIONS_PER_TIMELINE) {
        throw new Error(`[E_LIMIT_EXCEEDED] Maximum captions per timeline (${MAX_CAPTIONS_PER_TIMELINE}) reached`);
      }
      const ti = findTrackIdx(doc, op.track_id);
      ensureUnlocked(doc.tracks[ti]);
      if (doc.tracks[ti].captions.some((c) => c.id === op.segment.id)) {
        throw new Error(`[E_DUPLICATE_ID] Duplicate caption id '${op.segment.id}'`);
      }
      doc.tracks[ti].captions.push(structuredClone(op.segment));
      doc.tracks[ti].captions.sort((a, b) => a.start_us - b.start_us);
      inv.push({
        op: "delete_caption_segment",
        track_id: op.track_id,
        segment_id: op.segment.id,
      });
      break;
    }
    case "delete_caption_segment": {
      const ti = findTrackIdx(doc, op.track_id);
      ensureUnlocked(doc.tracks[ti]);
      const ci = doc.tracks[ti].captions.findIndex((c) => c.id === op.segment_id);
      if (ci === -1) throw new Error(`[E_CAPTION_NOT_FOUND] Caption '${op.segment_id}' not found`);
      const [removed] = doc.tracks[ti].captions.splice(ci, 1);
      inv.push({
        op: "add_caption_segment",
        track_id: op.track_id,
        segment: removed,
      });
      break;
    }
    case "replace_caption_segment": {
      const ti = findTrackIdx(doc, op.track_id);
      ensureUnlocked(doc.tracks[ti]);
      const ci = doc.tracks[ti].captions.findIndex((c) => c.id === op.segment.id);
      if (ci === -1) throw new Error(`[E_CAPTION_NOT_FOUND] Caption '${op.segment.id}' not found`);
      const old = structuredClone(doc.tracks[ti].captions[ci]);
      doc.tracks[ti].captions[ci] = structuredClone(op.segment);
      doc.tracks[ti].captions.sort((a, b) => a.start_us - b.start_us);
      inv.push({ op: "replace_caption_segment", track_id: op.track_id, segment: old });
      break;
    }
    case "edit_caption_text": {
      const ti = findTrackIdx(doc, op.track_id);
      ensureUnlocked(doc.tracks[ti]);
      const ci = doc.tracks[ti].captions.findIndex((c) => c.id === op.segment_id);
      if (ci === -1) throw new Error(`[E_CAPTION_NOT_FOUND] Caption '${op.segment_id}' not found`);
      const old = structuredClone(doc.tracks[ti].captions[ci]);
      doc.tracks[ti].captions[ci].words = redistributeCaptionWords(
        old.start_us,
        old.end_us,
        op.new_text
      );
      doc.tracks[ti].captions[ci].flags.user_modified = true;
      inv.push({ op: "replace_caption_segment", track_id: op.track_id, segment: old });
      break;
    }
    case "retime_caption": {
      if (op.new_start_us < 0 || op.new_end_us <= op.new_start_us) {
        throw new Error("[E_INVALID_TIMING] Invalid caption retime bounds");
      }
      const ti = findTrackIdx(doc, op.track_id);
      ensureUnlocked(doc.tracks[ti]);
      const ci = doc.tracks[ti].captions.findIndex((c) => c.id === op.segment_id);
      if (ci === -1) throw new Error(`[E_CAPTION_NOT_FOUND] Caption '${op.segment_id}' not found`);
      const old = structuredClone(doc.tracks[ti].captions[ci]);
      doc.tracks[ti].captions[ci].words = retimeWords(
        old.words,
        old.start_us,
        old.end_us,
        op.new_start_us,
        op.new_end_us
      );
      doc.tracks[ti].captions[ci].start_us = op.new_start_us;
      doc.tracks[ti].captions[ci].end_us = op.new_end_us;
      doc.tracks[ti].captions[ci].flags.user_modified = true;
      doc.tracks[ti].captions.sort((a, b) => a.start_us - b.start_us);
      inv.push({ op: "replace_caption_segment", track_id: op.track_id, segment: old });
      break;
    }
    case "split_caption": {
      if (totalCaptionsCount(doc) >= MAX_CAPTIONS_PER_TIMELINE) {
        throw new Error("[E_LIMIT_EXCEEDED] Maximum captions per timeline reached");
      }
      const ti = findTrackIdx(doc, op.track_id);
      ensureUnlocked(doc.tracks[ti]);
      const ci = doc.tracks[ti].captions.findIndex((c) => c.id === op.segment_id);
      if (ci === -1) throw new Error(`[E_CAPTION_NOT_FOUND] Caption '${op.segment_id}' not found`);
      const old = structuredClone(doc.tracks[ti].captions[ci]);
      if (op.word_index <= 0 || op.word_index >= old.words.length) {
        throw new Error("[E_INVALID_TIMING] word_index out of bounds for split_caption");
      }
      const splitT = old.words[op.word_index].start_us;
      const left = structuredClone(old);
      left.end_us = Math.max(left.start_us + 1, splitT);
      left.words = structuredClone(old.words.slice(0, op.word_index));
      left.flags.user_modified = true;

      const right: CaptionSegment = {
        id: op.new_segment_id,
        start_us: left.end_us,
        end_us: Math.max(left.end_us + 1, old.end_us),
        words: structuredClone(old.words.slice(op.word_index)),
        speaker: old.speaker ?? null,
        style_override: old.style_override ? structuredClone(old.style_override) : null,
        flags: { ai_generated: old.flags.ai_generated, user_modified: true },
      };
      doc.tracks[ti].captions[ci] = left;
      doc.tracks[ti].captions.push(right);
      doc.tracks[ti].captions.sort((a, b) => a.start_us - b.start_us);

      inv.push({ op: "replace_caption_segment", track_id: op.track_id, segment: old });
      inv.push({
        op: "delete_caption_segment",
        track_id: op.track_id,
        segment_id: op.new_segment_id,
      });
      break;
    }
    case "merge_caption": {
      const ti = findTrackIdx(doc, op.track_id);
      ensureUnlocked(doc.tracks[ti]);
      const ci = doc.tracks[ti].captions.findIndex((c) => c.id === op.segment_id);
      const ni = doc.tracks[ti].captions.findIndex((c) => c.id === op.next_segment_id);
      if (ci === -1) throw new Error(`[E_CAPTION_NOT_FOUND] Caption '${op.segment_id}' not found`);
      if (ni === -1) throw new Error(`[E_CAPTION_NOT_FOUND] Next caption '${op.next_segment_id}' not found`);
      if (ci === ni) throw new Error("[E_INVALID_SCOPE] Cannot merge caption with itself");
      const oldFirst = structuredClone(doc.tracks[ti].captions[ci]);
      const oldSecond = structuredClone(doc.tracks[ti].captions[ni]);
      const merged = structuredClone(oldFirst);
      merged.start_us = Math.min(oldFirst.start_us, oldSecond.start_us);
      merged.end_us = Math.max(oldFirst.end_us, oldSecond.end_us);
      merged.words = [...oldFirst.words, ...structuredClone(oldSecond.words)].sort(
        (a, b) => a.start_us - b.start_us
      );
      merged.flags.user_modified = true;
      doc.tracks[ti].captions[ci] = merged;
      doc.tracks[ti].captions.splice(ni, 1);

      inv.push({
        op: "add_caption_segment",
        track_id: op.track_id,
        segment: oldSecond,
      });
      inv.push({
        op: "replace_caption_segment",
        track_id: op.track_id,
        segment: oldFirst,
      });
      break;
    }
    case "set_caption_style": {
      if (op.scope === "all") {
        const oldVal = structuredClone(doc.caption_style_default);
        doc.caption_style_default = structuredClone(op.style as CaptionStyle);
        inv.push({ op: "set_caption_style", scope: "all", style: oldVal });
      } else if (op.scope === "segment") {
        if (!op.track_id || !op.segment_id) throw new Error("[E_INVALID_SCOPE] track_id and segment_id required");
        const ti = findTrackIdx(doc, op.track_id);
        const ci = doc.tracks[ti].captions.findIndex((c) => c.id === op.segment_id);
        if (ci === -1) throw new Error(`[E_CAPTION_NOT_FOUND] Caption '${op.segment_id}' not found`);
        const oldOv = doc.tracks[ti].captions[ci].style_override ?? null;
        const oldMod = doc.tracks[ti].captions[ci].flags.user_modified;
        doc.tracks[ti].captions[ci].style_override =
          op.style === null ? null : (structuredClone(op.style) as Record<string, unknown>);
        doc.tracks[ti].captions[ci].flags.user_modified =
          op.mark_user_modified !== undefined && op.mark_user_modified !== null
            ? op.mark_user_modified
            : true;
        inv.push({
          op: "set_caption_style",
          scope: "segment",
          track_id: op.track_id,
          segment_id: op.segment_id,
          style: oldOv,
          mark_user_modified: oldMod,
        });
      } else if (op.scope === "speaker") {
        if (!op.speaker) throw new Error("[E_INVALID_SCOPE] speaker required");
        if (!doc.caption_style_default.speaker_colors) {
          doc.caption_style_default.speaker_colors = {};
        }
        const prev = doc.caption_style_default.speaker_colors[op.speaker] ?? null;
        if (typeof op.style === "string") {
          doc.caption_style_default.speaker_colors[op.speaker] = op.style;
        } else {
          delete doc.caption_style_default.speaker_colors[op.speaker];
        }
        inv.push({
          op: "set_caption_style",
          scope: "speaker",
          speaker: op.speaker,
          style: prev,
        });
      } else {
        throw new Error(`[E_INVALID_SCOPE] Invalid set_caption_style scope '${op.scope}'`);
      }
      break;
    }
    case "add_asset": {
      if (doc.assets.some((a) => a.id === op.asset.id)) {
        throw new Error(`[E_DUPLICATE_ID] Duplicate asset id '${op.asset.id}'`);
      }
      doc.assets.push(structuredClone(op.asset));
      inv.push({ op: "remove_asset", asset_id: op.asset.id });
      break;
    }
    case "remove_asset": {
      const ai = doc.assets.findIndex((a) => a.id === op.asset_id);
      if (ai === -1) throw new Error(`[E_ASSET_NOT_FOUND] Asset '${op.asset_id}' not found`);
      const [removed] = doc.assets.splice(ai, 1);
      inv.push({ op: "add_asset", asset: removed });
      break;
    }
    case "replace_asset": {
      const [ti, ii] = findItemPos(doc, op.item_id);
      ensureUnlocked(doc.tracks[ti]);
      const it = doc.tracks[ti].items[ii];
      const oldAsset = it.asset_id ?? null;
      const oldMod = it.flags.user_modified;
      it.asset_id = op.new_asset_id ?? null;
      it.flags.user_modified =
        op.preserve_user_modified !== undefined && op.preserve_user_modified !== null
          ? op.preserve_user_modified
          : true;
      inv.push({
        op: "replace_asset",
        item_id: op.item_id,
        new_asset_id: oldAsset,
        preserve_user_modified: oldMod,
      });
      break;
    }
    case "add_transition": {
      const [ti, ii] = findItemPos(doc, op.item_id);
      ensureUnlocked(doc.tracks[ti]);
      const it = doc.tracks[ti].items[ii];
      const oldTr = it.transition_in ?? null;
      const oldMod = it.flags.user_modified;
      it.transition_in = op.transition_in ?? null;
      it.flags.user_modified =
        op.mark_user_modified !== undefined && op.mark_user_modified !== null
          ? op.mark_user_modified
          : true;
      inv.push({
        op: "add_transition",
        item_id: op.item_id,
        transition_in: oldTr,
        mark_user_modified: oldMod,
      });
      break;
    }
    case "set_keyframes": {
      const [ti, ii] = findItemPos(doc, op.item_id);
      ensureUnlocked(doc.tracks[ti]);
      const it = doc.tracks[ti].items[ii];
      const oldKf = structuredClone(it.keyframes);
      const oldMod = it.flags.user_modified;
      it.keyframes = structuredClone(op.keyframes);
      it.flags.user_modified =
        op.preserve_user_modified !== undefined && op.preserve_user_modified !== null
          ? op.preserve_user_modified
          : true;
      inv.push({
        op: "set_keyframes",
        item_id: op.item_id,
        keyframes: oldKf,
        preserve_user_modified: oldMod,
      });
      break;
    }
    case "add_marker": {
      if (op.marker.time_us < 0) throw new Error("[E_INVALID_TIMING] Marker time_us must be non-negative");
      if (doc.markers.some((m) => m.id === op.marker.id)) {
        throw new Error(`[E_DUPLICATE_ID] Duplicate marker id '${op.marker.id}'`);
      }
      doc.markers.push(structuredClone(op.marker));
      doc.markers.sort((a, b) => a.time_us - b.time_us);
      inv.push({ op: "remove_marker", marker_id: op.marker.id });
      break;
    }
    case "remove_marker": {
      const mi = doc.markers.findIndex((m) => m.id === op.marker_id);
      if (mi === -1) throw new Error(`[E_MARKER_NOT_FOUND] Marker '${op.marker_id}' not found`);
      const [removed] = doc.markers.splice(mi, 1);
      inv.push({ op: "add_marker", marker: removed });
      break;
    }
    case "link_audio": {
      const grp = op.linked_group || `grp-${op.item_ids.join("-")}`;
      const prevGroups: Array<[string, string | null]> = [];
      for (const iid of op.item_ids) {
        const [ti, ii] = findItemPos(doc, iid);
        prevGroups.push([iid, doc.tracks[ti].items[ii].linked_group ?? null]);
        doc.tracks[ti].items[ii].linked_group = grp;
      }
      for (const [iid, og] of prevGroups) {
        if (og) inv.push({ op: "link_audio", item_ids: [iid], linked_group: og });
        else inv.push({ op: "unlink_audio", item_ids: [iid] });
      }
      break;
    }
    case "unlink_audio": {
      for (const iid of op.item_ids) {
        const [ti, ii] = findItemPos(doc, iid);
        const og = doc.tracks[ti].items[ii].linked_group ?? null;
        doc.tracks[ti].items[ii].linked_group = null;
        if (og) inv.push({ op: "link_audio", item_ids: [iid], linked_group: og });
      }
      break;
    }
  }
  doc.duration_us = computeDurationUs(doc);
  return inv;
}

export function applyBatch(
  doc: Timeline,
  expectedRevision: number | null,
  ops: TimelineOp[]
): AppliedBatch {
  if (ops.length > MAX_OPS_PER_BATCH) {
    throw new Error(`[E_LIMIT_EXCEEDED] Too many ops in single request (${ops.length} > ${MAX_OPS_PER_BATCH})`);
  }
  if (expectedRevision !== null && doc.revision !== expectedRevision) {
    throw new Error(
      `[E_REV_CONFLICT] Revision conflict: expected revision ${expectedRevision}, current revision ${doc.revision}`
    );
  }
  const backup = cloneDoc(doc);
  const allInverses: TimelineOp[] = [];
  try {
    for (const op of ops) {
      const invs = applyOp(doc, op);
      for (let i = invs.length - 1; i >= 0; i--) {
        allInverses.push(invs[i]);
      }
    }
  } catch (err) {
    Object.assign(doc, backup);
    throw err;
  }
  allInverses.reverse();
  doc.revision += 1;
  doc.duration_us = computeDurationUs(doc);
  return {
    revision: doc.revision,
    inverse_ops: allInverses,
  };
}
