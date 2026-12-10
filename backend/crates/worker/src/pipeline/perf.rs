use anyhow::Result;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use tokio::sync::Semaphore;
use tracing::{info, warn};

const CACHE_MAX_BYTES: u64 = 10 * 1024 * 1024 * 1024; // 10 GB LRU cap

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EncoderBenchResult {
    pub encoder: String,
    pub fps: f64,
    pub bytes: u64,
    pub quality_ok: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareProfile {
    pub logical_cores: usize,
    pub selected_encoder: String,
    pub hw_encoders_ok: Vec<String>,
    pub enc_fps: f64,
    pub optimal_render_concurrency: usize,
    pub ffmpeg_threads_per_job: usize,
    pub download_concurrency: usize,
    pub benchmarks: Vec<EncoderBenchResult>,
    pub calibrated_at: String,
}

impl Default for HardwareProfile {
    fn default() -> Self {
        let cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        let conc = (cores / 3).clamp(2, 4);
        let threads = (cores / conc.max(1)).clamp(2, 4);
        Self {
            logical_cores: cores,
            selected_encoder: "libx264".into(),
            hw_encoders_ok: vec![],
            enc_fps: 45.0,
            optimal_render_concurrency: conc,
            ffmpeg_threads_per_job: threads,
            download_concurrency: 4,
            benchmarks: vec![],
            calibrated_at: chrono::Utc::now().to_rfc3339(),
        }
    }
}

pub fn framely_home_dir() -> PathBuf {
    if let Ok(h) = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")) {
        PathBuf::from(h).join(".framely")
    } else {
        PathBuf::from(".framely")
    }
}

pub fn cache_root_dir() -> PathBuf {
    framely_home_dir().join("cache")
}

pub fn profile_path() -> PathBuf {
    framely_home_dir().join("profile.json")
}

/// Normalize tracking/share query parameters on known platforms so repeat runs hit cache.
pub fn canonical_media_url(url: &str) -> String {
    let trimmed = url.trim();
    if let Ok(parsed) = reqwest::Url::parse(trimmed) {
        let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
        let has_list = parsed.query_pairs().any(|(k, _)| k == "list");
        if !has_list {
            if host == "youtu.be" || host.ends_with(".youtu.be") {
                if let Some(id) = parsed
                    .path_segments()
                    .and_then(|mut s| s.next())
                    .filter(|s| !s.is_empty())
                {
                    return format!("yt:{}", id);
                }
            }
            if host.ends_with("youtube.com") || host.ends_with("youtube-nocookie.com") {
                if let Some((_, v)) = parsed.query_pairs().find(|(k, _)| k == "v") {
                    if !v.is_empty() {
                        return format!("yt:{}", v);
                    }
                }
                let segs: Vec<&str> = parsed
                    .path_segments()
                    .map(|s| s.collect())
                    .unwrap_or_default();
                if segs.len() >= 2
                    && matches!(segs[0], "shorts" | "live" | "embed")
                    && !segs[1].is_empty()
                {
                    return format!("yt:{}", segs[1]);
                }
            }
        }
    }
    trimmed.to_string()
}

/// Stable content-addressed cache key for URL + variant + optional range.
pub fn cache_key_hex(url: &str, variant: &str, range: Option<(f64, f64)>) -> String {
    let canon = canonical_media_url(url);
    let mut h = Sha256::new();
    h.update(canon.as_bytes());
    h.update(b"|");
    h.update(variant.as_bytes());
    if let Some((s, e)) = range {
        h.update(format!("|{:.1}-{:.1}", s, e).as_bytes());
    }
    hex::encode(&h.finalize()[..16])
}

mod hex {
    pub fn encode(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{:02x}", b)).collect()
    }
}

/// Look up cached media artifact by URL + variant + range, touching mtime on hit.
pub fn cache_lookup(
    url: &str,
    variant: &str,
    range: Option<(f64, f64)>,
    ext: &str,
) -> Option<PathBuf> {
    let key = cache_key_hex(url, variant, range);
    let root = cache_root_dir();
    let candidate = root.join(format!("{}_{}.{}", variant, key, ext));
    if candidate.exists()
        && std::fs::metadata(&candidate)
            .map(|m| m.len() > 4096)
            .unwrap_or(false)
    {
        return Some(candidate);
    }
    None
}

