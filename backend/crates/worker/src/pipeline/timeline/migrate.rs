use super::super::transcribe::DeepgramWord;
use super::ops::redistribute_caption_words;
use super::schema::{
    compute_duration_us, Canvas, CaptionSegment, CaptionStyle, CropRect, FitMode, Item, ItemFlags,
    Timeline, TimelineAsset, Track, TrackType, Transform, CURRENT_SCHEMA_VERSION,
};
use novaclip_db::{GeneratedClip, MediaAsset, Task};
use serde_json::{json, Value};

fn canvas_for_ratio(ratio: &str) -> Canvas {
    match ratio {
        "16:9" => Canvas {
            w: 1920,
            h: 1080,
            ratio: "16:9".into(),
        },
        "1:1" => Canvas {
            w: 1080,
            h: 1080,
            ratio: "1:1".into(),
        },
        "4:5" => Canvas {
            w: 1080,
            h: 1350,
            ratio: "4:5".into(),
        },
        "3:4" => Canvas {
            w: 1080,
            h: 1440,
            ratio: "3:4".into(),
        },
        "4:3" => Canvas {
            w: 1440,
            h: 1080,
            ratio: "4:3".into(),
        },
        _ => Canvas {
            w: 1080,
            h: 1920,
            ratio: if ratio == "original" {
                "original".into()
            } else {
                "9:16".into()
            },
        },
    }
}

pub fn parse_ts_secs(s: &str) -> f64 {
    let trimmed = s.trim();
    if let Ok(v) = trimmed.parse::<f64>() {
        return v.max(0.0);
    }
    let parts: Vec<&str> = trimmed.split(':').collect();
    match parts.len() {
        2 => {
            let m: f64 = parts[0].parse().unwrap_or(0.0);
            let sec: f64 = parts[1].parse().unwrap_or(0.0);
            (m * 60.0 + sec).max(0.0)
        }
        3 => {
            let h: f64 = parts[0].parse().unwrap_or(0.0);
            let m: f64 = parts[1].parse().unwrap_or(0.0);
            let sec: f64 = parts[2].parse().unwrap_or(0.0);
            (h * 3600.0 + m * 60.0 + sec).max(0.0)
        }
        _ => 0.0,
    }
}

