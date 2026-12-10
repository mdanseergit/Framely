pub mod pipeline;
pub use pipeline::PipelineConfig;

use novaclip_db::DbPool;
use std::path::{Path, PathBuf};
use tokio::process::Command;
use tracing::{error, info, warn};
use uuid::Uuid;

pub use pipeline::studio_llm::ScriptItem;
pub use pipeline::tts::WordTimestamp;

struct WordRange {
    start_idx: usize,
    end_idx: usize,
    start_time: f64,
    end_time: f64,
}

/// Start the in-process worker loop. Receives task IDs from the API via an
/// mpsc channel and processes each in a spawned Tokio task.
pub async fn run_worker(db: DbPool, mut rx: tokio::sync::mpsc::Receiver<Uuid>) {
    info!("Framely Worker started — waiting for in-process jobs...");

    // Auto-update yt-dlp at startup and once every 24h without blocking job intake.
    let temp_dir = std::env::var("TEMP_DIR").unwrap_or_else(|_| "temp".into());
    tokio::spawn(async move {
        loop {
            match pipeline::ingest::maybe_auto_update_ytdlp(&temp_dir, false).await {
                Ok(msg) => info!("[yt-dlp] {}", msg),
                Err(e) => warn!("[yt-dlp] auto-update check failed: {}", e),
            }
            tokio::time::sleep(std::time::Duration::from_secs(24 * 3600)).await;
        }
    });

    while let Some(task_id) = rx.recv().await {
        let db_clone = db.clone();
        tokio::spawn(async move {
            info!("Processing task: {}", task_id);
            if let Err(e) = process_task(db_clone.clone(), task_id).await {
                error!("Pipeline failed for task {}: {}", task_id, e);
                sqlx::query(
                    "UPDATE tasks SET status = 'error', error_message = ?, updated_at = datetime('now') WHERE id = ?"
                )
                .bind(e.to_string())
                .bind(task_id.to_string())
                .execute(&db_clone)
                .await
                .ok();
            }
        });
    }
}

/// Write progress directly to the tasks table. Replaces Redis pub/sub.
pub async fn emit_progress(db: &DbPool, task_id: &str, percent: i32, message: &str, status: &str) {
    sqlx::query(
        "UPDATE tasks SET progress = ?, progress_message = ?, status = ?, updated_at = datetime('now') WHERE id = ?"
    )
    .bind(percent)
    .bind(message)
    .bind(status)
    .bind(task_id)
    .execute(db)
    .await
    .ok();
}

/// Returns true if cancel_requested is set; also updates status to 'cancelled'.
pub async fn check_cancelled(db: &DbPool, task_id: &str) -> bool {
    let flag: Option<i64> = sqlx::query_scalar("SELECT cancel_requested FROM tasks WHERE id = ?")
        .bind(task_id)
        .fetch_optional(db)
        .await
        .ok()
        .flatten();

    if flag.unwrap_or(0) != 0 {
        sqlx::query(
            "UPDATE tasks SET status = 'cancelled', updated_at = datetime('now') WHERE id = ?",
        )
        .bind(task_id)
        .execute(db)
        .await
        .ok();
        info!("Task {} cancelled by user", task_id);
        true
    } else {
        false
    }
}

async fn process_task(db: DbPool, task_id: Uuid) -> anyhow::Result<()> {
    let task_id_str = task_id.to_string();

    let task = match sqlx::query_as::<_, novaclip_db::Task>("SELECT * FROM tasks WHERE id = ?")
        .bind(&task_id_str)
        .fetch_optional(&db)
        .await
    {
        Ok(Some(t)) => t,
        Ok(None) => {
            warn!("Task {} not found in DB — skipping", task_id);
            return Ok(());
        }
        Err(e) => return Err(e.into()),
    };

    if task.cancel_requested {
        info!("Task {} was already cancelled — skipping", task_id);
        return Ok(());
    }

    let cfg = PipelineConfig {
        task_id,
        url: task.source_url.clone(),
        source_type: task.source_type.clone(),
        aspect_ratio: task.aspect_ratio.clone(),
        num_clips: task.num_clips,
        font_family: task.font_family.clone(),
        font_size: task.font_size,
        font_color: task.font_color.clone(),
        caption_template: task.caption_template.clone(),
        add_subtitles: task.add_subtitles,
        include_broll: task.include_broll,
        processing_mode: task.processing_mode.clone(),
        cut_long_pauses: task.cut_long_pauses,
        pause_threshold_ms: task.pause_threshold_ms,
        remove_filler_words: task.remove_filler_words,
        auto_vertical_reframe: task.auto_vertical_reframe,
        reframe_preset: task.reframe_preset.clone(),
        reframe_frame_skip: task.reframe_frame_skip.max(1) as u32,
        reframe_layout: task.reframe_layout.clone(),
        speaker_active_switch: task.speaker_active_switch,
        split_divider: task.split_divider,
        originality_boost: task.originality_boost.clone(),
        translate_language: task.translate_language.clone(),
        giphy_api_key: std::env::var("GIPHY_API_KEY")
            .ok()
            .filter(|s| !s.is_empty())
            .or_else(|| task.giphy_api_key.clone().filter(|s| !s.trim().is_empty())),
        filtered_words: serde_json::from_str::<Vec<String>>(&task.filtered_words)
            .unwrap_or_default(),
        output_dir: std::env::var("OUTPUT_DIR").unwrap_or_else(|_| "outputs".into()),
        temp_dir: std::env::var("TEMP_DIR").unwrap_or_else(|_| "temp".into()),
        gemini_api_key: task
            .gemini_api_key
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| std::env::var("GEMINI_API_KEY").unwrap_or_default()),
        gemini_model: std::env::var("GEMINI_MODEL")
            .unwrap_or_else(|_| "gemini-3.1-flash-lite".into()),
        llm_provider: task.llm_provider.clone(),
        deepgram_api_key: task
            .deepgram_api_key
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| std::env::var("DEEPGRAM_API_KEY").unwrap_or_default()),
        openrouter_api_key: task
            .openrouter_api_key
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| std::env::var("OPENROUTER_API_KEY").unwrap_or_default()),
        stt_provider: if task.stt_provider.trim().is_empty() {
            std::env::var("STT_PROVIDER").unwrap_or_else(|_| "deepgram".into())
        } else {
            task.stt_provider.clone()
        },
        vosk_model_path: std::env::var("VOSK_MODEL_PATH")
            .unwrap_or_else(|_| "models/vosk-model-small-en-us-0.15".into()),
        whisper_model_path: std::env::var("WHISPER_MODEL_PATH")
            .unwrap_or_else(|_| "models/ggml-base.bin".into()),
        pyannote_segmentation_model_path: std::env::var("PYANNOTE_SEGMENTATION_MODEL_PATH")
            .unwrap_or_else(|_| "models/segmentation-3.0.onnx".into()),
        pyannote_embedding_model_path: std::env::var("PYANNOTE_EMBEDDING_MODEL_PATH")
            .unwrap_or_else(|_| "models/wespeaker_en_voxceleb_CAM++.onnx".into()),
        pexels_api_key: std::env::var("PEXELS_API_KEY")
            .ok()
            .filter(|s| !s.is_empty()),
        pixabay_api_key: std::env::var("PIXABAY_API_KEY")
            .ok()
            .filter(|s| !s.is_empty()),
        studio_payload: task
            .studio_payload
            .as_ref()
            .and_then(|s| serde_json::from_str(s).ok()),
        highlight_color: task.highlight_color.clone(),
        caption_animation: task.caption_animation.clone(),
        auto_emojis: task.auto_emojis,
        watermark_position: task.watermark_position.clone(),
        watermark_opacity: task.watermark_opacity,
        watermark_path: task.watermark_path.clone(),
        novaedit_payload: task
            .novaedit_payload
            .as_ref()
            .and_then(|s| serde_json::from_str(s).ok()),
        edit_plan: task
            .edit_plan
            .as_ref()
            .and_then(|s| serde_json::from_str(s).ok()),
        review_score: task
            .review_score
            .as_ref()
            .and_then(|s| serde_json::from_str(s).ok()),
        repurpose_payload: task
            .repurpose_payload
            .as_ref()
            .and_then(|s| serde_json::from_str(s).ok()),
        repurpose_result: task
            .repurpose_result
            .as_ref()
            .and_then(|s| serde_json::from_str(s).ok()),
    };

    let output_dir = PathBuf::from(&cfg.output_dir).join(task_id.to_string());
    tokio::fs::create_dir_all(&output_dir).await?;

    if cfg.source_type == "agentic" {
        // NovaEdit fully manages its own status transitions (awaiting_approval / completed)
        return pipeline::nova_edit::process_nova_edit_task(&db, &cfg, &output_dir, &task_id_str)
            .await;
    }

    if cfg.source_type == "repurpose" {
        return pipeline::repurpose::process_repurpose_task(&db, &cfg, &output_dir, &task_id_str)
            .await;
    }

    if cfg.source_type == "studio" {
        process_studio_task(&db, &cfg, &output_dir, &task_id_str).await?;
        publish_studio_video_if_requested(&db, &cfg, &output_dir, &task_id_str).await;
    } else {
        process_standard_task(&db, &cfg, &output_dir, &task_id_str).await?;
    }

    sqlx::query(
        "UPDATE tasks SET status = 'completed', progress = 100, progress_message = 'All clips ready!', completed_at = datetime('now'), updated_at = datetime('now') WHERE id = ?"
    )
    .bind(&task_id_str)
    .execute(&db)
    .await?;

    info!("Task {} completed", task_id);
    Ok(())
}

/// After a studio task finishes, publish the final video to YouTube via
/// Upload-Post when the AI Shorts payload requests it (shorts_payload.publish).
async fn publish_studio_video_if_requested(
    db: &DbPool,
    cfg: &PipelineConfig,
    output_dir: &Path,
    task_id_str: &str,
) {
    let Some(payload) = cfg.studio_payload.as_ref() else {
        return;
    };
    if payload.get("mode").and_then(|v| v.as_str()) != Some("ai-shorts") {
        return;
    }
    let shorts = payload
        .get("shorts_payload")
        .cloned()
        .unwrap_or_else(|| serde_json::json!({}));
    if shorts
        .get("publish")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
        != true
    {
        return;
    }
    let Some(api_key) = payload
        .pointer("/api_keys/uploadpost_key")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
    else {
        warn!("[Publish] AI Shorts auto-publish requested but no Upload-Post API key was provided");
        return;
    };

    let video_path = output_dir.join("final_video.mp4");
    if !video_path.exists() {
        warn!(
            "[Publish] Final video missing at {} — skipping auto-publish",
            video_path.display()
        );
        return;
    }

    let script = payload.get("script").and_then(|v| v.as_str()).unwrap_or("");
    let product_desc = shorts
        .get("product_description")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let title = product_desc.split('\n').next().unwrap_or(script).trim();
    let title = if title.is_empty() {
        "AI Short".to_string()
    } else {
        title.chars().take(70).collect()
    };
    let description = format!("{}\n\n#shorts #ai #product", script.trim());

    let profile = shorts
        .get("uploadpost_profile")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_string());

    let username = match profile {
        Some(p) => p,
        None => match pipeline::uploadpost::resolve_profile(api_key).await {
            Ok(u) => u,
            Err(e) => {
                warn!("[Publish] Failed to resolve Upload-Post profile: {}", e);
                return;
            }
        },
    };

    emit_progress(
        db,
        task_id_str,
        96,
        "Publishing to YouTube (Upload-Post)...",
        "processing",
    )
    .await;
    info!(
        "[Publish] Uploading {} to YouTube via Upload-Post as '{}'",
        video_path.display(),
        username
    );
    match pipeline::uploadpost::publish_video(
        api_key,
        &username,
        &video_path,
        &title,
        &description,
        &["youtube".to_string()],
    )
    .await
    {
        Ok(body) => {
            emit_progress(db, task_id_str, 99, "Published to YouTube!", "processing").await;
            info!("[Publish] YouTube publish submitted successfully: {}", body);
        }
        Err(e) => {
            warn!("[Publish] Upload-Post publish failed: {}", e);
        }
    }
}

pub async fn load_link_access_options(
    db: &DbPool,
    temp_dir: &str,
) -> pipeline::ingest::LinkAccessOptions {
    let row: Option<(
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        i32,
        i64,
    )> = sqlx::query_as(
        "SELECT cookies_encrypted, cookies_from_browser, pot_provider_url, ytdlp_proxy, cobalt_api_url, source_height, max_duration_seconds FROM link_access_settings WHERE id = 1",
    )
    .fetch_optional(db)
    .await
    .ok()
    .flatten();

    if let Some((cookies_enc, browser, pot, proxy, cobalt, height, max_dur)) = row {
        let cookies_text = cookies_enc.as_deref().and_then(novaclip_db::decrypt_secret);
        pipeline::ingest::LinkAccessOptions {
            cookies_text,
            cookies_from_browser: browser,
            pot_provider_url: pot,
            proxy_url: proxy,
            cobalt_api_url: cobalt,
            source_height: height,
            max_duration_seconds: max_dur,
            temp_dir: temp_dir.to_string(),
            allow_playlist: false,
            skip_probe_in_download: false,
        }
    } else {
        pipeline::ingest::LinkAccessOptions {
            temp_dir: temp_dir.to_string(),
            source_height: 1080,
            max_duration_seconds: pipeline::ingest::DEFAULT_MAX_DURATION_SECS,
            ..Default::default()
        }
    }
}

