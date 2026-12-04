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
    let expected: String = mac.finalize().into_bytes().iter().map(|b| format!("{:02x}", b)).collect();
    expected == sig
}

/// Service-layer moment finder over transcript (token-efficient, grounded timestamps).
pub async fn find_moments_service(state: &AppState, task_id: &str, query: &str, limit: usize) -> Result<Value, String> {
    let task: Option<Task> = sqlx::query_as("SELECT * FROM tasks WHERE id = ?")
        .bind(task_id)
        .fetch_optional(&state.db)
        .await
        .map_err(|e| e.to_string())?;
    let task = task.ok_or_else(|| "Video/task not found".to_string())?;
    let transcript = task.transcript_cache.unwrap_or_default();
    if transcript.trim().is_empty() {
        return Ok(json!({ "task_id": task_id, "query": query, "moments": [], "note": "Transcript not ready yet" }));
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
                let hits = q_terms.iter().filter(|t| lower.contains(t.as_str())).count();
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

pub async fn chat_with_video_service(state: &AppState, task_id: &str, question: &str) -> Result<Value, String> {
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

pub async fn wait_for_job_service(state: &AppState, task_id: &str, timeout_secs: u64) -> Result<Value, String> {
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
    let source_type = if req.url.starts_with("upload://") { "upload" } else { "video_url" };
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
    Ok((StatusCode::CREATED, Json(json!({"job_id": task_id, "video_id": task_id, "status": "queued"}))))
}

async fn get_video(State(state): State<AppState>, Path(id): Path<String>) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let task: Option<Task> = sqlx::query_as("SELECT * FROM tasks WHERE id = ?").bind(&id).fetch_optional(&state.db).await.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": e.to_string()}))))?;
    let Some(t) = task else {
        return Err((StatusCode::NOT_FOUND, Json(json!({"error": "Video not found"}))));
    };
    let clips: Vec<GeneratedClip> = sqlx::query_as("SELECT * FROM generated_clips WHERE task_id = ? ORDER BY clip_order ASC")
        .bind(&id).fetch_all(&state.db).await.unwrap_or_default();
    Ok(Json(json!({"id": t.id, "status": t.status, "progress": t.progress, "title": t.source_title, "clips": clips})))
}

async fn delete_video(State(state): State<AppState>, Path(id): Path<String>) -> Json<Value> {
    sqlx::query("DELETE FROM tasks WHERE id = ?").bind(&id).execute(&state.db).await.ok();
    Json(json!({ "deleted": true, "id": id }))
}

#[derive(Deserialize)]
struct FindMomentsReq { query: String, limit: Option<usize> }

async fn find_moments_route(State(state): State<AppState>, Path(id): Path<String>, Json(req): Json<FindMomentsReq>) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    find_moments_service(&state, &id, &req.query, req.limit.unwrap_or(8))
        .await
        .map(Json)
        .map_err(|e| (StatusCode::NOT_FOUND, Json(json!({"error": e}))))
}

async fn summarize_route(State(state): State<AppState>, Path(id): Path<String>) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    summarize_service(&state, &id)
        .await
        .map(Json)
        .map_err(|e| (StatusCode::NOT_FOUND, Json(json!({"error": e}))))
}

async fn notes_route(State(state): State<AppState>, Path(id): Path<String>) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let s = summarize_service(&state, &id).await.map_err(|e| (StatusCode::NOT_FOUND, Json(json!({"error": e}))))?;
    Ok(Json(json!({"task_id": id, "notes_markdown": format!("# Notes: {}\n\n{}", s["title"].as_str().unwrap_or("Video"), s["summary_excerpt"].as_str().unwrap_or(""))})))
}

async fn mind_map_route(State(state): State<AppState>, Path(id): Path<String>) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let s = summarize_service(&state, &id).await.map_err(|e| (StatusCode::NOT_FOUND, Json(json!({"error": e}))))?;
    let nodes: Vec<Value> = s["highlights"].as_array().cloned().unwrap_or_default();
    Ok(Json(json!({"task_id": id, "root": s["title"], "branches": nodes})))
}

#[derive(Deserialize)]
struct ChatReq { question: String }

async fn chat_route(State(state): State<AppState>, Path(id): Path<String>, Json(req): Json<ChatReq>) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    chat_with_video_service(&state, &id, &req.question)
        .await
        .map(Json)
        .map_err(|e| (StatusCode::NOT_FOUND, Json(json!({"error": e}))))
}