/// Derive a clean v1 Timeline document lazily from an existing `GeneratedClip` + `Task` + optional
/// transcript word timings + optional primary `MediaAsset`. Every auto-created item carries
/// `flags.ai_generated = true` and `flags.user_modified = false`.
pub fn derive_timeline_from_clip(
    clip: &GeneratedClip,
    task: &Task,
    transcript_words: Option<&[DeepgramWord]>,
    source_asset: Option<&MediaAsset>,
) -> Timeline {
    let src_in_s = parse_ts_secs(&clip.start_time);
    let src_out_s = parse_ts_secs(&clip.end_time).max(src_in_s + clip.duration.max(1.0));
    let total_dur_us = ((clip.duration.max(0.5)) * 1_000_000.0).round() as i64;
    let src_in_us = (src_in_s * 1_000_000.0).round() as i64;
    let src_out_us = (src_out_s * 1_000_000.0).round() as i64;

    let canvas = canvas_for_ratio(&task.aspect_ratio);
    let primary_asset_id = source_asset
        .map(|a| a.id.clone())
        .unwrap_or_else(|| format!("clip-src-{}", clip.id));

    let asset_entry = if let Some(a) = source_asset {
        TimelineAsset {
            id: a.id.clone(),
            kind: a.kind.clone(),
            path_hash: a.sha256.clone(),
            duration_us: a.duration_ms.unwrap_or(total_dur_us / 1000) * 1000,
            size: a.bytes,
            proxy: a.proxy_path.clone(),
            waveform: a.waveform_path.clone(),
            thumbs: a.filmstrip_path.clone(),
            license_note: a.font_license.clone(),
            uploaded_by_user: true,
        }
    } else {
        TimelineAsset {
            id: primary_asset_id.clone(),
            kind: "video".into(),
            path_hash: clip.id.clone(),
            duration_us: src_out_us.max(total_dur_us),
            size: 0,
            proxy: None,
            waveform: None,
            thumbs: None,
            license_note: None,
            uploaded_by_user: false,
        }
    };

    // Derive video & linked audio segments from ShortBlueprint segments if present
    let mut video_items: Vec<Item> = Vec::new();
    let mut audio_items: Vec<Item> = Vec::new();
    let mut overlay_items: Vec<Item> = Vec::new();

    let bp_val: Option<Value> = clip
        .blueprint_json
        .as_deref()
        .and_then(|s| serde_json::from_str(s).ok());

    let mut cur_timeline_us = 0i64;
    let mut used_segments = false;
    if let Some(ref bp) = bp_val {
        if let Some(segs) = bp.get("segments").and_then(|s| s.as_array()) {
            for (idx, seg) in segs.iter().enumerate() {
                let ss = seg
                    .get("src_start")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(src_in_s);
                let se = seg
                    .get("src_end")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(src_out_s);
                let dur = ((se - ss).max(0.2) * 1_000_000.0).round() as i64;
                let s_in = (ss.max(0.0) * 1_000_000.0).round() as i64;
                let s_out = s_in + dur;
                let grp = format!("av-{}", idx);
                video_items.push(Item {
                    id: format!("v-{}", idx),
                    track_id: "v1".into(),
                    start_us: cur_timeline_us,
                    duration_us: dur,
                    asset_id: Some(primary_asset_id.clone()),
                    source_in_us: s_in,
                    source_out_us: s_out,
                    speed: 1.0,
                    volume: 0.0,
                    fade_in_us: 0,
                    fade_out_us: 0,
                    opacity: 1.0,
                    transform: Transform {
                        x: 0.0,
                        y: 0.0,
                        scale: 1.0,
                        rotation: 0.0,
                        crop: CropRect::default(),
                        mask: None,
                        fit: if task.aspect_ratio == "16:9" {
                            FitMode::Fit
                        } else {
                            FitMode::Fill
                        },
                    },
                    keyframes: Vec::new(),
                    transition_in: None,
                    linked_group: Some(grp.clone()),
                    flags: ItemFlags {
                        ai_generated: true,
                        user_modified: false,
                    },
                    text: None,
                    style: None,
                });
                audio_items.push(Item {
                    id: format!("a-{}", idx),
                    track_id: "a1".into(),
                    start_us: cur_timeline_us,
                    duration_us: dur,
                    asset_id: Some(primary_asset_id.clone()),
                    source_in_us: s_in,
                    source_out_us: s_out,
                    speed: 1.0,
                    volume: 1.0,
                    fade_in_us: 0,
                    fade_out_us: 300_000.min(dur / 4),
                    opacity: 1.0,
                    transform: Transform::default(),
                    keyframes: Vec::new(),
                    transition_in: None,
                    linked_group: Some(grp),
                    flags: ItemFlags {
                        ai_generated: true,
                        user_modified: false,
                    },
                    text: None,
                    style: None,
                });
                cur_timeline_us += dur;
                used_segments = true;
            }
        }
    }

    if !used_segments {
        let grp = "av-0".to_string();
        video_items.push(Item {
            id: "v-0".into(),
            track_id: "v1".into(),
            start_us: 0,
            duration_us: total_dur_us,
            asset_id: Some(primary_asset_id.clone()),
            source_in_us: src_in_us,
            source_out_us: src_out_us.max(src_in_us + total_dur_us),
            speed: 1.0,
            volume: 0.0,
            fade_in_us: 0,
            fade_out_us: 0,
            opacity: 1.0,
            transform: Transform::default(),
            keyframes: Vec::new(),
            transition_in: None,
            linked_group: Some(grp.clone()),
            flags: ItemFlags {
                ai_generated: true,
                user_modified: false,
            },
            text: None,
            style: None,
        });
        audio_items.push(Item {
            id: "a-0".into(),
            track_id: "a1".into(),
            start_us: 0,
            duration_us: total_dur_us,
            asset_id: Some(primary_asset_id),
            source_in_us: src_in_us,
            source_out_us: src_out_us.max(src_in_us + total_dur_us),
            speed: 1.0,
            volume: 1.0,
            fade_in_us: 0,
            fade_out_us: 300_000.min(total_dur_us / 4),
            opacity: 1.0,
            transform: Transform::default(),
            keyframes: Vec::new(),
            transition_in: None,
            linked_group: Some(grp),
            flags: ItemFlags {
                ai_generated: true,
                user_modified: false,
            },
            text: None,
            style: None,
        });
    }

    // Hook overlay if hook card or hook title present
    if let Some(ref hook) = clip.hook_title {
        if !hook.trim().is_empty() {
            overlay_items.push(Item {
                id: "hook-0".into(),
                track_id: "o1".into(),
                start_us: 0,
                duration_us: 3_000_000.min(total_dur_us),
                asset_id: None,
                source_in_us: 0,
                source_out_us: 3_000_000.min(total_dur_us),
                speed: 1.0,
                volume: 0.0,
                fade_in_us: 0,
                fade_out_us: 0,
                opacity: 1.0,
                transform: Transform {
                    x: 0.0,
                    y: -0.25,
                    scale: 1.0,
                    rotation: 0.0,
                    crop: CropRect::default(),
                    mask: None,
                    fit: FitMode::Fit,
                },
                keyframes: Vec::new(),
                transition_in: None,
                linked_group: None,
                flags: ItemFlags {
                    ai_generated: true,
                    user_modified: false,
                },
                text: Some(hook.clone()),
                style: Some(json!({ "role": "hook_card", "template": clip.template_id })),
            });
        }
    }

    // Derive captions from TranscriptWord timings or proportional split of clip.transcript_text
    let mut captions: Vec<CaptionSegment> = Vec::new();
    if let Some(words) = transcript_words {
        let in_clip: Vec<&DeepgramWord> = words
            .iter()
            .filter(|w| w.end > src_in_s && w.start < src_out_s)
            .collect();
        for (cidx, chunk) in in_clip.chunks(4).enumerate() {
            let s_us =
                ((chunk.first().unwrap().start - src_in_s).max(0.0) * 1_000_000.0).round() as i64;
            let e_us =
                ((chunk.last().unwrap().end - src_in_s).max(0.2) * 1_000_000.0).round() as i64;
            let mapped_words = chunk
                .iter()
                .map(|w| super::schema::CaptionWord {
                    text: w.word.clone(),
                    start_us: ((w.start - src_in_s).max(0.0) * 1_000_000.0).round() as i64,
                    end_us: ((w.end - src_in_s).max(0.1) * 1_000_000.0).round() as i64,
                })
                .collect();
            captions.push(CaptionSegment {
                id: format!("cap-{}", cidx),
                start_us: s_us,
                end_us: e_us.max(s_us + 200_000),
                words: mapped_words,
                speaker: chunk
                    .first()
                    .and_then(|w| w.speaker.map(|s| format!("S{}", s))),
                style_override: None,
                flags: ItemFlags {
                    ai_generated: true,
                    user_modified: false,
                },
            });
        }
    } else if let Some(ref txt) = clip.transcript_text {
        let all_words: Vec<&str> = txt.split_whitespace().collect();
        if !all_words.is_empty() {
            let chunk_count = (all_words.len() + 3) / 4;
            let step = (total_dur_us / chunk_count as i64).max(400_000);
            for (cidx, chunk) in all_words.chunks(4).enumerate() {
                let cs = (cidx as i64) * step;
                let ce = if cidx + 1 == chunk_count {
                    total_dur_us.max(cs + 400_000)
                } else {
                    ((cidx + 1) as i64) * step
                };
                let phrase = chunk.join(" ");
                captions.push(CaptionSegment {
                    id: format!("cap-{}", cidx),
                    start_us: cs,
                    end_us: ce,
                    words: redistribute_caption_words(cs, ce, &phrase),
                    speaker: None,
                    style_override: None,
                    flags: ItemFlags {
                        ai_generated: true,
                        user_modified: false,
                    },
                });
            }
        }
    }

    let mut tracks = vec![
        Track {
            id: "v1".into(),
            track_type: TrackType::Video,
            order: 0,
            name: "Main Video".into(),
            muted: false,
            locked: false,
            hidden: false,
            magnetic: true,
            items: video_items,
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
            captions,
        },
        Track {
            id: "a1".into(),
            track_type: TrackType::Audio,
            order: 2,
            name: "Original Audio".into(),
            muted: false,
            locked: false,
            hidden: false,
            magnetic: false,
            items: audio_items,
            captions: Vec::new(),
        },
    ];
    if !overlay_items.is_empty() {
        tracks.push(Track {
            id: "o1".into(),
            track_type: TrackType::Text,
            order: 3,
            name: "Hook & Overlays".into(),
            muted: false,
            locked: false,
            hidden: false,
            magnetic: false,
            items: overlay_items,
            captions: Vec::new(),
        });
    }

    let mut style = CaptionStyle::default();
    style.template_id = clip.template_id.clone();
    style.font_family = task.font_family.clone();
    style.font_size = task.font_size;
    style.primary_color = task.font_color.clone();
    style.highlight_color = task.highlight_color.clone();
    style.animation = task.caption_animation.clone();

    let mut tl = Timeline {
        schema_version: CURRENT_SCHEMA_VERSION,
        id: format!("tl-{}", clip.id),
        clip_id: clip.id.clone(),
        fps: 30.0,
        duration_us: total_dur_us,
        canvas,
        tracks,
        assets: vec![asset_entry],
        markers: Vec::new(),
        caption_style_default: style,
        revision: 1,
    };
    let d = compute_duration_us(&tl);
    if d > 0 {
        tl.duration_us = d;
    }
    tl
}