struct StageSpan {
    stage: &'static str,
    started_at: std::time::Instant,
    start_ms: u64,
}

struct StageRecorder {
    pipeline_start: std::time::Instant,
    spans: Vec<serde_json::Value>,
    stage_totals_ms: std::collections::BTreeMap<String, u64>,
}

impl StageRecorder {
    fn new() -> Self {
        Self {
            pipeline_start: std::time::Instant::now(),
            spans: Vec::new(),
            stage_totals_ms: std::collections::BTreeMap::new(),
        }
    }

    fn begin(&self, stage: &'static str) -> StageSpan {
        StageSpan {
            stage,
            started_at: std::time::Instant::now(),
            start_ms: self.pipeline_start.elapsed().as_millis() as u64,
        }
    }

    fn end(&mut self, span: StageSpan, bytes: u64, frames: u64, detail: &str) {
        let end_ms = self.pipeline_start.elapsed().as_millis() as u64;
        let duration_ms = span.started_at.elapsed().as_millis() as u64;
        *self
            .stage_totals_ms
            .entry(span.stage.to_string())
            .or_insert(0) += duration_ms;
        self.spans.push(serde_json::json!({
            "stage": span.stage,
            "start_ms": span.start_ms,
            "end_ms": end_ms,
            "duration_ms": duration_ms,
            "bytes": bytes,
            "frames": frames,
            "detail": detail,
        }));
    }

    async fn flush(&self, db: &DbPool, task_id_str: &str, extra: serde_json::Value) {
        let payload = serde_json::json!({
            "total_ms": self.pipeline_start.elapsed().as_millis() as u64,
            "stage_totals_ms": self.stage_totals_ms,
            "spans": self.spans,
            "meta": extra,
        });
        sqlx::query(
            "UPDATE tasks SET stage_timings = ?, updated_at = datetime('now') WHERE id = ?",
        )
        .bind(payload.to_string())
        .bind(task_id_str)
        .execute(db)
        .await
        .ok();
    }
}

