use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;
use tracing::{info, warn};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QaCheckItem {
    pub name: String,
    pub passed: bool,
    pub value: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipQaReport {
    pub clip_id: String,
    pub passed: bool,
    pub video_codec: String,
    pub audio_codec: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub duration_seconds: f64,
    pub planned_duration_seconds: f64,
    pub loudness_lufs: Option<f64>,
    pub black_frame_events: usize,
    pub freeze_events: usize,
    pub remux_ok: bool,
    pub caption_overflow_warnings: Vec<String>,
    pub warnings: Vec<String>,
    pub checks: Vec<QaCheckItem>,
    pub thumbnails: Vec<String>,
}

/// Measure integrated loudness (LUFS) via ffmpeg loudnorm analysis pass.
pub async fn measure_loudness_lufs(clip_path: &Path) -> Option<f64> {
    let out = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        tokio::process::Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-i",
                clip_path.to_str().unwrap_or_default(),
                "-af",
                "loudnorm=I=-14:TP=-1.5:LRA=11:print_format=json",
                "-f",
                "null",
                "-",
            ])
            .output(),
    )
    .await
    .ok()?
    .ok()?;
    let stderr = String::from_utf8_lossy(&out.stderr);
    let start_brace = stderr.rfind('{')?;
    let end_brace = stderr.rfind('}')?;
    if end_brace <= start_brace {
        return None;
    }
    let json: Value = serde_json::from_str(&stderr[start_brace..=end_brace]).ok()?;
    json["input_i"].as_str()?.trim().parse::<f64>().ok()
}

/// Measure black frames, freeze frames, and integrated loudness (LUFS) in one single-pass FFmpeg run.
async fn analyze_black_freeze_and_loudness(clip_path: &Path) -> ((usize, usize), Option<f64>) {
    let out = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        tokio::process::Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-threads",
                "2",
                "-filter_threads",
                "2",
                "-i",
                clip_path.to_str().unwrap_or_default(),
                "-vf",
                "blackdetect=d=0.5:pix_th=0.10,freezedetect=n=0.003:d=1.5",
                "-af",
                "loudnorm=I=-14:TP=-1.5:LRA=11:print_format=json",
                "-f",
                "null",
                "-",
            ])
            .output(),
    )
    .await;

    let mut black = 0usize;
    let mut freeze = 0usize;
    let mut lufs = None;
    if let Ok(Ok(o)) = out {
        let s = String::from_utf8_lossy(&o.stderr);
        black = s.matches("black_start:").count();
        freeze = s.matches("freeze_start:").count();
        if let (Some(sb), Some(eb)) = (s.rfind('{'), s.rfind('}')) {
            if eb > sb {
                if let Ok(v) = serde_json::from_str::<Value>(&s[sb..=eb]) {
                    lufs = v["input_i"]
                        .as_str()
                        .and_then(|x| x.trim().parse::<f64>().ok());
                }
            }
        }
    }
    ((black, freeze), lufs)
}

/// Check black frames and freeze frames on the rendered clip.
#[allow(dead_code)]
async fn detect_black_and_freeze(clip_path: &Path) -> (usize, usize) {
    let out = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        tokio::process::Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-i",
                clip_path.to_str().unwrap_or_default(),
                "-vf",
                "blackdetect=d=0.5:pix_th=0.10,freezedetect=n=0.003:d=1.5",
                "-an",
                "-f",
                "null",
                "-",
            ])
            .output(),
    )
    .await;

    let mut black = 0usize;
    let mut freeze = 0usize;
    if let Ok(Ok(o)) = out {
        let s = String::from_utf8_lossy(&o.stderr);
        black = s.matches("black_start:").count();
        freeze = s.matches("freeze_start:").count();
    }
    (black, freeze)
}

/// Verify file remuxes cleanly without container/stream corruption.
async fn check_remux_ok(clip_path: &Path) -> bool {
    tokio::time::timeout(
        std::time::Duration::from_secs(15),
        tokio::process::Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-i",
                clip_path.to_str().unwrap_or_default(),
                "-c",
                "copy",
                "-f",
                "mp4",
                "-y",
                if cfg!(windows) { "NUL" } else { "/dev/null" },
            ])
            .output(),
    )
    .await
    .map(|r| {
        r.map(|o| o.status.success() && o.stderr.is_empty())
            .unwrap_or(false)
    })
    .unwrap_or(false)
}