async fn transcript_route(State(state): State<AppState>, Path(id): Path<String>, Query(q): Query<HashMap<String, usize>>) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let task: Option<Task> = sqlx::query_as("SELECT * FROM tasks WHERE id = ?").bind(&id).fetch_optional(&state.db).await.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": e.to_string()}))))?;
    let Some(t) = task else { return Err((StatusCode::NOT_FOUND, Json(json!({"error": "Not found"})))); };
    let text = t.transcript_cache.unwrap_or_default();
    let offset = *q.get("offset_lines").unwrap_or(&0);
    let limit = (*q.get("limit_lines").unwrap_or(&80)).min(200);
    let all_lines: Vec<&str> = text.lines().collect();
    let slice: Vec<&str> = all_lines.iter().skip(offset).take(limit).copied().collect();
    Ok(Json(json!({"task_id": id, "total_lines": all_lines.len(), "offset_lines": offset, "lines": slice})))
}

#[derive(Deserialize)]
struct EnhanceReq { speech: Option<bool>, video: Option<bool>, upscale_2x: Option<bool> }

async fn enhance_route(State(state): State<AppState>, Path(id): Path<String>, Json(req): Json<EnhanceReq>) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let clips: Vec<GeneratedClip> = sqlx::query_as("SELECT * FROM generated_clips WHERE task_id = ?").bind(&id).fetch_all(&state.db).await.unwrap_or_default();
    let mut enhanced = 0usize;
    let speech = req.speech.unwrap_or(true);
    let video = req.video.unwrap_or(true);
    let mut af = Vec::new();
    if speech { af.push("afftdn=nf=-25,loudnorm=I=-16:TP=-1.5:LRA=11"); }
    let mut vf = Vec::new();
    if video { vf.push("hqdn3d=1.5:1.5:6:6,unsharp=5:5:0.8:5:5:0.0"); }
    if req.upscale_2x.unwrap_or(false) { vf.push("scale=iw*2:ih*2:flags=lanczos"); }

    for clip in clips {
        let p = std::path::Path::new(&clip.file_path);
        if !p.exists() { continue; }
        let out = p.with_file_name(format!("enh_{}.mp4", Uuid::new_v4().simple()));
        let mut args = vec!["-y".to_string(), "-i".into(), clip.file_path.clone()];
        if !vf.is_empty() { args.extend(["-vf".into(), vf.join(",")]); }
        if !af.is_empty() { args.extend(["-af".into(), af.join(",")]); }
        args.extend(["-c:v".into(), "libx264".into(), "-preset".into(), "fast".into(), "-crf".into(), "18".into(), "-c:a".into(), "aac".into(), out.to_string_lossy().to_string()]);
        if tokio::process::Command::new("ffmpeg").args(&args).status().await.map(|s| s.success()).unwrap_or(false) {
            sqlx::query("UPDATE generated_clips SET file_path = ?, updated_at = datetime('now') WHERE id = ?")
                .bind(out.to_string_lossy().to_string())
                .bind(&clip.id)
                .execute(&state.db).await.ok();
            enhanced += 1;
        }
    }
    Ok(Json(json!({"task_id": id, "enhanced_clips": enhanced})))
}

async fn get_job_route(State(state): State<AppState>, Path(id): Path<String>) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    wait_for_job_service(&state, &id, 1).await.map(Json).map_err(|e| (StatusCode::NOT_FOUND, Json(json!({"error": e}))))
}

async fn wait_job_route(State(state): State<AppState>, Path(id): Path<String>) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    wait_for_job_service(&state, &id, 45).await.map(Json).map_err(|e| (StatusCode::NOT_FOUND, Json(json!({"error": e}))))
}

async fn cancel_job_route(State(state): State<AppState>, Path(id): Path<String>) -> Json<Value> {
    sqlx::query("UPDATE tasks SET cancel_requested = 1, status = 'cancelled' WHERE id = ?").bind(&id).execute(&state.db).await.ok();
    Json(json!({"cancelled": true, "job_id": id}))
}

