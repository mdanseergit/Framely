use super::ops::canonical_timeline_hash;
use super::schema::{escape_ass_text, FitMode, Item, Timeline, TrackType};
use crate::pipeline::caption::{ass_timestamp, get_caption_style, mask_profanity};
use anyhow::{bail, Context, Result};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use tracing::{info, warn};

pub const MINIMAL_COMPILER_VERSION: &str = "minimal-v2";
pub const DEFAULT_TARGET_LUFS: f64 = -14.0;
pub const DEFAULT_TARGET_TRUE_PEAK: f64 = -1.5;

#[derive(Debug, Clone)]
pub struct MinimalExportConfig {
    /// Lookup from timeline `asset.id` -> absolute original file path on local disk.
    pub asset_paths: HashMap<String, PathBuf>,
    /// Destination MP4 file path to materialize (copies cached render if cache hits).
    pub out_path: PathBuf,
    /// Directory storing deterministic per-clip cached renders (`<clip>_<mode>_<hash16>.mp4`).
    pub cache_dir: PathBuf,
    /// Working temp directory where filter scripts and ASS files are written (used as FFmpeg `current_dir`).
    pub temp_dir: PathBuf,
    /// Optional shared per-project fonts directory passed to libass (`:fontsdir=`).
    pub fonts_dir: Option<PathBuf>,
    /// Draft mode renders at half resolution (540p short-side) from normalized proxies when available.
    pub draft: bool,
    /// Apply speech denoising before loudnorm on final renders.
    pub denoise_audio: bool,
    /// Target integrated loudness in LUFS for two-pass EBU R128 normalization (default `-14.0`).
    pub target_lufs: Option<f64>,
    /// Maximum true peak in dBTP for two-pass loudness normalization (default `-1.5`).
    pub target_true_peak: Option<f64>,
    /// FFmpeg video encoder (`libx264` by default).
    pub encoder: String,
    /// Optional FFmpeg `-threads` limit.
    pub threads: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct MinimalExportResult {
    pub output_path: PathBuf,
    pub cache_path: PathBuf,
    pub cache_key: String,
    pub cache_hit: bool,
    pub width: u32,
    pub height: u32,
    pub duration_sec: f64,
    pub ass_path: Option<PathBuf>,
}

fn hex_to_ass_color(hex: &str) -> String {
    let h = hex.trim().trim_start_matches('#');
    if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return "&H00FFFFFF&".to_string();
    }
    let r = &h[0..2];
    let g = &h[2..4];
    let b = &h[4..6];
    format!("&H00{}{}{}&", b, g, r)
}

fn format_ffmpeg_path_escaped(p: &Path) -> String {
    p.to_string_lossy()
        .replace('\\', "/")
        .replace(':', "\\:")
        .replace('\'', "\\'")
}

fn build_atempo_chain(speed: f64) -> Vec<String> {
    let mut rem = speed.clamp(0.25, 4.0);
    if (rem - 1.0).abs() < 0.001 {
        return Vec::new();
    }
    let mut filters = Vec::new();
    while rem > 2.0 + 1e-6 {
        filters.push("atempo=2.0".to_string());
        rem /= 2.0;
    }
    while rem < 0.5 - 1e-6 {
        filters.push("atempo=0.5".to_string());
        rem /= 0.5;
    }
    filters.push(format!("atempo={:.5}", rem));
    filters
}

/// Deterministic per-clip cache key derived from canonical timeline JSON hash,
/// sorted asset content hashes, render mode flags, loudness target, and compiler version.
pub fn compute_export_cache_key(
    timeline: &Timeline,
    draft: bool,
    denoise_audio: bool,
    target_lufs: f64,
    target_true_peak: f64,
) -> String {
    let tl_hash = canonical_timeline_hash(timeline);
    let mut asset_hashes: BTreeMap<&str, &str> = BTreeMap::new();
    for a in &timeline.assets {
        asset_hashes.insert(a.id.as_str(), a.path_hash.as_str());
    }
    let mut h = Sha256::new();
    h.update(MINIMAL_COMPILER_VERSION.as_bytes());
    h.update(b"|");
    h.update(tl_hash.as_bytes());
    h.update(b"|");
    h.update(if draft { b"draft" } else { b"final" });
    h.update(b"|");
    h.update(if denoise_audio {
        b"denoise".as_slice()
    } else {
        b"raw".as_slice()
    });
    h.update(format!("|lufs={:.2}|tp={:.2}", target_lufs, target_true_peak).as_bytes());
    for (k, v) in asset_hashes {
        h.update(b"|");
        h.update(k.as_bytes());
        h.update(b"=");
        h.update(v.as_bytes());
    }
    h.finalize().iter().map(|b| format!("{:02x}", b)).collect()
}

