use anyhow::{Context, Result};
use novaclip_db::{GeneratedClip, MediaAsset, Task};
use novaclip_worker::pipeline::shorts_render::{
    render_single_pass_clip, FastPassConfig, ShortsRenderOptions,
};
use novaclip_worker::pipeline::timeline::{
    apply_batch, derive_timeline_from_clip, export_minimal_timeline, FitMode, MinimalExportConfig,
    TimelineOp, DEFAULT_TARGET_LUFS, DEFAULT_TARGET_TRUE_PEAK,
};
use novaclip_worker::pipeline::transcribe::DeepgramWord;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Serialize)]
struct ParityCaseResult {
    name: String,
    source_kind: String,
    ratio: String,
    layout: String,
    has_captions: bool,
    captions_count: usize,
    old_path: String,
    new_path: String,
    ssim_all: f64,
    ssim_y: f64,
    old_duration_s: f64,
    new_duration_s: f64,
    duration_delta_ms: f64,
    old_lufs: f64,
    new_lufs: f64,
    target_lufs: f64,
    target_lufs_delta: f64,
    lufs_delta_vs_legacy: f64,
    new_true_peak_dbtp: Option<f64>,
    final_width: u32,
    final_height: u32,
    draft_width: u32,
    draft_height: u32,
    cache_hit_on_repeat: bool,
    speed_export_duration_s: Option<f64>,
    notes: String,
    passed: bool,
}

#[derive(Serialize)]
struct ParityReport {
    measured_at: String,
    source_video: String,
    ssim_threshold: f64,
    max_duration_delta_ms: f64,
    target_lufs: f64,
    target_lufs_tolerance: f64,
    cases: Vec<ParityCaseResult>,
}

async fn run_ffmpeg(args: &[&str]) -> Result<()> {
    let mut cmd_args = vec!["-protocol_whitelist", "file,pipe", "-nostdin", "-y"];
    cmd_args.extend_from_slice(args);
    let out = tokio::process::Command::new("ffmpeg")
        .args(&cmd_args)
        .output()
        .await?;
    if !out.status.success() {
        let tail: String = String::from_utf8_lossy(&out.stderr)
            .lines()
            .rev()
            .take(5)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join(" | ");
        anyhow::bail!("ffmpeg fixture generation failed: {}", tail);
    }
    Ok(())
}

async fn probe_video_info(path: &Path) -> Result<(f64, u32, u32)> {
    let out = tokio::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "format=duration:stream=width,height",
            "-of",
            "json",
            path.to_str().unwrap_or_default(),
        ])
        .output()
        .await?;
    let v: serde_json::Value = serde_json::from_slice(&out.stdout)?;
    let dur = v["format"]["duration"]
        .as_str()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0);
    let vs = &v["streams"][0];
    let w = vs["width"].as_u64().unwrap_or(0) as u32;
    let h = vs["height"].as_u64().unwrap_or(0) as u32;
    Ok((dur, w, h))
}

async fn measure_ssim(a: &Path, b: &Path) -> Result<(f64, f64)> {
    let out = tokio::process::Command::new("ffmpeg")
        .args([
            "-protocol_whitelist",
            "file,pipe",
            "-nostdin",
            "-i",
            a.to_str().unwrap_or_default(),
            "-i",
            b.to_str().unwrap_or_default(),
            "-lavfi",
            "[0:v]fps=30,setpts=PTS-STARTPTS[v0];[1:v]fps=30,setpts=PTS-STARTPTS[v1];[v0][v1]ssim",
            "-f",
            "null",
            "-",
        ])
        .output()
        .await?;
    let log = String::from_utf8_lossy(&out.stderr);
    let line = log
        .lines()
        .rev()
        .find(|l| l.contains("SSIM") && l.contains("All:"))
        .context("Missing SSIM output from ffmpeg")?;
    let parse_metric = |prefix: &str| -> f64 {
        line.split_whitespace()
            .find(|tok| tok.starts_with(prefix))
            .and_then(|tok| tok.trim_start_matches(prefix).parse::<f64>().ok())
            .unwrap_or(0.0)
    };
    Ok((parse_metric("All:"), parse_metric("Y:")))
}