/// Generate 4 frame thumbnails (15%, 40%, 65%, 85%) concurrently for agent `review_clip` inspection.
pub async fn extract_review_thumbnails(
    clip_path: &Path,
    duration: f64,
    out_dir: &Path,
    clip_id: &str,
) -> Vec<String> {
    let _ = tokio::fs::create_dir_all(out_dir).await;
    let dur = duration.max(1.0);
    let fracs = [0.15, 0.40, 0.65, 0.85];
    let futs = fracs.iter().enumerate().map(|(idx, f)| async move {
        let ts = (dur * f).min((dur - 0.1).max(0.0));
        let thumb_path = out_dir.join(format!("{}_qa_{}.jpg", clip_id, idx + 1));
        let ok = tokio::process::Command::new("ffmpeg")
            .args([
                "-y",
                "-threads",
                "1",
                "-ss",
                &format!("{:.2}", ts),
                "-i",
                clip_path.to_str().unwrap_or_default(),
                "-vframes",
                "1",
                "-vf",
                "scale=360:-1",
                thumb_path.to_str().unwrap_or_default(),
            ])
            .output()
            .await
            .map(|o| o.status.success())
            .unwrap_or(false);
        if ok && thumb_path.exists() {
            let abs = std::fs::canonicalize(&thumb_path).unwrap_or_else(|_| thumb_path.clone());
            return Some(
                abs.to_string_lossy()
                    .trim_start_matches("\\\\?\\")
                    .to_string(),
            );
        }
        None
    });
    futures::future::join_all(futs)
        .await
        .into_iter()
        .flatten()
        .collect()
}

/// Check SRT/caption strings for excessive line length / off-screen overflow risks at 1080x1920.
pub fn check_caption_overflow(srt_text: Option<&str>) -> Vec<String> {
    let mut warns = Vec::new();
    let Some(raw) = srt_text else { return warns };
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.contains("-->")
            || trimmed.chars().all(|c| c.is_ascii_digit())
        {
            continue;
        }
        if trimmed.len() > 64 {
            warns.push(format!(
                "Caption cue >64 chars may wrap/overflow safe zone: '{}...'",
                &trimmed[..trimmed.len().min(36)]
            ));
            if warns.len() >= 5 {
                break;
            }
        }
    }
    warns
}

/// Full automatic QA gate on a rendered clip MP4 + optional caption check.
pub async fn run_clip_qa_gate(
    clip_id: &str,
    clip_path: &Path,
    planned_duration: f64,
    expected_width: u32,
    expected_height: u32,
    srt_text: Option<&str>,
    thumb_dir: &Path,
) -> Result<ClipQaReport> {
    let probe = tokio::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration:stream=codec_type,codec_name,width,height,r_frame_rate",
            "-of",
            "json",
            clip_path.to_str().unwrap_or_default(),
        ])
        .output()
        .await
        .context("ffprobe QA check failed")?;

    let v: Value = serde_json::from_slice(&probe.stdout).unwrap_or_else(|_| json!({}));
    let dur = v["format"]["duration"]
        .as_str()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0);

    let streams = v["streams"].as_array().cloned().unwrap_or_default();
    let video_stream = streams.iter().find(|s| s["codec_type"] == "video");
    let audio_stream = streams.iter().find(|s| s["codec_type"] == "audio");

    let video_codec = video_stream
        .and_then(|s| s["codec_name"].as_str())
        .unwrap_or("missing")
        .to_string();
    let audio_codec = audio_stream
        .and_then(|s| s["codec_name"].as_str())
        .unwrap_or("missing")
        .to_string();
    let width = video_stream.and_then(|s| s["width"].as_u64()).unwrap_or(0) as u32;
    let height = video_stream.and_then(|s| s["height"].as_u64()).unwrap_or(0) as u32;
    let fps = video_stream
        .and_then(|s| s["r_frame_rate"].as_str())
        .and_then(|r| {
            let mut p = r.split('/');
            let num: f64 = p.next()?.parse().ok()?;
            let den: f64 = p.next().unwrap_or("1").parse().ok()?;
            if den > 0.0 {
                Some(num / den)
            } else {
                None
            }
        })
        .unwrap_or(0.0);

    let (((black_events, freeze_events), loudness_lufs), remux_ok, thumbnails) = tokio::join!(
        analyze_black_freeze_and_loudness(clip_path),
        check_remux_ok(clip_path),
        extract_review_thumbnails(clip_path, dur, thumb_dir, clip_id),
    );
    let cap_warns = check_caption_overflow(srt_text);

    let dur_ok = if planned_duration > 0.0 {
        (dur - planned_duration).abs() <= 0.35
    } else {
        dur > 1.0
    };
    let codec_ok = video_codec == "h264" && audio_codec == "aac";
    let res_ok = if expected_width > 0 && expected_height > 0 {
        width == expected_width && height == expected_height
    } else {
        width > 0 && height > 0
    };
    let loud_ok = loudness_lufs
        .map(|l| (l - (-14.0)).abs() <= 2.5 || !l.is_finite())
        .unwrap_or(true);

    let checks = vec![
        QaCheckItem {
            name: "streams_and_codecs".into(),
            passed: codec_ok,
            value: format!("{}/{}", video_codec, audio_codec),
            detail: "Expected h264 video + aac audio".into(),
        },
        QaCheckItem {
            name: "resolution_and_fps".into(),
            passed: res_ok && fps >= 10.0,
            value: format!("{}x{} @ {:.1}fps", width, height, fps),
            detail: format!("Target {}x{}", expected_width, expected_height),
        },
        QaCheckItem {
            name: "duration_tolerance".into(),
            passed: dur_ok,
            value: format!("{:.2}s (plan {:.2}s)", dur, planned_duration),
            detail: "Within tolerance of plan".into(),
        },
        QaCheckItem {
            name: "black_and_freeze".into(),
            passed: black_events == 0 && freeze_events == 0,
            value: format!("black={}, freeze={}", black_events, freeze_events),
            detail: "No unintended black or frozen frames".into(),
        },
        QaCheckItem {
            name: "loudness_target".into(),
            passed: loud_ok,
            value: loudness_lufs
                .map(|l| format!("{:.1} LUFS", l))
                .unwrap_or_else(|| "silent/n.a.".into()),
            detail: "Target ~ -14 LUFS".into(),
        },
        QaCheckItem {
            name: "container_remux".into(),
            passed: remux_ok,
            value: if remux_ok {
                "clean".into()
            } else {
                "errors".into()
            },
            detail: "Re-mux integrity check".into(),
        },
    ];

    let mut warnings = cap_warns.clone();
    for c in &checks {
        if !c.passed {
            warnings.push(format!("QA {} failed: {} ({})", c.name, c.value, c.detail));
        }
    }

    let passed = codec_ok && res_ok && dur_ok && remux_ok;
    if !passed {
        warn!("Clip QA failed for {}: {:?}", clip_id, warnings);
    } else {
        info!(
            "Clip QA passed for {} ({}x{}, {:.1}s, lufs={:?})",
            clip_id, width, height, dur, loudness_lufs
        );
    }

    Ok(ClipQaReport {
        clip_id: clip_id.to_string(),
        passed,
        video_codec,
        audio_codec,
        width,
        height,
        fps,
        duration_seconds: dur,
        planned_duration_seconds: planned_duration,
        loudness_lufs,
        black_frame_events: black_events,
        freeze_events,
        remux_ok,
        caption_overflow_warnings: cap_warns,
        warnings,
        checks,
        thumbnails,
    })
}