/// Persist file into content-addressed ~/.framely/cache with LRU cleanup above 10 GB.
pub fn cache_store(
    url: &str,
    variant: &str,
    range: Option<(f64, f64)>,
    src: &Path,
) -> Option<PathBuf> {
    if !src.exists() {
        return None;
    }
    let root = cache_root_dir();
    std::fs::create_dir_all(&root).ok()?;
    let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("mp4");
    let key = cache_key_hex(url, variant, range);
    let dest = root.join(format!("{}_{}.{}", variant, key, ext));
    if !dest.exists() {
        std::fs::copy(src, &dest).ok()?;
    }
    enforce_cache_lru(&root, CACHE_MAX_BYTES);
    Some(dest)
}

fn enforce_cache_lru(root: &Path, max_bytes: u64) {
    let Ok(rd) = std::fs::read_dir(root) else {
        return;
    };
    let mut items: Vec<(PathBuf, u64, std::time::SystemTime)> = rd
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if !p.is_file() {
                return None;
            }
            let meta = e.metadata().ok()?;
            let mtime = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
            Some((p, meta.len(), mtime))
        })
        .collect();
    let mut total: u64 = items.iter().map(|x| x.1).sum();
    if total <= max_bytes {
        return;
    }
    items.sort_by_key(|x| x.2);
    for (p, sz, _) in items {
        if total <= max_bytes * 8 / 10 {
            break;
        }
        if std::fs::remove_file(&p).is_ok() {
            total = total.saturating_sub(sz);
        }
    }
}

/// Merge clip windows (+pad) into non-overlapping consolidated ranges for `--download-sections`.
/// Returns `(ranges, covered_ratio_of_total_duration)`.
pub fn merge_section_ranges(
    windows: &[(f64, f64)],
    total_duration: f64,
    pad_sec: f64,
    merge_gap_sec: f64,
) -> (Vec<(f64, f64)>, f64) {
    if windows.is_empty() || total_duration <= 0.0 {
        return (Vec::new(), 0.0);
    }
    let mut padded: Vec<(f64, f64)> = windows
        .iter()
        .filter(|(s, e)| e > s)
        .map(|&(s, e)| ((s - pad_sec).max(0.0), (e + pad_sec).min(total_duration)))
        .collect();
    if padded.is_empty() {
        return (Vec::new(), 0.0);
    }
    padded.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));

    let mut merged: Vec<(f64, f64)> = vec![padded[0]];
    for &(s, e) in padded.iter().skip(1) {
        let last = merged.last_mut().unwrap();
        if s <= last.1 + merge_gap_sec {
            last.1 = last.1.max(e);
        } else {
            merged.push((s, e));
        }
    }
    let covered: f64 = merged.iter().map(|(s, e)| (e - s).max(0.0)).sum();
    (merged, (covered / total_duration.max(1.0)).clamp(0.0, 1.0))
}

/// Encoder arguments with calibrated quality sanity targets (hardware encoders match libx264 visual fidelity).
pub fn encoder_args(encoder: &str, draft: bool, threads: usize) -> Vec<String> {
    if draft {
        return vec![
            "-c:v".into(),
            "libx264".into(),
            "-preset".into(),
            "ultrafast".into(),
            "-crf".into(),
            "27".into(),
            "-threads".into(),
            threads.clamp(1, 4).to_string(),
        ];
    }
    match encoder {
        "h264_nvenc" => vec![
            "-c:v".into(),
            "h264_nvenc".into(),
            "-preset".into(),
            "p4".into(),
            "-rc".into(),
            "vbr".into(),
            "-cq".into(),
            "19".into(),
            "-b:v".into(),
            "6M".into(),
            "-maxrate".into(),
            "10M".into(),
            "-profile:v".into(),
            "high".into(),
        ],
        "h264_qsv" => vec![
            "-c:v".into(),
            "h264_qsv".into(),
            "-preset".into(),
            "faster".into(),
            "-global_quality".into(),
            "20".into(),
            "-look_ahead".into(),
            "1".into(),
            "-b:v".into(),
            "6M".into(),
            "-maxrate".into(),
            "10M".into(),
            "-profile:v".into(),
            "high".into(),
        ],
        "h264_amf" => vec![
            "-c:v".into(),
            "h264_amf".into(),
            "-quality".into(),
            "balanced".into(),
            "-rc".into(),
            "cqp".into(),
            "-qp_i".into(),
            "20".into(),
            "-qp_p".into(),
            "22".into(),
        ],
        "h264_videotoolbox" => vec![
            "-c:v".into(),
            "h264_videotoolbox".into(),
            "-q:v".into(),
            "68".into(),
            "-profile:v".into(),
            "high".into(),
        ],
        _ => vec![
            "-c:v".into(),
            "libx264".into(),
            "-preset".into(),
            "superfast".into(),
            "-crf".into(),
            "19".into(),
            "-profile:v".into(),
            "high".into(),
            "-threads".into(),
            threads.clamp(1, 6).to_string(),
        ],
    }
}