/// Standard pipeline: download video, transcribe, analyze, extract clips
async fn process_standard_task(
    db: &DbPool,
    cfg: &PipelineConfig,
    output_dir: &Path,
    task_id_str: &str,
) -> anyhow::Result<()> {
    use pipeline::{
        analyze::{analyze_transcript_mapreduce, resolve_auto_clip_count},
        captions::fetch_and_validate_platform_captions,
        dedup::timestamp_to_seconds,
        download::{
            acquire_clip_sources, download_audio_only_cached, extract_audio, get_video_duration,
            probe_url_fast, resolve_upload_path, SectionSource,
        },
        perf::{format_eta_text, get_scheduler, merge_section_ranges, LiveEtaTracker},
        shorts_render::{render_single_pass_clip, FastPassConfig, ShortsRenderOptions},
        story::{
            build_sentences, build_video_digest, generate_story_candidates,
            refine_clips_batch_on_audio, select_story_blueprints, transcript_sha256,
            BatchRefineRequest, ShortBlueprint,
        },
        transcribe::{
            build_transcript_for_prompt, classify_stt_error, transcribe_audio_chunked,
            DeepgramWord, TimestampedTranscript,
        },
    };
    use std::sync::Arc;
    use tokio::sync::Mutex;

    let task_id = cfg.task_id;
    let scheduler = get_scheduler().await;
    let mut rec = StageRecorder::new();

    emit_progress(
        db,
        task_id_str,
        5,
        "Probing link & captions in parallel...",
        "processing",
    )
    .await;
    let mut link_opts = load_link_access_options(db, &cfg.temp_dir).await;
    let stt_order = std::env::var("FRAMELY_STT_ORDER").unwrap_or_else(|_| "captions_first".into());

    let mut local_source_path: Option<PathBuf> = None;
    let mut probed_duration: f64 = 0.0;
    let mut transcript_opt: Option<TimestampedTranscript> = None;
    let mut cleanup_audio: Option<PathBuf> = None;

    // STAGE 1: Parallel metadata probe + captions check (NO upfront 1080p download, NO 360p full proxy)
    let sp_acq1 = rec.begin("probe_and_captions");
    if cfg.source_type == "upload"
        || cfg.source_type == "local_file"
        || cfg.url.starts_with("asset://")
        || Path::new(&cfg.url).exists()
    {
        let p = if let Some(aid) = cfg.url.strip_prefix("asset://") {
            let stored_opt: Option<String> = sqlx::query_scalar(
                "SELECT stored_path FROM media_assets WHERE id = ? OR sha256 = ? LIMIT 1",
            )
            .bind(aid)
            .bind(aid)
            .fetch_optional(db)
            .await
            .ok()
            .flatten();
            match stored_opt {
                Some(sp) => PathBuf::from(sp),
                None => anyhow::bail!("Media asset '{}' not found", aid),
            }
        } else if cfg.source_type == "upload" {
            resolve_upload_path(&cfg.url, &cfg.temp_dir)
        } else {
            PathBuf::from(&cfg.url)
        };
        if !p.exists() {
            anyhow::bail!("Uploaded file not found: {}", p.display());
        }
        probed_duration = get_video_duration(&p).await.unwrap_or(0.0);
        local_source_path = Some(p);
    } else if stt_order != "local_first" {
        let (probe_res, cap_res) = tokio::join!(
            probe_url_fast(&cfg.url, &link_opts),
            fetch_and_validate_platform_captions(
                &cfg.url,
                0.0,
                &cfg.translate_language,
                &link_opts
            )
        );
        if let Some(pr) = probe_res {
            probed_duration = pr.duration_seconds.unwrap_or(0.0);
            if !pr.title.trim().is_empty() {
                sqlx::query("UPDATE tasks SET source_title = COALESCE(NULLIF(source_title, source_url), ?) WHERE id = ?")
                    .bind(&pr.title)
                    .bind(task_id_str)
                    .execute(db)
                    .await
                    .ok();
            }
        }
        if let Ok((cap_tr, cap_src)) = cap_res {
            info!(
                "DAG fast path: validated {} ({} words) — skipped full pre-download & audio STT",
                cap_src,
                cap_tr.words.len()
            );
            if probed_duration <= 0.0 {
                probed_duration = cap_tr.duration;
            }
            transcript_opt = Some(cap_tr);
        }
    } else {
        if let Some(pr) = probe_url_fast(&cfg.url, &link_opts).await {
            probed_duration = pr.duration_seconds.unwrap_or(0.0);
        }
    }
    rec.end(
        sp_acq1,
        0,
        0,
        if transcript_opt.is_some() {
            "captions_hit"
        } else {
            "captions_miss"
        },
    );

    if check_cancelled(db, task_id_str).await {
        return Ok(());
    }
    if probed_duration > 0.0 {
        link_opts.skip_probe_in_download = true;
    }

    // STAGE 1B: Audio-only fallback when captions missed; overlap full1080 prefetch when duration < 1800s
    let mut prefetched_full_task: Option<tokio::task::JoinHandle<anyhow::Result<PathBuf>>> = None;
    let transcript = if let Some(tr) = transcript_opt {
        let sp_stt = rec.begin("transcribe");
        rec.end(sp_stt, 0, tr.words.len() as u64, "skipped_captions_hit");
        tr
    } else {
        if local_source_path.is_none() && probed_duration > 0.0 && probed_duration < 1800.0 {
            let pf_url = cfg.url.clone();
            let pf_opts = link_opts.clone();
            prefetched_full_task = Some(tokio::spawn(async move {
                pipeline::download::download_full_cached(&pf_url, &pf_opts).await
            }));
        }
        let sp_aud_dl = rec.begin("audio_download");
        let wav_path = if let Some(ref p) = local_source_path {
            extract_audio(p, &cfg.temp_dir).await.map_err(|e| {
                let f = classify_stt_error(&e.to_string());
                anyhow::anyhow!(
                    "{}::{}",
                    serde_json::to_string(&f).unwrap_or_default(),
                    f.message
                )
            })?
        } else {
            emit_progress(
                db,
                task_id_str,
                15,
                "Downloading audio track...",
                "processing",
            )
            .await;
            let raw_audio = download_audio_only_cached(&cfg.url, &link_opts).await?;
            if probed_duration <= 0.0 {
                probed_duration = get_video_duration(&raw_audio).await.unwrap_or(0.0);
            }
            let wav = extract_audio(&raw_audio, &cfg.temp_dir)
                .await
                .map_err(|e| {
                    let f = classify_stt_error(&e.to_string());
                    anyhow::anyhow!(
                        "{}::{}",
                        serde_json::to_string(&f).unwrap_or_default(),
                        f.message
                    )
                })?;
            cleanup_audio = Some(wav.clone());
            wav
        };
        let aud_bytes = tokio::fs::metadata(&wav_path)
            .await
            .map(|m| m.len())
            .unwrap_or(0);
        rec.end(sp_aud_dl, aud_bytes, 0, "audio_only_16k");

        let sp_stt = rec.begin("transcribe");
        emit_progress(db, task_id_str, 25, "Transcribing speech...", "processing").await;
        let tr = transcribe_audio_chunked(
            &wav_path,
            probed_duration,
            &cfg.temp_dir,
            &cfg.stt_provider,
            &cfg.deepgram_api_key,
            Path::new(&cfg.vosk_model_path),
            Path::new(&cfg.whisper_model_path),
            Path::new(&cfg.pyannote_segmentation_model_path),
            Path::new(&cfg.pyannote_embedding_model_path),
        )
        .await
        .map_err(|e| {
            let f = classify_stt_error(&e.to_string());
            anyhow::anyhow!(
                "{}::{}",
                serde_json::to_string(&f).unwrap_or_default(),
                f.message
            )
        })?;
        rec.end(sp_stt, aud_bytes, tr.words.len() as u64, "chunked_stt");
        tr
    };

    let duration = probed_duration.max(transcript.duration).max(1.0);
    let transcript_text = build_transcript_for_prompt(&transcript);
    sqlx::query("UPDATE tasks SET transcript_cache = ?, updated_at = datetime('now') WHERE id = ?")
        .bind(&transcript_text)
        .bind(task_id_str)
        .execute(db)
        .await
        .ok();

    if check_cancelled(db, task_id_str).await {
        return Ok(());
    }
    if probed_duration > 0.0 {
        link_opts.skip_probe_in_download = true;
    }

    // Resolve Auto clip count (Step L2: ~1 clip / 3.5 min, min 3, max 30)
    let resolved_num_clips = if cfg.num_clips <= 0 {
        let auto_n = resolve_auto_clip_count(duration);
        sqlx::query("UPDATE tasks SET num_clips = ? WHERE id = ?")
            .bind(auto_n)
            .bind(task_id_str)
            .execute(db)
            .await
            .ok();
        auto_n
    } else {
        cfg.num_clips.clamp(1, 30)
    };

    let mut eta_tracker =
        LiveEtaTracker::new(duration, resolved_num_clips, "fast", &scheduler.profile);
    let snap0 = eta_tracker.update(35, resolved_num_clips as usize);
    sqlx::query("UPDATE tasks SET eta_low_seconds = ?, eta_high_seconds = ?, first_clip_eta_seconds = ? WHERE id = ?")
        .bind(snap0.low_seconds)
        .bind(snap0.high_seconds)
        .bind(snap0.first_clip_seconds)
        .bind(task_id_str)
        .execute(db)
        .await
        .ok();

    emit_progress(
        db,
        task_id_str,
        38,
        &format!(
            "Finding up to {} best moments ({})...",
            resolved_num_clips,
            format_eta_text(&snap0)
        ),
        "processing",
    )
    .await;

    // STAGE 2: N2 Real Sentences -> N3 Whole-Video Digest + Exclusions -> N4/N5 StoryBlueprints & Critic
    let sp_ana = rec.begin("analyze");
    let source_title_opt: Option<String> =
        sqlx::query_scalar("SELECT source_title FROM tasks WHERE id = ?")
            .bind(task_id_str)
            .fetch_optional(db)
            .await
            .ok()
            .flatten()
            .flatten();
    let t_hash = transcript_sha256(&transcript_text);
    let sentences = build_sentences(&transcript.words);
    let digest = build_video_digest(&sentences, duration, source_title_opt.as_deref());
    let sents_json = serde_json::to_string(&sentences).unwrap_or_else(|_| "[]".into());
    let digest_json = serde_json::to_string(&digest).unwrap_or_else(|_| "{}".into());
    sqlx::query(
        "INSERT INTO video_sentences (video_id, transcript_hash, sentences_json, digest_json) VALUES (?,?,?,?)
         ON CONFLICT(video_id, transcript_hash) DO UPDATE SET sentences_json=excluded.sentences_json, digest_json=excluded.digest_json",
    )
    .bind(task_id_str)
    .bind(&t_hash)
    .bind(&sents_json)
    .bind(&digest_json)
    .execute(db)
    .await
    .ok();

    let (selected_bps, raw_candidates_count) = if cfg.processing_mode == "just_edit" {
        let title_str = source_title_opt
            .clone()
            .filter(|t| {
                !t.trim().is_empty() && !t.starts_with("upload://") && !t.starts_with("asset://")
            })
            .unwrap_or_else(|| "Full Video Timeline".to_string());
        let first_id = sentences
            .first()
            .map(|s| s.id.clone())
            .unwrap_or_else(|| "S1".to_string());
        let last_id = sentences
            .last()
            .map(|s| s.id.clone())
            .unwrap_or_else(|| first_id.clone());
        let last_idx = sentences.len().saturating_sub(1);
        let dur_secs = duration.max(0.0).round() as u64;
        let bp = ShortBlueprint {
            id: uuid::Uuid::new_v4().to_string(),
            sentence_start_id: first_id.clone(),
            sentence_end_id: last_id.clone(),
            start_sentence_idx: 0,
            end_sentence_idx: last_idx,
            start_time: "00:00".to_string(),
            end_time: format!("{:02}:{:02}", dur_secs / 60, dur_secs % 60),
            src_start: 0.0,
            src_end: duration,
            duration,
            segments: vec![pipeline::story::BlueprintSegment {
                src_start: 0.0,
                src_end: duration,
                start_sentence_id: first_id,
                end_sentence_id: last_id,
                role: "body".to_string(),
                text: transcript_text.clone(),
            }],
            hook: pipeline::story::HookSpec {
                text: title_str.clone(),
                technique: "first_line".to_string(),
                start: 0.0,
                end: duration.min(3.0),
                alternatives: Vec::new(),
            },
            outro: pipeline::story::OutroSpec {
                outro_type: "natural".to_string(),
                text: String::new(),
            },
            title: title_str,
            why_it_works: "Direct timeline edit from your uploaded footage with auto-captions."
                .to_string(),
            scores: pipeline::story::BlueprintScores {
                hook: 80,
                self_contained: 100,
                arc_completeness: 90,
                emotion: 75,
                shareability: 80,
                clean_boundaries: 100,
                overall: 85,
            },
            fatal_flaws: Vec::new(),
            transcript_text: transcript_text.clone(),
            critic_passed: true,
            chapter_id: None,
        };
        rec.end(sp_ana, transcript_text.len() as u64, 1, "just_edit_bypass");
        let sp_dedup = rec.begin("dedup");
        rec.end(sp_dedup, 0, 1, "1->1");
        (vec![bp], 1usize)
    } else {
        let mut story_pool =
            generate_story_candidates(&sentences, &digest, resolved_num_clips as usize);

        // Optional LLM proposals (grounded via sentence/timestamp alignment if paid keys/Ollama exist)
        let has_llm_key =
            !cfg.gemini_api_key.trim().is_empty() || !cfg.openrouter_api_key.trim().is_empty();
        if has_llm_key && std::env::var("BRAIN").ok().as_deref() != Some("agent") {
            if let Ok(analysis) = analyze_transcript_mapreduce(
                &transcript_text,
                resolved_num_clips,
                &cfg.llm_provider,
                &cfg.gemini_api_key,
                &cfg.openrouter_api_key,
            )
            .await
            {
                for seg in analysis.most_relevant_segments {
                    let ts_s = timestamp_to_seconds(&seg.start_time);
                    let ts_e = timestamp_to_seconds(&seg.end_time);
                    if let (Some(si), Some(ei)) = (
                        sentences.iter().position(|s| s.end >= ts_s).or(Some(0)),
                        sentences.iter().rposition(|s| s.start <= ts_e),
                    ) {
                        if let Some(bp) = pipeline::story::assemble_blueprint(
                            &sentences,
                            &digest,
                            si,
                            ei.max(si),
                            &seg.reasoning,
                            seg.hook_title,
                        ) {
                            story_pool.push(bp);
                        }
                    }
                }
            }
        }

        let raw_candidates_count = story_pool.len();
        rec.end(
            sp_ana,
            transcript_text.len() as u64,
            raw_candidates_count as u64,
            "story_digest_blueprints",
        );

        let sp_dedup = rec.begin("dedup");
        let (mut selected_bps, mut quality_bar_note) = select_story_blueprints(
            story_pool.clone(),
            duration,
            resolved_num_clips as usize,
            false,
        );
        if selected_bps.is_empty() && !story_pool.is_empty() {
            let (relaxed, r_note) =
                select_story_blueprints(story_pool, duration, resolved_num_clips as usize, true);
            selected_bps = relaxed;
            quality_bar_note = r_note.or_else(|| {
                Some(
                    "Strict story critic had zero passes; showing best complete-sentence candidates."
                        .into(),
                )
            });
        }
        if let Some(ref note) = quality_bar_note {
            sqlx::query("UPDATE tasks SET quality_bar_note = ? WHERE id = ?")
                .bind(note)
                .bind(task_id_str)
                .execute(db)
                .await
                .ok();
        }
        rec.end(
            sp_dedup,
            0,
            selected_bps.len() as u64,
            &format!("{}->{}", raw_candidates_count, selected_bps.len()),
        );
        (selected_bps, raw_candidates_count)
    };
    info!(
        "Story DAG selected {} clean clips from {} blueprints (requested {})",
        selected_bps.len(),
        raw_candidates_count,
        resolved_num_clips
    );

    if selected_bps.is_empty() {
        anyhow::bail!("No clips met the story-complete quality bar for this transcript.");
    }
    if check_cancelled(db, task_id_str).await {
        return Ok(());
    }
    if probed_duration > 0.0 {
        link_opts.skip_probe_in_download = true;
    }

    // STAGE 3: Targeted Parallel Section Download (`--download-sections` +-2s or full cached if >60%)
    let clip_windows: Vec<(f64, f64)> = selected_bps
        .iter()
        .map(|bp| (bp.src_start, bp.src_end))
        .collect();
    let adaptive_gap = (duration / 100.0).clamp(12.0, 90.0);
    let (merged_ranges, covered_ratio) =
        merge_section_ranges(&clip_windows, duration, 7.5, adaptive_gap);

    let use_sections = !merged_ranges.is_empty()
        && covered_ratio <= 0.35
        && duration >= 1800.0
        && merged_ranges.len() <= 5
        && prefetched_full_task.is_none();
    emit_progress(
        db,
        task_id_str,
        48,
        &if use_sections {
            format!(
                "Fetching video sections ({:.0}% of duration)...",
                covered_ratio * 100.0
            )
        } else {
            "Downloading cached source video...".to_string()
        },
        "processing",
    )
    .await;

    let sp_sec = rec.begin("section_download");
    let sources: Vec<SectionSource> = if let Some(ref local_p) = local_source_path {
        vec![SectionSource {
            range_start: 0.0,
            range_end: duration,
            path: local_p.clone(),
            local_offset: 0.0,
        }]
    } else if let Some(pf_handle) = prefetched_full_task.take() {
        match pf_handle.await {
            Ok(Ok(full_p)) => vec![SectionSource {
                range_start: 0.0,
                range_end: duration.max(1.0),
                path: full_p,
                local_offset: 0.0,
            }],
            _ => {
                acquire_clip_sources(
                    &cfg.url,
                    &merged_ranges,
                    covered_ratio,
                    duration,
                    &link_opts,
                    scheduler.profile.download_concurrency,
                )
                .await?
            }
        }
    } else {
        acquire_clip_sources(
            &cfg.url,
            &merged_ranges,
            covered_ratio,
            duration,
            &link_opts,
            scheduler.profile.download_concurrency,
        )
        .await?
    };
    let sec_bytes: u64 = sources
        .iter()
        .filter_map(|s| std::fs::metadata(&s.path).ok().map(|m| m.len()))
        .sum();
    rec.end(
        sp_sec,
        sec_bytes,
        0,
        &format!("{}_sources_{:.0}pct", sources.len(), covered_ratio * 100.0),
    );

    let resolve_source = |s: f64, e: f64| -> SectionSource {
        sources
            .iter()
            .find(|src| s >= src.range_start - 0.5 && e <= src.range_end + 0.5)
            .cloned()
            .unwrap_or_else(|| sources[0].clone())
    };

    // STAGE 3B (N2): Refine chosen ranges (+-3s) in ONE batched faster-whisper process + silence snap
    emit_progress(
        db,
        task_id_str,
        50,
        "Refining speech & clean sentence cuts...",
        "processing",
    )
    .await;
    let temp_refine_dir = PathBuf::from(&cfg.temp_dir).join("audio_refine");
    let lang_hint = cfg.translate_language.clone();
    let fallback_words = transcript.words.clone();
    let mut staged: Vec<(usize, String, ShortBlueprint, SectionSource)> =
        Vec::with_capacity(selected_bps.len());
    let mut batch_reqs: Vec<BatchRefineRequest> = Vec::with_capacity(selected_bps.len());
    for (idx, bp) in selected_bps.into_iter().enumerate() {
        let cid = Uuid::new_v4().to_string();
        let src = resolve_source(bp.src_start, bp.src_end);
        batch_reqs.push(BatchRefineRequest {
            id: cid.clone(),
            media_path: src.path.clone(),
            pad_slice_start: src.local_offset,
            proposed_start: bp.src_start,
            proposed_end: bp.src_end,
        });
        staged.push((idx, cid, bp, src));
    }

    let mut refined_map =
        refine_clips_batch_on_audio(batch_reqs, &temp_refine_dir, &lang_hint).await;
    let mut draft_jobs: Vec<(
        usize,
        String,
        ShortBlueprint,
        SectionSource,
        Vec<DeepgramWord>,
    )> = Vec::with_capacity(staged.len());
    for (idx, cid, mut bp, src) in staged {
        let mut clip_words = fallback_words.clone();
        if let Some(ref_res) = refined_map.remove(&cid) {
            if ref_res.end > ref_res.start + 10.0 {
                bp.src_start = ref_res.start;
                bp.src_end = ref_res.end;
                bp.duration = (ref_res.end - ref_res.start).max(1.0);
            }
            if ref_res.used_whisper && !ref_res.words.is_empty() {
                clip_words = ref_res.words;
                let new_text = clip_words
                    .iter()
                    .filter(|w| w.end >= bp.src_start && w.start <= bp.src_end)
                    .map(|w| w.punctuated_word.as_deref().unwrap_or(&w.word))
                    .collect::<Vec<_>>()
                    .join(" ");
                if !new_text.trim().is_empty() {
                    bp.transcript_text = new_text;
                }
            }
        }
        draft_jobs.push((idx, cid, bp, src, clip_words));
    }

    // STAGE 4: Unified Draft-Priority Streaming Worker Pool (no idle barrier between Drafts and Finals)
    let total_clips = draft_jobs.len();
    let temp_render_dir = PathBuf::from(&cfg.temp_dir).join("dag_render");
    tokio::fs::create_dir_all(&temp_render_dir).await.ok();

    let task_meta: Option<(Option<String>, Option<String>)> =
        sqlx::query_as("SELECT template_id, intensity FROM tasks WHERE id = ?")
            .bind(task_id_str)
            .fetch_optional(db)
            .await
            .unwrap_or(None);
    let task_tpl_id = task_meta
        .as_ref()
        .and_then(|r| r.0.clone())
        .filter(|s| !s.is_empty());
    let task_intensity = task_meta
        .as_ref()
        .and_then(|r| r.1.clone())
        .unwrap_or_else(|| "balanced".into());

    let mut sp_draft_opt = Some(rec.begin("draft_render"));
    let mut sp_final_opt = None;
    let draft_done = Arc::new(Mutex::new(0usize));
    let final_done = Arc::new(Mutex::new(0usize));
    let eta_shared = Arc::new(Mutex::new(eta_tracker));

    type DraftJobItem = (
        usize,
        String,
        ShortBlueprint,
        SectionSource,
        Vec<DeepgramWord>,
    );
    enum Stage4Outcome {
        Draft(anyhow::Result<(DraftJobItem, PathBuf)>),
        Final(anyhow::Result<PathBuf>),
    }

    let make_draft_fut = |item: DraftJobItem| {
        let (idx, clip_id, bp, src, clip_words) = item.clone();
        let db = db.clone();
        let out_dir = output_dir.to_path_buf();
        let tmp_dir = temp_render_dir.clone();
        let task_str = task_id_str.to_string();
        let ratio = cfg.aspect_ratio.clone();
        let layout = cfg.reframe_layout.clone();
        let tpl = cfg.caption_template.clone();
        let font_fam = cfg.font_family.clone();
        let font_sz = cfg.font_size;
        let done_ctr = Arc::clone(&draft_done);
        let sem = Arc::clone(&scheduler.render_sem);
        let threads = scheduler.profile.ffmpeg_threads_per_job;
        let wm = cfg.watermark_path.as_ref().map(PathBuf::from);

        Box::pin(async move {
            let _permit = sem.acquire_owned().await.ok();
            let s = bp.src_start;
            let e = bp.src_end;
            let title = bp.title.clone();
            let opts = ShortsRenderOptions {
                clip_id: clip_id.clone(),
                task_id: task_str.clone(),
                start: s,
                end: e,
                title,
                score: bp.scores.overall,
                clip_order: idx + 1,
                ratio,
                layout: if layout == "auto" {
                    "full".into()
                } else {
                    layout
                },
                caption_style: tpl.clone(),
                font_family: font_fam,
                font_size: font_sz,
                hook_text: Some(bp.hook.text.clone()),
                trim_silences: false,
                denoise_audio: false,
                watermark_path: wm,
                segments: None,
            };
            let pass = FastPassConfig {
                draft: true,
                local_offset: src.local_offset,
                encoder: "libx264".into(),
                threads,
                run_qa: false,
                zoom_punch: false,
                fade_transitions: false,
                progress_bar: false,
                color_grade: "clean".into(),
                edit_plan: None,
            };
            let (draft_mp4, _) =
                render_single_pass_clip(&src.path, &out_dir, &tmp_dir, &clip_words, &opts, &pass)
                    .await?;
            let fname = draft_mp4
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            let dur = (e - s).max(1.0);
            let bp_json = serde_json::to_string(&bp).ok();
            let flaws_json = serde_json::to_string(&bp.fatal_flaws).unwrap_or_else(|_| "[]".into());
            sqlx::query(
                r#"INSERT INTO generated_clips
                    (id, task_id, clip_order, filename, file_path, start_time, end_time, duration,
                     transcript_text, relevance_score, virality_score, hook_score, engagement_score,
                     value_score, shareability_score, hook_type, hook_title, reasoning,
                     render_status, draft_file_path, template_id, qa_passed,
                     blueprint_json, why_it_works, hook_technique, outro_type, sentence_start_id, sentence_end_id, critic_passed, fatal_flaws_json)
                   VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)"#,
            )
            .bind(&clip_id)
            .bind(&task_str)
            .bind(idx as i32)
            .bind(&fname)
            .bind(draft_mp4.to_str().unwrap_or_default())
            .bind(&bp.start_time)
            .bind(&bp.end_time)
            .bind(dur)
            .bind(&bp.transcript_text)
            .bind((bp.scores.overall as f64) / 100.0)
            .bind(bp.scores.overall)
            .bind(bp.scores.hook / 4)
            .bind(bp.scores.emotion / 4)
            .bind(bp.scores.arc_completeness / 4)
            .bind(bp.scores.shareability / 4)
            .bind(&bp.hook.technique)
            .bind(&bp.hook.text)
            .bind(&bp.why_it_works)
            .bind("draft")
            .bind(draft_mp4.to_str().unwrap_or_default())
            .bind(&tpl)
            .bind(0i64)
            .bind(&bp_json)
            .bind(&bp.why_it_works)
            .bind(&bp.hook.technique)
            .bind(&bp.outro.outro_type)
            .bind(&bp.sentence_start_id)
            .bind(&bp.sentence_end_id)
            .bind(if bp.critic_passed { 1i64 } else { 0i64 })
            .bind(&flaws_json)
            .execute(&db)
            .await?;

            let mut guard = done_ctr.lock().await;
            *guard += 1;
            let done_n = *guard;
            let pct = 52 + ((done_n * 20) / total_clips.max(1)) as i32;
            emit_progress(
                &db,
                &task_str,
                pct,
                &format!("Preview draft {}/{} ready", done_n, total_clips),
                "processing",
            )
            .await;
            Ok::<(DraftJobItem, PathBuf), anyhow::Error>((item, draft_mp4))
        })
    };

    let make_final_fut = |item: DraftJobItem| {
        let (idx, clip_id, bp, src, clip_words) = item;
        let db = db.clone();
        let out_dir = output_dir.to_path_buf();
        let tmp_dir = temp_render_dir.clone();
        let task_str = task_id_str.to_string();
        let ratio = cfg.aspect_ratio.clone();
        let layout = cfg.reframe_layout.clone();
        let tpl = task_tpl_id
            .clone()
            .unwrap_or_else(|| cfg.caption_template.clone());
        let intensity = task_intensity.clone();
        let font_fam = cfg.font_family.clone();
        let font_sz = cfg.font_size;
        let done_ctr = Arc::clone(&final_done);
        let eta_mtx = Arc::clone(&eta_shared);
        let sem = Arc::clone(&scheduler.render_sem);
        let encoder = scheduler.profile.selected_encoder.clone();
        let threads = scheduler.profile.ffmpeg_threads_per_job;
        let wm = cfg.watermark_path.as_ref().map(PathBuf::from);

        Box::pin(async move {
            let _permit = sem.acquire_owned().await.ok();
            let c_t0 = std::time::Instant::now();
            let s = bp.src_start;
            let e = bp.src_end;
            let title = bp.title.clone();
            let tpl_def = pipeline::templates::resolve_template_with_intensity(&tpl, &intensity);
            let plan = pipeline::templates::EditPlan {
                template_id: tpl_def.id.clone(),
                intensity: intensity.clone(),
                hook_text: Some(bp.hook.text.clone()),
                lower_third_name: None,
                emphasis_words: Vec::new(),
                zoom_cues: Vec::new(),
                sfx_cues: Vec::new(),
                broll_queries: Vec::new(),
                music_mood: Some(tpl_def.music_mood.clone()),
                transition: if tpl_def.fade_transitions {
                    Some("fade".into())
                } else {
                    None
                },
                color_grade: Some(tpl_def.color_grade.clone()),
                profanity_mask: false,
                trim_silences: tpl_def.trim_silences,
                auto_emoji: false,
                progress_bar: Some(tpl_def.progress_bar),
            };
            let plan_json = serde_json::to_string(&plan).ok();
            let opts = ShortsRenderOptions {
                clip_id: clip_id.clone(),
                task_id: task_str.clone(),
                start: s,
                end: e,
                title,
                score: bp.scores.overall,
                clip_order: idx + 1,
                ratio,
                layout: if layout == "auto" {
                    tpl_def.default_layout.clone()
                } else {
                    layout
                },
                caption_style: tpl_def.id.clone(),
                font_family: font_fam,
                font_size: font_sz,
                hook_text: Some(bp.hook.text.clone()),
                trim_silences: tpl_def.trim_silences,
                denoise_audio: false,
                watermark_path: wm,
                segments: None,
            };
            let pass = FastPassConfig {
                draft: false,
                local_offset: src.local_offset,
                encoder,
                threads,
                run_qa: true,
                zoom_punch: tpl_def.zoom_punch,
                fade_transitions: tpl_def.fade_transitions,
                progress_bar: tpl_def.progress_bar,
                color_grade: tpl_def.color_grade.clone(),
                edit_plan: Some(plan),
            };
            let (final_mp4, qa_opt) =
                render_single_pass_clip(&src.path, &out_dir, &tmp_dir, &clip_words, &opts, &pass)
                    .await?;
            let qa_ok = qa_opt.as_ref().map(|q| q.passed).unwrap_or(true);
            let fname = final_mp4
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();

            sqlx::query(
                "UPDATE generated_clips SET file_path = ?, filename = ?, render_status = 'final', template_id = ?, edit_plan_json = ?, qa_passed = ?, updated_at = datetime('now') WHERE id = ?",
            )
            .bind(final_mp4.to_str().unwrap_or_default())
            .bind(&fname)
            .bind(&tpl_def.id)
            .bind(&plan_json)
            .bind(if qa_ok { 1i64 } else { 0i64 })
            .bind(&clip_id)
            .execute(&db)
            .await?;

            let mut guard = done_ctr.lock().await;
            *guard += 1;
            let done_n = *guard;
            let pct = 72 + ((done_n * 27) / total_clips.max(1)) as i32;
            let mut eta_g = eta_mtx.lock().await;
            eta_g.observe_clip_done(c_t0.elapsed().as_secs_f64());
            let snap = eta_g.update(pct, total_clips.saturating_sub(done_n));
            sqlx::query("UPDATE tasks SET eta_low_seconds = ?, eta_high_seconds = ? WHERE id = ?")
                .bind(snap.low_seconds)
                .bind(snap.high_seconds)
                .bind(&task_str)
                .execute(&db)
                .await
                .ok();

            emit_progress(
                &db,
                &task_str,
                pct,
                &format!(
                    "Final HD clip {}/{} ready ({})",
                    done_n,
                    total_clips,
                    format_eta_text(&snap)
                ),
                "processing",
            )
            .await;
            Ok::<PathBuf, anyhow::Error>(final_mp4)
        })
    };

    let render_conc = scheduler.profile.optimal_render_concurrency.clamp(1, 4);
    let mut draft_queue: std::collections::VecDeque<DraftJobItem> =
        draft_jobs.into_iter().collect();
    let mut final_queue: std::collections::VecDeque<DraftJobItem> =
        std::collections::VecDeque::with_capacity(total_clips);
    let mut active_futs: futures::stream::FuturesUnordered<
        std::pin::Pin<Box<dyn std::future::Future<Output = Stage4Outcome> + Send>>,
    > = futures::stream::FuturesUnordered::new();

    let mut drafts_in_flight = 0usize;
    for _ in 0..render_conc {
        if let Some(item) = draft_queue.pop_front() {
            let fut = make_draft_fut(item);
            active_futs.push(Box::pin(async move { Stage4Outcome::Draft(fut.await) }));
            drafts_in_flight += 1;
        }
    }

    let mut draft_bytes = 0u64;
    let mut draft_ok_count = 0usize;
    let mut final_bytes = 0u64;
    let mut final_ok_count = 0usize;

    while let Some(outcome) = futures::stream::StreamExt::next(&mut active_futs).await {
        match outcome {
            Stage4Outcome::Draft(Ok((item, dp))) => {
                drafts_in_flight = drafts_in_flight.saturating_sub(1);
                draft_bytes += std::fs::metadata(&dp).map(|m| m.len()).unwrap_or(0);
                draft_ok_count += 1;
                final_queue.push_back(item);
            }
            Stage4Outcome::Draft(Err(e)) => {
                drafts_in_flight = drafts_in_flight.saturating_sub(1);
                warn!("Draft render failed for clip: {}", e);
            }
            Stage4Outcome::Final(Ok(fp)) => {
                final_bytes += std::fs::metadata(&fp).map(|m| m.len()).unwrap_or(0);
                final_ok_count += 1;
            }
            Stage4Outcome::Final(Err(e)) => {
                warn!("Final HD render failed for clip: {}", e);
            }
        }

        if sp_draft_opt.is_some() && draft_queue.is_empty() && drafts_in_flight == 0 {
            if let Some(sp_draft) = sp_draft_opt.take() {
                rec.end(
                    sp_draft,
                    draft_bytes,
                    (total_clips * 900) as u64,
                    &format!("{}_drafts", draft_ok_count),
                );
            }
            if check_cancelled(db, task_id_str).await {
                return Ok(());
            }
        }

        while active_futs.len() < render_conc {
            if let Some(item) = draft_queue.pop_front() {
                let fut = make_draft_fut(item);
                active_futs.push(Box::pin(async move { Stage4Outcome::Draft(fut.await) }));
                drafts_in_flight += 1;
            } else if let Some(item) = final_queue.pop_front() {
                if sp_final_opt.is_none() {
                    sp_final_opt = Some(rec.begin("final_render"));
                }
                let fut = make_final_fut(item);
                active_futs.push(Box::pin(async move { Stage4Outcome::Final(fut.await) }));
            } else {
                break;
            }
        }
    }

    if let Some(sp_draft) = sp_draft_opt.take() {
        rec.end(
            sp_draft,
            draft_bytes,
            (total_clips * 900) as u64,
            &format!("{}_drafts", draft_ok_count),
        );
    }
    if let Some(sp_final) = sp_final_opt {
        rec.end(
            sp_final,
            final_bytes,
            (final_ok_count * 900) as u64,
            &format!(
                "{}_finals_{}",
                final_ok_count, scheduler.profile.selected_encoder
            ),
        );
    }

    let total_wall_s = rec.pipeline_start.elapsed().as_secs_f64().max(0.1);
    let init_mid_s = eta_shared.lock().await.initial_est.initial_mid_seconds as f64;
    let eta_err_pct = ((init_mid_s - total_wall_s).abs() / total_wall_s * 100.0).round();

    sqlx::query("UPDATE tasks SET eta_low_seconds = 0, eta_high_seconds = 0 WHERE id = ?")
        .bind(task_id_str)
        .execute(db)
        .await
        .ok();

    rec.flush(
        db,
        task_id_str,
        serde_json::json!({
            "requested_clips": resolved_num_clips,
            "raw_candidates": raw_candidates_count,
            "deduped_clips": total_clips,
            "rendered_clips": final_ok_count,
            "duration_s": duration,
            "encoder": scheduler.profile.selected_encoder,
            "render_concurrency": scheduler.profile.optimal_render_concurrency,
            "initial_est_mid_s": init_mid_s,
            "actual_wall_s": total_wall_s,
            "eta_error_pct": eta_err_pct,
        }),
    )
    .await;

    if let Some(a) = cleanup_audio {
        tokio::fs::remove_file(&a).await.ok();
    }
    info!(
        "DAG task {} completed in {:.1}s ({} clips, encoder={}, eta_err={}%)",
        task_id, total_wall_s, final_ok_count, scheduler.profile.selected_encoder, eta_err_pct
    );
    Ok(())
}