/// Build an ASS subtitle script from the timeline's caption track using hardened ASS escaping.
pub fn build_timeline_ass(
    timeline: &Timeline,
    target_w: u32,
    target_h: u32,
    draft: bool,
) -> Option<String> {
    let cap_track = timeline
        .tracks
        .iter()
        .find(|t| t.track_type == TrackType::Caption && !t.hidden)?;
    if cap_track.captions.is_empty() {
        return None;
    }

    let cs = &timeline.caption_style_default;
    let base_fs = if draft {
        (cs.font_size / 2).max(20)
    } else {
        cs.font_size.max(36)
    };
    let mut style = get_caption_style(&cs.template_id, &cs.font_family, base_fs, &cs.primary_color);
    if !cs.animation.trim().is_empty() && cs.template_id == "default" {
        style.animation = cs.animation.clone();
    }
    if !cs.highlight_color.trim().is_empty() && cs.template_id == "default" {
        style.highlight_color = hex_to_ass_color(&cs.highlight_color);
    }
    if !cs.outline_color.trim().is_empty() && cs.template_id == "default" {
        style.stroke_color = hex_to_ass_color(&cs.outline_color);
    }
    let y_frac = match cs.position.as_str() {
        "top" => 0.16,
        "center" | "middle" => 0.50,
        _ => style.position_y_frac,
    };
    let y_pos = ((target_h as f64) * y_frac).round() as u32;

    let mut ass = format!(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: {}\nPlayResY: {}\nWrapStyle: 2\nScaledBorderAndShadow: yes\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,{},{},{},&H00000000,{},{},1,0,0,0,100,100,0,0,1,{},0,5,60,60,60,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n",
        target_w,
        target_h,
        escape_ass_text(&style.font_family),
        style.font_size,
        style.primary_color,
        style.stroke_color,
        if style.background { "&H99000000" } else { "&H00000000" },
        style.stroke_width
    );

    let mut sorted_caps = cap_track.captions.clone();
    sorted_caps.sort_by_key(|c| c.start_us);

    for seg in &sorted_caps {
        let seg_primary = seg
            .speaker
            .as_deref()
            .and_then(|sp| cs.speaker_colors.get(sp))
            .map(|c| hex_to_ass_color(c))
            .unwrap_or_else(|| style.primary_color.clone());

        if seg.words.is_empty() {
            continue;
        }
        let fmt_word = |raw: &str| -> String {
            let cleaned = if style.profanity_mask {
                mask_profanity(raw)
            } else {
                raw.to_string()
            };
            if style.uppercase {
                cleaned.to_uppercase()
            } else {
                cleaned
            }
        };

        if style.word_pop && style.animation != "slide_fade" && style.animation != "static" {
            for (i, tw) in seg.words.iter().enumerate() {
                let ws = (tw.start_us as f64 / 1_000_000.0).max(0.0);
                let we = (tw.end_us as f64 / 1_000_000.0).max(ws + 0.12);
                let mut line = String::new();
                for (j, w) in seg.words.iter().enumerate() {
                    if style.animation == "typewriter" && j > i {
                        continue;
                    }
                    let txt = escape_ass_text(&fmt_word(&w.text));
                    let is_emph = style
                        .emphasis_words
                        .iter()
                        .any(|e| !e.is_empty() && txt.to_ascii_lowercase().contains(e.as_str()));
                    if i == j {
                        let tag = match style.animation.as_str() {
                            "bounce" => format!(
                                "{{\\c{}\\fscx100\\fscy100\\t(0,110,\\fscx128\\fscy128)\\t(110,240,\\fscx108\\fscy108)}}{}{{\\r}} ",
                                style.highlight_color, txt
                            ),
                            "shake" => format!(
                                "{{\\c{}\\fscx116\\fscy116\\frz3\\t(0,75,\\frz-3)\\t(75,150,\\frz0)}}{}{{\\r}} ",
                                style.highlight_color, txt
                            ),
                            _ => format!(
                                "{{\\c{}\\fscx{}\\fscy{}}}{}{{\\r}} ",
                                style.highlight_color,
                                if is_emph { 124 } else { 114 },
                                if is_emph { 124 } else { 114 },
                                txt
                            ),
                        };
                        line.push_str(&tag);
                    } else {
                        let color = if is_emph {
                            &style.highlight_color
                        } else {
                            &seg_primary
                        };
                        line.push_str(&format!("{{\\c{}}}{} ", color, txt));
                    }
                }
                ass.push_str(&format!(
                    "Dialogue: 0,{},{},Default,,0,0,0,,{{\\pos({},{})}}{}\n",
                    ass_timestamp(ws),
                    ass_timestamp(we),
                    target_w / 2,
                    y_pos,
                    line.trim_end()
                ));
            }
        } else {
            let ls = (seg.start_us as f64 / 1_000_000.0).max(0.0);
            let le = (seg.end_us as f64 / 1_000_000.0).max(ls + 0.15);
            let full = seg
                .words
                .iter()
                .map(|w| escape_ass_text(&fmt_word(&w.text)))
                .collect::<Vec<_>>()
                .join(" ");
            let fade_tag = if style.animation == "slide_fade" {
                "\\fad(120,90)"
            } else {
                ""
            };
            ass.push_str(&format!(
                "Dialogue: 0,{},{},Default,,0,0,0,,{{\\pos({},{}){}\\c{}}}{}\n",
                ass_timestamp(ls),
                ass_timestamp(le),
                target_w / 2,
                y_pos,
                fade_tag,
                seg_primary,
                full
            ));
        }
    }

    Some(ass)
}

