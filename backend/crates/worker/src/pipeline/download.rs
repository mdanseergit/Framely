use crate::pipeline::ingest::{
    apply_common_ytdlp_args, detect_js_runtime, download_link, find_ytdlp_cmd, probe_link,
    write_temp_cookies, LinkAccessOptions,
};
use crate::pipeline::perf::{cache_lookup, cache_store};
use anyhow::Result;
use futures::stream::{FuturesUnordered, StreamExt};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tokio::process::Command;
use tracing::info;
use tracing::warn;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SectionSource {
    pub range_start: f64,
    pub range_end: f64,
    pub path: PathBuf,
    /// Subtract `local_offset` from global clip timestamps when reading this file.
    pub local_offset: f64,
}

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
    download_link(url, opts).await.map_err(|e| {
        anyhow::anyhow!(
            "{}::{}",
            serde_json::to_string(&e).unwrap_or_default(),
            e.message
        )
    })
}

/// Resolve an uploaded video path (upload://filename -> actual path).
/// Sanitizes filename so `..` or path separators cannot escape the uploads directory.
pub fn resolve_upload_path(url: &str, temp_dir: &str) -> PathBuf {
    let raw = url.strip_prefix("upload://").unwrap_or(url);
    let safe_name = std::path::Path::new(raw)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("invalid");
    PathBuf::from(format!("{}/uploads/{}", temp_dir, safe_name))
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
        info!(
            "Using cached 16kHz mono WAV audio: {}",
            audio_path.display()
        );
        return Ok(audio_path);
    }

    info!("Extracting 16kHz mono WAV audio for transcription...");
    let status = tokio::process::Command::new("ffmpeg")
        .args([
            "-y",
            "-i",
            video_path.to_str().unwrap(),
            "-vn",
            "-ac",
            "1",
            "-ar",
            "16000",
            "-c:a",
            "pcm_s16le",
            "-f",
            "wav",
            audio_path.to_str().unwrap(),
        ])
        .status()
        .await?;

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
            "-y",
            "-i",
            video_path.to_str().unwrap_or_default(),
            "-vf",
            "scale=-2:360",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-crf",
            "28",
            "-c:a",
            "aac",
            "-b:a",
            "96k",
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
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
            video_path.to_str().unwrap(),
        ])
        .output()
        .await?;
    let s = String::from_utf8_lossy(&output.stdout);
    Ok(s.trim().parse::<f64>().unwrap_or(0.0))
}

/// Fast URL metadata probe (~2-4s, zero media bytes downloaded).
pub async fn probe_url_fast(
    url: &str,
    opts: &LinkAccessOptions,
) -> Option<crate::pipeline::ingest::ProbeResult> {
    probe_link(url, opts).await.ok()
}

/// Download & cache full video in `~/.framely/cache` so repeat jobs or >60% coverage skip network.
pub async fn download_full_cached(url: &str, opts: &LinkAccessOptions) -> Result<PathBuf> {
    if let Some(hit) = cache_lookup(url, "full1080", None, "mp4") {
        info!("Cache HIT full1080 for {}", url);
        return Ok(hit);
    }
    let dl = download_with_options(url, opts).await?;
    Ok(cache_store(url, "full1080", None, &dl).unwrap_or(dl))
}

