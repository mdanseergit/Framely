use crate::pipeline::dedup::timestamp_to_seconds;
use anyhow::Result;
use std::path::{Path, PathBuf};
use tracing::info;

/// Build FFmpeg crop/scale filter string for a given aspect ratio
pub fn build_crop_filter(aspect_ratio: &str) -> String {
    match aspect_ratio {
        "9:16" => "scale=-1:1920:flags=lanczos,crop=1080:1920:(iw-1080)/2:0,setsar=1".to_string(),
        "1:1" => "scale=-1:1080:flags=lanczos,crop=1080:1080:(iw-1080)/2:(ih-1080)/2,setsar=1"
            .to_string(),
        "4:5" => "scale=-1:1350:flags=lanczos,crop=1080:1350:(iw-1080)/2:0,setsar=1".to_string(),
        "3:4" => "scale=-1:1440:flags=lanczos,crop=1080:1440:(iw-1080)/2:0,setsar=1".to_string(),
        "16:9" => {
            "scale=1920:-1:flags=lanczos,pad=1920:1080:(ow-iw)/2:(oh-ih)/2,setsar=1".to_string()
        }
        "4:3" => "scale=-1:1080:flags=lanczos,crop=1440:1080:(iw-1440)/2:0,setsar=1".to_string(),
        _ => "".to_string(), // original — no filter
    }
}

/// Detect available hardware H.264 encoder, falling back to libx264.
pub async fn detect_hw_encoder() -> &'static str {
    if let Ok(out) = tokio::process::Command::new("ffmpeg")
        .args(["-hide_banner", "-encoders"])
        .output()
        .await
    {
        let s = String::from_utf8_lossy(&out.stdout);
        if cfg!(target_os = "macos") && s.contains("h264_videotoolbox") {
            return "h264_videotoolbox";
        }
        if s.contains("h264_nvenc") {
            // Probe nvenc quickly in case driver isn't present
            if tokio::process::Command::new("ffmpeg")
                .args([
                    "-y",
                    "-f",
                    "lavfi",
                    "-i",
                    "color=c=black:s=64x64:d=0.1",
                    "-c:v",
                    "h264_nvenc",
                    "-f",
                    "null",
                    "-",
                ])
                .output()
                .await
                .map(|o| o.status.success())
                .unwrap_or(false)
            {
                return "h264_nvenc";
            }
        }
        if cfg!(target_os = "linux")
            && s.contains("h264_vaapi")
            && Path::new("/dev/dri/renderD128").exists()
        {
            return "h264_vaapi";
        }
    }
    "libx264"
}

/// Extract a clip from the source video using FFmpeg
/// If `skip_crop` is true, extracts at original aspect ratio (no crop filter).
pub async fn extract_clip(
    source: &Path,
    output_dir: &Path,
    clip_index: i32,
    start_time: &str,
    end_time: &str,
    aspect_ratio: &str,
    task_id: &str,
    skip_crop: bool,
) -> Result<PathBuf> {
    tokio::fs::create_dir_all(output_dir).await?;

    let start_secs = timestamp_to_seconds(start_time);
    let end_secs = timestamp_to_seconds(end_time);
    let duration = end_secs - start_secs;

    if duration <= 0.0 {
        anyhow::bail!("Clip duration <= 0: {} - {}", start_time, end_time);
    }

    let filename = format!("clip_{:02}_{}.mp4", clip_index + 1, &task_id[..8]);
    let output_path = output_dir.join(&filename);

    info!(
        "Extracting clip {} [{} - {}] ({:.1}s)",
        clip_index + 1,
        start_time,
        end_time,
        duration
    );

    let mut args: Vec<String> = vec![
        "-y".into(),
        "-ss".into(),
        start_secs.to_string(),
        "-i".into(),
        source.to_str().unwrap().to_string(),
        "-t".into(),
        duration.to_string(),
    ];

    let crop_filter = if skip_crop {
        String::new()
    } else {
        build_crop_filter(aspect_ratio)
    };

    if crop_filter.is_empty() && aspect_ratio == "original" && !skip_crop {
        // Stream-copy cut when no reframe/filter is needed
        args.extend([
            "-c".into(),
            "copy".into(),
            "-movflags".into(),
            "+faststart".into(),
            output_path.to_str().unwrap().to_string(),
        ]);
    } else {
        if !crop_filter.is_empty() {
            args.extend(["-vf".into(), crop_filter]);
        }
        let encoder = detect_hw_encoder().await;
        args.extend(["-c:v".into(), encoder.into()]);
        if encoder == "libx264" {
            args.extend([
                "-preset".into(),
                "fast".into(),
                "-crf".into(),
                "18".into(),
                "-profile:v".into(),
                "high".into(),
            ]);
        }
        args.extend([
            "-pix_fmt".into(),
            "yuv420p".into(),
            "-c:a".into(),
            "aac".into(),
            "-b:a".into(),
            "192k".into(),
            "-movflags".into(),
            "+faststart".into(),
            output_path.to_str().unwrap().to_string(),
        ]);
    }

    let status = tokio::process::Command::new("ffmpeg")
        .args(&args)
        .status()
        .await?;

    if !status.success() {
        anyhow::bail!("FFmpeg clip extraction failed for clip {}", clip_index + 1);
    }

    info!(
        "Clip {} extracted: {}",
        clip_index + 1,
        output_path.display()
    );
    Ok(output_path)
}