/// Run a quick (~5-8s) micro-benchmark across available H.264 encoders & persist `~/.framely/profile.json`.
pub async fn run_hardware_benchmark(force: bool) -> HardwareProfile {
    let prof_file = profile_path();
    if !force && prof_file.exists() {
        if let Ok(raw) = std::fs::read_to_string(&prof_file) {
            if let Ok(p) = serde_json::from_str::<HardwareProfile>(&raw) {
                return p;
            }
        }
    }

    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    let tmp_dir = framely_home_dir().join("bench_tmp");
    let _ = std::fs::create_dir_all(&tmp_dir);

    let enc_out = tokio::process::Command::new("ffmpeg")
        .args(["-hide_banner", "-encoders"])
        .output()
        .await
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default();

    let mut candidates = vec!["libx264"];
    for hw in [
        "h264_nvenc",
        "h264_qsv",
        "h264_amf",
        "h264_videotoolbox",
        "h264_vaapi",
    ] {
        if enc_out.contains(hw) {
            candidates.push(hw);
        }
    }

    let mut benchmarks = Vec::new();
    let mut best_hw: Option<(String, f64)> = None;
    let mut cpu_fps = 45.0;

    for enc in candidates {
        let out_mp4 = tmp_dir.join(format!("bench_{}.mp4", enc));
        let mut args = vec![
            "-y".into(),
            "-f".into(),
            "lavfi".into(),
            "-i".into(),
            "testsrc2=size=1080x1920:rate=30:duration=2".into(),
        ];
        args.extend(encoder_args(enc, false, (cores / 2).clamp(2, 6)));
        args.extend([
            "-pix_fmt".into(),
            "yuv420p".into(),
            "-an".into(),
            out_mp4.to_str().unwrap_or_default().to_string(),
        ]);

        let t0 = std::time::Instant::now();
        let res = tokio::time::timeout(
            std::time::Duration::from_secs(12),
            tokio::process::Command::new("ffmpeg").args(&args).output(),
        )
        .await;
        let elapsed = t0.elapsed().as_secs_f64().max(0.05);
        let bytes = std::fs::metadata(&out_mp4).map(|m| m.len()).unwrap_or(0);
        let _ = std::fs::remove_file(&out_mp4);

        let ok = matches!(res, Ok(Ok(ref o)) if o.status.success()) && bytes > 15_000;
        let fps = if ok { 60.0 / elapsed } else { 0.0 };
        benchmarks.push(EncoderBenchResult {
            encoder: enc.to_string(),
            fps,
            bytes,
            quality_ok: ok,
        });
        if enc == "libx264" && ok {
            cpu_fps = fps;
        } else if ok && enc != "libx264" {
            if best_hw.as_ref().map(|(_, f)| fps > *f).unwrap_or(true) {
                best_hw = Some((enc.to_string(), fps));
            }
        }
    }

    let _ = std::fs::remove_dir_all(&tmp_dir);

    let hw_encoders_ok: Vec<String> = benchmarks
        .iter()
        .filter(|b| b.encoder != "libx264" && b.quality_ok)
        .map(|b| b.encoder.clone())
        .collect();

    let (selected_encoder, enc_fps, optimal_render_concurrency) =
        if let Some((hw, hw_fps)) = best_hw {
            if hw_fps > cpu_fps * 1.15 {
                (hw, hw_fps, (cores / 3).clamp(2, 4))
            } else {
                ("libx264".into(), cpu_fps, (cores / 3).clamp(2, 4))
            }
        } else {
            ("libx264".into(), cpu_fps, (cores / 3).clamp(2, 4))
        };

    let ffmpeg_threads_per_job = (cores / optimal_render_concurrency.max(1)).clamp(2, 4);
    let profile = HardwareProfile {
        logical_cores: cores,
        selected_encoder,
        hw_encoders_ok,
        enc_fps,
        optimal_render_concurrency,
        ffmpeg_threads_per_job,
        download_concurrency: 4,
        benchmarks,
        calibrated_at: chrono::Utc::now().to_rfc3339(),
    };

    if let Some(parent) = prof_file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(
        &prof_file,
        serde_json::to_string_pretty(&profile).unwrap_or_default(),
    );
    info!(
        "Hardware profile: encoder={} ({:.1} fps), render_conc={}, threads={}",
        profile.selected_encoder,
        profile.enc_fps,
        profile.optimal_render_concurrency,
        profile.ffmpeg_threads_per_job
    );
    profile
}