fn resolve_item_source_path(
    item: &Item,
    timeline: &Timeline,
    config: &MinimalExportConfig,
) -> Result<PathBuf> {
    let asset_id = item
        .asset_id
        .as_deref()
        .context("Video/audio item missing asset_id")?;
    let asset = timeline.assets.iter().find(|a| a.id == asset_id);
    if config.draft {
        if let Some(proxy_str) = asset.and_then(|a| a.proxy.as_deref()) {
            let pp = PathBuf::from(proxy_str);
            if pp.exists() {
                return Ok(pp);
            }
        }
    }
    if let Some(p) = config.asset_paths.get(asset_id) {
        if p.exists() {
            return Ok(p.clone());
        }
    }
    if let Some(proxy_str) = asset.and_then(|a| a.proxy.as_deref()) {
        let pp = PathBuf::from(proxy_str);
        if pp.exists() {
            return Ok(pp);
        }
    }
    bail!("Source file missing for timeline asset '{}'", asset_id)
}

/// Compile and render a minimal Timeline (`v1` video items with trim/speed/fit, linked `a1` audio
/// with trim/speed/volume/fades, and `c1` captions via hardened ASS) in ONE FFmpeg single-pass
/// command using `-filter_complex_script`, `-protocol_whitelist file,pipe`, and `-nostdin`.
pub async fn export_minimal_timeline(
    timeline: &Timeline,
    config: &MinimalExportConfig,
) -> Result<MinimalExportResult> {
    tokio::fs::create_dir_all(&config.cache_dir).await?;
    tokio::fs::create_dir_all(&config.temp_dir).await?;
    if let Some(parent) = config.out_path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }

    let full_w = timeline.canvas.w.max(360) & !1;
    let full_h = timeline.canvas.h.max(360) & !1;
    let (target_w, target_h) = if config.draft {
        ((full_w / 2).max(360) & !1, (full_h / 2).max(360) & !1)
    } else {
        (full_w, full_h)
    };

    let target_lufs = config
        .target_lufs
        .unwrap_or(DEFAULT_TARGET_LUFS)
        .clamp(-30.0, -5.0);
    let target_tp = config
        .target_true_peak
        .unwrap_or(DEFAULT_TARGET_TRUE_PEAK)
        .clamp(-9.0, -0.1);
    let cache_key = compute_export_cache_key(
        timeline,
        config.draft,
        config.denoise_audio,
        target_lufs,
        target_tp,
    );
    let cache_name = format!(
        "{}_{}_{}.mp4",
        timeline.clip_id,
        if config.draft { "draft" } else { "final" },
        &cache_key[..16]
    );
    let cache_path = config.cache_dir.join(cache_name);
    let duration_sec = (timeline.duration_us as f64 / 1_000_000.0).max(0.2);

    if cache_path.exists()
        && tokio::fs::metadata(&cache_path)
            .await
            .map(|m| m.len() > 1024)
            .unwrap_or(false)
    {
        if cache_path != config.out_path {
            tokio::fs::copy(&cache_path, &config.out_path).await?;
        }
        return Ok(MinimalExportResult {
            output_path: config.out_path.clone(),
            cache_path,
            cache_key,
            cache_hit: true,
            width: target_w,
            height: target_h,
            duration_sec,
            ass_path: None,
        });
    }

    let v_track = timeline
        .tracks
        .iter()
        .find(|t| t.track_type == TrackType::Video && !t.hidden)
        .context("Timeline has no active video track")?;
    let mut v_items = v_track.items.clone();
    v_items.sort_by_key(|it| it.start_us);
    if v_items.is_empty() {
        bail!("Timeline video track contains no items to render");
    }

    let a_items: Vec<Item> = timeline
        .tracks
        .iter()
        .find(|t| t.track_type == TrackType::Audio && !t.hidden && !t.muted)
        .map(|t| {
            let mut items = t.items.clone();
            items.sort_by_key(|it| it.start_us);
            items
        })
        .unwrap_or_default();

    // Register unique asset inputs cleanly once
    let mut input_paths: Vec<PathBuf> = Vec::new();
    let mut path_to_idx: HashMap<PathBuf, usize> = HashMap::new();
    let mut register_path = |p: PathBuf| -> usize {
        if let Some(&idx) = path_to_idx.get(&p) {
            return idx;
        }
        let idx = input_paths.len();
        path_to_idx.insert(p.clone(), idx);
        input_paths.push(p);
        idx
    };

    let mut v_inputs: Vec<(usize, &Item)> = Vec::with_capacity(v_items.len());
    for it in &v_items {
        let p = resolve_item_source_path(it, timeline, config)?;
        let canon = std::fs::canonicalize(&p).unwrap_or(p);
        let idx = register_path(canon);
        v_inputs.push((idx, it));
    }
    let mut a_inputs: Vec<(usize, &Item)> = Vec::with_capacity(a_items.len());
    for it in &a_items {
        let p = resolve_item_source_path(it, timeline, config)?;
        let canon = std::fs::canonicalize(&p).unwrap_or(p);
        let idx = register_path(canon);
        a_inputs.push((idx, it));
    }

    // Optimization for the most common single-clip contiguous slice: fast input pre-seek avoids
    // decoding an hour of video before `trim=start=...` while remaining 100% single-pass filter_complex.
    let single_fast_seek_s: Option<f64> = if input_paths.len() == 1
        && v_inputs.len() == 1
        && a_inputs.len() <= 1
        && a_inputs
            .first()
            .map(|(_, a)| a.source_in_us == v_inputs[0].1.source_in_us)
            .unwrap_or(true)
    {
        let src_in_s = (v_inputs[0].1.source_in_us as f64) / 1_000_000.0;
        if src_in_s > 3.0 {
            Some((src_in_s - 1.5).max(0.0))
        } else {
            None
        }
    } else {
        None
    };

    // Probe each unique source for legacy MKV/AVI stream rotation tags (ignored by FFmpeg autorotate)
    // and 10-bit pixel formats so VFR/HDR/rotated originals produce parity-clean SDR 30fps outputs.
    let mut input_quirks: Vec<(&'static str, bool)> = Vec::with_capacity(input_paths.len());
    for p in &input_paths {
        input_quirks.push(probe_video_quirks(p).await);
    }

    let mut fc_lines: Vec<String> = Vec::new();
    let mut v_labels: Vec<String> = Vec::with_capacity(v_inputs.len());
    for (seg_idx, (in_idx, it)) in v_inputs.iter().enumerate() {
        let base_shift = single_fast_seek_s.unwrap_or(0.0);
        let src_in_s = ((it.source_in_us as f64) / 1_000_000.0 - base_shift).max(0.0);
        let src_out_s = ((it.source_out_us as f64) / 1_000_000.0 - base_shift).max(src_in_s + 0.05);
        let spd = it.speed.clamp(0.25, 4.0);
        let lbl = format!("vseg_{}", seg_idx);
        let (legacy_rot, is_10bit) = input_quirks.get(*in_idx).copied().unwrap_or(("", false));
        let hdr_tonemap = if is_10bit {
            "eq=contrast=1.04:saturation=1.08,format=yuv420p,"
        } else {
            ""
        };

        let fit_chain = match it.transform.fit {
            FitMode::Fit | FitMode::Blur if timeline.canvas.ratio == "9:16" => format!(
                "split=2[bg_{i}][fg_{i}];[bg_{i}]scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h},boxblur=16:2[bgb_{i}];[fg_{i}]scale={w}:-2:force_original_aspect_ratio=decrease[fgb_{i}];[bgb_{i}][fgb_{i}]overlay=(W-w)/2:(H-h)/2,setsar=1",
                i = seg_idx,
                w = target_w,
                h = target_h
            ),
            FitMode::Fill => format!(
                "scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h},setsar=1",
                w = target_w,
                h = target_h
            ),
            _ => format!(
                "scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,setsar=1",
                w = target_w,
                h = target_h
            ),
        };

        let pts_expr = if (spd - 1.0).abs() > 0.001 {
            format!("(PTS-STARTPTS)/{:.5}", spd)
        } else {
            "PTS-STARTPTS".to_string()
        };
        let norm_prefix = format!("{}{}fps=30,", legacy_rot, hdr_tonemap);

        // Note: fit_chain may produce multiple sub-filters with `[bg_i][fg_i]` when Blur/9:16 Fit is active
        if fit_chain.contains("split=2") {
            let trimmed_lbl = format!("vtrim_{}", seg_idx);
            fc_lines.push(format!(
                "[{in_idx}:v]trim=start={s:.3}:end={e:.3},setpts={pts},{norm_prefix}null[{trimmed}];[{trimmed}]{fit}[{lbl}]",
                in_idx = in_idx,
                s = src_in_s,
                e = src_out_s,
                pts = pts_expr,
                norm_prefix = norm_prefix,
                trimmed = trimmed_lbl,
                fit = fit_chain,
                lbl = lbl
            ));
        } else {
            fc_lines.push(format!(
                "[{in_idx}:v]trim=start={s:.3}:end={e:.3},setpts={pts},{norm_prefix}{fit}[{lbl}]",
                in_idx = in_idx,
                s = src_in_s,
                e = src_out_s,
                pts = pts_expr,
                norm_prefix = norm_prefix,
                fit = fit_chain,
                lbl = lbl
            ));
        }
        v_labels.push(format!("[{}]", lbl));
    }

    let v_joined_lbl = if v_labels.len() > 1 {
        fc_lines.push(format!(
            "{}concat=n={}:v=1:a=0[vcat]",
            v_labels.join(""),
            v_labels.len()
        ));
        "vcat".to_string()
    } else {
        "vseg_0".to_string()
    };

    // Write optional ASS captions file inside temp_dir and apply with shared fontsdir
    let ass_filename = format!("tl_{}_{}.ass", timeline.clip_id, &cache_key[..10]);
    let ass_path = config.temp_dir.join(&ass_filename);
    let has_ass =
        if let Some(ass_text) = build_timeline_ass(timeline, target_w, target_h, config.draft) {
            tokio::fs::write(&ass_path, ass_text).await?;
            true
        } else {
            false
        };

    if has_ass {
        let fonts_dir_opt = config
            .fonts_dir
            .as_deref()
            .filter(|p| p.exists())
            .map(format_ffmpeg_path_escaped)
            .or_else(|| {
                let win_fonts = Path::new("C:\\Windows\\Fonts");
                win_fonts
                    .exists()
                    .then(|| format_ffmpeg_path_escaped(win_fonts))
            });
        let ass_filter = match fonts_dir_opt {
            Some(fd) => format!("ass='{}':fontsdir='{}'", ass_filename, fd),
            None => format!("ass='{}'", ass_filename),
        };
        fc_lines.push(format!("[{}]{}[vout]", v_joined_lbl, ass_filter));
    } else {
        fc_lines.push(format!("[{}]null[vout]", v_joined_lbl));
    }

    // Audio chain (two-pass loudnorm when !config.draft)
    let has_audio = !a_inputs.is_empty();
    if has_audio {
        let mut a_fc_pre: Vec<String> = Vec::new();
        let mut a_labels: Vec<String> = Vec::with_capacity(a_inputs.len());
        for (seg_idx, (in_idx, it)) in a_inputs.iter().enumerate() {
            let base_shift = single_fast_seek_s.unwrap_or(0.0);
            let src_in_s = ((it.source_in_us as f64) / 1_000_000.0 - base_shift).max(0.0);
            let src_out_s =
                ((it.source_out_us as f64) / 1_000_000.0 - base_shift).max(src_in_s + 0.05);
            let spd = it.speed.clamp(0.25, 4.0);
            let item_dur_s = ((src_out_s - src_in_s) / spd).max(0.1);
            let lbl = format!("aseg_{}", seg_idx);

            let mut chain = vec![
                format!("atrim=start={:.3}:end={:.3}", src_in_s, src_out_s),
                "asetpts=PTS-STARTPTS".to_string(),
            ];
            chain.extend(build_atempo_chain(spd));
            if (it.volume - 1.0).abs() > 0.005 {
                chain.push(format!("volume={:.3}", it.volume.clamp(0.0, 2.5)));
            }
            if it.fade_in_us > 0 {
                let d = (it.fade_in_us as f64 / 1_000_000.0).min(item_dur_s * 0.45);
                if d >= 0.01 {
                    chain.push(format!("afade=t=in:st=0:d={:.3}", d));
                }
            }
            if it.fade_out_us > 0 {
                let d = (it.fade_out_us as f64 / 1_000_000.0).min(item_dur_s * 0.45);
                let st = (item_dur_s - d).max(0.0);
                if d >= 0.01 {
                    chain.push(format!("afade=t=out:st={:.3}:d={:.3}", st, d));
                }
            }
            let stmt = format!("[{}:a]{}[{}]", in_idx, chain.join(","), lbl);
            a_fc_pre.push(stmt.clone());
            fc_lines.push(stmt);
            a_labels.push(format!("[{}]", lbl));
        }

        let a_joined = if a_labels.len() > 1 {
            let cat_stmt = format!(
                "{}concat=n={}:v=0:a=1[acat]",
                a_labels.join(""),
                a_labels.len()
            );
            a_fc_pre.push(cat_stmt.clone());
            fc_lines.push(cat_stmt);
            "acat".to_string()
        } else {
            "aseg_0".to_string()
        };

        if config.draft {
            fc_lines.push(format!("[{}]aresample=async=1:first_pts=0[aout]", a_joined));
        } else {
            let pre_filter = if config.denoise_audio {
                "highpass=f=80,afftdn=nf=-25"
            } else {
                "aresample=async=1"
            };
            let loudnorm_filter = build_two_pass_loudnorm_filter(
                &input_paths,
                single_fast_seek_s,
                &a_fc_pre,
                &a_joined,
                pre_filter,
                target_lufs,
                target_tp,
                &config.temp_dir,
                &cache_key,
            )
            .await;
            match loudnorm_filter {
                Some(ln) => fc_lines.push(format!(
                    "[{}]{},{},aresample=48000[aout]",
                    a_joined, pre_filter, ln
                )),
                None => fc_lines.push(format!("[{}]{}[aout]", a_joined, pre_filter)),
            }
        }
    }

    let fc_filename = format!("fc_{}_{}.txt", timeline.clip_id, &cache_key[..10]);
    let fc_path = config.temp_dir.join(&fc_filename);
    let fc_script = fc_lines.join(";\n");
    tokio::fs::write(&fc_path, &fc_script).await?;

    let abs_cache = if cache_path.is_absolute() {
        cache_path.clone()
    } else {
        std::env::current_dir()?.join(&cache_path)
    };

    let mut args: Vec<String> = vec![
        "-protocol_whitelist".into(),
        "file,pipe".into(),
        "-nostdin".into(),
        "-y".into(),
    ];
    for (idx, in_path) in input_paths.iter().enumerate() {
        if idx == 0 {
            if let Some(pre_s) = single_fast_seek_s {
                if pre_s > 0.0 {
                    args.extend(["-ss".into(), format!("{:.3}", pre_s)]);
                }
            }
        }
        args.extend(["-i".into(), in_path.to_string_lossy().to_string()]);
    }
    args.extend(["-filter_complex_script".into(), fc_filename.clone()]);
    args.extend(["-map".into(), "[vout]".into()]);
    if has_audio {
        args.extend(["-map".into(), "[aout]".into()]);
    }
    args.extend([
        "-r".into(),
        "30".into(),
        "-c:v".into(),
        if config.draft {
            "libx264".into()
        } else {
            config.encoder.clone()
        },
    ]);
    if config.draft || config.encoder == "libx264" {
        args.extend([
            "-preset".into(),
            if config.draft {
                "ultrafast"
            } else {
                "veryfast"
            }
            .into(),
            "-crf".into(),
            if config.draft { "26" } else { "21" }.into(),
        ]);
    }
    if let Some(th) = config.threads {
        if th > 0 {
            args.extend(["-threads".into(), th.to_string()]);
        }
    }
    args.extend([
        "-pix_fmt".into(),
        "yuv420p".into(),
        "-colorspace".into(),
        "bt709".into(),
        "-color_primaries".into(),
        "bt709".into(),
        "-color_trc".into(),
        "bt709".into(),
    ]);
    if has_audio {
        args.extend([
            "-c:a".into(),
            "aac".into(),
            "-b:a".into(),
            if config.draft { "96k" } else { "192k" }.into(),
            "-ar".into(),
            if config.draft { "44100" } else { "48000" }.into(),
        ]);
    }
    args.extend(["-movflags".into(), "+faststart".into()]);
    args.push(abs_cache.to_string_lossy().to_string());

    info!(
        "Exporting minimal timeline clip={} draft={} {}x{} cache_key={}.. using -filter_complex_script",
        timeline.clip_id,
        config.draft,
        target_w,
        target_h,
        &cache_key[..12]
    );

    let out = tokio::process::Command::new("ffmpeg")
        .args(&args)
        .current_dir(&config.temp_dir)
        .output()
        .await
        .context("Failed to spawn ffmpeg for minimal timeline export")?;

    let _ = tokio::fs::remove_file(&fc_path).await;

    if !out.status.success() || !abs_cache.exists() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let tail: String = stderr
            .lines()
            .rev()
            .take(8)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join(" | ");
        bail!("Minimal timeline export failed: {}", tail);
    }

    if abs_cache != config.out_path {
        tokio::fs::copy(&abs_cache, &config.out_path).await?;
    }

    Ok(MinimalExportResult {
        output_path: config.out_path.clone(),
        cache_path: abs_cache,
        cache_key,
        cache_hit: false,
        width: target_w,
        height: target_h,
        duration_sec,
        ass_path: if has_ass { Some(ass_path) } else { None },
    })
}