async fn run_ytdlp_targeted(
    url: &str,
    opts: &LinkAccessOptions,
    format_spec: &str,
    section: Option<(f64, f64)>,
    merge_mp4: bool,
) -> Result<PathBuf> {
    let ytdlp = find_ytdlp_cmd();
    let js_runtime = detect_js_runtime().await;
    tokio::fs::create_dir_all(&opts.temp_dir).await.ok();

    let cookies_path = if let Some(ct) = opts
        .cookies_text
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        write_temp_cookies(&opts.temp_dir, ct).await.ok()
    } else {
        None
    };

    let clients: [Option<&str>; 2] = [None, Some("youtube:player-client=android_vr,web_safari")];

    let mut last_err = anyhow::anyhow!("yt-dlp targeted fetch failed");
    for client_ea in clients {
        let id = uuid::Uuid::new_v4().to_string();
        let mut args = vec![
            "--format".into(),
            format_spec.to_string(),
            "--output".into(),
            format!("{}.%(ext)s", id),
            "--concurrent-fragments".into(),
            "8".into(),
            "--retries".into(),
            "2".into(),
            "--fragment-retries".into(),
            "2".into(),
            "--socket-timeout".into(),
            "15".into(),
            "--no-playlist".into(),
            "--no-warnings".into(),
        ];
        if merge_mp4 {
            args.extend(["--merge-output-format".into(), "mp4".into()]);
        }
        if let Some((s, e)) = section {
            args.extend(["--download-sections".into(), format!("*{:.2}-{:.2}", s, e)]);
        }
        apply_common_ytdlp_args(
            &mut args,
            opts,
            js_runtime.as_ref(),
            client_ea,
            cookies_path.as_deref(),
        )
        .await;
        args.push(url.to_string());

        let abs_ytdlp =
            if Path::new(&ytdlp).is_relative() && (ytdlp.contains('/') || ytdlp.contains('\\')) {
                std::env::current_dir()
                    .unwrap_or_default()
                    .join(&ytdlp)
                    .to_string_lossy()
                    .to_string()
            } else {
                ytdlp.clone()
            };
        let mut cmd = Command::new(&abs_ytdlp);
        cmd.current_dir(&opts.temp_dir)
            .args(&args)
            .kill_on_drop(true)
            .env("PYTHONIOENCODING", "utf-8")
            .env("PYTHONUTF8", "1");

        let timeout_secs = if section.is_some() { 25 } else { 60 };
        let out =
            tokio::time::timeout(std::time::Duration::from_secs(timeout_secs), cmd.output()).await;

        match out {
            Ok(Ok(o)) if o.status.success() => {
                if let Ok(mut entries) = tokio::fs::read_dir(&opts.temp_dir).await {
                    while let Ok(Some(entry)) = entries.next_entry().await {
                        let p = entry.path();
                        if p.file_stem().and_then(|s| s.to_str()) == Some(id.as_str())
                            && !p.to_string_lossy().ends_with(".part")
                            && std::fs::metadata(&p)
                                .map(|m| m.len() > 2048)
                                .unwrap_or(false)
                        {
                            if let Some(cp) = &cookies_path {
                                tokio::fs::remove_file(cp).await.ok();
                            }
                            return Ok(p);
                        }
                    }
                }
            }
            Ok(Ok(o)) => {
                cleanup_prefix_files(&opts.temp_dir, &id).await;
                last_err = anyhow::anyhow!(
                    "{}",
                    String::from_utf8_lossy(&o.stderr)
                        .chars()
                        .take(240)
                        .collect::<String>()
                );
            }
            Ok(Err(e)) => {
                cleanup_prefix_files(&opts.temp_dir, &id).await;
                last_err = e.into();
            }
            Err(_) => {
                cleanup_prefix_files(&opts.temp_dir, &id).await;
                last_err = anyhow::anyhow!("yt-dlp targeted attempt timed out ({}s)", timeout_secs);
            }
        }
    }

    if let Some(cp) = &cookies_path {
        tokio::fs::remove_file(cp).await.ok();
    }
    Err(last_err)
}

async fn cleanup_prefix_files(temp_dir: &str, prefix: &str) {
    if let Ok(mut entries) = tokio::fs::read_dir(temp_dir).await {
        while let Ok(Some(entry)) = entries.next_entry().await {
            let p = entry.path();
            if p.file_name()
                .map(|n| n.to_string_lossy().starts_with(prefix))
                .unwrap_or(false)
            {
                let _ = tokio::fs::remove_file(p).await;
            }
        }
    }
}

