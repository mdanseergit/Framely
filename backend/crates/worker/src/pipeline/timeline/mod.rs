pub mod export;
pub mod migrate;
pub mod ops;
pub mod schema;

pub use export::{
    build_timeline_ass, compute_export_cache_key, export_minimal_timeline, MinimalExportConfig,
    MinimalExportResult, DEFAULT_TARGET_LUFS, DEFAULT_TARGET_TRUE_PEAK, MINIMAL_COMPILER_VERSION,
};

pub use migrate::derive_timeline_from_clip;
pub use ops::{
    apply_batch, apply_op, canonical_timeline_hash, extract_error_code, redistribute_caption_words,
    regenerate_ai_preserving_user, AppliedBatch, TimelineOp, MAX_CAPTIONS_PER_TIMELINE,
    MAX_ITEMS_PER_TIMELINE, MAX_OPS_PER_BATCH, MAX_TRACKS_PER_TIMELINE,
};
pub use schema::{
    compute_duration_us, escape_ass_text, upgrade_v0_to_v1, Canvas, CaptionSegment, CaptionStyle,
    CaptionWord, CropRect, FitMode, Item, ItemFlags, Keyframe, Marker, Timeline, TimelineAsset,
    Track, TrackType, Transform, TransitionSpec, CURRENT_SCHEMA_VERSION,
};