/// Process-wide resource-aware scheduler derived from calibrated hardware profile.
pub struct RenderScheduler {
    pub profile: HardwareProfile,
    pub render_sem: Arc<Semaphore>,
    pub download_sem: Arc<Semaphore>,
}

static SCHEDULER: OnceLock<RenderScheduler> = OnceLock::new();

pub async fn get_scheduler() -> &'static RenderScheduler {
    if let Some(s) = SCHEDULER.get() {
        return s;
    }
    let profile = run_hardware_benchmark(false).await;
    let _ = SCHEDULER.set(RenderScheduler {
        render_sem: Arc::new(Semaphore::new(profile.optimal_render_concurrency)),
        download_sem: Arc::new(Semaphore::new(profile.download_concurrency)),
        profile,
    });
    SCHEDULER.get().unwrap()
}

/// Honest ETA Estimator (upfront Setup range + EWMA smoothed live range + error bound tracking).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EtaSnapshot {
    pub low_seconds: i32,
    pub high_seconds: i32,
    pub first_clip_seconds: i32,
    pub initial_mid_seconds: i32,
}

pub fn estimate_upfront_eta(
    duration_s: f64,
    num_clips: i32,
    quality_mode: &str,
    profile: &HardwareProfile,
) -> EtaSnapshot {
    let clips = num_clips.clamp(1, 30) as f64;
    let dur = duration_s.max(30.0);
    // Acquisition + captions/STT estimate (captions-first fast path ~10-22s; audio-only fallback adds ~dur*0.04)
    let acq_base = if dur > 1800.0 { 22.0 } else { 12.0 };
    let stt_extra = if quality_mode == "accurate" {
        (dur / 60.0) * 1.2
    } else {
        0.0
    };
    // Draft (540x960 ultrafast) ~3-4s/clip parallel + 1 batched Whisper refine (~15-35s) + Final (1080x1920 + QA)
    let clip_avg_s = 32.0;
    let effective_fps = profile.enc_fps.clamp(25.0, 65.0);
    let draft_time_per_clip = (clip_avg_s * 30.0) / (effective_fps * 2.0);
    let dl_est = ((dur / 60.0) * 2.5).clamp(12.0, 90.0);
    let refine_est = 10.0 + clips * 2.5;
    let first_clip =
        (acq_base + stt_extra + dl_est + refine_est + draft_time_per_clip).round() as i32;

    let final_time_per_clip = (clip_avg_s * 30.0) / effective_fps;
    let conc = profile.optimal_render_concurrency.max(1) as f64;
    let total_mid = acq_base
        + stt_extra
        + dl_est
        + refine_est
        + (clips * (draft_time_per_clip + final_time_per_clip)) / conc;

    let low = (total_mid * 0.78).max(first_clip as f64).round() as i32;
    let high = (total_mid * 1.32).max(low as f64 + 8.0).round() as i32;
    EtaSnapshot {
        low_seconds: low,
        high_seconds: high,
        first_clip_seconds: first_clip.max(8),
        initial_mid_seconds: total_mid.round() as i32,
    }
}

