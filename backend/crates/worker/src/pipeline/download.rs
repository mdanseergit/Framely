use anyhow::Result;
use std::path::{Path, PathBuf};
use tracing::info;
use crate::pipeline::ingest::{download_link, LinkAccessOptions};

/// Download any supported video URL using the Framely resolver chain (yt-dlp + fallbacks).
pub async fn download_youtube(url: &str, temp_dir: &str) -> Result<PathBuf> {
    let opts = LinkAccessOptions {
        temp_dir: temp_dir.to_string(),
        source_height: 1080,
        max_duration_seconds: 14_400,
        ..Default::default()
    };
    download_with_options(url, &opts).await
}

/// Download any supported video URL with explicit LinkAccessOptions (cookies, PO token, proxy, quality cap).
pub async fn download_with_options(url: &str, opts: &LinkAccessOptions) -> Result<PathBuf> {
    info!("Downloading media URL via resolver chain: {}", url);
    download_link(url, opts)
        .await
        .map_err(|e| anyhow::anyhow!("{}::{}", serde_json::to_string(&e).unwrap_or_default(), e.message))
}

/// Resolve an uploaded video path (upload://filename -> actual path)
pub fn resolve_upload_path(url: &str, temp_dir: &str) -> PathBuf {
    let filename = url.strip_prefix("upload://").unwrap_or(url);
    PathBuf::from(format!("{}/uploads/{}", temp_dir, filename))
}

/// Check whether a media file contains at least one audio stream via ffprobe.
pub async fn has_audio_stream(video_path: &Path) -> bool {
    let out = tokio::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "a",
            "-show_entries",
            "stream=codec_type",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
            video_path.to_str().unwrap_or_default(),
        ])
        .output()
        .await;
    match out {
        Ok(o) => !String::from_utf8_lossy(&o.stdout).trim().is_empty(),
        Err(_) => true,
    }
}

/// Extract audio from video to 16 kHz mono WAV streamed to disk for STT.
pub async fn extract_audio(video_path: &Path, temp_dir: &str) -> Result<PathBuf> {
    if !has_audio_stream(video_path).await {
        anyhow::bail!("NO_AUDIO_STREAM::This video does not contain an audio stream (cannot transcribe speech).");
    }

    let stem = video_path.file_stem().unwrap_or_default().to_string_lossy();
    let audio_path = PathBuf::from(format!("{}/{}_audio.wav", temp_dir, stem));

    if audio_path.exists() && audio_path.metadata()?.len() > 0 {
        info!("Using cached 16kHz mono WAV audio: {}", audio_path.display());
        return Ok(audio_path);
    }

    info!("Extracting 16kHz mono WAV audio for transcription...");
    let status = tokio::process::Command::new("ffmpeg")
        .args([
            "-y", "-i", video_path.to_str().unwrap(),
            "-vn", "-ac", "1", "-ar", "16000",
            "-c:a", "pcm_s16le", "-f", "wav",
            audio_path.to_str().unwrap(),
        ])
        .status().await?;

    if !status.success() {
        anyhow::bail!("AUDIO_EXTRACT_FAILED::ffmpeg failed to extract 16kHz mono audio.");
    }
    Ok(audio_path)
}

/// Create a cached 360p proxy MP4 for fast analysis and editor preview on large sources.
pub async fn create_proxy_video(video_path: &Path, temp_dir: &str) -> Result<PathBuf> {
    let stem = video_path.file_stem().unwrap_or_default().to_string_lossy();
    let proxy_path = PathBuf::from(format!("{}/{}_proxy360.mp4", temp_dir, stem));
    if proxy_path.exists() && proxy_path.metadata().map(|m| m.len() > 0).unwrap_or(false) {
        return Ok(proxy_path);
    }
    info!("Creating 360p analysis proxy for {}", video_path.display());
    let status = tokio::process::Command::new("ffmpeg")
        .args([
            "-y", "-i", video_path.to_str().unwrap_or_default(),
            "-vf", "scale=-2:360",
            "-c:v", "libx264", "-preset", "ultrafast", "-crf", "28",
            "-c:a", "aac", "-b:a", "96k",
            proxy_path.to_str().unwrap_or_default(),
        ])
        .status()
        .await?;
    if !status.success() {
        anyhow::bail!("ffmpeg 360p proxy generation failed");
    }
    Ok(proxy_path)
}

/// Get video duration in seconds via ffprobe
pub async fn get_video_duration(video_path: &Path) -> Result<f64> {
    let output = tokio::process::Command::new("ffprobe")
        .args([
            "-v", "error",
            "-show_entries", "format=duration",
            "-of", "default=noprint_wrappers=1:nokey=1",
            video_path.to_str().unwrap(),
        ])
        .output().await?;
    let s = String::from_utf8_lossy(&output.stdout);
    Ok(s.trim().parse::<f64>().unwrap_or(0.0))
}
