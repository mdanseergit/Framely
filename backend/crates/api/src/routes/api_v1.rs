use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{Html, Response},
    routing::{delete, get, post},
    Json, Router,
};
use hmac::{Hmac, Mac};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::Sha256;
use std::collections::HashMap;
use std::time::Duration;
use uuid::Uuid;

use crate::routes::oauth::hash_token;
use crate::state::AppState;
use novaclip_db::{GeneratedClip, Task};

type HmacSha256 = Hmac<Sha256>;

pub fn api_v1_router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/openapi.json", get(openapi_spec))
        .route("/api/v1/videos", get(list_videos).post(create_video))
        .route("/api/v1/videos/{id}", get(get_video).delete(delete_video))
        .route("/api/v1/videos/{id}/find-moments", post(find_moments_route))
        .route("/api/v1/videos/{id}/summarize", post(summarize_route))
        .route("/api/v1/videos/{id}/notes", post(notes_route))
        .route("/api/v1/videos/{id}/mind-map", post(mind_map_route))
        .route("/api/v1/videos/{id}/chat", post(chat_route))
        .route("/api/v1/videos/{id}/transcript", get(transcript_route))
        .route("/api/v1/videos/{id}/enhance", post(enhance_route))
        .route("/api/v1/jobs/{id}", get(get_job_route))
        .route("/api/v1/jobs/{id}/wait", post(wait_job_route))
        .route("/api/v1/jobs/{id}/cancel", post(cancel_job_route))
        .route("/api/v1/jobs/{id}/resume", post(resume_job_route))
        .route("/api/v1/exports/download", get(signed_download))
        .route("/api/v1/agents", get(list_agents))
        .route("/api/v1/agents/{id}", delete(revoke_agent))
        .route("/api/v1/agents/keys", post(create_api_key))
        .route("/api/v1/agents/logs", get(list_agent_logs))
        .route("/api/v1/webhooks", get(list_webhooks).post(create_webhook))
        .route("/api/v1/webhooks/{id}", delete(delete_webhook))
        .route("/install-plugin", get(install_plugin_html))
        .route("/install-plugin.md", get(install_plugin_md))
        .route("/llms.txt", get(llms_txt))
        .route("/agent-manifest.json", get(agent_manifest))
        .route("/api/v1/estimate", get(estimate_route))
        .route(
            "/api/v1/templates",
            get(list_templates_route).post(save_template_route),
        )
        .route(
            "/api/v1/templates/{id}/preview",
            get(template_preview_route),
        )
        .route(
            "/api/v1/templates/extract-lab",
            post(extract_template_lab_route)
                .layer(axum::extract::DefaultBodyLimit::max(64 * 1024 * 1024)),
        )
        .route("/api/v1/tasks/{id}/bulk-edit", post(bulk_edit_route))
        .route(
            "/api/v1/tasks/{id}/clips/{clip_id}/undo-edit",
            post(undo_clip_edit_route),
        )
        .route(
            "/api/v1/tasks/{id}/clips/{clip_id}/preview-frame",
            post(preview_clip_frame_route),
        )
        .route(
            "/api/v1/ai/providers",
            get(list_ai_providers_route).post(save_ai_provider_route),
        )
        .route(
            "/api/v1/ai/providers/{id}",
            delete(delete_ai_provider_route),
        )
        .route(
            "/api/v1/ai/providers/fetch-models",
            post(fetch_ai_models_route),
        )
        .route("/api/v1/ai/providers/test", post(test_ai_provider_route))
        .route(
            "/api/v1/ai/settings",
            get(get_ai_settings_route).put(save_ai_settings_route),
        )
        .route("/api/v1/ai/complete", post(ai_complete_route))
        .route(
            "/api/v1/tasks/{id}/clips/{clip_id}/feedback",
            post(clip_feedback_route),
        )
        .route(
            "/api/v1/tasks/{id}/clips/{clip_id}/story-edit",
            post(story_edit_clip_route),
        )
        .route(
            "/api/v1/tasks/{id}/show-relaxed",
            post(show_relaxed_clips_route),
        )
}

fn signing_key() -> Vec<u8> {
    std::env::var("FRAMELY_SECRET_KEY")
        .unwrap_or_else(|_| "framely-dev-signing-key".into())
        .into_bytes()
}

pub fn sign_export_url(base: &str, task_id: &str, clip_id: &str, ttl_secs: i64) -> String {
    let exp = chrono::Utc::now().timestamp() + ttl_secs;
    let payload = format!("{}:{}:{}", task_id, clip_id, exp);
    let mut mac = <HmacSha256 as Mac>::new_from_slice(&signing_key()).expect("hmac");
    mac.update(payload.as_bytes());
    let sig = mac
        .finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{:02x}", b))
        .collect::<String>();
    format!(
        "{}/api/v1/exports/download?task_id={}&clip_id={}&exp={}&sig={}",
        base.trim_end_matches('/'),
        task_id,
        clip_id,
        exp,
        sig
    )
}

pub fn verify_export_sig(task_id: &str, clip_id: &str, exp: i64, sig: &str) -> bool {
    if chrono::Utc::now().timestamp() > exp {
        return false;
    }
    let payload = format!("{}:{}:{}", task_id, clip_id, exp);
    let Ok(mut mac) = <HmacSha256 as Mac>::new_from_slice(&signing_key()) else {
        return false;
    };
    mac.update(payload.as_bytes());
    let expected: String = mac
        .finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{:02x}", b))
        .collect();
    expected == sig
}

/// Service-layer moment finder over transcript (token-efficient, grounded timestamps).
pub async fn find_moments_service(
    state: &AppState,
    task_id: &str,
    query: &str,
    limit: usize,
) -> Result<Value, String> {
    let task: Option<Task> = sqlx::query_as("SELECT * FROM tasks WHERE id = ?")
        .bind(task_id)
        .fetch_optional(&state.db)
        .await
        .map_err(|e| e.to_string())?;
    let task = task.ok_or_else(|| "Video/task not found".to_string())?;
    let transcript = task.transcript_cache.unwrap_or_default();
    if transcript.trim().is_empty() {
        return Ok(
            json!({ "task_id": task_id, "query": query, "moments": [], "note": "Transcript not ready yet" }),
        );
    }

    let q_terms: Vec<String> = query
        .to_lowercase()
        .split_whitespace()
        .filter(|w| w.len() > 2)
        .map(|s| s.to_string())
        .collect();

    let mut matches: Vec<(f64, String, String)> = Vec::new();
    for line in transcript.lines() {
        if let Some(rest) = line.strip_prefix('[') {
            if let Some((range, text)) = rest.split_once(']') {
                let lower = text.to_lowercase();
                let hits = q_terms
                    .iter()
                    .filter(|t| lower.contains(t.as_str()))
                    .count();
                if hits > 0 || q_terms.is_empty() {
                    let conf = if q_terms.is_empty() {
                        0.6
                    } else {
                        (hits as f64 / q_terms.len() as f64).min(1.0)
                    };
                    let snippet: String = text.trim().chars().take(140).collect();
                    matches.push((conf, range.trim().to_string(), snippet));
                }
            }
        }
    }

    matches.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let items: Vec<Value> = matches
        .into_iter()
        .take(limit.clamp(1, 20))
        .map(|(conf, range, snippet)| {
            json!({
                "timestamp": range,
                "confidence": (conf * 100.0).round() / 100.0,
                "snippet": snippet
            })
        })
        .collect();

    Ok(json!({
        "task_id": task_id,
        "query": query,
        "count": items.len(),
        "moments": items
    }))
}

pub async fn summarize_service(state: &AppState, task_id: &str) -> Result<Value, String> {
    let task: Option<Task> = sqlx::query_as("SELECT * FROM tasks WHERE id = ?")
        .bind(task_id)
        .fetch_optional(&state.db)
        .await
        .map_err(|e| e.to_string())?;
    let task = task.ok_or_else(|| "Video/task not found".to_string())?;
    let clips: Vec<GeneratedClip> = sqlx::query_as(
        "SELECT * FROM generated_clips WHERE task_id = ? ORDER BY virality_score DESC LIMIT 8",
    )
    .bind(task_id)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let transcript = task.transcript_cache.unwrap_or_default();
    let preview_lines: Vec<&str> = transcript.lines().take(12).collect();
    let highlights: Vec<Value> = clips
        .iter()
        .map(|c| {
            json!({
                "clip_id": c.id,
                "title": c.hook_title,
                "start": c.start_time,
                "end": c.end_time,
                "score": c.virality_score,
                "reason": c.reasoning
            })
        })
        .collect();

    Ok(json!({
        "task_id": task_id,
        "title": task.source_title,
        "highlights": highlights,
        "summary_excerpt": preview_lines.join(" ")
    }))
}

pub async fn chat_with_video_service(
    state: &AppState,
    task_id: &str,
    question: &str,
) -> Result<Value, String> {
    let moments = find_moments_service(state, task_id, question, 5).await?;
    let items = moments["moments"].as_array().cloned().unwrap_or_default();
    let answer = if items.is_empty() {
        "No matching timestamped segments were found in the transcript.".to_string()
    } else {
        let citations: Vec<String> = items
            .iter()
            .filter_map(|m| {
                Some(format!(
                    "[{}] {}",
                    m["timestamp"].as_str()?,
                    m["snippet"].as_str()?
                ))
            })
            .collect();
        format!("Relevant grounded moments:\n{}", citations.join("\n"))
    };
    Ok(json!({
        "task_id": task_id,
        "question": question,
        "answer": answer,
        "citations": items
    }))
}