/// Studio faceless AI pipeline: decompose script, scrape media, full voiceover, global captions
async fn process_studio_task(
    db: &DbPool,
    cfg: &PipelineConfig,
    output_dir: &Path,
    task_id_str: &str,
) -> anyhow::Result<()> {
    use pipeline::{
        caption::get_caption_style, crop::output_dimensions, scraper::StudioScraper,
        studio_llm::StudioLlmProcessor, tts::TtsEngine,
    };

    let payload = cfg
        .studio_payload
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("No studio_payload found for studio task"))?;

    let script = payload["script"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("Missing script in studio_payload"))?;
    let mode = payload["mode"].as_str().unwrap_or("stock");
    let llm_provider = payload["llm_provider"]
        .as_str()
        .unwrap_or("gemini-3.1-flash-lite");
    let mut tts_provider = payload["tts_provider"].as_str().unwrap_or("edge-tts");
    if mode == "ai" && !matches!(tts_provider, "elevenlabs" | "deepgram-aura") {
        warn!("AI B-Roll mode requires Deepgram or ElevenLabs TTS (word timestamps); using Deepgram Aura instead of '{}'", tts_provider);
        tts_provider = "deepgram-aura";
    }
    let voice = payload["voice"]
        .as_str()
        .unwrap_or("en-US-ChristopherNeural");
    let target_duration = payload["duration"].as_i64().unwrap_or(60) as i32;
    let scraper_source = payload["source"].as_str().unwrap_or("all");
    let media_type = payload["media_type"].as_str().unwrap_or("video");
    let vibe = payload["vibe"].as_str().unwrap_or("aesthetic");
    let subtitle_style = payload["subtitle_style"]
        .as_str()
        .unwrap_or("high_retention");
    let bg_music = payload["bg_music"].as_str().unwrap_or("none");

    let gemini_key = payload["api_keys"]["gemini_key"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| Some(&cfg.gemini_api_key))
        .unwrap_or("");
    let deepgram_key = payload["api_keys"]["deepgram_key"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| Some(&cfg.deepgram_api_key))
        .unwrap_or("");
    let openrouter_key = payload["api_keys"]["openrouter_key"].as_str().unwrap_or("");
    let elevenlabs_key = payload["api_keys"]["elevenlabs_key"].as_str().unwrap_or("");
    let pexels_key = payload["api_keys"]["pexels_key"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| cfg.pexels_api_key.as_deref())
        .unwrap_or("");
    let pixabay_key = payload["api_keys"]["pixabay_key"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| cfg.pixabay_api_key.as_deref())
        .unwrap_or("");
    let wavespeed_key = payload["api_keys"]["wavespeed_key"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .or_else(|| {
            std::env::var("WAVESPEED_API_KEY")
                .ok()
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_default();

    if (mode == "ai" || mode == "ai-shorts") && wavespeed_key.is_empty() {
        anyhow::bail!(
            "{} mode requires a WaveSpeed API key. Add it in Settings.",
            if mode == "ai" {
                "AI B-Roll"
            } else {
                "AI Shorts"
            }
        );
    }

    let (out_width, out_height) = output_dimensions(&cfg.aspect_ratio);

    let caption_template = match subtitle_style {
        "yellow_box" => "vibrant",
        "bold_outline" => "bold",
        "minimal" => "minimal",
        _ => "default",
    };
    let mut caption_style = get_caption_style(
        caption_template,
        &cfg.font_family,
        cfg.font_size,
        &cfg.font_color,
    );
    {
        let h = cfg.highlight_color.trim_start_matches('#');
        if h.len() == 6 {
            caption_style.highlight_color = format!("&H00{}{}{}&", &h[4..6], &h[2..4], &h[0..2]);
        }
    }
    caption_style.word_pop = cfg.caption_animation == "word_pop";

    // Step 1: Decompose script into sentence + keyword items
    emit_progress(
        db,
        task_id_str,
        10,
        "Decomposing script with AI...",
        "processing",
    )
    .await;
    let processor = StudioLlmProcessor::new(
        gemini_key.to_string(),
        llm_provider.to_string(),
        openrouter_key.to_string(),
    );
    let items = processor
        .decompose_script(script, target_duration)
        .await
        .map_err(|e| anyhow::anyhow!("Script decomposition failed: {}", e))?;

    if items.is_empty() {
        anyhow::bail!("Script decomposition returned zero items");
    }

    let total_items = items.len();
    info!("Decomposed script into {} items", total_items);

    let tts = TtsEngine::new(
        PathBuf::from(&cfg.temp_dir),
        elevenlabs_key.to_string(),
        deepgram_key.to_string(),
    );
    let scraper = StudioScraper::new(
        PathBuf::from(&cfg.temp_dir).join("studio_media"),
        pexels_key.to_string(),
        pixabay_key.to_string(),
    );

    // Step 2: Generate full-script voiceover + word timestamps
    emit_progress(
        db,
        task_id_str,
        15,
        "Generating full voiceover...",
        "processing",
    )
    .await;
    let full_script_text: Vec<&str> = items.iter().map(|i| i.sentence.as_str()).collect();
    let full_script_joined = full_script_text.join(" ");

    let (full_audio_path, word_timestamps) = tts
        .synthesize_full(&full_script_joined, tts_provider, voice)
        .await
        .map_err(|e| anyhow::anyhow!("Full script TTS failed: {}", e))?;

    let mut temp_files: Vec<PathBuf> = vec![full_audio_path.clone()];
    let total_audio_dur = word_timestamps.last().map(|w| w.end).unwrap_or(10.0);
    info!(
        "Full voiceover generated: {} words, {:.1}s",
        word_timestamps.len(),
        total_audio_dur
    );

    // Map each sentence item to a range of word indices in the timestamp list
    let mut sentence_word_ranges: Vec<WordRange> = Vec::new();
    let mut char_offset = 0;
    let mut word_idx = 0;
    for item in &items {
        let sentence_lower = item.sentence.to_lowercase();
        let start_idx = word_idx;
        let mut matched_word_count = 0;
        let sentence_words: Vec<&str> = sentence_lower.split_whitespace().collect();
        while word_idx < word_timestamps.len() && matched_word_count < sentence_words.len() {
            let tw = word_timestamps[word_idx]
                .word
                .to_lowercase()
                .trim_matches(|c: char| !c.is_alphanumeric())
                .to_string();
            let sw =
                sentence_words[matched_word_count].trim_matches(|c: char| !c.is_alphanumeric());
            if tw == sw || tw.is_empty() {
                matched_word_count += 1;
            } else if matched_word_count > 0 {
                let mut check_ahead = false;
                for look in 1..=3 {
                    if word_idx + look < word_timestamps.len() {
                        let nw = word_timestamps[word_idx + look]
                            .word
                            .to_lowercase()
                            .trim_matches(|c: char| !c.is_alphanumeric())
                            .to_string();
                        if nw == *sw {
                            check_ahead = true;
                            break;
                        }
                    }
                }
                if !check_ahead {
                    matched_word_count = 0;
                }
            }
            char_offset += word_timestamps[word_idx].word.len() + 1;
            word_idx += 1;
        }
        let end_idx = word_idx.min(word_timestamps.len());
        let st = if start_idx < word_timestamps.len() {
            word_timestamps[start_idx].start
        } else {
            total_audio_dur
        };
        let et = if end_idx > 0 && end_idx <= word_timestamps.len() {
            word_timestamps[end_idx - 1].end
        } else {
            total_audio_dur
        };

        if start_idx == end_idx {
            let frac = char_offset as f64 / full_script_joined.len() as f64;
            let est_start = frac * total_audio_dur;
            let est_end = (char_offset + item.sentence.len()) as f64
                / full_script_joined.len() as f64
                * total_audio_dur;
            sentence_word_ranges.push(WordRange {
                start_idx,
                end_idx,
                start_time: est_start,
                end_time: est_end,
            });
        } else {
            sentence_word_ranges.push(WordRange {
                start_idx,
                end_idx,
                start_time: st,
                end_time: et,
            });
        }
    }

    // Step 3: Fetch ALL media clips first (one per item), store paths.
    // Stock mode scrapes Pexels/Pixabay; AI mode generates Seedance clips.
    emit_progress(db, task_id_str, 20, "Fetching media clips...", "processing").await;
    let mut media_paths: Vec<PathBuf> = Vec::new();

    if mode == "ai" {
        // AI B-Roll: detailed visual prompts -> WaveSpeed Seedance clips (Pexels fallback)
        let sentences: Vec<String> = items.iter().map(|i| i.sentence.clone()).collect();
        let keywords: Vec<String> = items.iter().map(|i| i.keyword.clone()).collect();
        emit_progress(
            db,
            task_id_str,
            20,
            "Writing AI B-roll prompts...",
            "processing",
        )
        .await;
        let prompts = processor
            .generate_ai_clip_prompts(
                &full_script_joined,
                &sentences,
                &keywords.first().cloned().unwrap_or_default(),
            )
            .await;
        let clip_sec = std::env::var("WAVESPEED_VIDEO_DURATION")
            .ok()
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(5);
        let ai_media_dir = output_dir.join("ai_media");
        emit_progress(
            db,
            task_id_str,
            22,
            "Generating AI B-roll clips (Seedance)...",
            "processing",
        )
        .await;
        let ai_paths = pipeline::wavespeed::generate_ai_media_paths(
            wavespeed_key.clone(),
            prompts.clone(),
            cfg.aspect_ratio.clone(),
            clip_sec,
            ai_media_dir,
            pexels_key.to_string(),
            keywords.clone(),
        )
        .await;
        for (i, p) in ai_paths.iter().enumerate() {
            if let Some(p) = p {
                temp_files.push(p.clone());
                media_paths.push(p.clone());
            } else {
                warn!(
                    "AI clip {} could not be generated — using placeholder",
                    i + 1
                );
                let placeholder = output_dir.join(format!("placeholder_{:02}.mp4", i + 1));
                let blank_dur = if i < sentence_word_ranges.len() {
                    (sentence_word_ranges[i].end_time - sentence_word_ranges[i].start_time).max(2.0)
                } else {
                    (total_audio_dur / total_items as f64).max(2.0)
                };
                let dur_str = format!("{:.3}", blank_dur);
                let vf = format!("color=c=black:s={}x{}:d={}", out_width, out_height, dur_str);
                let status = Command::new("ffmpeg")
                    .args(["-y", "-f", "lavfi", "-i", &vf])
                    .args([
                        "-c:v", "libx264", "-preset", "fast", "-crf", "23", "-pix_fmt", "yuv420p",
                    ])
                    .arg(placeholder.to_str().unwrap())
                    .status()
                    .await;
                match status {
                    Ok(s) if s.success() => {
                        temp_files.push(placeholder.clone());
                        media_paths.push(placeholder);
                    }
                    _ => {
                        warn!(
                            "Placeholder creation failed for scene {} — skipping entirely",
                            i + 1
                        );
                        continue;
                    }
                }
            }
        }
        if media_paths.is_empty() {
            anyhow::bail!(
                "All AI clip generation attempts failed — check your WaveSpeed key and model quota"
            );
        }
        let actual_total = media_paths.len().min(items.len());
        // BGM: Lyria (AI-generated) when requested
        let full_bgm = if bg_music != "none" {
            match pipeline::wavespeed::generate_background_music(
                &wavespeed_key,
                &full_script_joined,
                &output_dir,
            )
            .await
            {
                Ok(p) => {
                    temp_files.push(p.clone());
                    Some(p)
                }
                Err(e) => {
                    warn!(
                        "Lyria BGM generation failed: {} — continuing without BGM",
                        e
                    );
                    None
                }
            }
        } else {
            None
        };
        let mixed_full_audio = if let Some(ref bgm_path) = full_bgm {
            let mixed = output_dir.join("mixed_full_audio.mp3");
            match mix_audio(&full_audio_path, bgm_path, &mixed).await {
                Ok(()) => {
                    temp_files.push(mixed.clone());
                    mixed
                }
                Err(e) => {
                    warn!("Audio mixing failed: {} — using raw TTS", e);
                    full_audio_path.clone()
                }
            }
        } else {
            full_audio_path.clone()
        };
        // Re-run the common assembly/render path with the AI media
        return finish_studio_render(
            db,
            cfg,
            output_dir,
            task_id_str,
            items.as_slice(),
            &word_timestamps,
            &sentence_word_ranges,
            &media_paths,
            actual_total,
            &mixed_full_audio,
            &caption_style,
            out_width,
            out_height,
            total_audio_dur,
            vibe,
        )
        .await
        .map(|_| ());
    } else if mode == "ai-shorts" {
        // AI Shorts: Flux 2 Pro actor portrait → lip-synced talking head →
        // Seedance B-roll → composite. The talking head anchors the hook scene
        // (scene 0), B-roll covers the remaining sentences.
        let shorts = payload
            .get("shorts_payload")
            .cloned()
            .unwrap_or_else(|| serde_json::json!({}));
        let cost_mode = shorts["cost_mode"].as_str().unwrap_or("low");
        let actor_description = shorts["actor_description"].as_str().unwrap_or("");
        let product_description = shorts["product_description"].as_str().unwrap_or("");
        let actor_audio_url = shorts["actor_audio_url"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.to_string())
            .or_else(|| {
                std::env::var("WAVESPEED_AUDIO_URL")
                    .ok()
                    .filter(|s| !s.trim().is_empty())
            });
        let audio_url = actor_audio_url.as_deref();

        let portrait_prompt = if !actor_description.trim().is_empty() {
            format!(
                "{}. Front-facing waist-up portrait, eyes on camera, mouth relaxed and visible, photorealistic, professional studio lighting, clean blurred background, 9:16 vertical.",
                actor_description.trim()
            )
        } else if !product_description.trim().is_empty() {
            format!(
                "Professional UGC creator portrait, front-facing waist-up, eyes on camera, mouth relaxed and visible, promoting: {}. Photorealistic, studio lighting, clean blurred background, 9:16 vertical.",
                product_description.trim()
            )
        } else {
            "Professional UGC creator portrait, front-facing waist-up, eyes on camera, mouth relaxed and visible, friendly confident expression, photorealistic, studio lighting, clean blurred background, 9:16 vertical.".to_string()
        };

        let hook_text = items
            .first()
            .map(|i| i.sentence.clone())
            .unwrap_or_else(|| full_script_joined.clone());
        let hook_dur = sentence_word_ranges
            .first()
            .map(|r| (r.end_time - r.start_time).clamp(5.0, 15.0))
            .unwrap_or(8.0) as i32;

        // Premium InfiniteTalk lip-sync needs a hosted audio URL. If the caller
        // didn't provide one, synthesize the hook audio locally with the same TTS
        // voice and host it temporarily so the actor's lips match the voiceover.
        let hook_audio_path = if cost_mode == "premium" && audio_url.is_none() {
            match tts.synthesize(&hook_text, 0, tts_provider, voice).await {
                Ok(p) => {
                    temp_files.push(p.clone());
                    Some(p)
                }
                Err(e) => {
                    warn!("Hook audio TTS failed ({}): premium talking head will use AI Talking Photos text sync", e);
                    None
                }
            }
        } else {
            None
        };

        emit_progress(
            db,
            task_id_str,
            30,
            "Generating AI actor portrait (Flux 2 Pro)...",
            "processing",
        )
        .await;
        let shorts_media_dir = output_dir.join("shorts_media");
        let actor = pipeline::wavespeed::generate_ai_actor(
            &wavespeed_key,
            &portrait_prompt,
            &hook_text,
            hook_dur,
            audio_url,
            hook_audio_path.as_deref(),
            cost_mode == "premium",
            &shorts_media_dir,
        )
        .await;

        let mut media_paths: Vec<PathBuf> = Vec::new();
        match actor {
            Ok((_portrait, talking)) => {
                info!("AI actor talking head generated: {:?}", talking);
                media_paths.push(talking.clone());
                temp_files.push(talking);
            }
            Err(e) => {
                warn!(
                    "AI actor generation failed ({}): {} — continuing with B-roll only",
                    cost_mode, e
                );
            }
        }

        // B-roll: Seedance clips per sentence (Pexels fallback), same as AI mode
        let sentences: Vec<String> = items.iter().map(|i| i.sentence.clone()).collect();
        let keywords: Vec<String> = items.iter().map(|i| i.keyword.clone()).collect();
        emit_progress(
            db,
            task_id_str,
            45,
            "Writing B-roll prompts...",
            "processing",
        )
        .await;
        let prompts = processor
            .generate_ai_clip_prompts(
                &full_script_joined,
                &sentences,
                &keywords.first().cloned().unwrap_or_default(),
            )
            .await;
        let clip_sec = std::env::var("WAVESPEED_VIDEO_DURATION")
            .ok()
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(5);
        let ai_media_dir = output_dir.join("ai_media");
        emit_progress(
            db,
            task_id_str,
            50,
            "Generating B-roll clips (Seedance)...",
            "processing",
        )
        .await;
        let ai_paths = pipeline::wavespeed::generate_ai_media_paths(
            wavespeed_key.clone(),
            prompts.clone(),
            cfg.aspect_ratio.clone(),
            clip_sec,
            ai_media_dir,
            pexels_key.to_string(),
            keywords.clone(),
        )
        .await;
        for (i, p) in ai_paths.iter().enumerate() {
            if let Some(p) = p {
                temp_files.push(p.clone());
                media_paths.push(p.clone());
            } else {
                warn!("B-roll clip {} could not be generated — skipping", i + 1);
            }
        }

        if media_paths.is_empty() {
            anyhow::bail!("AI Shorts: all media generation attempts failed — check your WaveSpeed key and model quota");
        }
        let actual_total = media_paths.len().min(items.len());

        // BGM: Lyria (AI-generated) when requested
        let full_bgm = if bg_music != "none" {
            match pipeline::wavespeed::generate_background_music(
                &wavespeed_key,
                &full_script_joined,
                &output_dir,
            )
            .await
            {
                Ok(p) => {
                    temp_files.push(p.clone());
                    Some(p)
                }
                Err(e) => {
                    warn!(
                        "Lyria BGM generation failed: {} — continuing without BGM",
                        e
                    );
                    None
                }
            }
        } else {
            None
        };
        let mixed_full_audio = if let Some(ref bgm_path) = full_bgm {
            let mixed = output_dir.join("mixed_full_audio.mp3");
            match mix_audio(&full_audio_path, bgm_path, &mixed).await {
                Ok(()) => {
                    temp_files.push(mixed.clone());
                    mixed
                }
                Err(e) => {
                    warn!("Audio mixing failed: {} — using raw TTS", e);
                    full_audio_path.clone()
                }
            }
        } else {
            full_audio_path.clone()
        };

        return finish_studio_render(
            db,
            cfg,
            output_dir,
            task_id_str,
            items.as_slice(),
            &word_timestamps,
            &sentence_word_ranges,
            &media_paths,
            actual_total,
            &mixed_full_audio,
            &caption_style,
            out_width,
            out_height,
            total_audio_dur,
            vibe,
        )
        .await
        .map(|_| ());
    }

    for (i, item) in items.iter().enumerate() {
        if check_cancelled(db, task_id_str).await {
            return Ok(());
        }
        let msg = format!("Fetching media {} of {}...", i + 1, total_items);
        emit_progress(
            db,
            task_id_str,
            20 + (i * 20 / total_items.max(1)) as i32,
            &msg,
            "processing",
        )
        .await;
        match scraper
            .fetch_media(&item.keyword, scraper_source, media_type)
            .await
        {
            Ok(p) => {
                temp_files.push(p.clone());
                media_paths.push(p);
            }
            Err(e) => {
                warn!(
                    "Media scrape failed for scene {}: {} — using placeholder",
                    i + 1,
                    e
                );
                // Create a blank placeholder clip
                let placeholder = output_dir.join(format!("placeholder_{:02}.mp4", i + 1));
                let blank_dur = if i < sentence_word_ranges.len() {
                    (sentence_word_ranges[i].end_time - sentence_word_ranges[i].start_time).max(2.0)
                } else {
                    (total_audio_dur / total_items as f64).max(2.0)
                };
                let dur_str = format!("{:.3}", blank_dur);
                let vf = format!("color=c=black:s={}x{}:d={}", out_width, out_height, dur_str);
                let status = Command::new("ffmpeg")
                    .args(["-y", "-f", "lavfi", "-i", &vf])
                    .args([
                        "-c:v", "libx264", "-preset", "fast", "-crf", "23", "-pix_fmt", "yuv420p",
                    ])
                    .arg(placeholder.to_str().unwrap())
                    .status()
                    .await;
                match status {
                    Ok(s) if s.success() => {
                        temp_files.push(placeholder.clone());
                        media_paths.push(placeholder);
                    }
                    _ => {
                        warn!(
                            "Placeholder creation failed for scene {} — skipping entirely",
                            i + 1
                        );
                        continue;
                    }
                }
            }
        }
    }

    if media_paths.is_empty() {
        anyhow::bail!("All media fetch attempts failed");
    }
    let actual_total = media_paths.len().min(items.len());

    // Step 4: Generate BGM and mix with full voiceover
    let full_bgm = if bg_music != "none" {
        let bgm_path = output_dir.join("full_bgm.mp3");
        match generate_bgm(&bgm_path, bg_music, total_audio_dur).await {
            Ok(()) => {
                temp_files.push(bgm_path.clone());
                Some(bgm_path)
            }
            Err(e) => {
                warn!("BGM generation failed: {} — continuing without BGM", e);
                None
            }
        }
    } else {
        None
    };

    let mixed_full_audio = if let Some(ref bgm_path) = full_bgm {
        let mixed = output_dir.join("mixed_full_audio.mp3");
        match mix_audio(&full_audio_path, bgm_path, &mixed).await {
            Ok(()) => {
                temp_files.push(mixed.clone());
                mixed
            }
            Err(e) => {
                warn!("Audio mixing failed: {} — using raw TTS", e);
                full_audio_path.clone()
            }
        }
    } else {
        full_audio_path.clone()
    };

    // Step 5-7: Trim scenes, concat, captions, final render, insert clip record
    finish_studio_render(
        db,
        cfg,
        output_dir,
        task_id_str,
        items.as_slice(),
        &word_timestamps,
        &sentence_word_ranges,
        &media_paths,
        actual_total,
        &mixed_full_audio,
        &caption_style,
        out_width,
        out_height,
        total_audio_dur,
        vibe,
    )
    .await?;
    Ok(())
}

/// Shared tail of the studio pipeline: trims each scene to its sentence
/// duration, concatenates them, burns ASS captions, renders the final video
/// with audio + watermark, and inserts the clip record. Used by both the
/// stock and AI B-roll modes.
#[allow(clippy::too_many_arguments)]
async fn finish_studio_render(
    db: &DbPool,
    cfg: &PipelineConfig,
    output_dir: &Path,
    task_id_str: &str,
    items: &[ScriptItem],
    word_timestamps: &[WordTimestamp],
    sentence_word_ranges: &[WordRange],
    media_paths: &[PathBuf],
    actual_total: usize,
    mixed_full_audio: &Path,
    caption_style: &pipeline::caption::CaptionStyle,
    out_width: u32,
    out_height: u32,
    total_audio_dur: f64,
    vibe: &str,
) -> anyhow::Result<PathBuf> {
    let watermark_pos = &cfg.watermark_position;
    let watermark_opacity = cfg.watermark_opacity;
    let mut temp_files: Vec<PathBuf> = vec![mixed_full_audio.to_path_buf()];

    // Trim each media clip to its sentence duration, then concat into single video
    emit_progress(
        db,
        task_id_str,
        60,
        "Assembling video scenes...",
        "processing",
    )
    .await;
    let mut trimmed_clips: Vec<PathBuf> = Vec::new();
    for i in 0..actual_total {
        if i >= sentence_word_ranges.len() || i >= items.len() {
            break;
        }
        let range = &sentence_word_ranges[i];
        let dur = (range.end_time - range.start_time).max(1.0);
        let trimmed = output_dir.join(format!("trimmed_{:02}.mp4", i + 1));
        match trim_clip_to_duration(&media_paths[i], &trimmed, dur, out_width, out_height, vibe)
            .await
        {
            Ok(()) => {
                temp_files.push(trimmed.clone());
                trimmed_clips.push(trimmed);
            }
            Err(e) => {
                warn!("Trim failed for scene {}: {}", i + 1, e);
                // Create blank placeholder
                let placeholder = output_dir.join(format!("blank_{:02}.mp4", i + 1));
                let dur_str = format!("{:.3}", dur);
                let vf = format!("color=c=black:s={}x{}:d={}", out_width, out_height, dur_str);
                let _ = Command::new("ffmpeg")
                    .args(["-y", "-f", "lavfi", "-i", &vf])
                    .args([
                        "-c:v", "libx264", "-preset", "fast", "-crf", "23", "-pix_fmt", "yuv420p",
                    ])
                    .arg(placeholder.to_str().unwrap())
                    .status()
                    .await;
                if placeholder.exists() {
                    temp_files.push(placeholder.clone());
                    trimmed_clips.push(placeholder);
                }
            }
        }
    }

    if trimmed_clips.is_empty() {
        anyhow::bail!("No trimmed clips could be created");
    }

    let concated_video = output_dir.join("concated_video.mp4");
    concat_clips(&trimmed_clips, &concated_video)
        .await
        .map_err(|e| anyhow::anyhow!("Video concatenation failed: {}", e))?;
    temp_files.push(concated_video.clone());

    // Generate global ASS captions for entire video
    let ass_path = output_dir.join("captions.ass");
    if cfg.add_subtitles {
        generate_global_ass(
            &ass_path,
            word_timestamps,
            sentence_word_ranges,
            items,
            caption_style,
            cfg.auto_emojis,
            out_width,
            out_height,
        )
        .await?;
        temp_files.push(ass_path.clone());
    }

    // Final ffmpeg — burn captions + add audio + watermark in one pass
    emit_progress(
        db,
        task_id_str,
        85,
        "Rendering final video...",
        "processing",
    )
    .await;
    let final_output = output_dir.join("final_video.mp4");

    let actual_watermark: Option<PathBuf> = {
        let p_png = output_dir.join("watermark.png");
        let p_webp = output_dir.join("watermark.webp");
        let p_jpg = output_dir.join("watermark.jpg");
        let p_jpeg = output_dir.join("watermark.jpeg");
        if p_png.exists() {
            Some(p_png)
        } else if p_webp.exists() {
            Some(p_webp)
        } else if p_jpg.exists() {
            Some(p_jpg)
        } else if p_jpeg.exists() {
            Some(p_jpeg)
        } else {
            cfg.watermark_path
                .as_ref()
                .map(PathBuf::from)
                .filter(|p| p.exists())
        }
    };

    let has_watermark =
        !watermark_pos.is_empty() && watermark_opacity > 0.0 && actual_watermark.is_some();
    let wm_path = actual_watermark.unwrap_or_default();

    let mut ffmpeg_args = vec![
        "-y".to_string(),
        "-i".to_string(),
        concated_video.to_str().unwrap().to_string(),
        "-i".to_string(),
        mixed_full_audio.to_str().unwrap().to_string(),
    ];
    if has_watermark {
        ffmpeg_args.push("-loop".to_string());
        ffmpeg_args.push("1".to_string());
        ffmpeg_args.push("-i".to_string());
        ffmpeg_args.push(wm_path.to_str().unwrap().to_string());
    }

    let mut filter_parts: Vec<String> = Vec::new();

    // Caption burn
    if cfg.add_subtitles && ass_path.exists() {
        let ass_escaped = ass_path
            .to_str()
            .unwrap()
            .replace('\\', "/")
            .replace(':', "\\:");
        filter_parts.push(format!("[0:v]subtitles=filename='{}'[vcap]", ass_escaped));
    } else {
        filter_parts.push("[0:v]null[vcap]".to_string());
    }

    // Audio mapping
    filter_parts.push("[1:a]acopy[a]".to_string());

    // Watermark overlay
    if has_watermark {
        let alpha = if watermark_opacity > 1.0 {
            watermark_opacity / 100.0
        } else {
            watermark_opacity
        };
        let alpha = format!("{:.2}", alpha);
        let pos = match watermark_pos.as_str() {
            "top_left" => "30:30",
            "top_right" => "W-w-30:30",
            "bottom_left" => "30:H-h-30",
            "bottom_right" => "W-w-30:H-h-30",
            _ => "W-w-30:30",
        };
        // Scale logo to ~180px width for 1080p canvas, apply alpha transparency, then overlay
        let target_wm_width = (out_width as f64 * 0.18).round() as u32;
        filter_parts.push(format!(
            "[2:v]scale={}:-1,format=rgba,colorchannelmixer=aa={}[wm];[vcap][wm]overlay={}[vout]",
            target_wm_width, alpha, pos
        ));
    } else {
        filter_parts.push("[vcap]null[vout]".to_string());
    }

    let filter_complex = filter_parts.join("; ");
    ffmpeg_args.push("-filter_complex".to_string());
    ffmpeg_args.push(filter_complex);
    ffmpeg_args.push("-map".to_string());
    ffmpeg_args.push("[vout]".to_string());
    ffmpeg_args.push("-map".to_string());
    ffmpeg_args.push("[a]".to_string());
    ffmpeg_args.extend([
        "-c:v".to_string(),
        "libx264".to_string(),
        "-preset".to_string(),
        "medium".to_string(),
        "-crf".to_string(),
        "18".to_string(),
        "-c:a".to_string(),
        "aac".to_string(),
        "-b:a".to_string(),
        "192k".to_string(),
        "-pix_fmt".to_string(),
        "yuv420p".to_string(),
        "-movflags".to_string(),
        "+faststart".to_string(),
        "-shortest".to_string(),
        final_output.to_str().unwrap().to_string(),
    ]);

    let output = Command::new("ffmpeg")
        .args(&ffmpeg_args)
        .output()
        .await
        .map_err(|e| anyhow::anyhow!("Failed to spawn ffmpeg for final render: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        anyhow::bail!("Final video render ffmpeg failed: {}", stderr.trim());
    }

    if !final_output.exists() {
        anyhow::bail!("Final video was not created");
    }

    // Insert the final merged video as a single clip record
    let clip_id = Uuid::new_v4().to_string();
    let filename = "final_video.mp4".to_string();
    let all_sentences: Vec<&str> = items.iter().map(|i| i.sentence.as_str()).collect();
    let full_script_joined2 = all_sentences.join(" ");
    let hook_title = all_sentences.first().unwrap_or(&"");

    sqlx::query(
        r#"INSERT INTO generated_clips
            (id, task_id, clip_order, filename, file_path, start_time, end_time, duration,
             transcript_text, relevance_score, virality_score, hook_score, engagement_score,
             value_score, shareability_score, hook_type, hook_title, reasoning)
           VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)"#,
    )
    .bind(&clip_id)
    .bind(task_id_str)
    .bind(0)
    .bind(&filename)
    .bind(final_output.to_str().unwrap())
    .bind("0:00")
    .bind(format!("0:{:02}", total_audio_dur as i32))
    .bind(total_audio_dur)
    .bind(&full_script_joined2)
    .bind(1.0)
    .bind(100)
    .bind(100)
    .bind(100)
    .bind(100)
    .bind(100)
    .bind(Some("intro".to_string()))
    .bind(Some(hook_title.to_string()))
    .bind(Some("Studio task".to_string()))
    .execute(db)
    .await?;

    // Final progress
    emit_progress(db, task_id_str, 100, "Video ready!", "completed").await;

    // Cleanup temp files
    for f in &temp_files {
        if f != &final_output {
            tokio::fs::remove_file(f).await.ok();
        }
    }
    for c in &trimmed_clips {
        if c != &final_output {
            tokio::fs::remove_file(c).await.ok();
        }
    }
    if concated_video != final_output {
        tokio::fs::remove_file(&concated_video).await.ok();
    }

    info!(
        "Studio task {} completed — {} scenes → 1 final video ({:.1}s)",
        task_id_str, actual_total, total_audio_dur
    );
    Ok(final_output)
}

/// Create a video clip from media of exact duration (no audio)
async fn trim_clip_to_duration(
    media_path: &Path,
    output: &Path,
    duration: f64,
    width: u32,
    height: u32,
    vibe: &str,
) -> anyhow::Result<()> {
    let ext = media_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("mp4")
        .to_lowercase();
    let is_video = matches!(ext.as_str(), "mp4" | "mov" | "webm" | "avi" | "mkv");
    let dur_str = format!("{:.3}", duration);
    let vibe_filter = match vibe {
        "lofi" => ",colorchannelmixer=.8:.2:.1:.1:.2:.8:.1:.1:.1:.2:.8",
        "futuristic" => ",colorchannelmixer=1.2:0:0:0:0:1.2:0:0:0:0:1.2,hue=45",
        "black_and_white" => ",hue=s=0,colorchannelmixer=.3:.4:.3:0:.3:.4:.3:0:.3:.4:.3",
        _ => "",
    };

    let status = if is_video {
        let vf = format!(
            "scale={}:{}:force_original_aspect_ratio=increase,crop={}:{}{}",
            width, height, width, height, vibe_filter
        );
        Command::new("ffmpeg")
            .args([
                "-y",
                "-stream_loop",
                "-1",
                "-i",
                media_path.to_str().unwrap(),
            ])
            .args(["-vf", &vf, "-t", &dur_str])
            .args([
                "-c:v", "libx264", "-preset", "fast", "-crf", "18", "-pix_fmt", "yuv420p", "-an",
                "-r", "30",
            ])
            .arg(output.to_str().unwrap())
            .status()
            .await
    } else {
        let fps = 30;
        let total_frames = (duration * fps as f64).max(1.0) as u32;
        let vf = format!(
            "scale={}x{}:force_original_aspect_ratio=increase,zoompan=z='min(zoom+0.005,1.3)':d={}:s={}x{}{}",
            width, height, total_frames, width, height, vibe_filter
        );
        Command::new("ffmpeg")
            .args(["-y", "-loop", "1", "-i", media_path.to_str().unwrap()])
            .args(["-vf", &vf, "-t", &dur_str])
            .args([
                "-c:v", "libx264", "-preset", "fast", "-crf", "18", "-pix_fmt", "yuv420p", "-r",
                "30",
            ])
            .arg(output.to_str().unwrap())
            .status()
            .await
    };

    match status {
        Ok(s) if s.success() => Ok(()),
        _ => anyhow::bail!(
            "FFmpeg trim clip failed for {:?} (dur={})",
            media_path,
            dur_str
        ),
    }
}

/// Concat multiple video-only clips into one continuous video
async fn concat_clips(inputs: &[PathBuf], output: &Path) -> anyhow::Result<()> {
    let concat_file = output
        .parent()
        .unwrap_or(Path::new("."))
        .join("concat_media.txt");
    {
        use std::fmt::Write;
        let mut content = String::new();
        for path in inputs {
            let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
            let p = abs.to_str().unwrap_or_default().replace('\\', "/");
            let _ = writeln!(content, "file '{}'", p.replace('\'', "'\\''"));
        }
        tokio::fs::write(&concat_file, content.as_bytes())
            .await
            .ok();
    }

    let status = Command::new("ffmpeg")
        .args([
            "-y",
            "-f",
            "concat",
            "-safe",
            "0",
            "-i",
            concat_file.to_str().unwrap(),
        ])
        .args([
            "-c:v", "libx264", "-preset", "medium", "-crf", "18", "-pix_fmt", "yuv420p", "-an",
        ])
        .arg(output.to_str().unwrap())
        .status()
        .await;

    tokio::fs::remove_file(&concat_file).await.ok();

    match status {
        Ok(s) if s.success() => Ok(()),
        _ => anyhow::bail!("FFmpeg concat clips failed"),
    }
}

/// Generate a global ASS subtitle file for the entire video using absolute word timestamps
async fn generate_global_ass(
    ass_path: &Path,
    word_timestamps: &[WordTimestamp],
    sentence_ranges: &[WordRange],
    items: &[ScriptItem],
    style: &pipeline::caption::CaptionStyle,
    auto_emojis: bool,
    width: u32,
    height: u32,
) -> anyhow::Result<()> {
    use crate::pipeline::caption::{ass_timestamp, escape_ass};
    let y_pos = (height as f64 * style.position_y_frac) as u32;

    let mut ass = format!(
        r#"[Script Info]
ScriptType: v4.00+
PlayResX: {}
PlayResY: {}
WrapStyle: 2
ScaledBorderAndShadow: yes

[V4+ Styles]
Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding
Style: Default,{},{},{},&H00000000,{},{},1,0,0,0,100,100,0,0,1,{},0,5,60,60,60,1

[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
"#,
        width,
        height,
        style.font_family,
        style.font_size,
        style.primary_color,
        style.stroke_color,
        if style.background {
            "&H99000000"
        } else {
            "&H00000000"
        },
        style.stroke_width,
    );

    for (item, range) in items.iter().zip(sentence_ranges.iter()) {
        let seg_words: Vec<&WordTimestamp> = word_timestamps
            [range.start_idx..range.end_idx.min(word_timestamps.len())]
            .iter()
            .collect();
        if seg_words.is_empty() {
            continue;
        }

        let emoji = if auto_emojis {
            get_sentence_emoji(&item.sentence)
        } else {
            None
        };

        // Group words into lines by max_words_per_line
        let mut line_groups: Vec<Vec<&WordTimestamp>> = Vec::new();
        let mut current_line: Vec<&WordTimestamp> = Vec::new();
        for w in &seg_words {
            current_line.push(w);
            if current_line.len() >= style.max_words_per_line {
                line_groups.push(std::mem::take(&mut current_line));
            }
        }
        if !current_line.is_empty() {
            line_groups.push(current_line);
        }

        for line_words in &line_groups {
            if style.word_pop {
                for (i, target) in line_words.iter().enumerate() {
                    let ws = target.start.max(0.0);
                    let we = target.end.max(ws + 0.1);
                    let mut line_formatted = String::new();
                    for (j, w) in line_words.iter().enumerate() {
                        let mut text = if style.uppercase {
                            w.word.to_uppercase()
                        } else {
                            w.word.clone()
                        };
                        if let Some(e) = emoji {
                            if i == line_words.len() - 1 && j == line_words.len() - 1 {
                                text.push(' ');
                                text.push_str(e);
                            }
                        }
                        if i == j {
                            line_formatted.push_str(&format!(
                                "{{\\c{}\\fscx110\\fscy110}}{}{{\\r}} ",
                                style.highlight_color,
                                escape_ass(&text)
                            ));
                        } else {
                            line_formatted.push_str(&format!(
                                "{{\\c{}}}{} ",
                                style.primary_color,
                                escape_ass(&text)
                            ));
                        }
                    }
                    ass.push_str(&format!(
                        "Dialogue: 0,{},{},Default,,0,0,0,,{{\\pos({},{})}}{}\n",
                        ass_timestamp(ws),
                        ass_timestamp(we),
                        width / 2,
                        y_pos,
                        line_formatted.trim_end()
                    ));
                }
            } else {
                let start = line_words[0].start.max(0.0);
                let end = line_words.last().unwrap().end.max(start + 0.1);
                let mut text_parts: Vec<String> = line_words
                    .iter()
                    .map(|w| {
                        if style.uppercase {
                            w.word.to_uppercase()
                        } else {
                            w.word.clone()
                        }
                    })
                    .collect();
                if let Some(e) = emoji {
                    if let Some(last) = text_parts.last_mut() {
                        last.push(' ');
                        last.push_str(e);
                    }
                }
                let full_line = text_parts.join(" ");
                ass.push_str(&format!(
                    "Dialogue: 0,{},{},Default,,0,0,0,,{{\\pos({},{})\\c{}}}{}\n",
                    ass_timestamp(start),
                    ass_timestamp(end),
                    width / 2,
                    y_pos,
                    style.primary_color,
                    escape_ass(&full_line)
                ));
            }
        }
    }

    tokio::fs::write(ass_path, ass.as_bytes()).await?;
    Ok(())
}

/// Get audio duration in seconds via ffprobe
async fn get_audio_duration(path: &Path) -> Option<f64> {
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "csv=p=0",
            path.to_str().unwrap(),
        ])
        .output()
        .await
        .ok()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    stdout.trim().parse::<f64>().ok()
}

/// Generate a background music track using FFmpeg tones
async fn generate_bgm(output: &Path, style: &str, duration: f64) -> anyhow::Result<()> {
    let dur_str = format!("{}", duration);
    let (freq, amp) = match style {
        "upbeat" => (440.0, 0.03),
        "chill" => (220.0, 0.02),
        "cinematic" => (110.0, 0.04),
        _ => (0.0, 0.0),
    };
    if freq == 0.0 {
        anyhow::bail!("Unknown BGM style: {}", style);
    }
    let filter = format!("aevalsrc=sin({}*2*PI*t)*{}:d={}", freq, amp, dur_str);
    let status = Command::new("ffmpeg")
        .args([
            "-y",
            "-f",
            "lavfi",
            "-i",
            &filter,
            "-c:a",
            "libmp3lame",
            "-b:a",
            "128k",
            output.to_str().unwrap(),
        ])
        .status()
        .await?;
    if !status.success() {
        anyhow::bail!("FFmpeg BGM generation failed");
    }
    Ok(())
}

/// Mix TTS audio with background music (BGM at reduced volume)
async fn mix_audio(tts_path: &Path, bgm_path: &Path, output: &Path) -> anyhow::Result<()> {
    let status = Command::new("ffmpeg")
        .args([
            "-y",
            "-i",
            tts_path.to_str().unwrap(),
            "-i",
            bgm_path.to_str().unwrap(),
            "-filter_complex",
            "[1:a]volume=0.15[bgm];[0:a][bgm]amix=inputs=2:duration=first:dropout_transition=2",
            "-c:a",
            "libmp3lame",
            "-b:a",
            "128k",
            output.to_str().unwrap(),
        ])
        .status()
        .await?;
    if !status.success() {
        anyhow::bail!("FFmpeg audio mix failed");
    }
    Ok(())
}

/// Stitch background media + audio into a single video
async fn stitch_media_audio(
    media_path: &Path,
    audio_path: &Path,
    output: &Path,
    audio_duration: f64,
    width: u32,
    height: u32,
    vibe: &str,
) -> anyhow::Result<()> {
    let ext = media_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("mp4")
        .to_lowercase();
    let is_video = matches!(ext.as_str(), "mp4" | "mov" | "webm" | "avi" | "mkv");

    // Vibe-based color grading filter
    let vibe_filter = match vibe {
        "lofi" => ",colorchannelmixer=.8:.2:.1:.1:.2:.8:.1:.1:.1:.2:.8",
        "futuristic" => ",colorchannelmixer=1.2:0:0:0:0:1.2:0:0:0:0:1.2,hue=45",
        "black_and_white" => ",hue=s=0,colorchannelmixer=.3:.4:.3:0:.3:.4:.3:0:.3:.4:.3",
        _ => "",
    };

    let status = if is_video {
        let vf = format!(
            "scale={}:{}:force_original_aspect_ratio=increase,crop={}:{}{}",
            width, height, width, height, vibe_filter
        );
        Command::new("ffmpeg")
            .args([
                "-y",
                "-i",
                media_path.to_str().unwrap(),
                "-i",
                audio_path.to_str().unwrap(),
                "-map",
                "0:v:0",
                "-map",
                "1:a:0",
                "-c:v",
                "libx264",
                "-preset",
                "fast",
                "-crf",
                "18",
                "-vf",
                &vf,
                "-c:a",
                "aac",
                "-shortest",
                "-movflags",
                "+faststart",
                output.to_str().unwrap(),
            ])
            .status()
            .await
    } else {
        // Photo: create video with Ken Burns zoom-in effect
        let dur_str = format!("{}", audio_duration);
        let fps = 30;
        let total_frames = (audio_duration * fps as f64) as u32;
        let vf = format!(
            "scale={}x{}:force_original_aspect_ratio=increase,zoompan=z='min(zoom+0.005,1.3)':d={}:s={}x{}{}",
            width, height, total_frames.max(1), width, height, vibe_filter
        );
        Command::new("ffmpeg")
            .args([
                "-y",
                "-loop",
                "1",
                "-i",
                media_path.to_str().unwrap(),
                "-i",
                audio_path.to_str().unwrap(),
                "-map",
                "0:v:0",
                "-map",
                "1:a:0",
                "-c:v",
                "libx264",
                "-preset",
                "fast",
                "-crf",
                "18",
                "-vf",
                &vf,
                "-c:a",
                "aac",
                "-t",
                &dur_str,
                "-shortest",
                "-pix_fmt",
                "yuv420p",
                "-movflags",
                "+faststart",
                output.to_str().unwrap(),
            ])
            .status()
            .await
    };

    match status {
        Ok(s) if s.success() => Ok(()),
        _ => anyhow::bail!(
            "FFmpeg stitch failed for {:?} + {:?}",
            media_path,
            audio_path
        ),
    }
}

/// Apply watermark overlay using FFmpeg
async fn apply_watermark(
    input: &Path,
    output: &Path,
    position: &str,
    opacity: f64,
    watermark_path: &Path,
) -> anyhow::Result<()> {
    let pos_filter = match position {
        "top_left" => "10:10",
        "top_right" => "W-w-10:10",
        "bottom_left" => "10:H-h-10",
        "bottom_right" => "W-w-10:H-h-10",
        _ => "W-w-10:10",
    };
    let alpha = format!("{}", opacity / 100.0);
    let status = Command::new("ffmpeg")
        .args([
            "-y",
            "-i", input.to_str().unwrap(),
            "-i", watermark_path.to_str().unwrap(),
            "-filter_complex",
            &format!("[1:v]format=rgba,colorkey=0x000000:0.1:0.0,colorchannelmixer=aa={}[wm];[0:v][wm]overlay={}", alpha, pos_filter),
            "-c:v", "libx264",
            "-preset", "fast",
            "-crf", "18",
            "-c:a", "copy",
            output.to_str().unwrap(),
        ])
        .status().await?;
    if !status.success() {
        anyhow::bail!("FFmpeg watermark overlay failed");
    }
    Ok(())
}

/// Extract a segment of audio from a file using ffmpeg
async fn extract_audio_segment(
    input: &Path,
    start: f64,
    end: f64,
    output: &Path,
) -> anyhow::Result<()> {
    let duration = end - start;
    let status = Command::new("ffmpeg")
        .args([
            "-y",
            "-i",
            input.to_str().unwrap(),
            "-ss",
            &format!("{:.3}", start),
            "-t",
            &format!("{:.3}", duration),
            "-c",
            "copy",
            output.to_str().unwrap(),
        ])
        .status()
        .await
        .map_err(|e| anyhow::anyhow!("Failed to spawn ffmpeg for audio extract: {}", e))?;

    if !status.success() {
        anyhow::bail!("ffmpeg audio segment extraction failed");
    }
    Ok(())
}

/// Build a simple word-level array from a sentence for caption burning
fn build_simple_words(
    sentence: &str,
    total_duration: f64,
) -> Vec<crate::pipeline::transcribe::DeepgramWord> {
    let words: Vec<&str> = sentence.split_whitespace().collect();
    let n = words.len().max(1) as f64;
    let word_dur = total_duration / n;
    words
        .iter()
        .enumerate()
        .map(|(i, w)| {
            let start = i as f64 * word_dur;
            crate::pipeline::transcribe::DeepgramWord {
                word: w.to_string(),
                start,
                end: start + word_dur,
                confidence: 0.99,
                punctuated_word: Some(w.to_string()),
                speaker: None,
            }
        })
        .collect()
}

fn get_sentence_emoji(text: &str) -> Option<&'static str> {
    let pairs = [
        ("love", "❤️"),
        ("fire", "🔥"),
        ("money", "💰"),
        ("mind", "🧠"),
        ("brain", "🧠"),
        ("rocket", "🚀"),
        ("fast", "⚡"),
        ("power", "💪"),
        ("strong", "💪"),
        ("winner", "🏆"),
        ("win", "🏆"),
        ("goal", "🎯"),
        ("star", "⭐"),
        ("shining", "✨"),
        ("sparkle", "✨"),
        ("magic", "✨"),
        ("heart", "❤️"),
        ("cool", "😎"),
        ("awesome", "🔥"),
        ("amazing", "🔥"),
        ("crazy", "🤯"),
        ("wow", "😮"),
        ("shock", "😱"),
        ("laugh", "😂"),
        ("funny", "😂"),
        ("sad", "😢"),
        ("cry", "😭"),
        ("idea", "💡"),
        ("lightbulb", "💡"),
        ("book", "📚"),
        ("music", "🎵"),
        ("camera", "📷"),
        ("video", "🎥"),
        ("film", "🎬"),
        ("game", "🎮"),
        ("phone", "📱"),
        ("computer", "💻"),
        ("code", "💻"),
        ("web", "🌐"),
        ("world", "🌍"),
        ("travel", "✈️"),
        ("car", "🚗"),
        ("food", "🍔"),
        ("coffee", "☕"),
        ("sun", "☀️"),
        ("moon", "🌙"),
        ("nature", "🌿"),
        ("dog", "🐶"),
        ("cat", "🐱"),
        ("robot", "🤖"),
        ("alien", "👽"),
        ("100", "💯"),
        ("perfect", "💯"),
        ("time", "⏰"),
        ("clock", "⏰"),
    ];
    let lower = text.to_lowercase();
    for (keyword, emoji) in &pairs {
        if lower.contains(keyword) {
            return Some(emoji);
        }
    }
    None
}