async fn estimate_route(Query(q): Query<HashMap<String, String>>) -> Json<Value> {
    let dur_s: f64 = q
        .get("duration_seconds")
        .and_then(|s| s.parse().ok())
        .unwrap_or(600.0);
    let req_clips: i32 = q
        .get("num_clips")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let quality_mode = q.get("quality_mode").map(|s| s.as_str()).unwrap_or("fast");
    let resolved_clips = if req_clips <= 0 {
        novaclip_worker::pipeline::analyze::resolve_auto_clip_count(dur_s)
    } else {
        req_clips.clamp(1, 30)
    };
    let sched = novaclip_worker::pipeline::perf::get_scheduler().await;
    let est = novaclip_worker::pipeline::perf::estimate_upfront_eta(dur_s, resolved_clips, quality_mode, &sched.profile);
    Json(json!({
        "resolved_num_clips": resolved_clips,
        "low_seconds": est.low_seconds,
        "high_seconds": est.high_seconds,
        "first_clip_seconds": est.first_clip_seconds,
        "encoder": sched.profile.selected_encoder,
        "label": novaclip_worker::pipeline::perf::format_eta_text(&est)
    }))
}

async fn resume_job_route(State(state): State<AppState>, Path(id): Path<String>) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let uuid = Uuid::parse_str(&id).map_err(|_| (StatusCode::BAD_REQUEST, Json(json!({"error": "Invalid job ID"}))))?;
    sqlx::query("UPDATE tasks SET status = 'queued', cancel_requested = 0, progress = 0 WHERE id = ?").bind(&id).execute(&state.db).await.ok();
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
        return Err((StatusCode::FORBIDDEN, Json(json!({"error": "Expired or invalid signed download URL"}))));
    }
    let clip: Option<GeneratedClip> = sqlx::query_as("SELECT * FROM generated_clips WHERE id = ? AND task_id = ?")
        .bind(&clip_id).bind(&task_id).fetch_optional(&state.db).await.unwrap_or(None);
    let Some(c) = clip else {
        return Err((StatusCode::NOT_FOUND, Json(json!({"error": "Clip not found"}))));
    };
    let file = tokio::fs::File::open(&c.file_path).await
        .map_err(|e| (StatusCode::NOT_FOUND, Json(json!({"error": e.to_string()}))))?;
    let stream = tokio_util::io::ReaderStream::new(file);
    let name = crate::routes::clips::meaningful_clip_filename(&c, "mp4");
    Response::builder()
        .header("Content-Type", "video/mp4")
        .header("Content-Disposition", format!("attachment; filename=\"{}\"", name))
        .body(axum::body::Body::from_stream(stream))
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": e.to_string()}))))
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
    sqlx::query("UPDATE agent_tokens SET revoked = 1 WHERE id = ?").bind(&id).execute(&state.db).await.ok();
    Json(json!({ "revoked": true, "id": id }))
}

#[derive(Deserialize)]
struct CreateKeyReq { name: String, scope: Option<String> }

async fn create_api_key(State(state): State<AppState>, Json(req): Json<CreateKeyReq>) -> Json<Value> {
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
    ).fetch_all(&state.db).await.unwrap_or_default();
    let hooks: Vec<Value> = rows.into_iter().map(|(id, url, events, active, created_at)| {
        json!({"id": id, "url": url, "events": events, "active": active != 0, "created_at": created_at})
    }).collect();
    Json(json!({ "webhooks": hooks }))
}

#[derive(Deserialize)]
struct CreateWebhookReq { url: String, secret: Option<String>, events: Option<Vec<String>> }

async fn create_webhook(State(state): State<AppState>, Json(req): Json<CreateWebhookReq>) -> Json<Value> {
    let id = Uuid::new_v4().to_string();
    let secret = req.secret.unwrap_or_else(|| format!("whsec_{}", Uuid::new_v4().simple()));
    let enc = novaclip_db::encrypt_secret(&secret);
    let events = req.events.unwrap_or_else(|| vec!["job.completed".into(), "clip.ready".into()]).join(",");
    sqlx::query("INSERT INTO webhooks (id, url, secret_encrypted, events) VALUES (?,?,?,?)")
        .bind(&id).bind(&req.url).bind(&enc).bind(&events)
        .execute(&state.db).await.ok();
    Json(json!({ "id": id, "url": req.url, "events": events, "secret": secret }))
}

async fn delete_webhook(State(state): State<AppState>, Path(id): Path<String>) -> Json<Value> {
    sqlx::query("DELETE FROM webhooks WHERE id = ?").bind(&id).execute(&state.db).await.ok();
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
    let host = headers.get("host").and_then(|v| v.to_str().ok()).unwrap_or("localhost:8000");
    let proto = headers.get("x-forwarded-proto").and_then(|v| v.to_str().ok()).unwrap_or("http");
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
    let host = headers.get("host").and_then(|v| v.to_str().ok()).unwrap_or("localhost:8000");
    let proto = headers.get("x-forwarded-proto").and_then(|v| v.to_str().ok()).unwrap_or("http");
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