pub async fn wait_for_job_service(
    state: &AppState,
    task_id: &str,
    timeout_secs: u64,
) -> Result<Value, String> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(timeout_secs.clamp(1, 45));
    loop {
        let task: Option<Task> = sqlx::query_as("SELECT * FROM tasks WHERE id = ?")
            .bind(task_id)
            .fetch_optional(&state.db)
            .await
            .map_err(|e| e.to_string())?;
        let Some(t) = task else {
            return Err("Job not found".into());
        };
        if matches!(t.status.as_str(), "completed" | "error" | "cancelled")
            || tokio::time::Instant::now() >= deadline
        {
            return Ok(json!({
                "job_id": t.id,
                "status": t.status,
                "progress": t.progress,
                "message": t.progress_message,
                "error": t.error_message
            }));
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

async fn openapi_spec() -> Json<Value> {
    Json(json!({
        "openapi": "3.1.0",
        "info": { "title": "Framely API", "version": "1.0.0" },
        "paths": {
            "/api/v1/ingest/probe": { "post": { "summary": "Probe video link metadata" } },
            "/api/v1/videos": { "get": { "summary": "List videos/tasks" }, "post": { "summary": "Create video clipping job" } },
            "/api/v1/videos/{id}": { "get": { "summary": "Get video details" }, "delete": { "summary": "Delete video" } },
            "/api/v1/videos/{id}/find-moments": { "post": { "summary": "Find timestamped moments" } },
            "/api/v1/videos/{id}/summarize": { "post": { "summary": "Summarize video" } },
            "/api/v1/videos/{id}/chat": { "post": { "summary": "Chat with video citing timestamps" } },
            "/api/v1/videos/{id}/transcript": { "get": { "summary": "Paginated transcript" } },
            "/api/v1/jobs/{id}/wait": { "post": { "summary": "Long-poll job up to 45s" } },
            "/api/v1/doctor": { "get": { "summary": "System health & dependency checks" } }
        }
    }))
}

#[derive(Deserialize)]
struct CreateVideoReq {
    url: String,
    num_clips: Option<i32>,
    aspect_ratio: Option<String>,
    translate_language: Option<String>,
    caption_template: Option<String>,
}

async fn list_videos(State(state): State<AppState>) -> Json<Value> {
    let rows: Vec<Task> = sqlx::query_as("SELECT * FROM tasks ORDER BY created_at DESC LIMIT 50")
        .fetch_all(&state.db)
        .await
        .unwrap_or_default();
    let videos: Vec<Value> = rows
        .into_iter()
        .map(|t| json!({"id": t.id, "status": t.status, "progress": t.progress, "title": t.source_title, "url": t.source_url, "created_at": t.created_at}))
        .collect();
    Json(json!({ "videos": videos }))
}

async fn create_video(
    State(state): State<AppState>,
    Json(req): Json<CreateVideoReq>,
) -> Result<(StatusCode, Json<Value>), (StatusCode, Json<Value>)> {
    let task_id = Uuid::new_v4();
    let source_type = if req.url.starts_with("upload://") {
        "upload"
    } else {
        "video_url"
    };
    sqlx::query(
        r#"INSERT INTO tasks
           (id, source_url, source_title, source_type, aspect_ratio, num_clips, font_family, font_size,
            font_color, caption_template, add_subtitles, include_broll, processing_mode,
            cut_long_pauses, pause_threshold_ms, remove_filler_words, filtered_words,
            stt_provider, auto_vertical_reframe, reframe_preset, reframe_frame_skip,
            reframe_layout, speaker_active_switch, split_divider, originality_boost, translate_language)
           VALUES (?,?,?,?,?,?,'THEBOLDFONT',32,'#FFFFFF',?,1,0,'fast',0,900,0,'[]','whisper',1,'talking_head',1,'auto',0,0,'none',?)"#,
    )
    .bind(task_id.to_string())
    .bind(&req.url)
    .bind(&req.url)
    .bind(source_type)
    .bind(req.aspect_ratio.as_deref().unwrap_or("9:16"))
    .bind(req.num_clips.unwrap_or(8).clamp(1, 30))
    .bind(req.caption_template.as_deref().unwrap_or("default"))
    .bind(req.translate_language.as_deref().unwrap_or(""))
    .execute(&state.db)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": e.to_string()}))))?;

    state.job_tx.send(task_id).await.ok();
    Ok((
        StatusCode::CREATED,
        Json(json!({"job_id": task_id, "video_id": task_id, "status": "queued"})),
    ))
}

async fn get_video(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let task: Option<Task> = sqlx::query_as("SELECT * FROM tasks WHERE id = ?")
        .bind(&id)
        .fetch_optional(&state.db)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })?;
    let Some(t) = task else {
        return Err((
            StatusCode::NOT_FOUND,
            Json(json!({"error": "Video not found"})),
        ));
    };
    let clips: Vec<GeneratedClip> =
        sqlx::query_as("SELECT * FROM generated_clips WHERE task_id = ? ORDER BY clip_order ASC")
            .bind(&id)
            .fetch_all(&state.db)
            .await
            .unwrap_or_default();
    Ok(Json(
        json!({"id": t.id, "status": t.status, "progress": t.progress, "title": t.source_title, "clips": clips}),
    ))
}

async fn delete_video(State(state): State<AppState>, Path(id): Path<String>) -> Json<Value> {
    sqlx::query("DELETE FROM tasks WHERE id = ?")
        .bind(&id)
        .execute(&state.db)
        .await
        .ok();
    Json(json!({ "deleted": true, "id": id }))
}

#[derive(Deserialize)]
struct FindMomentsReq {
    query: String,
    limit: Option<usize>,
}

async fn find_moments_route(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<FindMomentsReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    find_moments_service(&state, &id, &req.query, req.limit.unwrap_or(8))
        .await
        .map(Json)
        .map_err(|e| (StatusCode::NOT_FOUND, Json(json!({"error": e}))))
}

async fn summarize_route(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    summarize_service(&state, &id)
        .await
        .map(Json)
        .map_err(|e| (StatusCode::NOT_FOUND, Json(json!({"error": e}))))
}

async fn notes_route(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let s = summarize_service(&state, &id)
        .await
        .map_err(|e| (StatusCode::NOT_FOUND, Json(json!({"error": e}))))?;
    Ok(Json(
        json!({"task_id": id, "notes_markdown": format!("# Notes: {}\n\n{}", s["title"].as_str().unwrap_or("Video"), s["summary_excerpt"].as_str().unwrap_or(""))}),
    ))
}

async fn mind_map_route(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let s = summarize_service(&state, &id)
        .await
        .map_err(|e| (StatusCode::NOT_FOUND, Json(json!({"error": e}))))?;
    let nodes: Vec<Value> = s["highlights"].as_array().cloned().unwrap_or_default();
    Ok(Json(
        json!({"task_id": id, "root": s["title"], "branches": nodes}),
    ))
}

#[derive(Deserialize)]
struct ChatReq {
    question: String,
}

async fn chat_route(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<ChatReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    chat_with_video_service(&state, &id, &req.question)
        .await
        .map(Json)
        .map_err(|e| (StatusCode::NOT_FOUND, Json(json!({"error": e}))))
}

async fn transcript_route(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<HashMap<String, usize>>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let task: Option<Task> = sqlx::query_as("SELECT * FROM tasks WHERE id = ?")
        .bind(&id)
        .fetch_optional(&state.db)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })?;
    let Some(t) = task else {
        return Err((StatusCode::NOT_FOUND, Json(json!({"error": "Not found"}))));
    };
    let text = t.transcript_cache.unwrap_or_default();
    let offset = *q.get("offset_lines").unwrap_or(&0);
    let limit = (*q.get("limit_lines").unwrap_or(&80)).min(200);
    let all_lines: Vec<&str> = text.lines().collect();
    let slice: Vec<&str> = all_lines.iter().skip(offset).take(limit).copied().collect();
    Ok(Json(
        json!({"task_id": id, "total_lines": all_lines.len(), "offset_lines": offset, "lines": slice}),
    ))
}

#[derive(Deserialize)]
struct EnhanceReq {
    speech: Option<bool>,
    video: Option<bool>,
    upscale_2x: Option<bool>,
}