async fn probe_video_quirks(path: &Path) -> (&'static str, bool) {
    let out = tokio::process::Command::new("ffprobe")
        .args([
            "-protocol_whitelist",
            "file,pipe",
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_streams",
            "-of",
            "json",
            path.to_str().unwrap_or_default(),
        ])
        .output()
        .await;
    let Ok(out) = out else {
        return ("", false);
    };
    let Ok(v) = serde_json::from_slice::<Value>(&out.stdout) else {
        return ("", false);
    };
    let Some(vs) = v["streams"].as_array().and_then(|a| a.first()) else {
        return ("", false);
    };
    let has_dm = vs["side_data_list"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .any(|sd| sd["rotation"].is_number() || sd["displaymatrix"].is_string())
        })
        .unwrap_or(false);
    let tag_rot = vs["tags"]
        .as_object()
        .and_then(|m| m.iter().find(|(k, _)| k.eq_ignore_ascii_case("rotate")))
        .and_then(|(_, rv)| {
            rv.as_str()
                .and_then(|s| s.trim().parse::<f64>().ok())
                .or_else(|| rv.as_f64())
        })
        .map(|d| ((d.round() as i32 % 360) + 360) % 360)
        .unwrap_or(0);
    let legacy_rot = if !has_dm {
        match tag_rot {
            90 => "transpose=1,",
            180 => "hflip,vflip,",
            270 => "transpose=2,",
            _ => "",
        }
    } else {
        ""
    };
    let pix_fmt = vs["pix_fmt"].as_str().unwrap_or("");
    let color_tr = vs["color_transfer"].as_str().unwrap_or("");
    let is_10bit = pix_fmt.contains("10") || matches!(color_tr, "smpte2084" | "arib-std-b67");
    (legacy_rot, is_10bit)
}

