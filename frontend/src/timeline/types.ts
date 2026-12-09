export const CURRENT_SCHEMA_VERSION = 1;

export type TrackType = "video" | "audio" | "caption" | "overlay" | "text" | "effect";
export type FitMode = "fill" | "fit" | "blur";

export interface Canvas {
  w: number;
  h: number;
  ratio: string;
}

export interface CropRect {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

export interface Transform {
  x: number;
  y: number;
  scale: number;
  rotation: number;
  crop: CropRect;
  mask?: Record<string, unknown> | null;
  fit: FitMode;
}

export interface Keyframe {
  time_us: number;
  prop: string;
  value: number;
  easing?: string | null;
}

export interface TransitionSpec {
  kind: string;
  duration_us: number;
}

export interface ItemFlags {
  ai_generated: boolean;
  user_modified: boolean;
}

export interface Item {
  id: string;
  track_id: string;
  start_us: number;
  duration_us: number;
  asset_id?: string | null;
  source_in_us: number;
  source_out_us: number;
  speed: number;
  volume: number;
  fade_in_us: number;
  fade_out_us: number;
  opacity: number;
  transform: Transform;
  keyframes: Keyframe[];
  transition_in?: TransitionSpec | null;
  linked_group?: string | null;
  flags: ItemFlags;
  text?: string | null;
  style?: Record<string, unknown> | null;
}

export interface CaptionWord {
  text: string;
  start_us: number;
  end_us: number;
}

export interface CaptionSegment {
  id: string;
  start_us: number;
  end_us: number;
  words: CaptionWord[];
  speaker?: string | null;
  style_override?: Record<string, unknown> | null;
  flags: ItemFlags;
}

export interface CaptionStyle {
  template_id: string;
  font_family: string;
  font_size: number;
  primary_color: string;
  highlight_color: string;
  outline_color: string;
  position: string;
  animation: string;
  max_words_per_line: number;
  speaker_colors?: Record<string, string>;
}

export interface Track {
  id: string;
  type: TrackType;
  order: number;
  name: string;
  muted: boolean;
  locked: boolean;
  hidden: boolean;
  magnetic: boolean;
  items: Item[];
  captions: CaptionSegment[];
}

export interface TimelineAsset {
  id: string;
  kind: string;
  path_hash: string;
  duration_us: number;
  size: number;
  proxy?: string | null;
  waveform?: string | null;
  thumbs?: string | null;
  license_note?: string | null;
  uploaded_by_user: boolean;
}

export interface Marker {
  id: string;
  time_us: number;
  label: string;
  color?: string | null;
}

export interface Timeline {
  schema_version: number;
  id: string;
  clip_id: string;
  fps: number;
  duration_us: number;
  canvas: Canvas;
  tracks: Track[];
  assets: TimelineAsset[];
  markers: Marker[];
  caption_style_default: CaptionStyle;
  revision: number;
}

export type TimelineOp =
  | { op: "add_item"; track_id: string; item: Item }
  | {
      op: "move_item";
      item_id: string;
      to_track_id: string;
      new_start_us: number;
      mark_user_modified?: boolean | null;
    }
  | {
      op: "trim_item";
      item_id: string;
      new_start_us: number;
      new_duration_us: number;
      new_source_in_us: number;
      new_source_out_us: number;
      sync_captions?: boolean;
      mark_user_modified?: boolean | null;
    }
  | { op: "split_item"; item_id: string; split_us: number; new_right_id: string }
  | { op: "delete_item"; item_id: string; ripple?: boolean }
  | { op: "duplicate_item"; item_id: string; new_item_id: string; offset_us: number }
  | {
      op: "set_item_props";
      item_id: string;
      opacity?: number | null;
      transform?: Transform | null;
      text?: string | null;
      style?: Record<string, unknown> | null;
      mark_user_modified?: boolean | null;
    }
  | {
      op: "set_speed";
      item_id: string;
      speed: number;
      new_duration_us?: number | null;
      mark_user_modified?: boolean | null;
    }
  | {
      op: "set_volume";
      item_id: string;
      volume: number;
      fade_in_us: number;
      fade_out_us: number;
      mark_user_modified?: boolean | null;
    }
  | { op: "add_track"; track: Track; index?: number | null }
  | { op: "remove_track"; track_id: string }
  | { op: "reorder_track"; track_id: string; new_order: number }
  | {
      op: "toggle_track";
      track_id: string;
      muted?: boolean | null;
      locked?: boolean | null;
      hidden?: boolean | null;
      magnetic?: boolean | null;
    }
  | { op: "add_caption_segment"; track_id: string; segment: CaptionSegment }
  | { op: "delete_caption_segment"; track_id: string; segment_id: string }
  | { op: "replace_caption_segment"; track_id: string; segment: CaptionSegment }
  | { op: "edit_caption_text"; track_id: string; segment_id: string; new_text: string }
  | {
      op: "retime_caption";
      track_id: string;
      segment_id: string;
      new_start_us: number;
      new_end_us: number;
    }
  | {
      op: "split_caption";
      track_id: string;
      segment_id: string;
      word_index: number;
      new_segment_id: string;
    }
  | { op: "merge_caption"; track_id: string; segment_id: string; next_segment_id: string }
  | {
      op: "set_caption_style";
      scope: "all" | "segment" | "speaker";
      track_id?: string | null;
      segment_id?: string | null;
      speaker?: string | null;
      style: unknown;
      mark_user_modified?: boolean | null;
    }
  | { op: "add_asset"; asset: TimelineAsset }
  | { op: "remove_asset"; asset_id: string }
  | {
      op: "replace_asset";
      item_id: string;
      new_asset_id?: string | null;
      preserve_user_modified?: boolean | null;
    }
  | {
      op: "add_transition";
      item_id: string;
      transition_in?: TransitionSpec | null;
      mark_user_modified?: boolean | null;
    }
  | {
      op: "set_keyframes";
      item_id: string;
      keyframes: Keyframe[];
      preserve_user_modified?: boolean | null;
    }
  | { op: "add_marker"; marker: Marker }
  | { op: "remove_marker"; marker_id: string }
  | { op: "link_audio"; item_ids: string[]; linked_group?: string | null }
  | { op: "unlink_audio"; item_ids: string[] };

export interface AppliedBatch {
  revision: number;
  inverse_ops: TimelineOp[];
}