async fn enhance_route(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<EnhanceReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let clips: Vec<GeneratedClip> =
        sqlx::query_as("SELECT * FROM generated_clips WHERE task_id = ?")
            .bind(&id)
            .fetch_all(&state.db)
            .await
            .unwrap_or_default();
    let mut enhanced = 0usize;
    let speech = req.speech.unwrap_or(true);
    let video = req.video.unwrap_or(true);
    let mut af = Vec::new();
    if speech {
        af.push("afftdn=nf=-25,loudnorm=I=-16:TP=-1.5:LRA=11");
    }
    let mut vf = Vec::new();
    if video {
        vf.push("hqdn3d=1.5:1.5:6:6,unsharp=5:5:0.8:5:5:0.0");
    }
    if req.upscale_2x.unwrap_or(false) {
        vf.push("scale=iw*2:ih*2:flags=lanczos");
    }

    for clip in clips {
        let p = std::path::Path::new(&clip.file_path);
        if !p.exists() {
            continue;
        }
        let out = p.with_file_name(format!("enh_{}.mp4", Uuid::new_v4().simple()));
        let mut args = vec!["-y".to_string(), "-i".into(), clip.file_path.clone()];
        if !vf.is_empty() {
            args.extend(["-vf".into(), vf.join(",")]);
        }
        if !af.is_empty() {
            args.extend(["-af".into(), af.join(",")]);
        }
        args.extend([
            "-c:v".into(),
            "libx264".into(),
            "-preset".into(),
            "fast".into(),
            "-crf".into(),
            "18".into(),
            "-c:a".into(),
            "aac".into(),
            out.to_string_lossy().to_string(),
        ]);
        if tokio::process::Command::new("ffmpeg")
            .args(&args)
            .status()
            .await
            .map(|s| s.success())
            .unwrap_or(false)
        {
            sqlx::query("UPDATE generated_clips SET file_path = ?, updated_at = datetime('now') WHERE id = ?")
                .bind(out.to_string_lossy().to_string())
                .bind(&clip.id)
                .execute(&state.db).await.ok();
            enhanced += 1;
        }
    }
    Ok(Json(json!({"task_id": id, "enhanced_clips": enhanced})))
}

async fn get_job_route(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    wait_for_job_service(&state, &id, 1)
        .await
        .map(Json)
        .map_err(|e| (StatusCode::NOT_FOUND, Json(json!({"error": e}))))
}

async fn wait_job_route(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    wait_for_job_service(&state, &id, 45)
        .await
        .map(Json)
        .map_err(|e| (StatusCode::NOT_FOUND, Json(json!({"error": e}))))
}

async fn cancel_job_route(State(state): State<AppState>, Path(id): Path<String>) -> Json<Value> {
    sqlx::query("UPDATE tasks SET cancel_requested = 1, status = 'cancelled' WHERE id = ?")
        .bind(&id)
        .execute(&state.db)
        .await
        .ok();
    Json(json!({"cancelled": true, "job_id": id}))
}

async fn estimate_route(Query(q): Query<HashMap<String, String>>) -> Json<Value> {
    let dur_s: f64 = q
        .get("duration_seconds")
        .and_then(|s| s.parse().ok())
        .unwrap_or(600.0);
    let req_clips: i32 = q.get("num_clips").and_then(|s| s.parse().ok()).unwrap_or(0);
    let quality_mode = q.get("quality_mode").map(|s| s.as_str()).unwrap_or("fast");
    let resolved_clips = if req_clips <= 0 {
        novaclip_worker::pipeline::analyze::resolve_auto_clip_count(dur_s)
    } else {
        req_clips.clamp(1, 30)
    };
    let sched = novaclip_worker::pipeline::perf::get_scheduler().await;
    let est = novaclip_worker::pipeline::perf::estimate_upfront_eta(
        dur_s,
        resolved_clips,
        quality_mode,
        &sched.profile,
    );
    Json(json!({
        "resolved_num_clips": resolved_clips,
        "low_seconds": est.low_seconds,
        "high_seconds": est.high_seconds,
        "first_clip_seconds": est.first_clip_seconds,
        "encoder": sched.profile.selected_encoder,
        "label": novaclip_worker::pipeline::perf::format_eta_text(&est)
    }))
}

async fn resume_job_route(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let uuid = Uuid::parse_str(&id).map_err(|_| {
        (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": "Invalid job ID"})),
        )
    })?;
    sqlx::query(
        "UPDATE tasks SET status = 'queued', cancel_requested = 0, progress = 0 WHERE id = ?",
    )
    .bind(&id)
    .execute(&state.db)
    .await
    .ok();
    state.job_tx.send(uuid).await.ok();
    Ok(Json(json!({"resumed": true, "job_id": id})))
}

async fn signed_download(
    State(state): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> Result<Response, (StatusCode, Json<Value>)> {
    let task_id = q.get("task_id").cloned().unwrap_or_default();
    let clip_id = q.get("clip_id").cloned().unwrap_or_default();
    let exp: i64 = q.get("exp").and_then(|s| s.parse().ok()).unwrap_or(0);
    let sig = q.get("sig").cloned().unwrap_or_default();
    if !verify_export_sig(&task_id, &clip_id, exp, &sig) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({"error": "Expired or invalid signed download URL"})),
        ));
    }
    let clip: Option<GeneratedClip> =
        sqlx::query_as("SELECT * FROM generated_clips WHERE id = ? AND task_id = ?")
            .bind(&clip_id)
            .bind(&task_id)
            .fetch_optional(&state.db)
            .await
            .unwrap_or(None);
    let Some(c) = clip else {
        return Err((
            StatusCode::NOT_FOUND,
            Json(json!({"error": "Clip not found"})),
        ));
    };
    let file = tokio::fs::File::open(&c.file_path)
        .await
        .map_err(|e| (StatusCode::NOT_FOUND, Json(json!({"error": e.to_string()}))))?;
    let stream = tokio_util::io::ReaderStream::new(file);
    let name = crate::routes::clips::meaningful_clip_filename(&c, "mp4");
    Response::builder()
        .header("Content-Type", "video/mp4")
        .header(
            "Content-Disposition",
            format!("attachment; filename=\"{}\"", name),
        )
        .body(axum::body::Body::from_stream(stream))
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })
}

async fn list_agents(State(state): State<AppState>) -> Json<Value> {
    let rows: Vec<(String, String, String, String, i64, Option<String>, String)> = sqlx::query_as(
        "SELECT id, client_name, scope, token_type, revoked, last_used_at, created_at FROM agent_tokens ORDER BY created_at DESC",
    ).fetch_all(&state.db).await.unwrap_or_default();
    let agents: Vec<Value> = rows.into_iter().map(|(id, name, scope, token_type, revoked, last_used, created_at)| {
        json!({"id": id, "client_name": name, "scope": scope, "token_type": token_type, "revoked": revoked != 0, "last_used_at": last_used, "created_at": created_at})
    }).collect();
    Json(json!({ "agents": agents }))
}

async fn revoke_agent(State(state): State<AppState>, Path(id): Path<String>) -> Json<Value> {
    sqlx::query("UPDATE agent_tokens SET revoked = 1 WHERE id = ?")
        .bind(&id)
        .execute(&state.db)
        .await
        .ok();
    Json(json!({ "revoked": true, "id": id }))
}

#[derive(Deserialize)]
struct CreateKeyReq {
    name: String,
    scope: Option<String>,
}

async fn create_api_key(
    State(state): State<AppState>,
    Json(req): Json<CreateKeyReq>,
) -> Json<Value> {
    let id = Uuid::new_v4().to_string();
    let raw_key = format!("fr_key_{}", Uuid::new_v4().simple());
    let scope = req.scope.unwrap_or_else(|| "read clip".into());
    sqlx::query("INSERT INTO agent_tokens (id, client_id, client_name, token_hash, scope, token_type) VALUES (?,?,?,?,?,'api_key')")
        .bind(&id).bind(&id).bind(&req.name).bind(hash_token(&raw_key)).bind(&scope)
        .execute(&state.db).await.ok();
    Json(json!({ "id": id, "name": req.name, "scope": scope, "api_key": raw_key }))
}

async fn list_agent_logs(State(state): State<AppState>) -> Json<Value> {
    let rows: Vec<(i64, Option<String>, String, Option<String>, String, String, String)> = sqlx::query_as(
        "SELECT id, agent_name, tool_name, job_id, scope, status, created_at FROM agent_activity_logs ORDER BY id DESC LIMIT 100",
    ).fetch_all(&state.db).await.unwrap_or_default();
    let logs: Vec<Value> = rows.into_iter().map(|(id, agent_name, tool_name, job_id, scope, status, created_at)| {
        json!({"id": id, "agent_name": agent_name, "tool_name": tool_name, "job_id": job_id, "scope": scope, "status": status, "created_at": created_at})
    }).collect();
    Json(json!({ "logs": logs }))
}