/// Download ONLY audio (`bestaudio/best`) when captions are unavailable — ~10-20x smaller than 1080p MP4.
pub async fn download_audio_only_cached(url: &str, opts: &LinkAccessOptions) -> Result<PathBuf> {
    for ext in ["m4a", "webm", "opus", "mp4"] {
        if let Some(hit) = cache_lookup(url, "audio", None, ext) {
            info!("Cache HIT audio ({}) for {}", ext, url);
            return Ok(hit);
        }
    }
    info!("Downloading audio-only stream (-N 8) for {}", url);
    let path =
        run_ytdlp_targeted(url, opts, "bestaudio[ext=m4a]/bestaudio/best", None, false).await?;
    Ok(cache_store(url, "audio", None, &path).unwrap_or(path))
}

/// Download ONLY the merged chosen clip time ranges on 30+ min videos via `--download-sections`.
/// For shorter videos (<30m), higher coverage (>35%), or >5 ranges, fetches one full cached `-N 8` download
/// and aborts early on first section error before falling back.
pub async fn acquire_clip_sources(
    url: &str,
    ranges: &[(f64, f64)],
    covered_ratio: f64,
    duration: f64,
    opts: &LinkAccessOptions,
    concurrency: usize,
) -> Result<Vec<SectionSource>> {
    if ranges.is_empty() || covered_ratio > 0.35 || duration < 1800.0 || ranges.len() > 5 {
        let full = download_full_cached(url, opts).await?;
        return Ok(vec![SectionSource {
            range_start: 0.0,
            range_end: duration.max(1.0),
            path: full,
            local_offset: 0.0,
        }]);
    }

    if let Some(hit) = cache_lookup(url, "full1080", None, "mp4") {
        info!("Cache HIT full1080 (skipping sections) for {}", url);
        return Ok(vec![SectionSource {
            range_start: 0.0,
            range_end: duration.max(1.0),
            path: hit,
            local_offset: 0.0,
        }]);
    }

    let h = if opts.source_height > 0 {
        opts.source_height
    } else {
        1080
    };
    let fmt = format!(
        "bestvideo[height<={}][vcodec^=avc1][fps<=30]+bestaudio[ext=m4a]/bestvideo[height<={}][vcodec^=avc1]+bestaudio/bestvideo[height<={}]+bestaudio/best[height<={}]/best",
        h, h, h, h
    );

    info!(
        "Parallel section download: {} ranges ({:.0}% of {:.0}s video), conc={}",
        ranges.len(),
        covered_ratio * 100.0,
        duration,
        concurrency
    );

    let max_in_flight = concurrency.clamp(1, 3);
    let mut pending = ranges.iter().copied();
    let mut futs = FuturesUnordered::new();

    let spawn_range = |(s, e): (f64, f64), fmt: String| async move {
        if let Some(hit) = cache_lookup(url, "sec1080", Some((s, e)), "mp4") {
            return Ok::<SectionSource, anyhow::Error>(SectionSource {
                range_start: s,
                range_end: e,
                path: hit,
                local_offset: s,
            });
        }
        let path = run_ytdlp_targeted(url, opts, &fmt, Some((s, e)), true).await?;
        let cached = cache_store(url, "sec1080", Some((s, e)), &path).unwrap_or(path);
        Ok::<SectionSource, anyhow::Error>(SectionSource {
            range_start: s,
            range_end: e,
            path: cached,
            local_offset: s,
        })
    };

    for _ in 0..max_in_flight {
        if let Some(r) = pending.next() {
            futs.push(spawn_range(r, fmt.clone()));
        }
    }

    let mut ok_sources = Vec::new();
    while let Some(res) = futs.next().await {
        match res {
            Ok(sec) => {
                ok_sources.push(sec);
                if let Some(r) = pending.next() {
                    futs.push(spawn_range(r, fmt.clone()));
                }
            }
            Err(err) => {
                warn!(
                    "Section download failed fast ({}); aborting remaining sections and fetching full source",
                    err
                );
                drop(futs);
                let full = download_full_cached(url, opts).await?;
                return Ok(vec![SectionSource {
                    range_start: 0.0,
                    range_end: duration.max(1.0),
                    path: full,
                    local_offset: 0.0,
                }]);
            }
        }
    }

    Ok(ok_sources)
}
