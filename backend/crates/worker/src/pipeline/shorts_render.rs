use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tracing::{info, warn};

use crate::pipeline::caption::{build_ass_content, get_caption_style};
use crate::pipeline::clip::detect_hw_encoder;
use crate::pipeline::crop::output_dimensions;
use crate::pipeline::perf::encoder_args;
use crate::pipeline::qa::{auto_fix_clip_if_needed, run_clip_qa_gate, ClipQaReport};
use crate::pipeline::transcribe::DeepgramWord;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShortsRenderOptions {
    pub clip_id: String,
    pub task_id: String,
    pub start: f64,
    pub end: f64,
    pub title: String,
    pub score: i32,
    pub clip_order: usize,
    pub ratio: String,
    pub layout: String,
    pub caption_style: String,
    pub font_family: String,
    pub font_size: i32,
    pub hook_text: Option<String>,
    pub trim_silences: bool,
    pub denoise_audio: bool,
    pub watermark_path: Option<PathBuf>,
    pub segments: Option<Vec<(f64, f64)>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FastPassConfig {
    pub draft: bool,
    /// Subtract `local_offset` when seeking inside a clipped/section-downloaded file.
    pub local_offset: f64,
    pub encoder: String,
    pub threads: usize,
    pub run_qa: bool,
    pub zoom_punch: bool,
    pub fade_transitions: bool,
    pub progress_bar: bool,
    pub color_grade: String,
}

impl Default for FastPassConfig {
    fn default() -> Self {
        Self {
            draft: false,
            local_offset: 0.0,
            encoder: "libx264".into(),
            threads: 4,
            run_qa: true,
            zoom_punch: true,
            fade_transitions: true,
            progress_bar: false,
            color_grade: "clean".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderedShortResult {
    pub mp4_path: PathBuf,
    pub srt_path: PathBuf,
    pub thumbnail_path: PathBuf,
    pub qa_report: ClipQaReport,
}

pub fn ratio_dimensions(ratio: &str) -> (u32, u32) {
    match ratio {
        "9:16" => (1080, 1920),
        "1:1" => (1080, 1080),
        "4:5" => (1080, 1350),
        "3:4" => (1080, 1440),
        "16:9" => (1920, 1080),
        _ => (1080, 1920),
    }
}

pub fn slugify_title(title: &str) -> String {
    let mut s = String::with_capacity(title.len().min(48));
    let mut last_dash = false;
    for ch in title.chars() {
        if ch.is_ascii_alphanumeric() {
            s.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !s.is_empty() {
            s.push('-');
            last_dash = true;
        }
        if s.len() >= 42 {
            break;
        }
    }
    let trimmed = s.trim_matches('-');
    if trimmed.is_empty() {
        "clip".to_string()
    } else {
        trimmed.to_string()
    }
}

fn format_srt_ts(secs: f64) -> String {
    let ms = (secs.max(0.0) * 1000.0).round() as u64;
    let h = ms / 3_600_000;
    let m = (ms % 3_600_000) / 60_000;
    let s = (ms % 60_000) / 1000;
    let rem = ms % 1000;
    format!("{:02}:{:02}:{:02},{:03}", h, m, s, rem)
}

/// Generate clean SRT caption text shifted cleanly relative to the clip start.
pub fn build_clip_srt(words: &[DeepgramWord], start: f64, end: f64) -> String {
    let slice: Vec<&DeepgramWord> = words
        .iter()
        .filter(|w| w.end >= start && w.start <= end)
        .collect();
    if slice.is_empty() {
        return String::new();
    }

    let mut cues = Vec::new();
    let mut chunk: Vec<&DeepgramWord> = Vec::new();
    let mut idx = 1usize;

    for (i, &w) in slice.iter().enumerate() {
        chunk.push(w);
        let pw = w.punctuated_word.as_deref().unwrap_or(&w.word);
        let pause = slice.get(i + 1).map(|nx| nx.start - w.end >= 0.45).unwrap_or(true);
        if chunk.len() >= 5 || (pause && chunk.len() >= 2) || pw.ends_with('.') || pw.ends_with('?') || pw.ends_with('!') || i == slice.len() - 1 {
            let cs = (chunk.first().unwrap().start - start).max(0.0);
            let ce = (chunk.last().unwrap().end - start).max(cs + 0.25);
            let line = chunk
                .iter()
                .map(|x| x.punctuated_word.as_deref().unwrap_or(&x.word))
                .collect::<Vec<_>>()
                .join(" ");
            cues.push(format!("{}\n{} --> {}\n{}\n", idx, format_srt_ts(cs), format_srt_ts(ce), line));
            idx += 1;
            chunk.clear();
        }
    }
    cues.join("\n")
}

/// Escape text cleanly for FFmpeg drawtext filter.
fn escape_drawtext(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace(':', "\\:")
        .replace('\'', "\\'")
        .replace('%', "\\%")
}

/// Render an edited platform-ready Short (1080x1920 H.264 + AAC CFR +faststart,
/// reframe layout, hook overlay, burned animated captions, loudness normalization, QA gate).
pub async fn render_edited_short(
    source_video: &Path,
    export_dir: &Path,
    temp_dir: &Path,
    words: &[DeepgramWord],
    opts: &ShortsRenderOptions,
) -> Result<RenderedShortResult> {
    tokio::fs::create_dir_all(export_dir).await?;
    tokio::fs::create_dir_all(temp_dir).await?;

    let (target_w, target_h) = ratio_dimensions(&opts.ratio);
    let slug = slugify_title(&opts.title);
    let stem = format!("{:02}-{}-{}", opts.clip_order.max(1), slug, opts.score);
    let out_mp4 = export_dir.join(format!("{}.mp4", stem));
    let out_srt = export_dir.join(format!("{}.srt", stem));
    let out_thumb = export_dir.join(format!("{}.jpg", stem));

    // Write SRT alongside MP4
    let srt_text = build_clip_srt(words, opts.start, opts.end);
    if !srt_text.is_empty() {
        tokio::fs::write(&out_srt, &srt_text).await?;
    }

    let ass_filename = format!("short_{}_{}.ass", opts.clip_id, opts.clip_order);
    let ass_path = temp_dir.join(&ass_filename);
    let clip_word_refs: Vec<&DeepgramWord> = words
        .iter()
        .filter(|w| w.end >= opts.start && w.start <= opts.end)
        .collect();

    let style = get_caption_style(
        &opts.caption_style,
        &opts.font_family,
        opts.font_size.max(36),
        "#FFFFFF",
    );
    let dur = (opts.end - opts.start).max(1.0);
    let ass_ok = if !clip_word_refs.is_empty() {
        let ass_content = build_ass_content(
            &clip_word_refs,
            opts.start,
            &style,
            opts.hook_text.as_deref(),
            dur,
            target_w,
            target_h,
        );
        tokio::fs::write(&ass_path, &ass_content).await.is_ok()
    } else {
        false
    };

    // Determine source dimensions via ffprobe to pick graceful Reframe / Fit layout
    let probe_dim = tokio::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height",
            "-of",
            "csv=p=0:s=x",
            source_video.to_str().unwrap_or_default(),
        ])
        .output()
        .await
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "1920x1080".into());
    let mut parts = probe_dim.split('x');
    let src_w: u32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(1920);
    let src_h: u32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(1080);

    let (dim_w, dim_h) = output_dimensions(&opts.ratio);
    let (target_w, target_h) = if dim_w > 0 && dim_h > 0 { (dim_w, dim_h) } else { (target_w, target_h) };
    let effective_layout = if opts.layout == "auto" {
        if src_w > src_h && opts.ratio == "9:16" {
            "fit"
        } else {
            "full"
        }
    } else {
        opts.layout.as_str()
    };

    let mut vf_chain = if opts.ratio == "9:16" && effective_layout == "fit" && src_w > src_h {
        format!(
            "split=2[bg][fg];[bg]scale={}:{}:force_original_aspect_ratio=increase,crop={}:{},boxblur=20:2[bgb];[fg]scale={}:-2:force_original_aspect_ratio=decrease[fgb];[bgb][fgb]overlay=(W-w)/2:(H-h)/2,setsar=1",
            target_w, target_h, target_w, target_h, target_w
        )
    } else if opts.ratio == "9:16" {
        format!(
            "scale={}:{}:force_original_aspect_ratio=increase,crop={}:{},setsar=1",
            target_w, target_h, target_w, target_h
        )
    } else {
        format!(
            "scale={}:{}:force_original_aspect_ratio=decrease,pad={}:{}:(ow-iw)/2:(oh-ih)/2,setsar=1",
            target_w, target_h, target_w, target_h
        )
    };

    // Optional hook badge at start (first 2.8s)
    if let Some(hook) = opts.hook_text.as_deref().filter(|h| !h.trim().is_empty()) {
        let escaped = escape_drawtext(hook.trim());
        let fontfile = [
            "C:\\Windows\\Fonts\\arialbd.ttf",
            "C:\\Windows\\Fonts\\arial.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        ]
        .iter()
        .find(|p| Path::new(p).exists())
        .map(|p| {
            let norm = p.replace('\\', "/").replace(':', "\\:");
            format!("fontfile='{}':", norm)
        })
        .unwrap_or_default();
        vf_chain.push_str(&format!(
            ",drawtext={}text='{}':fontsize=52:fontcolor=white:borderw=4:bordercolor=black:box=1:boxcolor=black@0.65:boxborderw=14:x=(w-text_w)/2:y=190:enable='between(t,0,2.8)'",
            fontfile, escaped
        ));
    }

    if ass_ok && ass_path.exists() {
        // Use relative filename from current_dir(temp_dir) so libass never breaks on Windows ':' or non-ASCII paths.
        if Path::new("C:\\Windows\\Fonts").exists() {
            vf_chain.push_str(&format!(",ass='{}':fontsdir='C\\:/Windows/Fonts'", ass_filename));
        } else {
            vf_chain.push_str(&format!(",ass='{}'", ass_filename));
        }
    }

    let mut af_chain = Vec::new();
    if opts.denoise_audio {
        af_chain.push("highpass=f=80,afftdn=nf=-25".to_string());
    }
    af_chain.push("loudnorm=I=-14:TP=-1.5:LRA=11".to_string());

    let encoder = detect_hw_encoder().await;
    info!(
        "Rendering edited Short {} [{:.2}s-{:.2}s] ({}x{}, encoder={}, layout={})",
        out_mp4.display(),
        opts.start,
        opts.end,
        target_w,
        target_h,
        encoder,
        effective_layout
    );

    let abs_source = std::fs::canonicalize(source_video).unwrap_or_else(|_| source_video.to_path_buf());
    let abs_out = if out_mp4.is_absolute() {
        out_mp4.clone()
    } else {
        std::env::current_dir().unwrap_or_default().join(&out_mp4)
    };

    let mut args = vec![
        "-y".to_string(),
        "-ss".into(),
        format!("{:.3}", opts.start),
        "-t".into(),
        format!("{:.3}", dur),
        "-i".into(),
        abs_source.to_str().unwrap_or_default().to_string(),
        "-vf".into(),
        vf_chain,
        "-af".into(),
        af_chain.join(","),
        "-c:v".into(),
        encoder.into(),
        "-r".into(),
        "30".into(),
        "-pix_fmt".into(),
        "yuv420p".into(),
    ];
    if encoder == "libx264" {
        args.extend(["-preset".into(), "veryfast".into(), "-crf".into(), "21".into()]);
    }
    args.extend([
        "-c:a".into(),
        "aac".into(),
        "-b:a".into(),
        "128k".into(),
        "-ar".into(),
        "44100".into(),
        "-movflags".into(),
        "+faststart".into(),
        abs_out.to_str().unwrap_or_default().to_string(),
    ]);

    let out = tokio::process::Command::new("ffmpeg")
        .args(&args)
        .current_dir(temp_dir)
        .output()
        .await?;

    if ass_path.exists() {
        let _ = tokio::fs::remove_file(&ass_path).await;
    }

    if !out.status.success() || !out_mp4.exists() {
        let err = String::from_utf8_lossy(&out.stderr);
        let tail: String = err.lines().rev().take(6).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" | ");
        anyhow::bail!("Short render failed for {}: {}", out_mp4.display(), tail);
    }

    // Automatic QA gate + auto-fix pass if needed
    let mut qa = run_clip_qa_gate(
        &opts.clip_id,
        &out_mp4,
        dur,
        target_w,
        target_h,
        Some(&srt_text),
        temp_dir,
    )
    .await?;

    if !qa.passed || qa.loudness_lufs.map(|l| l.is_finite() && (l - (-14.0)).abs() > 2.5).unwrap_or(false) {
        if auto_fix_clip_if_needed(&out_mp4, &qa, target_w, target_h).await.unwrap_or(false) {
            qa = run_clip_qa_gate(
                &opts.clip_id,
                &out_mp4,
                dur,
                target_w,
                target_h,
                Some(&srt_text),
                temp_dir,
            )
            .await?;
        } else {
            warn!("Auto-fix did not clear QA warnings on {}", out_mp4.display());
        }
    }

    if let Some(first_thumb) = qa.thumbnails.first() {
        let _ = tokio::fs::copy(first_thumb, &out_thumb).await;
    }

    Ok(RenderedShortResult {
        mp4_path: out_mp4,
        srt_path: out_srt,
        thumbnail_path: out_thumb,
        qa_report: qa,
    })
}

/// High-speed single-pass FFmpeg renderer supporting both Draft (`540x960 ultrafast`) and Final (`1080x1920` HW/calibrated + BT.709 + AAC 192k 48kHz + -14 LUFS) with fast two-stage pre-seek.
pub async fn render_single_pass_clip(
    source_video: &Path,
    export_dir: &Path,
    temp_dir: &Path,
    words: &[DeepgramWord],
    opts: &ShortsRenderOptions,
    pass: &FastPassConfig,
) -> Result<(PathBuf, Option<ClipQaReport>)> {
    tokio::fs::create_dir_all(export_dir).await?;
    tokio::fs::create_dir_all(temp_dir).await?;

    let (full_w, full_h) = output_dimensions(&opts.ratio);
    let (target_w, target_h) = if pass.draft {
        ((full_w / 2).max(360) & !1, (full_h / 2).max(360) & !1)
    } else {
        (full_w.max(360), full_h.max(360))
    };

    let slug = slugify_title(&opts.title);
    let suffix = if pass.draft { "_draft" } else { "" };
    let stem = format!("{:02}-{}-{}{}", opts.clip_order.max(1), slug, opts.score, suffix);
    let out_mp4 = export_dir.join(format!("{}.mp4", stem));
    let dur = (opts.end - opts.start).max(1.0);

    // Relative seeking inside full or `--download-sections` source
    let rel_start = (opts.start - pass.local_offset).max(0.0);
    let pre_seek = (rel_start - 1.5).max(0.0);
    let post_seek = (rel_start - pre_seek).max(0.0);

    let ass_filename = format!("sp_{}_{}_{}.ass", opts.clip_id, if pass.draft { "d" } else { "f" }, opts.clip_order);
    let ass_path = temp_dir.join(&ass_filename);
    let clip_word_refs: Vec<&DeepgramWord> = words
        .iter()
        .filter(|w| w.end >= opts.start && w.start <= opts.end)
        .collect();
    let base_fs = if pass.draft { (opts.font_size / 2).max(20) } else { opts.font_size.max(42) };
    let style = get_caption_style(&opts.caption_style, &opts.font_family, base_fs, "#FFFFFF");
    let ass_ok = if !clip_word_refs.is_empty() {
        let ass_content = build_ass_content(
            &clip_word_refs,
            opts.start,
            &style,
            if pass.draft { None } else { opts.hook_text.as_deref() },
            dur,
            target_w,
            target_h,
        );
        tokio::fs::write(&ass_path, &ass_content).await.is_ok()
    } else {
        false
    };

    // Single-pass reframe + optional mild color grade + transitions + hook overlay + burned ASS captions
    let mut vf_chain = if opts.ratio == "9:16" && opts.layout == "fit" {
        format!(
            "split=2[bg][fg];[bg]scale={}:{}:force_original_aspect_ratio=increase,crop={}:{},boxblur=16:2[bgb];[fg]scale={}:-2:force_original_aspect_ratio=decrease[fgb];[bgb][fgb]overlay=(W-w)/2:(H-h)/2,setsar=1",
            target_w, target_h, target_w, target_h, target_w
        )
    } else if opts.ratio == "9:16" {
        format!(
            "scale={}:{}:force_original_aspect_ratio=increase,crop={}:{},setsar=1",
            target_w, target_h, target_w, target_h
        )
    } else {
        format!(
            "scale={}:{}:force_original_aspect_ratio=decrease,pad={}:{}:(ow-iw)/2:(oh-ih)/2,setsar=1",
            target_w, target_h, target_w, target_h
        )
    };

    if !pass.draft {
        match pass.color_grade.as_str() {
            "vivid" => vf_chain.push_str(",eq=contrast=1.06:saturation=1.18"),
            "warm" => vf_chain.push_str(",colorbalance=rs=0.04:gs=0.01:bs=-0.04"),
            "cinematic" => vf_chain.push_str(",eq=contrast=1.08:saturation=0.95"),
            "mono" => vf_chain.push_str(",hue=s=0"),
            _ => {}
        }
        if pass.fade_transitions && dur >= 3.0 {
            vf_chain.push_str(",fade=t=in:st=0:d=0.18");
        }
        if pass.progress_bar {
            vf_chain.push_str(&format!(",drawbox=x=0:y=ih-10:w=iw*min(1\\,t/{:.2}):h=10:color=#EB64B6:t=fill", dur));
        }
        if let Some(hook) = opts.hook_text.as_deref().filter(|h| !h.trim().is_empty()) {
            let escaped = escape_drawtext(hook.trim());
            let fontfile = [
                "C:\\Windows\\Fonts\\arialbd.ttf",
                "C:\\Windows\\Fonts\\arial.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            ]
            .iter()
            .find(|p| Path::new(p).exists())
            .map(|p| format!("fontfile='{}':", p.replace('\\', "/").replace(':', "\\:")))
            .unwrap_or_default();
            vf_chain.push_str(&format!(
                ",drawtext={}text='{}':fontsize=50:fontcolor=white:borderw=4:bordercolor=black:box=1:boxcolor=black@0.72:boxborderw=14:x=(w-text_w)/2:y=180:enable='between(t,0,2.8)'",
                fontfile, escaped
            ));
        }
    }

    if ass_ok && ass_path.exists() {
        if Path::new("C:\\Windows\\Fonts").exists() {
            vf_chain.push_str(&format!(",ass='{}':fontsdir='C\\:/Windows/Fonts'", ass_filename));
        } else {
            vf_chain.push_str(&format!(",ass='{}'", ass_filename));
        }
    }

    let af = if pass.draft {
        "aresample=async=1:first_pts=0".to_string()
    } else if opts.denoise_audio {
        format!(
            "highpass=f=80,afftdn=nf=-25,loudnorm=I=-14:TP=-1.5:LRA=11,afade=t=in:st=0:d=0.05,afade=t=out:st={:.2}:d=0.08",
            (dur - 0.1).max(0.1)
        )
    } else {
        format!(
            "loudnorm=I=-14:TP=-1.5:LRA=11,afade=t=in:st=0:d=0.05,afade=t=out:st={:.2}:d=0.08",
            (dur - 0.1).max(0.1)
        )
    };

    let abs_source = std::fs::canonicalize(source_video).unwrap_or_else(|_| source_video.to_path_buf());
    let abs_out = if out_mp4.is_absolute() {
        out_mp4.clone()
    } else {
        std::env::current_dir().unwrap_or_default().join(&out_mp4)
    };

    let run_encode = |encoder_name: &str| {
        let mut args = vec![
            "-y".to_string(),
            "-ss".into(),
            format!("{:.3}", pre_seek),
            "-i".into(),
            abs_source.to_str().unwrap_or_default().to_string(),
            "-ss".into(),
            format!("{:.3}", post_seek),
            "-t".into(),
            format!("{:.3}", dur),
            "-vf".into(),
            vf_chain.clone(),
            "-af".into(),
            af.clone(),
        ];
        args.extend(encoder_args(encoder_name, pass.draft, pass.threads));
        args.extend([
            "-pix_fmt".into(),
            "yuv420p".into(),
            "-colorspace".into(),
            "bt709".into(),
            "-color_primaries".into(),
            "bt709".into(),
            "-color_trc".into(),
            "bt709".into(),
            "-c:a".into(),
            "aac".into(),
            "-b:a".into(),
            if pass.draft { "96k" } else { "192k" }.into(),
            "-ar".into(),
            if pass.draft { "44100" } else { "48000" }.into(),
            "-movflags".into(),
            "+faststart".into(),
            abs_out.to_str().unwrap_or_default().to_string(),
        ]);
        args
    };

    let primary_enc = if pass.draft { "libx264" } else { pass.encoder.as_str() };
    let mut out = tokio::process::Command::new("ffmpeg")
        .args(run_encode(primary_enc))
        .current_dir(temp_dir)
        .output()
        .await?;

    if (!out.status.success() || !out_mp4.exists()) && primary_enc != "libx264" {
        warn!("Hardware encoder {} failed on clip {}; retrying cleanly on libx264", primary_enc, opts.clip_id);
        out = tokio::process::Command::new("ffmpeg")
            .args(run_encode("libx264"))
            .current_dir(temp_dir)
            .output()
            .await?;
    }

    if ass_path.exists() {
        let _ = tokio::fs::remove_file(&ass_path).await;
    }

    if !out.status.success() || !out_mp4.exists() {
        let err = String::from_utf8_lossy(&out.stderr);
        let tail: String = err.lines().rev().take(5).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" | ");
        anyhow::bail!("Single-pass render failed for {}: {}", out_mp4.display(), tail);
    }

    if pass.draft || !pass.run_qa {
        return Ok((out_mp4, None));
    }

    let qa = run_clip_qa_gate(&opts.clip_id, &out_mp4, dur, target_w, target_h, None, temp_dir).await?;
    Ok((out_mp4, Some(qa)))
}