async fn list_webhooks(State(state): State<AppState>) -> Json<Value> {
    let rows: Vec<(String, String, String, i64, String)> = sqlx::query_as(
        "SELECT id, url, events, active, created_at FROM webhooks ORDER BY created_at DESC",
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();
    let hooks: Vec<Value> = rows.into_iter().map(|(id, url, events, active, created_at)| {
        json!({"id": id, "url": url, "events": events, "active": active != 0, "created_at": created_at})
    }).collect();
    Json(json!({ "webhooks": hooks }))
}

#[derive(Deserialize)]
struct CreateWebhookReq {
    url: String,
    secret: Option<String>,
    events: Option<Vec<String>>,
}

async fn create_webhook(
    State(state): State<AppState>,
    Json(req): Json<CreateWebhookReq>,
) -> Json<Value> {
    let id = Uuid::new_v4().to_string();
    let secret = req
        .secret
        .unwrap_or_else(|| format!("whsec_{}", Uuid::new_v4().simple()));
    let enc = novaclip_db::encrypt_secret(&secret);
    let events = req
        .events
        .unwrap_or_else(|| vec!["job.completed".into(), "clip.ready".into()])
        .join(",");
    sqlx::query("INSERT INTO webhooks (id, url, secret_encrypted, events) VALUES (?,?,?,?)")
        .bind(&id)
        .bind(&req.url)
        .bind(&enc)
        .bind(&events)
        .execute(&state.db)
        .await
        .ok();
    Json(json!({ "id": id, "url": req.url, "events": events, "secret": secret }))
}

async fn delete_webhook(State(state): State<AppState>, Path(id): Path<String>) -> Json<Value> {
    sqlx::query("DELETE FROM webhooks WHERE id = ?")
        .bind(&id)
        .execute(&state.db)
        .await
        .ok();
    Json(json!({ "deleted": true, "id": id }))
}

fn install_instructions_md(host: &str) -> String {
    format!(
        r#"# Install & Authorize Framely Plugin (`framely`)

1. **Detect your client** (Claude Code, Codex, Cursor, VS Code, OpenCode, Gemini CLI, Antigravity, Windsurf, Cline, Zed, Kiro).
2. **Check for an existing Framely install** first so you never register duplicate tools.
3. **Prefer installer / plugin > MCP + Skill > MCP only > stdio bridge** (`npx @framely/mcp --server {host}`).
4. **Show the user every file you will create or edit and ask approval before applying changes.** Never run `curl | sh` or disable safety prompts.
5. **Authorize via OAuth 2.1 + PKCE** (`{host}/.well-known/oauth-authorization-server`) or device code, then verify by calling `framely_get_account`.
6. Suggest three starter prompts:
   - "Turn this YouTube link into 8 vertical clips with captions"
   - "Find every moment they talk about pricing in this video"
   - "Summarize this lecture with timestamped notes"

## Manual Client Snippets
- **Claude Code:** `claude mcp add --transport http framely {host}/open/mcp`
- **Codex (`~/.codex/config.toml`):** `[mcp_servers.framely]\nurl = "{host}/open/mcp"`
- **Cursor (`.cursor/mcp.json`):** `{{"mcpServers":{{"framely":{{"url":"{host}/open/mcp"}}}}}}`
- **VS Code (`.vscode/mcp.json`):** `{{"servers":{{"framely":{{"type":"http","url":"{host}/open/mcp"}}}}}}`
- **OpenCode (`opencode.json`):** `{{"mcp":{{"framely":{{"type":"remote","url":"{host}/open/mcp","enabled":true}}}}}}`
- **Gemini CLI (`~/.gemini/settings.json`):** `{{"mcpServers":{{"framely":{{"httpUrl":"{host}/open/mcp"}}}}}}`
"#,
        host = host
    )
}

async fn install_plugin_md(headers: HeaderMap) -> String {
    let host = headers
        .get("host")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("localhost:8000");
    let proto = headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("http");
    install_instructions_md(&format!("{}://{}", proto, host))
}

async fn install_plugin_html(headers: HeaderMap) -> Html<String> {
    let md = install_plugin_md(headers).await;
    Html(format!(
        "<!doctype html><html><head><meta charset='utf-8'><title>Install Framely Plugin</title><style>body{{background:#FBF3E4;color:#0B0D0B;font-family:Inter,sans-serif;max-width:860px;margin:40px auto;padding:0 16px}}pre{{background:#0B0D0B;color:#FBF3E4;padding:16px;overflow:auto}}</style></head><body><pre>{}</pre></body></html>",
        md.replace('&', "&amp;").replace('<', "&lt;")
    ))
}

async fn llms_txt(headers: HeaderMap) -> String {
    install_plugin_md(headers).await
}

async fn agent_manifest(headers: HeaderMap) -> Json<Value> {
    let host = headers
        .get("host")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("localhost:8000");
    let proto = headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("http");
    let base = format!("{}://{}", proto, host);
    Json(json!({
        "name": "framely",
        "version": "1.0.0",
        "mcp_url": format!("{}/open/mcp", base),
        "oauth_metadata": format!("{}/.well-known/oauth-authorization-server", base),
        "install_doc": format!("{}/install-plugin.md", base),
        "skill": "/skills/framely/SKILL.md",
        "stdio_bridge": "npx @framely/mcp"
    }))
}

async fn list_templates_route(State(state): State<AppState>) -> Json<Value> {
    let mut all = novaclip_worker::pipeline::templates::builtin_templates();
    let custom_rows: Vec<(String, String)> =
        sqlx::query_as("SELECT id, definition_json FROM custom_templates ORDER BY created_at DESC")
            .fetch_all(&state.db)
            .await
            .unwrap_or_default();
    for (_cid, def_json) in custom_rows {
        if let Ok(tpl) = serde_json::from_str::<
            novaclip_worker::pipeline::templates::TemplateDefinition,
        >(&def_json)
        {
            all.push(tpl);
        }
    }
    let items: Vec<Value> = all
        .into_iter()
        .map(|t| {
            let mut v = serde_json::to_value(&t).unwrap_or_else(|_| json!({}));
            if let Some(obj) = v.as_object_mut() {
                obj.insert(
                    "preview_mp4_url".into(),
                    json!(format!("/api/v1/templates/{}/preview", t.id)),
                );
                obj.insert(
                    "preview_jpg_url".into(),
                    json!(format!("/api/v1/templates/{}/preview?format=jpg", t.id)),
                );
            }
            v
        })
        .collect();
    Json(json!({ "templates": items, "count": items.len() }))
}

async fn save_template_route(
    State(state): State<AppState>,
    Json(mut tpl): Json<novaclip_worker::pipeline::templates::TemplateDefinition>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if tpl.id.trim().is_empty() {
        tpl.id = format!("custom-{}", &Uuid::new_v4().to_string()[..8]);
    }
    let def_json = serde_json::to_string(&tpl).map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": e.to_string()})),
        )
    })?;
    sqlx::query(
        "INSERT INTO custom_templates (id, name, category, intensity, definition_json) VALUES (?,?,?,?,?)
         ON CONFLICT(id) DO UPDATE SET name=excluded.name, category=excluded.category, definition_json=excluded.definition_json",
    )
    .bind(&tpl.id)
    .bind(&tpl.name)
    .bind(&tpl.category)
    .bind("balanced")
    .bind(&def_json)
    .execute(&state.db)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": e.to_string()}))))?;
    Ok(Json(json!({ "saved": true, "template": tpl })))
}

async fn template_preview_route(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<HashMap<String, String>>,
) -> Result<Response, (StatusCode, Json<Value>)> {
    let intensity = q.get("intensity").map(|s| s.as_str()).unwrap_or("balanced");
    let fmt = q.get("format").map(|s| s.as_str()).unwrap_or("mp4");
    let dir = std::path::PathBuf::from(&state.config.output_dir).join("_template_previews");
    let safe_id: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let mp4_path = dir.join(format!("{}_{}.mp4", safe_id, intensity));
    let jpg_path = dir.join(format!("{}_{}.jpg", safe_id, intensity));

    if !mp4_path.exists() || !jpg_path.exists() {
        let tmp = std::path::PathBuf::from(&state.config.temp_dir).join("tpl_prev");
        novaclip_worker::pipeline::shorts_render::render_template_sample_clip(
            &id, intensity, &mp4_path, &jpg_path, &tmp,
        )
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })?;
    }

    let (target_path, ctype) = if fmt == "jpg" {
        (jpg_path, "image/jpeg")
    } else {
        (mp4_path, "video/mp4")
    };
    let bytes = tokio::fs::read(&target_path)
        .await
        .map_err(|e| (StatusCode::NOT_FOUND, Json(json!({"error": e.to_string()}))))?;
    Response::builder()
        .header("Content-Type", ctype)
        .header("Cache-Control", "public, max-age=3600")
        .body(axum::body::Body::from(bytes))
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })
}