/// Auto-fix loudness & container compatibility when initial QA detects loudness drift or wrong codec/fps.
pub async fn auto_fix_clip_if_needed(
    clip_path: &Path,
    report: &ClipQaReport,
    target_w: u32,
    target_h: u32,
) -> Result<bool> {
    let needs_loudnorm = report
        .loudness_lufs
        .map(|l| l.is_finite() && (l - (-14.0)).abs() > 2.5)
        .unwrap_or(false);
    let needs_video = !report.passed;
    if !needs_loudnorm && !needs_video {
        return Ok(false);
    }

    let fixed_tmp = clip_path.with_extension("qafix.mp4");
    let mut args = vec![
        "-y".to_string(),
        "-i".into(),
        clip_path.to_str().unwrap_or_default().to_string(),
    ];
    if needs_video {
        args.extend([
            "-vf".into(),
            format!("scale={}:{}:force_original_aspect_ratio=decrease,pad={}:{}:(ow-iw)/2:(oh-ih)/2,setsar=1", target_w, target_h, target_w, target_h),
            "-c:v".into(),
            "libx264".into(),
            "-preset".into(),
            "veryfast".into(),
            "-r".into(),
            "30".into(),
            "-pix_fmt".into(),
            "yuv420p".into(),
        ]);
    } else {
        args.extend(["-c:v".into(), "copy".into()]);
    }
    if needs_loudnorm || report.audio_codec != "aac" {
        args.extend([
            "-af".into(),
            "loudnorm=I=-14:TP=-1.5:LRA=11".into(),
            "-c:a".into(),
            "aac".into(),
            "-b:a".into(),
            "128k".into(),
        ]);
    } else {
        args.extend(["-c:a".into(), "copy".into()]);
    }
    args.extend([
        "-movflags".into(),
        "+faststart".into(),
        fixed_tmp.to_str().unwrap_or_default().to_string(),
    ]);

    let status = tokio::process::Command::new("ffmpeg")
        .args(&args)
        .status()
        .await?;
    if status.success() && fixed_tmp.exists() {
        tokio::fs::rename(&fixed_tmp, clip_path).await?;
        Ok(true)
    } else {
        tokio::fs::remove_file(&fixed_tmp).await.ok();
        Ok(false)
    }
}