/// Pass 1 of EBU R128 loudness normalization: measures integrated loudness (`input_i`),
/// true peak (`input_tp`), LRA, threshold, and offset via FFmpeg `loudnorm=print_format=json`,
/// returning a configured Pass-2 linear `loudnorm` filter expression (or skipping silence `<= -68 LUFS`).
#[allow(clippy::too_many_arguments)]
async fn build_two_pass_loudnorm_filter(
    input_paths: &[PathBuf],
    single_fast_seek_s: Option<f64>,
    a_fc_pre: &[String],
    a_joined_lbl: &str,
    pre_filter: &str,
    target_lufs: f64,
    target_tp: f64,
    temp_dir: &Path,
    cache_key: &str,
) -> Option<String> {
    let mut probe_lines = a_fc_pre.to_vec();
    probe_lines.push(format!(
        "[{}]{},loudnorm=I={:.2}:TP={:.2}:LRA=11:print_format=json[anorm_out]",
        a_joined_lbl, pre_filter, target_lufs, target_tp
    ));
    let fc_name = format!("anorm_{}.txt", &cache_key[..10]);
    let fc_path = temp_dir.join(&fc_name);
    if tokio::fs::write(&fc_path, probe_lines.join(";\n"))
        .await
        .is_err()
    {
        return Some(format!(
            "loudnorm=I={:.2}:TP={:.2}:LRA=11",
            target_lufs, target_tp
        ));
    }

    let mut args: Vec<String> = vec![
        "-protocol_whitelist".into(),
        "file,pipe".into(),
        "-nostdin".into(),
        "-y".into(),
    ];
    for (idx, p) in input_paths.iter().enumerate() {
        if idx == 0 {
            if let Some(pre_s) = single_fast_seek_s {
                if pre_s > 0.0 {
                    args.extend(["-ss".into(), format!("{:.3}", pre_s)]);
                }
            }
        }
        args.extend(["-i".into(), p.to_string_lossy().to_string()]);
    }
    args.extend([
        "-vn".into(),
        "-filter_complex_script".into(),
        fc_name,
        "-map".into(),
        "[anorm_out]".into(),
        "-f".into(),
        "null".into(),
        "-".into(),
    ]);

    let out = tokio::process::Command::new("ffmpeg")
        .args(&args)
        .current_dir(temp_dir)
        .output()
        .await;
    let _ = tokio::fs::remove_file(&fc_path).await;

    let Ok(out) = out else {
        return Some(format!(
            "loudnorm=I={:.2}:TP={:.2}:LRA=11",
            target_lufs, target_tp
        ));
    };
    let stderr = String::from_utf8_lossy(&out.stderr);
    let Some(json_start) = stderr.rfind('{') else {
        warn!("Two-pass loudnorm Pass 1 JSON missing; falling back to single-pass loudnorm");
        return Some(format!(
            "loudnorm=I={:.2}:TP={:.2}:LRA=11",
            target_lufs, target_tp
        ));
    };
    let Some(json_rel_end) = stderr[json_start..].rfind('}') else {
        return Some(format!(
            "loudnorm=I={:.2}:TP={:.2}:LRA=11",
            target_lufs, target_tp
        ));
    };
    let Ok(v) = serde_json::from_str::<Value>(&stderr[json_start..=json_start + json_rel_end])
    else {
        return Some(format!(
            "loudnorm=I={:.2}:TP={:.2}:LRA=11",
            target_lufs, target_tp
        ));
    };

    let parse_f = |k: &str| -> Option<f64> {
        v.get(k)
            .and_then(|x| {
                x.as_str()
                    .and_then(|s| s.parse::<f64>().ok())
                    .or_else(|| x.as_f64())
            })
            .filter(|x| x.is_finite())
    };
    let (Some(in_i), Some(in_tp), Some(in_lra), Some(in_th), Some(offset)) = (
        parse_f("input_i"),
        parse_f("input_tp"),
        parse_f("input_lra"),
        parse_f("input_thresh"),
        parse_f("target_offset"),
    ) else {
        return Some(format!(
            "loudnorm=I={:.2}:TP={:.2}:LRA=11",
            target_lufs, target_tp
        ));
    };

    if in_i <= -68.0 {
        warn!(
            "Skipping loudness boost on near-silent clip (input_i={:.1} LUFS)",
            in_i
        );
        return None;
    }

    Some(format!(
        "loudnorm=I={:.2}:TP={:.2}:LRA=11:measured_I={:.2}:measured_TP={:.2}:measured_LRA={:.2}:measured_thresh={:.2}:offset={:.2}:linear=true",
        target_lufs, target_tp, in_i, in_tp, in_lra, in_th, offset
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::timeline::schema::{
        Canvas, CaptionSegment, CaptionStyle, CaptionWord, ItemFlags, TimelineAsset, Track,
        CURRENT_SCHEMA_VERSION,
    };

    fn sample_doc() -> Timeline {
        Timeline {
            schema_version: CURRENT_SCHEMA_VERSION,
            id: "tl-1".into(),
            clip_id: "clip-1".into(),
            fps: 30.0,
            duration_us: 3_000_000,
            canvas: Canvas {
                w: 1080,
                h: 1920,
                ratio: "9:16".into(),
            },
            tracks: vec![Track {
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
                    start_us: 100_000,
                    end_us: 2_000_000,
                    words: vec![CaptionWord {
                        text: "{\\fad(0,0)}Injected\\Test".into(),
                        start_us: 100_000,
                        end_us: 1_500_000,
                    }],
                    speaker: None,
                    style_override: None,
                    flags: ItemFlags::default(),
                }],
            }],
            assets: vec![TimelineAsset {
                id: "a-1".into(),
                kind: "video".into(),
                path_hash: "deadbeef".into(),
                duration_us: 3_000_000,
                size: 100,
                proxy: None,
                waveform: None,
                thumbs: None,
                license_note: None,
                uploaded_by_user: false,
            }],
            markers: Vec::new(),
            caption_style_default: CaptionStyle::default(),
            revision: 1,
        }
    }

    #[test]
    fn export_cache_key_is_deterministic_across_revisions() {
        let d1 = sample_doc();
        let mut d2 = d1.clone();
        d2.revision = 42;
        assert_eq!(
            compute_export_cache_key(
                &d1,
                false,
                false,
                DEFAULT_TARGET_LUFS,
                DEFAULT_TARGET_TRUE_PEAK
            ),
            compute_export_cache_key(
                &d2,
                false,
                false,
                DEFAULT_TARGET_LUFS,
                DEFAULT_TARGET_TRUE_PEAK
            )
        );
        assert_ne!(
            compute_export_cache_key(
                &d1,
                false,
                false,
                DEFAULT_TARGET_LUFS,
                DEFAULT_TARGET_TRUE_PEAK
            ),
            compute_export_cache_key(
                &d1,
                true,
                false,
                DEFAULT_TARGET_LUFS,
                DEFAULT_TARGET_TRUE_PEAK
            )
        );
        assert_ne!(
            compute_export_cache_key(&d1, false, false, -14.0, -1.5),
            compute_export_cache_key(&d1, false, false, -16.0, -1.5)
        );
    }

    #[test]
    fn build_timeline_ass_escapes_user_override_braces() {
        let d = sample_doc();
        let ass = build_timeline_ass(&d, 1080, 1920, false).expect("ass content");
        assert!(!ass.contains("{\\fad(0,0)}"));
        assert!(ass.contains("INJECTED"));
    }
}