async fn extract_template_lab_route(
    State(state): State<AppState>,
    mut multipart: axum::extract::Multipart,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let tmp_dir = std::path::PathBuf::from(&state.config.temp_dir).join("template_lab");
    tokio::fs::create_dir_all(&tmp_dir).await.ok();
    let mut name = String::from("Reference Style");
    let mut category = String::from("Framely Signature");
    let mut saved_video: Option<std::path::PathBuf> = None;

    while let Some(field) = multipart.next_field().await.map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": format!("Multipart read error: {}", e)})),
        )
    })? {
        let field_name = field.name().unwrap_or("").to_string();
        if field_name == "name" {
            if let Ok(t) = field.text().await {
                if !t.trim().is_empty() {
                    name = t.trim().to_string();
                }
            }
        } else if field_name == "category" {
            if let Ok(t) = field.text().await {
                if !t.trim().is_empty() {
                    category = t.trim().to_string();
                }
            }
        } else if field_name == "file" {
            let fname = field.file_name().unwrap_or("ref.mp4").to_string();
            let ext = std::path::Path::new(&fname)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("mp4");
            let dest = tmp_dir.join(format!("lab_{}.{}", Uuid::new_v4().simple(), ext));
            let bytes = field.bytes().await.map_err(|e| {
                (
                    StatusCode::BAD_REQUEST,
                    Json(json!({"error": format!("Upload stream error: {}", e)})),
                )
            })?;
            tokio::fs::write(&dest, &bytes).await.map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({"error": format!("Temp write error: {}", e)})),
                )
            })?;
            saved_video = Some(dest);
        }
    }

    let Some(ref video_path) = saved_video else {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({"error": "Upload a short reference clip (MP4/MOV) in field 'file'."})),
        ));
    };

    // Measure color & luminance signalstats on 3 sampled frames via ffprobe/ffmpeg (style-only: no frames/logos kept)
    let probe_out = tokio::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height",
            "-show_entries",
            "format=duration",
            "-of",
            "json",
            video_path.to_str().unwrap_or_default(),
        ])
        .output()
        .await
        .ok();
    let probe_json: Value = probe_out
        .and_then(|o| serde_json::from_slice(&o.stdout).ok())
        .unwrap_or_else(|| json!({}));
    let w = probe_json["streams"][0]["width"].as_u64().unwrap_or(1080);
    let h = probe_json["streams"][0]["height"].as_u64().unwrap_or(1920);
    let dur = probe_json["format"]["duration"]
        .as_str()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(10.0);

    let sig_out = tokio::process::Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-ss",
            "0.5",
            "-i",
            video_path.to_str().unwrap_or_default(),
            "-vf",
            "select='eq(n\\,0)+eq(n\\,15)+eq(n\\,30)',signalstats",
            "-frames:v",
            "3",
            "-f",
            "null",
            "-",
        ])
        .output()
        .await
        .ok();
    let stderr_str = sig_out
        .as_ref()
        .map(|o| String::from_utf8_lossy(&o.stderr).to_string())
        .unwrap_or_default();
    let dark_mood = stderr_str.contains("YAVG:4")
        || stderr_str.contains("YAVG:5")
        || stderr_str.contains("YAVG:6");
    let layout = if w > h { "fit" } else { "full" };
    let slug = novaclip_worker::pipeline::shorts_render::slugify_title(&name);
    let tpl_id = format!("lab-{}-{}", slug, &Uuid::new_v4().to_string()[..4]);

    let draft_tpl = novaclip_worker::pipeline::templates::TemplateDefinition {
        id: tpl_id.clone(),
        name: name.clone(),
        category,
        description: format!("Extracted style parameters from {}x{} ({:.1}s) reference — style metadata only, no source frames retained.", w, h, dur),
        font_family: "SpaceGrotesk-Bold".into(),
        font_size: if h >= w { 46 } else { 40 },
        primary_hex: if dark_mood { "#FBF3E4".into() } else { "#FFFFFF".into() },
        highlight_hex: if dark_mood { "#EB64B6".into() } else { "#FFE000".into() },
        stroke_hex: "#0B0D0B".into(),
        caption_animation: if dur < 15.0 { "bounce".into() } else { "karaoke_pop".into() },
        words_per_line: 3,
        position_y_frac: 0.74,
        default_layout: layout.into(),
        color_grade: if dark_mood { "cinematic".into() } else { "vivid".into() },
        zoom_punch: true,
        fade_transitions: true,
        progress_bar: true,
        hook_card: true,
        lower_third: false,
        music_mood: "upbeat".into(),
        sfx_cue: "pop".into(),
        trim_silences: false,
        supports_rich_overlay: true,
    };

    let def_json = serde_json::to_string(&draft_tpl).unwrap_or_else(|_| "{}".into());
    sqlx::query("INSERT INTO custom_templates (id, name, category, intensity, definition_json) VALUES (?,?,?,?,?)")
        .bind(&draft_tpl.id)
        .bind(&draft_tpl.name)
        .bind(&draft_tpl.category)
        .bind("balanced")
        .bind(&def_json)
        .execute(&state.db)
        .await
        .ok();

    let _ = tokio::fs::remove_file(video_path).await;
    Ok(Json(json!({
        "template": draft_tpl,
        "preview_mp4_url": format!("/api/v1/templates/{}/preview", tpl_id),
        "preview_jpg_url": format!("/api/v1/templates/{}/preview?format=jpg", tpl_id),
        "rights_note": "Framely extracted typography, pacing, color grade, and motion style only. Reference footage was removed and never redistributed."
    })))
}

#[derive(Deserialize)]
struct BrandKitReq {
    font_family: Option<String>,
    lower_third_name: Option<String>,
}

#[derive(Deserialize)]
struct BulkEditReq {
    template_id: Option<String>,
    intensity: Option<String>,
    let_ai_choose: Option<bool>,
    brand_kit: Option<BrandKitReq>,
    clip_ids: Option<Vec<String>>,
}

fn resolve_cached_source_for_clip(
    state: &AppState,
    task: &Task,
    clip: &GeneratedClip,
) -> (std::path::PathBuf, f64) {
    let url_p = std::path::PathBuf::from(&task.source_url);
    if url_p.exists()
        && std::fs::metadata(&url_p)
            .map(|m| m.len() > 20_000)
            .unwrap_or(false)
    {
        return (url_p, 0.0);
    }
    if let Some(cached) =
        novaclip_worker::pipeline::perf::cache_lookup(&task.source_url, "full_source", None, "mp4")
            .or_else(|| {
                novaclip_worker::pipeline::perf::cache_lookup(
                    &task.source_url,
                    "full_src",
                    None,
                    "mp4",
                )
            })
            .or_else(|| {
                novaclip_worker::pipeline::perf::cache_lookup(&task.source_url, "full", None, "mp4")
            })
    {
        if cached.exists() {
            return (cached, 0.0);
        }
    }
    let temp_src = std::path::PathBuf::from(&state.config.temp_dir).join("source.mp4");
    if temp_src.exists() {
        return (temp_src, 0.0);
    }
    (
        std::path::PathBuf::from(&clip.file_path),
        crate::routes::brain_mcp::parse_ts(&clip.start_time),
    )
}

/// LEGACY: mutates EditPlan and calls `shorts_render::render_single_pass_clip` directly.
/// Scheduled to emit non-destructive `TimelineOp` batches across clips in WP4.
async fn bulk_edit_route(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<BulkEditReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let (task, tr) = crate::routes::brain_mcp::load_video_words(&state, &id)
        .await
        .map_err(|e| (StatusCode::NOT_FOUND, Json(json!({"error": e}))))?;
    let all_clips: Vec<GeneratedClip> =
        sqlx::query_as("SELECT * FROM generated_clips WHERE task_id = ? ORDER BY clip_order ASC")
            .bind(&id)
            .fetch_all(&state.db)
            .await
            .unwrap_or_default();

    let target_clips: Vec<GeneratedClip> = match req.clip_ids {
        Some(ref ids) if !ids.is_empty() => all_clips
            .into_iter()
            .filter(|c| ids.contains(&c.id))
            .collect(),
        _ => all_clips,
    };
    if target_clips.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({"error": "No matching clips found"})),
        ));
    }

    let intensity = req.intensity.clone().unwrap_or_else(|| "balanced".into());
    let base_tpl_id = req
        .template_id
        .clone()
        .unwrap_or_else(|| "framely-brutal-pink".into());
    let ai_picks = [
        "bold-pop",
        "framely-brutal-pink",
        "podcast-duo-clean",
        "editorial-clean",
        "headline-ticker",
        "gaming-rage-pop",
    ];
    let let_ai = req.let_ai_choose.unwrap_or(false);

    let out_dir = std::path::PathBuf::from(&state.config.output_dir).join(&id);
    let tmp_dir = std::path::PathBuf::from(&state.config.temp_dir).join("bulk_edit");
    tokio::fs::create_dir_all(&out_dir).await.ok();
    tokio::fs::create_dir_all(&tmp_dir).await.ok();

    let mut updated = Vec::new();
    for (i, clip) in target_clips.iter().enumerate() {
        let chosen_tpl_id = if let_ai {
            ai_picks[i % ai_picks.len()].to_string()
        } else {
            base_tpl_id.clone()
        };
        let tpl_def = novaclip_worker::pipeline::templates::resolve_template_with_intensity(
            &chosen_tpl_id,
            &intensity,
        );
        let plan = novaclip_worker::pipeline::templates::EditPlan {
            template_id: tpl_def.id.clone(),
            intensity: intensity.clone(),
            hook_text: clip.hook_title.clone(),
            lower_third_name: req
                .brand_kit
                .as_ref()
                .and_then(|b| b.lower_third_name.clone()),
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

        // Snapshot prior EditPlan for Undo
        let prev_ver: i32 = sqlx::query_scalar(
            "SELECT COALESCE(MAX(version), 0) FROM clip_edit_versions WHERE clip_id = ?",
        )
        .bind(&clip.id)
        .fetch_one(&state.db)
        .await
        .unwrap_or(0);
        let prev_json: Option<String> =
            sqlx::query_scalar("SELECT edit_plan_json FROM generated_clips WHERE id = ?")
                .bind(&clip.id)
                .fetch_optional(&state.db)
                .await
                .ok()
                .flatten()
                .flatten();
        sqlx::query("INSERT INTO clip_edit_versions (id, clip_id, task_id, version, edit_plan_json, template_id, intensity) VALUES (?,?,?,?,?,?,?)")
            .bind(Uuid::new_v4().to_string())
            .bind(&clip.id)
            .bind(&id)
            .bind(prev_ver + 1)
            .bind(prev_json.as_deref().unwrap_or("{}"))
            .bind(&clip.template_id)
            .bind(&intensity)
            .execute(&state.db)
            .await
            .ok();

        let s = crate::routes::brain_mcp::parse_ts(&clip.start_time);
        let e = crate::routes::brain_mcp::parse_ts(&clip.end_time);
        let (src_path, local_off) = resolve_cached_source_for_clip(&state, &task, clip);
        let using_clip_itself =
            local_off > 0.0 && src_path == std::path::PathBuf::from(&clip.file_path);

        let font_fam = req
            .brand_kit
            .as_ref()
            .and_then(|b| b.font_family.clone())
            .unwrap_or_else(|| tpl_def.font_family.clone());
        let opts = novaclip_worker::pipeline::shorts_render::ShortsRenderOptions {
            clip_id: clip.id.clone(),
            task_id: id.clone(),
            start: s,
            end: e,
            title: clip
                .hook_title
                .clone()
                .unwrap_or_else(|| format!("Clip {}", i + 1)),
            score: clip.virality_score,
            clip_order: (clip.clip_order.max(0) as usize) + 1,
            ratio: task.aspect_ratio.clone(),
            layout: tpl_def.default_layout.clone(),
            caption_style: tpl_def.id.clone(),
            font_family: font_fam,
            font_size: tpl_def.font_size,
            hook_text: clip.hook_title.clone(),
            trim_silences: tpl_def.trim_silences,
            denoise_audio: true,
            watermark_path: None,
            segments: None,
        };
        let sched = novaclip_worker::pipeline::perf::get_scheduler().await;
        let pass = novaclip_worker::pipeline::shorts_render::FastPassConfig {
            draft: false,
            local_offset: if using_clip_itself { s } else { 0.0 },
            encoder: sched.profile.selected_encoder.clone(),
            threads: sched.profile.ffmpeg_threads_per_job,
            run_qa: false,
            zoom_punch: tpl_def.zoom_punch,
            fade_transitions: tpl_def.fade_transitions,
            progress_bar: tpl_def.progress_bar,
            color_grade: tpl_def.color_grade.clone(),
            edit_plan: Some(plan.clone()),
        };

        if let Ok((new_mp4, _)) = novaclip_worker::pipeline::shorts_render::render_single_pass_clip(
            &src_path, &out_dir, &tmp_dir, &tr.words, &opts, &pass,
        )
        .await
        {
            let plan_json = serde_json::to_string(&plan).unwrap_or_else(|_| "{}".into());
            let fname = new_mp4
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            sqlx::query(
                "UPDATE generated_clips SET file_path = ?, filename = ?, template_id = ?, edit_plan_json = ?, render_status = 'final', updated_at = datetime('now') WHERE id = ?",
            )
            .bind(new_mp4.to_str().unwrap_or_default())
            .bind(&fname)
            .bind(&tpl_def.id)
            .bind(&plan_json)
            .bind(&clip.id)
            .execute(&state.db)
            .await
            .ok();
            updated.push(
                json!({ "clip_id": clip.id, "template_id": tpl_def.id, "intensity": intensity }),
            );
        }
    }

    Ok(Json(json!({
        "task_id": id,
        "updated_count": updated.len(),
        "clips": updated,
        "reused_cached_source": true
    })))
}