async fn measure_loudness(path: &Path) -> Result<(f64, Option<f64>)> {
    let out = tokio::process::Command::new("ffmpeg")
        .args([
            "-protocol_whitelist",
            "file,pipe",
            "-nostdin",
            "-i",
            path.to_str().unwrap_or_default(),
            "-af",
            "ebur128=peak=true:framelog=quiet",
            "-f",
            "null",
            "-",
        ])
        .output()
        .await?;
    let log = String::from_utf8_lossy(&out.stderr);
    let line_i = log
        .lines()
        .rev()
        .find(|l| l.trim_start().starts_with("I:") && l.contains("LUFS"))
        .context("Missing ebur128 integrated loudness line")?;
    let i_val = line_i
        .trim_start()
        .trim_start_matches("I:")
        .split_whitespace()
        .next()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(-24.0);
    let tp_val = log
        .lines()
        .rev()
        .find(|l| l.trim_start().starts_with("Peak:") && l.contains("dBFS"))
        .and_then(|l| {
            l.trim_start()
                .trim_start_matches("Peak:")
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<f64>().ok())
        });
    Ok((i_val, tp_val))
}

struct FixtureDef {
    name: &'static str,
    source_kind: &'static str,
    source_path: PathBuf,
    proxy_path: PathBuf,
    ratio: &'static str,
    layout: &'static str,
    start_s: f64,
    end_s: f64,
    check_speed: bool,
    notes: String,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cwd = std::env::current_dir()?;
    let root = if cwd
        .join("examples")
        .join("framely-sample-talk.mp4")
        .exists()
    {
        cwd
    } else if cwd
        .parent()
        .map(|p| p.join("examples").join("framely-sample-talk.mp4").exists())
        .unwrap_or(false)
    {
        cwd.parent().unwrap().to_path_buf()
    } else {
        anyhow::bail!("Could not locate repo root containing examples/framely-sample-talk.mp4");
    };
    let sample_canon =
        std::fs::canonicalize(root.join("examples").join("framely-sample-talk.mp4"))?;
    let (sample_dur, _, _) = probe_video_info(&sample_canon).await?;

    let tmp_base = std::env::temp_dir().join(format!("framely-partb-v2-{}", uuid::Uuid::new_v4()));
    let fix_dir = tmp_base.join("fixtures");
    let old_dir = tmp_base.join("old");
    let new_dir = tmp_base.join("new");
    let cache_dir = tmp_base.join("cache");
    let temp_dir = tmp_base.join("temp");
    for d in [&fix_dir, &old_dir, &new_dir, &cache_dir, &temp_dir] {
        tokio::fs::create_dir_all(d).await?;
    }

    // Helper: make matching 540p short-GOP proxy
    let make_proxy = |src: &Path, dst: &Path| {
        let s = src.to_string_lossy().to_string();
        let d = dst.to_string_lossy().to_string();
        async move {
            run_ffmpeg(&[
                "-i", &s,
                "-vf", "fps=30,scale='if(gte(iw,ih),-2,540)':'if(gte(iw,ih),540,-2)':flags=bilinear,format=yuv420p",
                "-c:v", "libx264", "-preset", "ultrafast", "-crf", "24", "-g", "15",
                "-c:a", "aac", "-ar", "48000", &d,
            ])
            .await
        }
    };

    let sample_proxy = fix_dir.join("sample_proxy.mp4");
    make_proxy(&sample_canon, &sample_proxy).await?;

