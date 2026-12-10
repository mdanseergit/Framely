use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

pub const CURRENT_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Timeline {
    pub schema_version: u32,
    pub id: String,
    pub clip_id: String,
    pub fps: f64,
    pub duration_us: i64,
    pub canvas: Canvas,
    pub tracks: Vec<Track>,
    pub assets: Vec<TimelineAsset>,
    pub markers: Vec<Marker>,
    pub caption_style_default: CaptionStyle,
    pub revision: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Canvas {
    pub w: u32,
    pub h: u32,
    pub ratio: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TrackType {
    Video,
    Audio,
    Caption,
    Overlay,
    Text,
    Effect,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Track {
    pub id: String,
    #[serde(rename = "type")]
    pub track_type: TrackType,
    pub order: i32,
    pub name: String,
    pub muted: bool,
    pub locked: bool,
    pub hidden: bool,
    pub magnetic: bool,
    #[serde(default)]
    pub items: Vec<Item>,
    #[serde(default)]
    pub captions: Vec<CaptionSegment>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FitMode {
    Fill,
    Fit,
    Blur,
}

impl Default for FitMode {
    fn default() -> Self {
        Self::Fill
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CropRect {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl Default for CropRect {
    fn default() -> Self {
        Self {
            left: 0.0,
            top: 0.0,
            right: 0.0,
            bottom: 0.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Transform {
    pub x: f64,
    pub y: f64,
    pub scale: f64,
    pub rotation: f64,
    #[serde(default)]
    pub crop: CropRect,
    #[serde(default)]
    pub mask: Option<Value>,
    #[serde(default)]
    pub fit: FitMode,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            scale: 1.0,
            rotation: 0.0,
            crop: CropRect::default(),
            mask: None,
            fit: FitMode::Fill,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Keyframe {
    pub time_us: i64,
    pub prop: String,
    pub value: f64,
    #[serde(default)]
    pub easing: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TransitionSpec {
    pub kind: String,
    pub duration_us: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct ItemFlags {
    pub ai_generated: bool,
    pub user_modified: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Item {
    pub id: String,
    pub track_id: String,
    pub start_us: i64,
    pub duration_us: i64,
    #[serde(default)]
    pub asset_id: Option<String>,
    pub source_in_us: i64,
    pub source_out_us: i64,
    pub speed: f64,
    pub volume: f64,
    pub fade_in_us: i64,
    pub fade_out_us: i64,
    pub opacity: f64,
    #[serde(default)]
    pub transform: Transform,
    #[serde(default)]
    pub keyframes: Vec<Keyframe>,
    #[serde(default)]
    pub transition_in: Option<TransitionSpec>,
    #[serde(default)]
    pub linked_group: Option<String>,
    #[serde(default)]
    pub flags: ItemFlags,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub style: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CaptionWord {
    pub text: String,
    pub start_us: i64,
    pub end_us: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CaptionSegment {
    pub id: String,
    pub start_us: i64,
    pub end_us: i64,
    pub words: Vec<CaptionWord>,
    #[serde(default)]
    pub speaker: Option<String>,
    #[serde(default)]
    pub style_override: Option<Value>,
    #[serde(default)]
    pub flags: ItemFlags,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CaptionStyle {
    pub template_id: String,
    pub font_family: String,
    pub font_size: i32,
    pub primary_color: String,
    pub highlight_color: String,
    pub outline_color: String,
    pub position: String,
    pub animation: String,
    pub max_words_per_line: i32,
    #[serde(default)]
    pub speaker_colors: HashMap<String, String>,
}

impl Default for CaptionStyle {
    fn default() -> Self {
        Self {
            template_id: "default".into(),
            font_family: "THEBOLDFONT".into(),
            font_size: 46,
            primary_color: "#FFFFFF".into(),
            highlight_color: "#EB64B6".into(),
            outline_color: "#0B0D0B".into(),
            position: "bottom".into(),
            animation: "karaoke_pop".into(),
            max_words_per_line: 4,
            speaker_colors: HashMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TimelineAsset {
    pub id: String,
    pub kind: String,
    pub path_hash: String,
    pub duration_us: i64,
    pub size: i64,
    #[serde(default)]
    pub proxy: Option<String>,
    #[serde(default)]
    pub waveform: Option<String>,
    #[serde(default)]
    pub thumbs: Option<String>,
    #[serde(default)]
    pub license_note: Option<String>,
    pub uploaded_by_user: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Marker {
    pub id: String,
    pub time_us: i64,
    pub label: String,
    #[serde(default)]
    pub color: Option<String>,
}

pub fn compute_duration_us(doc: &Timeline) -> i64 {
    let mut max_end = 0i64;
    for t in &doc.tracks {
        for it in &t.items {
            max_end = max_end.max(it.start_us + it.duration_us);
        }
        for cap in &t.captions {
            max_end = max_end.max(cap.end_us);
        }
    }
    max_end.max(0)
}

/// Escape user-supplied caption/text before embedding into ASS subtitle files.
/// Blocks override tag injection (`{`, `}`, `\`), removes control characters,
/// and converts linebreaks cleanly into ASS `\N`.
pub fn escape_ass_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 8);
    let cleaned = raw.replace("\r\n", "\n").replace('\r', "\n");
    for ch in cleaned.chars() {
        match ch {
            '\0' => {}
            c if c.is_control() && c != '\n' => {}
            '\n' => out.push_str("\\N"),
            '\\' => out.push('\u{2216}'), // visual safe slash avoiding ASS escape sequences
            '{' => out.push('\u{FF5B}'),  // fullwidth brace: never parsed as ASS override block
            '}' => out.push('\u{FF5D}'),
            c => out.push(c),
        }
    }
    out
}

/// Explicit schema upgrader from v0 (legacy seconds-based or missing fields) to v1.
pub fn upgrade_v0_to_v1(raw: Value) -> Result<Timeline> {
    let ver = raw
        .get("schema_version")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    if ver == 1 {
        return Ok(serde_json::from_value(raw)?);
    }
    if ver != 0 {
        bail!("Unsupported timeline schema_version {}", ver);
    }

    let id = raw
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("tl-upgraded")
        .to_string();
    let clip_id = raw
        .get("clip_id")
        .and_then(|v| v.as_str())
        .unwrap_or("clip-unknown")
        .to_string();
    let fps = raw.get("fps").and_then(|v| v.as_f64()).unwrap_or(30.0);
    let duration_us = raw
        .get("duration_us")
        .and_then(|v| v.as_i64())
        .unwrap_or_else(|| {
            ((raw
                .get("duration_seconds")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0))
                * 1_000_000.0)
                .round() as i64
        });

    let canvas = Canvas {
        w: raw
            .get("canvas")
            .and_then(|c| c.get("w"))
            .and_then(|v| v.as_u64())
            .unwrap_or(1080) as u32,
        h: raw
            .get("canvas")
            .and_then(|c| c.get("h"))
            .and_then(|v| v.as_u64())
            .unwrap_or(1920) as u32,
        ratio: raw
            .get("canvas")
            .and_then(|c| c.get("ratio"))
            .and_then(|v| v.as_str())
            .unwrap_or("9:16")
            .to_string(),
    };

    let mut tracks: Vec<Track> = Vec::new();
    if let Some(arr) = raw.get("tracks").and_then(|v| v.as_array()) {
        for (idx, tv) in arr.iter().enumerate() {
            let tid = tv
                .get("id")
                .and_then(|v| v.as_str())
                .unwrap_or("v1")
                .to_string();
            let ttype: TrackType = tv
                .get("type")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or(TrackType::Video);
            let mut items = Vec::new();
            if let Some(iarr) = tv.get("items").and_then(|v| v.as_array()) {
                for iv in iarr {
                    let s_us = iv
                        .get("start_us")
                        .and_then(|v| v.as_i64())
                        .unwrap_or_else(|| {
                            ((iv.get("start").and_then(|v| v.as_f64()).unwrap_or(0.0))
                                * 1_000_000.0)
                                .round() as i64
                        });
                    let d_us = iv
                        .get("duration_us")
                        .and_then(|v| v.as_i64())
                        .unwrap_or_else(|| {
                            ((iv.get("duration").and_then(|v| v.as_f64()).unwrap_or(1.0))
                                * 1_000_000.0)
                                .round() as i64
                        });
                    let sin_us = iv.get("source_in_us").and_then(|v| v.as_i64()).unwrap_or(0);
                    let sout_us = iv
                        .get("source_out_us")
                        .and_then(|v| v.as_i64())
                        .unwrap_or(sin_us + d_us);
                    items.push(Item {
                        id: iv
                            .get("id")
                            .and_then(|v| v.as_str())
                            .unwrap_or("item-1")
                            .to_string(),
                        track_id: tid.clone(),
                        start_us: s_us.max(0),
                        duration_us: d_us.max(1),
                        asset_id: iv
                            .get("asset_id")
                            .and_then(|v| v.as_str())
                            .map(str::to_string),
                        source_in_us: sin_us.max(0),
                        source_out_us: sout_us.max(sin_us),
                        speed: iv.get("speed").and_then(|v| v.as_f64()).unwrap_or(1.0),
                        volume: iv.get("volume").and_then(|v| v.as_f64()).unwrap_or(1.0),
                        fade_in_us: iv.get("fade_in_us").and_then(|v| v.as_i64()).unwrap_or(0),
                        fade_out_us: iv.get("fade_out_us").and_then(|v| v.as_i64()).unwrap_or(0),
                        opacity: iv.get("opacity").and_then(|v| v.as_f64()).unwrap_or(1.0),
                        transform: Transform::default(),
                        keyframes: Vec::new(),
                        transition_in: None,
                        linked_group: iv
                            .get("linked_group")
                            .and_then(|v| v.as_str())
                            .map(str::to_string),
                        flags: ItemFlags {
                            ai_generated: true,
                            user_modified: false,
                        },
                        text: iv.get("text").and_then(|v| v.as_str()).map(str::to_string),
                        style: None,
                    });
                }
            }
            tracks.push(Track {
                id: tid,
                track_type: ttype,
                order: tv
                    .get("order")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(idx as i64) as i32,
                name: tv
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Track")
                    .to_string(),
                muted: tv.get("muted").and_then(|v| v.as_bool()).unwrap_or(false),
                locked: tv.get("locked").and_then(|v| v.as_bool()).unwrap_or(false),
                hidden: tv.get("hidden").and_then(|v| v.as_bool()).unwrap_or(false),
                magnetic: tv
                    .get("magnetic")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
                items,
                captions: Vec::new(),
            });
        }
    }

    let mut tl = Timeline {
        schema_version: CURRENT_SCHEMA_VERSION,
        id,
        clip_id,
        fps,
        duration_us,
        canvas,
        tracks,
        assets: Vec::new(),
        markers: Vec::new(),
        caption_style_default: CaptionStyle::default(),
        revision: raw.get("revision").and_then(|v| v.as_i64()).unwrap_or(1),
    };
    let computed = compute_duration_us(&tl);
    if computed > 0 {
        tl.duration_us = computed;
    }
    Ok(tl)
}