async fn undo_clip_edit_route(
    State(state): State<AppState>,
    Path((id, clip_id)): Path<(String, String)>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let prev: Option<(String, i32, String, String, String)> = sqlx::query_as(
        "SELECT id, version, edit_plan_json, template_id, intensity FROM clip_edit_versions WHERE clip_id = ? AND task_id = ? AND undone = 0 ORDER BY version DESC LIMIT 1",
    )
    .bind(&clip_id)
    .bind(&id)
    .fetch_optional(&state.db)
    .await
    .unwrap_or(None);

    let Some((ver_id, ver_num, prev_json, prev_tpl, prev_intensity)) = prev else {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({"error": "Nothing to undo for this clip"})),
        ));
    };

    sqlx::query("UPDATE clip_edit_versions SET undone = 1 WHERE id = ?")
        .bind(&ver_id)
        .execute(&state.db)
        .await
        .ok();
    sqlx::query(
        "UPDATE generated_clips SET template_id = ?, edit_plan_json = ?, updated_at = datetime('now') WHERE id = ?",
    )
    .bind(&prev_tpl)
    .bind(&prev_json)
    .bind(&clip_id)
    .execute(&state.db)
    .await
    .ok();

    Ok(Json(json!({
        "undone": true,
        "version": ver_num,
        "restored_template_id": prev_tpl,
        "restored_intensity": prev_intensity
    })))
}

#[derive(Deserialize)]
struct PreviewFrameReq {
    at_offset_sec: Option<f64>,
    template_id: Option<String>,
    intensity: Option<String>,
}

async fn preview_clip_frame_route(
    State(state): State<AppState>,
    Path((id, clip_id)): Path<(String, String)>,
    Json(req): Json<PreviewFrameReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    use base64::Engine;
    let (task, tr) = crate::routes::brain_mcp::load_video_words(&state, &id)
        .await
        .map_err(|e| (StatusCode::NOT_FOUND, Json(json!({"error": e}))))?;
    let clip: GeneratedClip =
        sqlx::query_as("SELECT * FROM generated_clips WHERE id = ? AND task_id = ?")
            .bind(&clip_id)
            .bind(&id)
            .fetch_optional(&state.db)
            .await
            .unwrap_or(None)
            .ok_or_else(|| {
                (
                    StatusCode::NOT_FOUND,
                    Json(json!({"error": "Clip not found"})),
                )
            })?;

    let tpl_id = req.template_id.unwrap_or_else(|| clip.template_id.clone());
    let intensity = req.intensity.unwrap_or_else(|| "balanced".into());
    let tpl_def =
        novaclip_worker::pipeline::templates::resolve_template_with_intensity(&tpl_id, &intensity);
    let plan = novaclip_worker::pipeline::templates::EditPlan {
        template_id: tpl_def.id.clone(),
        intensity: intensity.clone(),
        hook_text: clip.hook_title.clone(),
        lower_third_name: None,
        emphasis_words: Vec::new(),
        zoom_cues: Vec::new(),
        sfx_cues: Vec::new(),
        broll_queries: Vec::new(),
        music_mood: Some(tpl_def.music_mood.clone()),
        transition: None,
        color_grade: Some(tpl_def.color_grade.clone()),
        profanity_mask: false,
        trim_silences: false,
        auto_emoji: false,
        progress_bar: Some(tpl_def.progress_bar),
    };

    let s = crate::routes::brain_mcp::parse_ts(&clip.start_time);
    let e = crate::routes::brain_mcp::parse_ts(&clip.end_time);
    let (src_path, local_off) = resolve_cached_source_for_clip(&state, &task, &clip);
    let using_clip_itself =
        local_off > 0.0 && src_path == std::path::PathBuf::from(&clip.file_path);

    let tmp_dir = std::path::PathBuf::from(&state.config.temp_dir).join("preview_frames");
    let out_jpg = tmp_dir.join(format!("pf_{}_{}.jpg", clip_id, tpl_def.id));
    let opts = novaclip_worker::pipeline::shorts_render::ShortsRenderOptions {
        clip_id: clip.id.clone(),
        task_id: id.clone(),
        start: s,
        end: e,
        title: clip.hook_title.clone().unwrap_or_default(),
        score: clip.virality_score,
        clip_order: (clip.clip_order.max(0) as usize) + 1,
        ratio: task.aspect_ratio.clone(),
        layout: tpl_def.default_layout.clone(),
        caption_style: tpl_def.id.clone(),
        font_family: tpl_def.font_family.clone(),
        font_size: tpl_def.font_size,
        hook_text: clip.hook_title.clone(),
        trim_silences: false,
        denoise_audio: false,
        watermark_path: None,
        segments: None,
    };
    let pass = novaclip_worker::pipeline::shorts_render::FastPassConfig {
        draft: false,
        local_offset: if using_clip_itself { s } else { 0.0 },
        encoder: "libx264".into(),
        threads: 2,
        run_qa: false,
        zoom_punch: tpl_def.zoom_punch,
        fade_transitions: false,
        progress_bar: tpl_def.progress_bar,
        color_grade: tpl_def.color_grade.clone(),
        edit_plan: Some(plan),
    };
    novaclip_worker::pipeline::shorts_render::render_exact_preview_frame(
        &src_path,
        &out_jpg,
        &tmp_dir,
        s,
        clip.duration.max(1.0),
        req.at_offset_sec.unwrap_or(1.2),
        &tr.words,
        &opts,
        &pass,
    )
    .await
    .map_err(|err| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": err.to_string()})),
        )
    })?;

    let bytes = tokio::fs::read(&out_jpg).await.map_err(|err| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": err.to_string()})),
        )
    })?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Ok(Json(json!({
        "data_url": format!("data:image/jpeg;base64,{}", b64),
        "template_id": tpl_def.id,
        "intensity": intensity
    })))
}

fn mask_key_hint(raw: &str) -> String {
    let t = raw.trim();
    if t.len() <= 8 {
        if t.is_empty() {
            return String::new();
        }
        return "***".into();
    }
    format!("{}...{}", &t[..4], &t[t.len() - 4..])
}

async fn load_provider_config_by_id(
    state: &AppState,
    provider_id: &str,
) -> Option<novaclip_worker::pipeline::llm_gateway::ProviderConfig> {
    let row: Option<(String, String, String, String, Option<String>, String, String)> = sqlx::query_as(
        "SELECT id, kind, label, base_url, encrypted_api_key, default_model, custom_headers_json FROM llm_providers WHERE id = ?",
    )
    .bind(provider_id)
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten();

    row.map(
        |(id, kind, label, base_url, enc_key, model, headers_json)| {
            let api_key = enc_key
                .as_deref()
                .and_then(novaclip_db::decrypt_secret)
                .unwrap_or_default();
            let custom_headers: HashMap<String, String> =
                serde_json::from_str(&headers_json).unwrap_or_default();
            novaclip_worker::pipeline::llm_gateway::ProviderConfig {
                id,
                kind,
                label,
                base_url,
                api_key,
                model,
                custom_headers,
            }
        },
    )
}