    // Rotated Display-Matrix phone-style source (landscape coded 640x360 w/ display_rotation 270 -> portrait upright)
    let rot_raw = fix_dir.join("_rot_raw.mp4");
    run_ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=640x360:rate=30:duration=5",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:sample_rate=44100:duration=5",
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        "-pix_fmt",
        "yuv420p",
        "-c:a",
        "aac",
        rot_raw.to_str().unwrap(),
    ])
    .await?;
    let rot_disp = fix_dir.join("rot_display_270.mp4");
    run_ffmpeg(&[
        "-noautorotate",
        "-display_rotation:v:0",
        "270",
        "-i",
        rot_raw.to_str().unwrap(),
        "-c",
        "copy",
        rot_disp.to_str().unwrap(),
    ])
    .await?;
    let rot_disp_proxy = fix_dir.join("rot_disp_proxy.mp4");
    make_proxy(&rot_disp, &rot_disp_proxy).await?;

    // Rotated Legacy MKV tag source (rotate=90 -> portrait 90 CW)
    let rot_mkv = fix_dir.join("rot_legacy_90.mkv");
    run_ffmpeg(&[
        "-i",
        rot_raw.to_str().unwrap(),
        "-c",
        "copy",
        "-metadata:s:v:0",
        "rotate=90",
        rot_mkv.to_str().unwrap(),
    ])
    .await?;
    let rot_mkv_upright_ref = fix_dir.join("rot_legacy_upright_ref.mp4");
    run_ffmpeg(&[
        "-i",
        rot_mkv.to_str().unwrap(),
        "-vf",
        "transpose=1,fps=30,format=yuv420p",
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        "-c:a",
        "aac",
        rot_mkv_upright_ref.to_str().unwrap(),
    ])
    .await?;
    let rot_mkv_proxy = fix_dir.join("rot_mkv_proxy.mp4");
    make_proxy(&rot_mkv_upright_ref, &rot_mkv_proxy).await?;

    // VFR fixture: concatenate 15fps segment + 30fps segment via mp4 timescale
    let vfr_a = fix_dir.join("_vfr_15.mp4");
    let vfr_b = fix_dir.join("_vfr_30.mp4");
    run_ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=960x540:rate=15:duration=2.5",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:sample_rate=48000:duration=2.5",
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        "-vsync",
        "vfr",
        "-c:a",
        "aac",
        vfr_a.to_str().unwrap(),
    ])
    .await?;
    run_ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=960x540:rate=30:duration=2.5",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=523:sample_rate=48000:duration=2.5",
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        "-vsync",
        "vfr",
        "-c:a",
        "aac",
        vfr_b.to_str().unwrap(),
    ])
    .await?;
    let vfr_concat_txt = fix_dir.join("vfr_list.txt");
    tokio::fs::write(
        &vfr_concat_txt,
        format!(
            "file '{}'\nfile '{}'\n",
            vfr_a.display().to_string().replace('\\', "/"),
            vfr_b.display().to_string().replace('\\', "/")
        ),
    )
    .await?;
    let vfr_src = fix_dir.join("vfr_source.mp4");
    run_ffmpeg(&[
        "-f",
        "concat",
        "-safe",
        "0",
        "-i",
        vfr_concat_txt.to_str().unwrap(),
        "-c",
        "copy",
        vfr_src.to_str().unwrap(),
    ])
    .await?;
    let vfr_proxy = fix_dir.join("vfr_proxy.mp4");
    make_proxy(&vfr_src, &vfr_proxy).await?;

    // HEVC (libx265) source
    let hevc_src = fix_dir.join("hevc_source.mp4");
    run_ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=960x540:rate=30:duration=5",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=330:sample_rate=48000:duration=5",
        "-c:v",
        "libx265",
        "-preset",
        "ultrafast",
        "-crf",
        "24",
        "-c:a",
        "aac",
        hevc_src.to_str().unwrap(),
    ])
    .await?;
    let hevc_proxy = fix_dir.join("hevc_proxy.mp4");
    make_proxy(&hevc_src, &hevc_proxy).await?;

    // 10-bit (yuv420p10le) source
    let tenbit_src = fix_dir.join("tenbit_source.mp4");
    run_ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=960x540:rate=30:duration=5",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=392:sample_rate=48000:duration=5",
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        "-pix_fmt",
        "yuv420p10le",
        "-c:a",
        "aac",
        tenbit_src.to_str().unwrap(),
    ])
    .await?;
    let tenbit_proxy = fix_dir.join("tenbit_proxy.mp4");
    make_proxy(&tenbit_src, &tenbit_proxy).await?;

    // 35-second clip fixture
    let long_src = fix_dir.join("long_35s.mp4");
    run_ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=960x540:rate=30:duration=35",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=440:sample_rate=48000:duration=35",
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        "-crf",
        "26",
        "-c:a",
        "aac",
        long_src.to_str().unwrap(),
    ])
    .await?;
    let long_proxy = fix_dir.join("long_proxy.mp4");
    make_proxy(&long_src, &long_proxy).await?;

    // Speech-heavy / low-loudness (-28 LUFS) edge-case fixture
    let quiet_src = fix_dir.join("quiet_speech_edge.mp4");
    run_ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc2=size=960x540:rate=30:duration=6",
        "-f",
        "lavfi",
        "-i",
        "sine=frequency=220:sample_rate=48000:duration=6",
        "-af",
        "volume=-19dB",
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        "-c:a",
        "aac",
        quiet_src.to_str().unwrap(),
    ])
    .await?;
    let quiet_proxy = fix_dir.join("quiet_proxy.mp4");
    make_proxy(&quiet_src, &quiet_proxy).await?;

    let mut sample_words: Vec<DeepgramWord> = Vec::new();
    let vocab = [
        "Framely", "turns", "long", "videos", "into", "clean", "Shorts", "now",
    ];
    for idx in 0..80 {
        let s = 0.2 + (idx as f64) * 0.43;
        let w = vocab[idx % vocab.len()];
        sample_words.push(DeepgramWord {
            word: w.to_string(),
            start: s,
            end: s + 0.38,
            confidence: 0.99,
            speaker: Some(0),
            punctuated_word: Some(w.to_string()),
        });
    }

    let mut fixtures = vec![
        FixtureDef {
            name: "clip1_portrait_fill_captions",
            source_kind: "sample_talk",
            source_path: sample_canon.clone(),
            proxy_path: sample_proxy.clone(),
            ratio: "9:16",
            layout: "full",
            start_s: 0.0,
            end_s: 4.15_f64.min(sample_dur),
            check_speed: true,
            notes: "Captions ON (word-timed karaoke), 9:16 fill crop from 16:9 sample talk".into(),
        },
        FixtureDef {
            name: "clip2_portrait_blur_fit_captions",
            source_kind: "sample_talk",
            source_path: sample_canon.clone(),
            proxy_path: sample_proxy.clone(),
            ratio: "9:16",
            layout: "fit",
            start_s: 4.15_f64.min(sample_dur - 4.0).max(0.0),
            end_s: 8.10_f64.min(sample_dur),
            check_speed: false,
            notes: "Captions ON, 9:16 blurred fit overlay".into(),
        },
        FixtureDef {
            name: "clip3_landscape_fit_captions",
            source_kind: "sample_talk",
            source_path: sample_canon.clone(),
            proxy_path: sample_proxy.clone(),
            ratio: "16:9",
            layout: "fit",
            start_s: 2.05_f64.min(sample_dur - 4.0).max(0.0),
            end_s: 6.45_f64.min(sample_dur),
            check_speed: false,
            notes: "Captions ON, 16:9 landscape letterbox fit".into(),
        },
        FixtureDef {
            name: "clip4_rotated_display_matrix",
            source_kind: "rotated_display_matrix",
            source_path: rot_disp.clone(),
            proxy_path: rot_disp_proxy.clone(),
            ratio: "9:16",
            layout: "full",
            start_s: 0.0,
            end_s: 4.5,
            check_speed: false,
            notes: "Captions ON; display_rotation=270 phone portrait clip".into(),
        },
        FixtureDef {
            name: "clip5_rotated_legacy_mkv",
            source_kind: "rotated_legacy_mkv",
            source_path: rot_mkv.clone(),
            proxy_path: rot_mkv_proxy.clone(),
            ratio: "9:16",
            layout: "full",
            start_s: 0.0,
            end_s: 4.5,
            check_speed: false,
            notes: "Captions ON; raw MKV ROTATE=90 tag vs pre-transposed legacy reference".into(),
        },
        FixtureDef {
            name: "clip6_vfr_source",
            source_kind: "vfr",
            source_path: vfr_src.clone(),
            proxy_path: vfr_proxy.clone(),
            ratio: "9:16",
            layout: "full",
            start_s: 0.2,
            end_s: 4.6,
            check_speed: false,
            notes: "Captions ON; 15fps/30fps variable-frame-rate concat normalized to 30fps CFR"
                .into(),
        },
        FixtureDef {
            name: "clip7_hevc_source",
            source_kind: "hevc",
            source_path: hevc_src.clone(),
            proxy_path: hevc_proxy.clone(),
            ratio: "9:16",
            layout: "full",
            start_s: 0.0,
            end_s: 4.5,
            check_speed: false,
            notes: "Captions ON; libx265 HEVC source".into(),
        },
        FixtureDef {
            name: "clip8_10bit_source",
            source_kind: "tenbit_hdr",
            source_path: tenbit_src.clone(),
            proxy_path: tenbit_proxy.clone(),
            ratio: "9:16",
            layout: "full",
            start_s: 0.0,
            end_s: 4.5,
            check_speed: false,
            notes: "Captions ON; yuv420p10le 10-bit source tone-mapped to yuv420p BT.709".into(),
        },
        FixtureDef {
            name: "clip9_long_35s",
            source_kind: "long_35s",
            source_path: long_src.clone(),
            proxy_path: long_proxy.clone(),
            ratio: "9:16",
            layout: "full",
            start_s: 0.5,
            end_s: 34.5,
            check_speed: false,
            notes: "Captions ON across 34s duration (long-clip regression)".into(),
        },
        FixtureDef {
            name: "clip10_low_loudness_edge",
            source_kind: "low_loudness_speech_edge",
            source_path: quiet_src.clone(),
            proxy_path: quiet_proxy.clone(),
            ratio: "9:16",
            layout: "full",
            start_s: 0.0,
            end_s: 5.0,
            check_speed: false,
            notes:
                "Captions ON; -28 LUFS quiet input boosted via two-pass loudnorm to -14 LUFS +/- 1"
                    .into(),
        },
    ];

    // Check optional real user phone footage if added at /data/eval-media/phone.mp4
    let real_phone_opt = [
        PathBuf::from("C:/data/eval-media/phone.mp4"),
        root.join("data").join("eval-media").join("phone.mp4"),
    ]
    .into_iter()
    .find(|p| p.exists());
    if let Some(real_phone) = real_phone_opt {
        let phone_proxy = fix_dir.join("real_phone_proxy.mp4");
        make_proxy(&real_phone, &phone_proxy).await?;
        let (pdur, _, _) = probe_video_info(&real_phone).await?;
        fixtures.push(FixtureDef {
            name: "clip11_real_phone_footage",
            source_kind: "real_phone_mp4",
            source_path: real_phone,
            proxy_path: phone_proxy,
            ratio: "9:16",
            layout: "full",
            start_s: 0.0,
            end_s: pdur.min(12.0),
            check_speed: false,
            notes: "Captions ON; real phone footage from /data/eval-media/phone.mp4".into(),
        });
    }

    let now = chrono::Utc::now();
    let ssim_threshold = 0.95;
    let max_duration_delta_ms = 120.0;
    let target_lufs = DEFAULT_TARGET_LUFS;
    let target_lufs_tolerance = 1.0;

    let mut results = Vec::new();
    for (idx, fx) in fixtures.iter().enumerate() {
        let clip_id = format!("parity-v2-{}", idx + 1);
        let dur_s = (fx.end_s - fx.start_s).max(1.5);
        // Legacy baseline for rotated MKV uses explicitly transposed upright ref so pixel parity holds
        let legacy_src = if fx.source_kind == "rotated_legacy_mkv" {
            &rot_mkv_upright_ref
        } else {
            &fx.source_path
        };

        let opts = ShortsRenderOptions {
            clip_id: clip_id.clone(),
            task_id: "task-parity-v2".into(),
            start: fx.start_s,
            end: fx.start_s + dur_s,
            title: fx.name.to_string(),
            score: 90,
            clip_order: idx + 1,
            ratio: fx.ratio.to_string(),
            layout: fx.layout.to_string(),
            caption_style: "default".into(),
            font_family: "THEBOLDFONT".into(),
            font_size: 46,
            hook_text: None,
            trim_silences: false,
            denoise_audio: false,
            watermark_path: None,
            segments: None,
        };
        let pass_cfg = FastPassConfig {
            draft: false,
            local_offset: 0.0,
            encoder: "libx264".into(),
            threads: 2,
            run_qa: false,
            edit_plan: None,
            zoom_punch: false,
            color_grade: "clean".into(),
            progress_bar: false,
            fade_transitions: false,
        };
        let (old_mp4, _) = render_single_pass_clip(
            legacy_src,
            &old_dir,
            &temp_dir,
            &sample_words,
            &opts,
            &pass_cfg,
        )
        .await?;

        let (src_dur, src_w, src_h) = probe_video_info(&fx.source_path).await?;
        let source_asset = MediaAsset {
            id: format!("asset-{}", idx),
            project_id: "proj-parity-v2".into(),
            kind: "video".into(),
            display_name: fx
                .source_path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .to_string(),
            sha256: format!("sha-v2-{}", idx),
            ext: "mp4".into(),
            mime: "video/mp4".into(),
            stored_path: fx.source_path.to_string_lossy().to_string(),
            bytes: tokio::fs::metadata(&fx.source_path).await?.len() as i64,
            duration_ms: Some((src_dur * 1000.0) as i64),
            width: Some(src_w as i64),
            height: Some(src_h as i64),
            fps: Some(30.0),
            pix_fmt: Some("yuv420p".into()),
            is_vfr: if fx.source_kind == "vfr" { 1 } else { 0 },
            is_hdr: if fx.source_kind == "tenbit_hdr" { 1 } else { 0 },
            rotation: 0,
            proxy_path: Some(fx.proxy_path.to_string_lossy().to_string()),
            filmstrip_path: None,
            filmstrip_cols: None,
            filmstrip_rows: None,
            waveform_path: None,
            audio_wav_path: None,
            loudness_lufs: None,
            font_family: None,
            font_license: None,
            status: "ready".into(),
            progress: 100,
            error_message: None,
            rights_confirmed: 1,
            used_in_count: 1,
            created_at: now.to_rfc3339(),
            updated_at: now.to_rfc3339(),
        };

        let clip_row = GeneratedClip {
            id: clip_id.clone(),
            task_id: "task-parity-v2".into(),
            clip_order: (idx + 1) as i32,
            filename: old_mp4.file_name().unwrap().to_string_lossy().to_string(),
            file_path: old_mp4.to_string_lossy().to_string(),
            start_time: format!("{:.3}", fx.start_s),
            end_time: format!("{:.3}", fx.start_s + dur_s),
            duration: dur_s,
            transcript_text: Some("Framely turns long videos into clean Shorts".into()),
            relevance_score: 0.9,
            virality_score: 90,
            hook_score: 22,
            engagement_score: 22,
            value_score: 23,
            shareability_score: 23,
            hook_type: None,
            hook_title: None,
            reasoning: None,
            render_status: "ready".into(),
            draft_file_path: None,
            edit_plan_json: None,
            template_id: "default".into(),
            qa_passed: 1,
            blueprint_json: None,
            why_it_works: None,
            hook_technique: None,
            outro_type: None,
            sentence_start_id: None,
            sentence_end_id: None,
            critic_passed: 1,
            fatal_flaws_json: None,
            created_at: now,
            updated_at: now,
        };
        let task_row = Task {
            id: "task-parity-v2".into(),
            status: "completed".into(),
            progress: 100,
            progress_message: None,
            source_url: "upload://fixture.mp4".into(),
            source_title: Some(fx.name.to_string()),
            source_type: "upload".into(),
            aspect_ratio: fx.ratio.to_string(),
            num_clips: 1,
            font_family: "THEBOLDFONT".into(),
            font_size: 46,
            font_color: "#FFFFFF".into(),
            caption_template: "default".into(),
            add_subtitles: true,
            include_broll: false,
            processing_mode: "balanced".into(),
            cut_long_pauses: false,
            pause_threshold_ms: 500,
            remove_filler_words: false,
            filtered_words: "[]".into(),
            transcript_cache: None,
            stage_timings: "{}".into(),
            error_message: None,
            gemini_api_key: None,
            deepgram_api_key: None,
            stt_provider: "local".into(),
            cancel_requested: false,
            auto_vertical_reframe: true,
            reframe_preset: "auto".into(),
            reframe_frame_skip: 3,
            reframe_layout: fx.layout.to_string(),
            speaker_active_switch: false,
            split_divider: false,
            originality_boost: "none".into(),
            translate_language: "none".into(),
            giphy_api_key: None,
            studio_payload: None,
            highlight_color: "#EB64B6".into(),
            caption_animation: "karaoke_pop".into(),
            auto_emojis: false,
            watermark_position: "none".into(),
            watermark_opacity: 0.8,
            watermark_path: None,
            novaedit_payload: None,
            edit_plan: None,
            review_score: None,
            llm_provider: "local".into(),
            openrouter_api_key: None,
            repurpose_payload: None,
            repurpose_result: None,
            made_by_agent: false,
            agent_client_name: None,
            brain_mode: "hybrid".into(),
            workspace_dir: None,
            eta_low_seconds: None,
            eta_high_seconds: None,
            first_clip_eta_seconds: None,
            quality_bar_note: None,
            quality_mode: "fast".into(),
            template_id: "default".into(),
            intensity: "balanced".into(),
            created_at: now,
            updated_at: now,
            completed_at: Some(now),
        };

        let mut tl = derive_timeline_from_clip(
            &clip_row,
            &task_row,
            Some(&sample_words),
            Some(&source_asset),
        );
        for tr in &mut tl.tracks {
            for it in &mut tr.items {
                if it.track_id == "v1" {
                    it.transform.fit = if fx.layout == "fit" {
                        FitMode::Fit
                    } else {
                        FitMode::Fill
                    };
                } else if it.track_id == "a1" {
                    it.fade_in_us = 50_000;
                    it.fade_out_us = 300_000;
                }
            }
        }
        let captions_count: usize = tl.tracks.iter().map(|t| t.captions.len()).sum();

        let mut asset_paths = HashMap::new();
        asset_paths.insert(source_asset.id.clone(), fx.source_path.clone());
        let new_mp4 = new_dir.join(format!("{}.mp4", fx.name));

        let final_res = export_minimal_timeline(
            &tl,
            &MinimalExportConfig {
                asset_paths: asset_paths.clone(),
                out_path: new_mp4.clone(),
                cache_dir: cache_dir.clone(),
                temp_dir: temp_dir.clone(),
                fonts_dir: None,
                draft: false,
                denoise_audio: false,
                target_lufs: Some(DEFAULT_TARGET_LUFS),
                target_true_peak: Some(DEFAULT_TARGET_TRUE_PEAK),
                encoder: "libx264".into(),
                threads: Some(2),
            },
        )
        .await?;
        anyhow::ensure!(!final_res.cache_hit);

        let repeat_res = export_minimal_timeline(
            &tl,
            &MinimalExportConfig {
                asset_paths: asset_paths.clone(),
                out_path: new_dir.join(format!("{}_cached.mp4", fx.name)),
                cache_dir: cache_dir.clone(),
                temp_dir: temp_dir.clone(),
                fonts_dir: None,
                draft: false,
                denoise_audio: false,
                target_lufs: Some(DEFAULT_TARGET_LUFS),
                target_true_peak: Some(DEFAULT_TARGET_TRUE_PEAK),
                encoder: "libx264".into(),
                threads: Some(2),
            },
        )
        .await?;

        let draft_res = export_minimal_timeline(
            &tl,
            &MinimalExportConfig {
                asset_paths: asset_paths.clone(),
                out_path: new_dir.join(format!("{}_draft.mp4", fx.name)),
                cache_dir: cache_dir.clone(),
                temp_dir: temp_dir.clone(),
                fonts_dir: None,
                draft: true,
                denoise_audio: false,
                target_lufs: Some(DEFAULT_TARGET_LUFS),
                target_true_peak: Some(DEFAULT_TARGET_TRUE_PEAK),
                encoder: "libx264".into(),
                threads: Some(2),
            },
        )
        .await?;

        let speed_dur = if fx.check_speed {
            let mut tl_spd = tl.clone();
            let spd_rev = tl_spd.revision;
            let _ = apply_batch(
                &mut tl_spd,
                Some(spd_rev),
                vec![
                    TimelineOp::SetSpeed {
                        item_id: "v-0".into(),
                        speed: 1.25,
                        new_duration_us: None,
                        mark_user_modified: Some(true),
                    },
                    TimelineOp::SetSpeed {
                        item_id: "a-0".into(),
                        speed: 1.25,
                        new_duration_us: None,
                        mark_user_modified: Some(true),
                    },
                ],
            )?;
            let spd_res = export_minimal_timeline(
                &tl_spd,
                &MinimalExportConfig {
                    asset_paths,
                    out_path: new_dir.join(format!("{}_125x.mp4", fx.name)),
                    cache_dir: cache_dir.clone(),
                    temp_dir: temp_dir.clone(),
                    fonts_dir: None,
                    draft: true,
                    denoise_audio: false,
                    target_lufs: Some(DEFAULT_TARGET_LUFS),
                    target_true_peak: Some(DEFAULT_TARGET_TRUE_PEAK),
                    encoder: "libx264".into(),
                    threads: Some(2),
                },
            )
            .await?;
            let (sd, _, _) = probe_video_info(&spd_res.output_path).await?;
            Some((sd * 1000.0).round() / 1000.0)
        } else {
            None
        };

        let (ssim_all, ssim_y) = measure_ssim(&old_mp4, &new_mp4).await?;
        let (old_dur, _, _) = probe_video_info(&old_mp4).await?;
        let (new_dur, out_w, out_h) = probe_video_info(&new_mp4).await?;
        let dur_delta_ms = ((old_dur - new_dur).abs()) * 1000.0;
        let (old_lufs, _) = measure_loudness(&old_mp4).await?;
        let (new_lufs, new_tp) = measure_loudness(&new_mp4).await?;
        let target_lufs_delta = (new_lufs - target_lufs).abs();
        let lufs_delta_vs_legacy = (old_lufs - new_lufs).abs();

        let passed = ssim_all >= ssim_threshold
            && dur_delta_ms <= max_duration_delta_ms
            && target_lufs_delta <= target_lufs_tolerance
            && repeat_res.cache_hit
            && draft_res.width < final_res.width
            && speed_dur.map(|sd| sd < old_dur * 0.9).unwrap_or(true);

        results.push(ParityCaseResult {
            name: fx.name.into(),
            source_kind: fx.source_kind.into(),
            ratio: fx.ratio.into(),
            layout: fx.layout.into(),
            has_captions: captions_count > 0,
            captions_count,
            old_path: old_mp4.file_name().unwrap().to_string_lossy().to_string(),
            new_path: new_mp4.file_name().unwrap().to_string_lossy().to_string(),
            ssim_all: (ssim_all * 10000.0).round() / 10000.0,
            ssim_y: (ssim_y * 10000.0).round() / 10000.0,
            old_duration_s: (old_dur * 1000.0).round() / 1000.0,
            new_duration_s: (new_dur * 1000.0).round() / 1000.0,
            duration_delta_ms: (dur_delta_ms * 10.0).round() / 10.0,
            old_lufs: (old_lufs * 100.0).round() / 100.0,
            new_lufs: (new_lufs * 100.0).round() / 100.0,
            target_lufs,
            target_lufs_delta: (target_lufs_delta * 100.0).round() / 100.0,
            lufs_delta_vs_legacy: (lufs_delta_vs_legacy * 100.0).round() / 100.0,
            new_true_peak_dbtp: new_tp.map(|v| (v * 100.0).round() / 100.0),
            final_width: out_w,
            final_height: out_h,
            draft_width: draft_res.width,
            draft_height: draft_res.height,
            cache_hit_on_repeat: repeat_res.cache_hit,
            speed_export_duration_s: speed_dur,
            notes: fx.notes.clone(),
            passed,
        });
    }

    let report = ParityReport {
        measured_at: chrono::Utc::now().to_rfc3339(),
        source_video: "examples/framely-sample-talk.mp4 + synthetic rotated/VFR/HEVC/10-bit/35s/low-LUFS fixtures".into(),
        ssim_threshold,
        max_duration_delta_ms,
        target_lufs,
        target_lufs_tolerance,
        cases: results,
    };

    let out_json = root.join("docs/measurements/exporter_parity.json");
    if let Some(parent) = out_json.parent() {
        tokio::fs::create_dir_all(parent).await.ok();
    }
    let json_text = serde_json::to_string_pretty(&report)?;
    tokio::fs::write(&out_json, &json_text).await?;
    println!("{}", json_text);

    let _ = tokio::fs::remove_dir_all(&tmp_base).await;
    anyhow::ensure!(
        report.cases.iter().all(|c| c.passed),
        "One or more Parity v2 cases failed! Check exporter_parity.json"
    );
    Ok(())
}