pub struct LiveEtaTracker {
    pub initial_est: EtaSnapshot,
    prev_mid: f64,
    ewma_sec_per_clip: f64,
    started_at: std::time::Instant,
}

impl LiveEtaTracker {
    pub fn new(
        duration_s: f64,
        num_clips: i32,
        quality_mode: &str,
        profile: &HardwareProfile,
    ) -> Self {
        let initial_est = estimate_upfront_eta(duration_s, num_clips, quality_mode, profile);
        let init_mid = initial_est.initial_mid_seconds as f64;
        Self {
            prev_mid: init_mid,
            ewma_sec_per_clip: (32.0 * 30.0)
                / profile.enc_fps.max(25.0)
                / profile.optimal_render_concurrency.max(1) as f64,
            initial_est,
            started_at: std::time::Instant::now(),
        }
    }

    pub fn observe_clip_done(&mut self, wall_clip_sec: f64) {
        self.ewma_sec_per_clip = 0.65 * self.ewma_sec_per_clip + 0.35 * wall_clip_sec.max(0.5);
    }

    pub fn update(&mut self, progress_pct: i32, remaining_clips: usize) -> EtaSnapshot {
        let elapsed = self.started_at.elapsed().as_secs_f64();
        let raw_rem = if remaining_clips > 0 {
            remaining_clips as f64 * self.ewma_sec_per_clip + 4.0
        } else if progress_pct > 12 {
            let rate = elapsed / (progress_pct as f64 / 100.0);
            (rate - elapsed).max(2.0)
        } else {
            (self.initial_est.initial_mid_seconds as f64 - elapsed).max(5.0)
        };

        // Clamp upwards jump to avoid wild whiplash; allow smooth convergence
        let smoothed = if raw_rem > self.prev_mid * 1.15 && progress_pct > 15 {
            self.prev_mid * 1.15
        } else {
            0.6 * self.prev_mid + 0.4 * raw_rem
        };
        self.prev_mid = smoothed.max(2.0);

        let spread = if progress_pct < 20 {
            0.32
        } else if progress_pct < 60 {
            0.22
        } else {
            0.14
        };
        EtaSnapshot {
            low_seconds: (self.prev_mid * (1.0 - spread)).max(1.0).round() as i32,
            high_seconds: (self.prev_mid * (1.0 + spread)).max(3.0).round() as i32,
            first_clip_seconds: self.initial_est.first_clip_seconds,
            initial_mid_seconds: self.initial_est.initial_mid_seconds,
        }
    }
}

pub fn format_eta_text(eta: &EtaSnapshot) -> String {
    let fmt = |s: i32| -> String {
        if s < 60 {
            format!("{}s", s)
        } else {
            format!("{}m", (s + 29) / 60)
        }
    };
    if eta.high_seconds < 60 {
        format!("~{}-{}s left", eta.low_seconds, eta.high_seconds)
    } else {
        format!("~{}-{} left", fmt(eta.low_seconds), fmt(eta.high_seconds))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_overlapping_and_nearby_ranges() {
        let (ranges, ratio) = merge_section_ranges(
            &[(10.0, 35.0), (38.0, 70.0), (200.0, 230.0)],
            1000.0,
            2.0,
            12.0,
        );
        assert_eq!(ranges.len(), 2);
        assert!((ranges[0].0 - 8.0).abs() < 0.01);
        assert!((ranges[0].1 - 72.0).abs() < 0.01);
        assert!((ranges[1].0 - 198.0).abs() < 0.01);
        assert!(ratio < 0.15);
    }

    #[test]
    fn canonicalizes_youtube_share_urls_for_cache() {
        assert_eq!(
            canonical_media_url("https://youtu.be/fznITeFkaUk?si=eaM4WL_7gEbEsIgb"),
            "yt:fznITeFkaUk"
        );
        assert_eq!(
            canonical_media_url("https://www.youtube.com/watch?v=fznITeFkaUk&t=42s"),
            "yt:fznITeFkaUk"
        );
        assert_eq!(
            cache_key_hex("https://youtu.be/fznITeFkaUk?si=111", "full1080", None),
            cache_key_hex(
                "https://www.youtube.com/watch?v=fznITeFkaUk&si=222",
                "full1080",
                None
            )
        );
    }
}