async fn list_ai_providers_route(State(state): State<AppState>) -> Json<Value> {
    let rows: Vec<(String, String, String, String, Option<String>, String, Option<String>, String, String, i32)> =
        sqlx::query_as(
            "SELECT id, kind, label, base_url, encrypted_api_key, default_model, vision_model, capabilities_json, custom_headers_json, enabled FROM llm_providers ORDER BY created_at DESC",
        )
        .fetch_all(&state.db)
        .await
        .unwrap_or_default();

    let saved: Vec<Value> = rows
        .into_iter()
        .map(|(id, kind, label, base_url, enc_key, default_model, vision_model, caps_j, headers_j, enabled)| {
            let dec = enc_key.as_deref().and_then(novaclip_db::decrypt_secret).unwrap_or_default();
            let has_key = !dec.trim().is_empty();
            json!({
                "id": id,
                "kind": kind,
                "label": label,
                "base_url": base_url,
                "has_key": has_key,
                "key_hint": if has_key { mask_key_hint(&dec) } else { "".into() },
                "default_model": default_model,
                "vision_model": vision_model,
                "capabilities": serde_json::from_str::<Value>(&caps_j).unwrap_or_else(|_| json!({})),
                "custom_headers": serde_json::from_str::<Value>(&headers_j).unwrap_or_else(|_| json!({})),
                "enabled": enabled != 0,
            })
        })
        .collect();

    let settings = load_ai_settings_map(&state).await;
    Json(json!({
        "presets": novaclip_worker::pipeline::llm_gateway::builtin_provider_presets(),
        "providers": saved,
        "settings": settings,
        "storage_note": "API keys are encrypted at rest locally and never leave your machine except directly to the provider endpoint you select."
    }))
}

#[derive(Deserialize)]
struct SaveProviderReq {
    id: Option<String>,
    kind: String,
    label: String,
    base_url: String,
    api_key: Option<String>,
    default_model: String,
    vision_model: Option<String>,
    custom_headers: Option<HashMap<String, String>>,
    enabled: Option<bool>,
}

async fn save_ai_provider_route(
    State(state): State<AppState>,
    Json(req): Json<SaveProviderReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let pid = req
        .id
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("prov-{}", &Uuid::new_v4().to_string()[..8]));
    let existing_enc: Option<String> =
        sqlx::query_scalar("SELECT encrypted_api_key FROM llm_providers WHERE id = ?")
            .bind(&pid)
            .fetch_optional(&state.db)
            .await
            .ok()
            .flatten()
            .flatten();

    let new_enc = match req.api_key.as_deref().map(str::trim) {
        Some(k) if !k.is_empty() => Some(novaclip_db::encrypt_secret(k)),
        _ => existing_enc,
    };

    let caps = novaclip_worker::pipeline::llm_gateway::infer_model_capabilities(&req.default_model);
    let caps_json = serde_json::to_string(&caps).unwrap_or_else(|_| "{}".into());
    let headers_json = serde_json::to_string(&req.custom_headers.unwrap_or_default())
        .unwrap_or_else(|_| "{}".into());
    let enabled = if req.enabled.unwrap_or(true) {
        1i32
    } else {
        0i32
    };

    sqlx::query(
        "INSERT INTO llm_providers (id, kind, label, base_url, encrypted_api_key, default_model, vision_model, capabilities_json, custom_headers_json, enabled, updated_at)
         VALUES (?,?,?,?,?,?,?,?,?,?,datetime('now'))
         ON CONFLICT(id) DO UPDATE SET
            kind=excluded.kind, label=excluded.label, base_url=excluded.base_url,
            encrypted_api_key=COALESCE(excluded.encrypted_api_key, llm_providers.encrypted_api_key),
            default_model=excluded.default_model, vision_model=excluded.vision_model,
            capabilities_json=excluded.capabilities_json, custom_headers_json=excluded.custom_headers_json,
            enabled=excluded.enabled, updated_at=datetime('now')",
    )
    .bind(&pid)
    .bind(&req.kind)
    .bind(&req.label)
    .bind(&req.base_url)
    .bind(&new_enc)
    .bind(&req.default_model)
    .bind(&req.vision_model)
    .bind(&caps_json)
    .bind(&headers_json)
    .bind(enabled)
    .execute(&state.db)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": e.to_string()}))))?;

    let has_key = new_enc
        .as_deref()
        .and_then(novaclip_db::decrypt_secret)
        .map(|s| !s.is_empty())
        .unwrap_or(false);
    Ok(Json(json!({
        "saved": true,
        "provider": {
            "id": pid,
            "kind": req.kind,
            "label": req.label,
            "base_url": req.base_url,
            "default_model": req.default_model,
            "vision_model": req.vision_model,
            "has_key": has_key,
            "capabilities": caps
        }
    })))
}

async fn delete_ai_provider_route(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Json<Value> {
    sqlx::query("DELETE FROM llm_providers WHERE id = ?")
        .bind(&id)
        .execute(&state.db)
        .await
        .ok();
    Json(json!({ "deleted": true, "id": id }))
}

#[derive(Deserialize)]
struct ProviderProbeReq {
    provider_id: Option<String>,
    kind: Option<String>,
    base_url: Option<String>,
    api_key: Option<String>,
    model: Option<String>,
    custom_headers: Option<HashMap<String, String>>,
}

async fn resolve_probe_config(
    state: &AppState,
    req: ProviderProbeReq,
) -> Result<novaclip_worker::pipeline::llm_gateway::ProviderConfig, String> {
    if let Some(ref pid) = req.provider_id {
        if let Some(mut cfg) = load_provider_config_by_id(state, pid).await {
            if let Some(m) = req.model.filter(|s| !s.is_empty()) {
                cfg.model = m;
            }
            if let Some(k) = req.api_key.filter(|s| !s.is_empty()) {
                cfg.api_key = k;
            }
            if let Some(u) = req.base_url.filter(|s| !s.is_empty()) {
                cfg.base_url = u;
            }
            return Ok(cfg);
        }
    }
    Ok(novaclip_worker::pipeline::llm_gateway::ProviderConfig {
        id: "ad-hoc".into(),
        kind: req.kind.unwrap_or_else(|| "openai_compatible".into()),
        label: "Custom".into(),
        base_url: req
            .base_url
            .ok_or_else(|| "base_url required".to_string())?,
        api_key: req.api_key.unwrap_or_default(),
        model: req.model.unwrap_or_else(|| "gpt-4o-mini".into()),
        custom_headers: req.custom_headers.unwrap_or_default(),
    })
}

async fn fetch_ai_models_route(
    State(state): State<AppState>,
    Json(req): Json<ProviderProbeReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let cfg = resolve_probe_config(&state, req)
        .await
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(json!({"error": e}))))?;
    let models = novaclip_worker::pipeline::llm_gateway::fetch_provider_models(&cfg)
        .await
        .map_err(|e| {
            let safe = novaclip_worker::pipeline::llm_gateway::redact_secrets(
                &e.to_string(),
                &[&cfg.api_key],
            );
            (StatusCode::BAD_GATEWAY, Json(json!({"error": safe})))
        })?;
    Ok(Json(json!({ "models": models, "count": models.len() })))
}

async fn test_ai_provider_route(
    State(state): State<AppState>,
    Json(req): Json<ProviderProbeReq>,
) -> Json<Value> {
    let Ok(cfg) = resolve_probe_config(&state, req).await else {
        return Json(json!({"ok": false, "error": "Missing provider configuration"}));
    };
    let res = novaclip_worker::pipeline::llm_gateway::test_provider_connection(&cfg).await;
    Json(serde_json::to_value(res).unwrap_or_else(|_| json!({"ok": false})))
}

async fn load_ai_settings_map(state: &AppState) -> Value {
    let rows: Vec<(String, String)> = sqlx::query_as("SELECT key, value_json FROM ai_settings")
        .fetch_all(&state.db)
        .await
        .unwrap_or_default();
    let mut map = serde_json::Map::new();
    for (k, vj) in rows {
        if k.ends_with("_secret") {
            let decrypted_nonempty = serde_json::from_str::<String>(&vj)
                .ok()
                .and_then(|s| novaclip_db::decrypt_secret(&s))
                .map(|s| !s.is_empty())
                .unwrap_or(false);
            map.insert(
                format!("has_{}", k.trim_end_matches("_secret")),
                json!(decrypted_nonempty),
            );
            continue;
        }
        if let Ok(v) = serde_json::from_str::<Value>(&vj) {
            map.insert(k, v);
        }
    }
    Value::Object(map)
}

async fn get_ai_settings_route(State(state): State<AppState>) -> Json<Value> {
    Json(load_ai_settings_map(&state).await)
}

async fn save_ai_settings_route(
    State(state): State<AppState>,
    Json(payload): Json<serde_json::Map<String, Value>>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    for (k, v) in payload {
        let store_val = if k.ends_with("_secret") {
            let raw = v.as_str().unwrap_or("");
            if raw.trim().is_empty() {
                continue;
            }
            json!(novaclip_db::encrypt_secret(raw.trim())).to_string()
        } else {
            v.to_string()
        };
        sqlx::query(
            "INSERT INTO ai_settings (key, value_json, updated_at) VALUES (?,?,datetime('now'))
             ON CONFLICT(key) DO UPDATE SET value_json=excluded.value_json, updated_at=datetime('now')",
        )
        .bind(&k)
        .bind(&store_val)
        .execute(&state.db)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": e.to_string()}))))?;
    }
    Ok(Json(
        json!({ "saved": true, "settings": load_ai_settings_map(&state).await }),
    ))
}

#[derive(Deserialize)]
struct AiCompleteReq {
    provider_id: Option<String>,
    model: Option<String>,
    system_prompt: String,
    user_prompt: String,
    required_keys: Option<Vec<String>>,
    use_cache: Option<bool>,
}

async fn ai_complete_route(
    State(state): State<AppState>,
    Json(req): Json<AiCompleteReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let settings = load_ai_settings_map(&state).await;
    let resolved_pid = req
        .provider_id
        .clone()
        .or_else(|| settings["brain_provider_id"].as_str().map(str::to_string))
        .unwrap_or_else(|| "auto".into());
    let mut cfg = if resolved_pid != "auto" {
        load_provider_config_by_id(&state, &resolved_pid)
            .await
            .ok_or_else(|| {
                (
                    StatusCode::NOT_FOUND,
                    Json(json!({"error": "Configured AI provider not found"})),
                )
            })?
    } else {
        // Auto resolves first enabled saved provider cleanly
        let first_id: Option<String> = sqlx::query_scalar(
            "SELECT id FROM llm_providers WHERE enabled = 1 ORDER BY updated_at DESC LIMIT 1",
        )
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten();
        let pid = first_id.ok_or_else(|| {
            (
                StatusCode::BAD_REQUEST,
                Json(json!({"error": "No AI provider configured"})),
            )
        })?;
        load_provider_config_by_id(&state, &pid)
            .await
            .ok_or_else(|| {
                (
                    StatusCode::NOT_FOUND,
                    Json(json!({"error": "Provider load error"})),
                )
            })?
    };
    if let Some(m) = req.model.filter(|s| !s.is_empty()) {
        cfg.model = m;
    }

    let hash = novaclip_worker::pipeline::llm_gateway::prompt_cache_key(
        &cfg.id,
        &cfg.model,
        &req.system_prompt,
        &req.user_prompt,
    );
    if req.use_cache.unwrap_or(true) {
        let cached: Option<String> = sqlx::query_scalar(
            "SELECT response_json FROM llm_response_cache WHERE prompt_hash = ?",
        )
        .bind(&hash)
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten();
        if let Some(cj) = cached {
            if let Ok(parsed) = serde_json::from_str::<Value>(&cj) {
                return Ok(Json(
                    json!({ "ok": true, "cached": true, "provider_id": cfg.id, "model": cfg.model, "result": parsed }),
                ));
            }
        }
    }

    let req_keys: Vec<String> = req.required_keys.unwrap_or_default();
    let req_refs: Vec<&str> = req_keys.iter().map(|s| s.as_str()).collect();
    let val = novaclip_worker::pipeline::llm_gateway::complete_structured_json(
        &cfg,
        &req.system_prompt,
        &req.user_prompt,
        &req_refs,
    )
    .await
    .map_err(|e| {
        let safe =
            novaclip_worker::pipeline::llm_gateway::redact_secrets(&e.to_string(), &[&cfg.api_key]);
        (StatusCode::BAD_GATEWAY, Json(json!({"error": safe})))
    })?;

    sqlx::query("INSERT OR REPLACE INTO llm_response_cache (prompt_hash, provider_id, model, response_json) VALUES (?,?,?,?)")
        .bind(&hash)
        .bind(&cfg.id)
        .bind(&cfg.model)
        .bind(val.to_string())
        .execute(&state.db)
        .await
        .ok();

    Ok(Json(
        json!({ "ok": true, "cached": false, "provider_id": cfg.id, "model": cfg.model, "result": val }),
    ))
}

#[derive(Deserialize)]
struct ClipFeedbackReq {
    thumb: i32,
    reason: Option<String>,
}

async fn clip_feedback_route(
    State(state): State<AppState>,
    Path((id, clip_id)): Path<(String, String)>,
    Json(req): Json<ClipFeedbackReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let thumb_val = if req.thumb >= 0 { 1 } else { -1 };
    sqlx::query(
        "INSERT INTO clip_feedback (id, clip_id, task_id, thumb, reason) VALUES (?,?,?,?,?)",
    )
    .bind(Uuid::new_v4().to_string())
    .bind(&clip_id)
    .bind(&id)
    .bind(thumb_val)
    .bind(req.reason.as_deref())
    .execute(&state.db)
    .await
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
    })?;
    Ok(Json(
        json!({ "saved": true, "clip_id": clip_id, "thumb": thumb_val }),
    ))
}

#[derive(Deserialize)]
struct StoryEditReq {
    hook_text: Option<String>,
    hook_technique: Option<String>,
    outro_type: Option<String>,
}

async fn story_edit_clip_route(
    State(state): State<AppState>,
    Path((id, clip_id)): Path<(String, String)>,
    Json(req): Json<StoryEditReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let clip: GeneratedClip =
        sqlx::query_as("SELECT * FROM generated_clips WHERE id = ? AND task_id = ?")
            .bind(&clip_id)
            .bind(&id)
            .fetch_optional(&state.db)
            .await
            .unwrap_or(None)
            .ok_or_else(|| {
                (
                    StatusCode::NOT_FOUND,
                    Json(json!({"error": "Clip not found"})),
                )
            })?;

    let mut bp_val: Value = clip
        .blueprint_json
        .as_deref()
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_else(|| json!({}));

    let new_hook = req
        .hook_text
        .clone()
        .or_else(|| clip.hook_title.clone())
        .unwrap_or_default();
    let new_tech = req
        .hook_technique
        .clone()
        .or_else(|| clip.hook_technique.clone())
        .unwrap_or_else(|| "hook_card".into());
    let new_outro = req
        .outro_type
        .clone()
        .or_else(|| clip.outro_type.clone())
        .unwrap_or_else(|| "natural".into());

    if let Some(obj) = bp_val.as_object_mut() {
        let mut h = obj
            .get("hook")
            .and_then(|v| v.as_object())
            .cloned()
            .unwrap_or_default();
        h.insert("text".into(), json!(new_hook));
        h.insert("technique".into(), json!(new_tech));
        obj.insert("hook".into(), Value::Object(h));
        let mut o = obj
            .get("outro")
            .and_then(|v| v.as_object())
            .cloned()
            .unwrap_or_default();
        o.insert("type".into(), json!(new_outro));
        obj.insert("outro".into(), Value::Object(o));
    }
    let bp_str = serde_json::to_string(&bp_val).unwrap_or_else(|_| "{}".into());

    sqlx::query(
        "UPDATE generated_clips SET hook_title = ?, hook_technique = ?, outro_type = ?, blueprint_json = ?, updated_at = datetime('now') WHERE id = ?",
    )
    .bind(&new_hook)
    .bind(&new_tech)
    .bind(&new_outro)
    .bind(&bp_str)
    .bind(&clip_id)
    .execute(&state.db)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": e.to_string()}))))?;

    // Re-render cleanly from cached source if available
    let _ = bulk_edit_route(
        State(state.clone()),
        Path(id),
        Json(BulkEditReq {
            template_id: Some(clip.template_id.clone()),
            intensity: Some("balanced".into()),
            let_ai_choose: Some(false),
            brand_kit: None,
            clip_ids: Some(vec![clip_id.clone()]),
        }),
    )
    .await;

    Ok(Json(json!({
        "updated": true,
        "clip_id": clip_id,
        "hook_title": new_hook,
        "hook_technique": new_tech,
        "outro_type": new_outro
    })))
}

async fn show_relaxed_clips_route(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let (task, tr) = crate::routes::brain_mcp::load_video_words(&state, &id)
        .await
        .map_err(|e| (StatusCode::NOT_FOUND, Json(json!({"error": e}))))?;
    let sents = novaclip_worker::pipeline::story::build_sentences(&tr.words);
    let dig = novaclip_worker::pipeline::story::build_video_digest(
        &sents,
        tr.duration,
        task.source_title.as_deref(),
    );
    let cands = novaclip_worker::pipeline::story::generate_story_candidates(
        &sents,
        &dig,
        task.num_clips.max(6) as usize,
    );
    let (relaxed, _) = novaclip_worker::pipeline::story::select_story_blueprints(
        cands,
        tr.duration,
        task.num_clips.max(6) as usize,
        true,
    );

    let items: Vec<Value> = relaxed
        .into_iter()
        .map(|bp| {
            json!({
                "sentence_start_id": bp.sentence_start_id,
                "sentence_end_id": bp.sentence_end_id,
                "start_time": bp.start_time,
                "end_time": bp.end_time,
                "duration": bp.duration,
                "title": bp.title,
                "overall": bp.scores.overall,
                "fatal_flaws": bp.fatal_flaws,
                "why_it_works": bp.why_it_works,
                "transcript_text": bp.transcript_text,
            })
        })
        .collect();
    Ok(Json(json!({ "task_id": id, "relaxed_candidates": items })))
}
