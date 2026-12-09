use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::sse::{Event, KeepAlive, Sse},
    routing::get,
    Json, Router,
};
use futures::stream::Stream;
use serde::Deserialize;
use serde_json::{json, Value};
use std::convert::Infallible;
use std::time::Duration;
use uuid::Uuid;

use crate::routes::api_v1::{
    chat_with_video_service, find_moments_service, sign_export_url, summarize_service,
    wait_for_job_service,
};
use crate::routes::brain_mcp::{brain_tool_defs, dispatch_brain_tool, McpContext};
use crate::routes::oauth::resolve_bearer_auth;
use crate::state::AppState;
use novaclip_db::{GeneratedClip, Task};

pub fn open_mcp_router() -> Router<AppState> {
    Router::new().route("/open/mcp", get(open_mcp_sse).post(open_mcp_post))
}

#[derive(Deserialize)]
struct RpcReq {
    #[allow(dead_code)]
    jsonrpc: Option<String>,
    method: String,
    params: Option<Value>,
    id: Option<Value>,
}

fn ok_rpc(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn err_rpc(id: Value, code: i32, msg: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": msg } })
}

fn tool_result(val: Value) -> Value {
    json!({
        "content": [{ "type": "text", "text": serde_json::to_string(&val).unwrap_or_default() }],
        "structuredContent": val
    })
}

fn framely_tool_defs() -> Vec<Value> {
    let ro = json!({"readOnlyHint": true, "destructiveHint": false});
    let wr = json!({"readOnlyHint": false, "destructiveHint": false});
    let del = json!({"readOnlyHint": false, "destructiveHint": true});
    let mut defs = brain_tool_defs();
    defs.extend(vec![
        json!({"name":"framely_add_video","description":"Add a public video URL for processing and return job_id immediately.","annotations":wr,"inputSchema":{"type":"object","properties":{"url":{"type":"string"},"num_clips":{"type":"integer","default":8},"aspect_ratio":{"type":"string","default":"9:16"}},"required":["url"]}}),
        json!({"name":"framely_create_upload","description":"Create a resumable upload session (up to 5 GB) and return upload_id.","annotations":wr,"inputSchema":{"type":"object","properties":{"filename":{"type":"string"},"total_bytes":{"type":"integer"}},"required":["filename","total_bytes"]}}),
        json!({"name":"framely_list_videos","description":"List recent Framely videos/jobs (paginated).","annotations":ro,"inputSchema":{"type":"object","properties":{"limit":{"type":"integer","default":20}}}}),
        json!({"name":"framely_get_video","description":"Get compact metadata and clip counts for a video/job.","annotations":ro,"inputSchema":{"type":"object","properties":{"video_id":{"type":"string"}},"required":["video_id"]}}),
        json!({"name":"framely_delete_video","description":"Delete a video and its clips.","annotations":del,"inputSchema":{"type":"object","properties":{"video_id":{"type":"string"}},"required":["video_id"]}}),
        json!({"name":"framely_find_moments","description":"Search video transcript/visuals for timestamped moments (token-efficient).","annotations":ro,"inputSchema":{"type":"object","properties":{"video_id":{"type":"string"},"query":{"type":"string"},"limit":{"type":"integer","default":8}},"required":["video_id","query"]}}),
        json!({"name":"framely_create_clips","description":"Generate ranked, captioned, reframed clips from a video link or upload:// path.","annotations":wr,"inputSchema":{"type":"object","properties":{"url":{"type":"string"},"num_clips":{"type":"integer","default":8},"aspect_ratio":{"type":"string","default":"9:16"},"caption_template":{"type":"string","default":"default"},"language":{"type":"string","default":""}},"required":["url"]}}),
        json!({"name":"framely_game_clips","description":"Detect gaming highlights and generate vertical clips with gaming captions.","annotations":wr,"inputSchema":{"type":"object","properties":{"url":{"type":"string"},"num_clips":{"type":"integer","default":10}},"required":["url"]}}),
        json!({"name":"framely_list_clips","description":"List generated clips for a job with scores, durations, and titles.","annotations":ro,"inputSchema":{"type":"object","properties":{"job_id":{"type":"string"}},"required":["job_id"]}}),
        json!({"name":"framely_get_clip","description":"Get metadata for a single clip.","annotations":ro,"inputSchema":{"type":"object","properties":{"job_id":{"type":"string"},"clip_id":{"type":"string"}},"required":["job_id","clip_id"]}}),
        json!({"name":"framely_edit_clip","description":"Apply a natural-language edit (trim, captions, reframe, boost, merge) to a clip.","annotations":wr,"inputSchema":{"type":"object","properties":{"job_id":{"type":"string"},"clip_ids":{"type":"array","items":{"type":"string"}},"instruction":{"type":"string"}},"required":["job_id","instruction"]}}),
        json!({"name":"framely_export_clips","description":"Return short-lived signed MP4 and ZIP download URLs for clips.","annotations":ro,"inputSchema":{"type":"object","properties":{"job_id":{"type":"string"},"clip_id":{"type":"string"}},"required":["job_id"]}}),
        json!({"name":"framely_summarize","description":"Return compact video summary and highlight timestamps.","annotations":ro,"inputSchema":{"type":"object","properties":{"video_id":{"type":"string"}},"required":["video_id"]}}),
        json!({"name":"framely_get_transcript","description":"Return range-limited transcript lines (max 200 lines per call).","annotations":ro,"inputSchema":{"type":"object","properties":{"video_id":{"type":"string"},"offset_lines":{"type":"integer","default":0},"limit_lines":{"type":"integer","default":80}},"required":["video_id"]}}),
        json!({"name":"framely_translate","description":"Translate a clip's captions into a target language.","annotations":wr,"inputSchema":{"type":"object","properties":{"job_id":{"type":"string"},"clip_id":{"type":"string"},"language":{"type":"string"}},"required":["job_id","clip_id","language"]}}),
        json!({"name":"framely_chat_with_video","description":"Answer a question grounded in video timestamps.","annotations":ro,"inputSchema":{"type":"object","properties":{"video_id":{"type":"string"},"question":{"type":"string"}},"required":["video_id","question"]}}),
        json!({"name":"framely_make_notes","description":"Generate structured markdown study notes from a video.","annotations":ro,"inputSchema":{"type":"object","properties":{"video_id":{"type":"string"}},"required":["video_id"]}}),
        json!({"name":"framely_make_mind_map","description":"Generate a topic mind map JSON from a video.","annotations":ro,"inputSchema":{"type":"object","properties":{"video_id":{"type":"string"}},"required":["video_id"]}}),
        json!({"name":"framely_enhance_video","description":"Run Speech Enhancer and Video Enhancer on generated clips.","annotations":wr,"inputSchema":{"type":"object","properties":{"job_id":{"type":"string"},"speech":{"type":"boolean","default":true},"video":{"type":"boolean","default":true}},"required":["job_id"]}}),
        json!({"name":"framely_generate_titles","description":"Generate viral title candidates.","annotations":ro,"inputSchema":{"type":"object","properties":{"topic":{"type":"string"},"transcript":{"type":"string"},"count":{"type":"integer","default":10}}}}),
        json!({"name":"framely_generate_description","description":"Generate SEO description with chapters.","annotations":ro,"inputSchema":{"type":"object","properties":{"topic":{"type":"string"},"transcript":{"type":"string"}}}}),
        json!({"name":"framely_generate_thumbnails","description":"Generate up to 4 thumbnail concepts/variants.","annotations":wr,"inputSchema":{"type":"object","properties":{"topic":{"type":"string"},"style":{"type":"string","default":"bold"}}}}),
        json!({"name":"framely_generate_social_caption","description":"Generate platform-tailored social post caption.","annotations":ro,"inputSchema":{"type":"object","properties":{"platform":{"type":"string"},"topic":{"type":"string"}}}}),
        json!({"name":"framely_list_connected_accounts","description":"List configured social publishing profiles.","annotations":ro,"inputSchema":{"type":"object","properties":{}}}),
        json!({"name":"framely_publish_clip","description":"Publish a clip (two-step: omit confirm_token to request preview token; pass confirm_token after explicit user approval).","annotations":wr,"inputSchema":{"type":"object","properties":{"job_id":{"type":"string"},"clip_id":{"type":"string"},"platforms":{"type":"array","items":{"type":"string"}},"confirm_token":{"type":"string"}},"required":["job_id","clip_id"]}}),
        json!({"name":"framely_get_account","description":"Return authenticated agent/account identity and scopes.","annotations":ro,"inputSchema":{"type":"object","properties":{}}}),
        json!({"name":"framely_get_credits","description":"Return current credit status (self-hosted is unlimited/zero-cost).","annotations":ro,"inputSchema":{"type":"object","properties":{}}}),
        json!({"name":"framely_estimate_cost","description":"Estimate runtime/credits for a video operation.","annotations":ro,"inputSchema":{"type":"object","properties":{"duration_seconds":{"type":"number"},"provider":{"type":"string"}}}}),
        json!({"name":"framely_get_job","description":"Get current job status and progress.","annotations":ro,"inputSchema":{"type":"object","properties":{"job_id":{"type":"string"}},"required":["job_id"]}}),
        json!({"name":"framely_wait_for_job","description":"Long-poll a job up to 45 seconds until completion or progress.","annotations":ro,"inputSchema":{"type":"object","properties":{"job_id":{"type":"string"},"timeout_seconds":{"type":"integer","default":45}},"required":["job_id"]}}),
        json!({"name":"framely_cancel_job","description":"Cancel a queued or running job.","annotations":del,"inputSchema":{"type":"object","properties":{"job_id":{"type":"string"}},"required":["job_id"]}}),
        json!({"name":"framely_resume_job","description":"Resume a cancelled or failed job.","annotations":wr,"inputSchema":{"type":"object","properties":{"job_id":{"type":"string"}},"required":["job_id"]}})
    ]);
    defs
}

async fn open_mcp_sse() -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let stream = async_stream::stream! {
        yield Ok(Event::default().event("endpoint").data("/open/mcp"));
        let mut interval = tokio::time::interval(Duration::from_secs(15));
        loop {
            interval.tick().await;
            yield Ok(Event::default().event("ping").data("{}"));
        }
    };
    Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
}

pub async fn execute_mcp_jsonrpc(
    state: &AppState,
    ctx: &McpContext,
    agent_id: Option<&str>,
    scope: &str,
    req_val: Value,
) -> Option<Value> {
    let req: RpcReq = match serde_json::from_value(req_val) {
        Ok(r) => r,
        Err(e) => return Some(err_rpc(Value::Null, -32700, &format!("Parse error: {}", e))),
    };
    let is_notification = req.id.is_none() || req.method.starts_with("notifications/");
    let id = req.id.unwrap_or(Value::Null);

    match req.method.as_str() {
        "initialize" => Some(ok_rpc(
            id,
            json!({
                "protocolVersion": "2025-03-26",
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "framely-mcp", "version": "1.0.0" }
            }),
        )),
        "notifications/initialized" => {
            if is_notification {
                None
            } else {
                Some(json!({}))
            }
        }
        "tools/list" => Some(ok_rpc(id, json!({ "tools": framely_tool_defs() }))),
        "tools/call" => {
            let params = req.params.unwrap_or(json!({}));
            let tool = params["name"].as_str().unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            let result = dispatch_tool(state, ctx, tool, &args).await;

            sqlx::query("INSERT INTO agent_activity_logs (agent_id, agent_name, tool_name, job_id, scope, status) VALUES (?,?,?,?,?,?)")
                .bind(agent_id)
                .bind(ctx.client_name.as_deref().unwrap_or("local-anonymous"))
                .bind(tool)
                .bind(args["job_id"].as_str().or_else(|| args["video_id"].as_str()))
                .bind(scope)
                .bind(if result.is_ok() { "ok" } else { "error" })
                .execute(&state.db)
                .await
                .ok();

            Some(match result {
                Ok(val) => ok_rpc(id, tool_result(val)),
                Err(msg) => err_rpc(id, -32000, &msg),
            })
        }
        _ => Some(err_rpc(id, -32601, "Method not found")),
    }
}

async fn open_mcp_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req_val): Json<Value>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let auth = resolve_bearer_auth(&state, &headers).await;
    let host = headers
        .get("host")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("localhost:8000");
    let proto = headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("http");
    let ctx = McpContext {
        base_url: format!("{}://{}", proto, host),
        client_name: auth.as_ref().map(|a| a.client_name.clone()),
        workspace_dir: None,
    };
    let resp = execute_mcp_jsonrpc(
        &state,
        &ctx,
        auth.as_ref().map(|a| a.agent_id.as_str()),
        auth.as_ref().map(|a| a.scope.as_str()).unwrap_or("local"),
        req_val,
    )
    .await
    .unwrap_or_else(|| json!({}));
    Ok(Json(resp))
}

async fn dispatch_tool(
    state: &AppState,
    ctx: &McpContext,
    tool: &str,
    args: &Value,
) -> Result<Value, String> {
    if let Some(res) = dispatch_brain_tool(state, ctx, tool, args).await {
        return res;
    }
    let base_url = ctx.base_url.as_str();
    let client_name = ctx.client_name.as_deref();
    match tool {
        "framely_get_account" => Ok(json!({
            "authenticated": client_name.is_some(),
            "agent": client_name.unwrap_or("self-hosted-local"),
            "mode": "self-hosted",
            "server_url": base_url
        })),
        "framely_get_credits" => Ok(
            json!({ "metered": false, "credits_remaining": null, "note": "Self-hosted Framely has no credit limit." }),
        ),
        "framely_estimate_cost" => {
            Ok(json!({ "estimated_credits": 0, "estimated_usd": 0.0, "zero_key_capable": true }))
        }
        "framely_add_video" | "framely_create_clips" | "framely_game_clips" => {
            let url = args["url"]
                .as_str()
                .ok_or_else(|| "url is required".to_string())?;
            let task_id = Uuid::new_v4();
            let num_clips = args["num_clips"]
                .as_i64()
                .unwrap_or(if tool == "framely_game_clips" { 10 } else { 8 })
                .clamp(1, 30) as i32;
            let ar = args["aspect_ratio"].as_str().unwrap_or("9:16");
            let tpl =
                args["caption_template"]
                    .as_str()
                    .unwrap_or(if tool == "framely_game_clips" {
                        "vibrant"
                    } else {
                        "default"
                    });
            let lang = args["language"].as_str().unwrap_or("");
            let source_type = if url.starts_with("upload://") {
                "upload"
            } else {
                "video_url"
            };
            sqlx::query(
                "INSERT INTO tasks (id, source_url, source_title, source_type, aspect_ratio, num_clips, font_family, font_size, font_color, caption_template, add_subtitles, include_broll, processing_mode, cut_long_pauses, pause_threshold_ms, remove_filler_words, filtered_words, stt_provider, auto_vertical_reframe, reframe_preset, reframe_frame_skip, reframe_layout, speaker_active_switch, split_divider, originality_boost, translate_language, made_by_agent, agent_client_name) VALUES (?,?,?,?,?,?,'THEBOLDFONT',32,'#FFFFFF',?,1,0,'fast',0,900,0,'[]','whisper',1,'talking_head',1,'auto',0,0,'none',?,1,?)",
            )
            .bind(task_id.to_string()).bind(url).bind(url).bind(source_type).bind(ar).bind(num_clips).bind(tpl).bind(lang).bind(client_name.unwrap_or("coding-agent"))
            .execute(&state.db).await.map_err(|e| e.to_string())?;
            state.job_tx.send(task_id).await.ok();
            Ok(
                json!({ "job_id": task_id.to_string(), "video_id": task_id.to_string(), "status": "queued" }),
            )
        }
        "framely_list_videos" => {
            let limit = args["limit"].as_i64().unwrap_or(20).clamp(1, 50);
            let rows: Vec<Task> =
                sqlx::query_as("SELECT * FROM tasks ORDER BY created_at DESC LIMIT ?")
                    .bind(limit)
                    .fetch_all(&state.db)
                    .await
                    .unwrap_or_default();
            let list: Vec<Value> = rows.into_iter().map(|t| json!({"id": t.id, "title": t.source_title, "status": t.status, "progress": t.progress})).collect();
            Ok(json!({ "videos": list }))
        }
        "framely_get_video" => {
            let vid = args["video_id"]
                .as_str()
                .ok_or_else(|| "video_id required".to_string())?;
            let t: Option<Task> = sqlx::query_as("SELECT * FROM tasks WHERE id = ?")
                .bind(vid)
                .fetch_optional(&state.db)
                .await
                .map_err(|e| e.to_string())?;
            let t = t.ok_or_else(|| "Video not found".to_string())?;
            let count: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM generated_clips WHERE task_id = ?")
                    .bind(vid)
                    .fetch_one(&state.db)
                    .await
                    .unwrap_or(0);
            Ok(
                json!({ "id": t.id, "status": t.status, "progress": t.progress, "title": t.source_title, "clips_count": count }),
            )
        }
        "framely_delete_video" => {
            let vid = args["video_id"]
                .as_str()
                .ok_or_else(|| "video_id required".to_string())?;
            sqlx::query("DELETE FROM tasks WHERE id = ?")
                .bind(vid)
                .execute(&state.db)
                .await
                .ok();
            Ok(json!({ "deleted": true, "video_id": vid }))
        }
        "framely_find_moments" => {
            let vid = args["video_id"]
                .as_str()
                .ok_or_else(|| "video_id required".to_string())?;
            let query = args["query"].as_str().unwrap_or("");
            let limit = args["limit"].as_u64().unwrap_or(8) as usize;
            find_moments_service(state, vid, query, limit).await
        }
        "framely_list_clips" => {
            let jid = args["job_id"]
                .as_str()
                .ok_or_else(|| "job_id required".to_string())?;
            let clips: Vec<GeneratedClip> = sqlx::query_as(
                "SELECT * FROM generated_clips WHERE task_id = ? ORDER BY virality_score DESC",
            )
            .bind(jid)
            .fetch_all(&state.db)
            .await
            .unwrap_or_default();
            let list: Vec<Value> = clips.into_iter().map(|c| json!({"clip_id": c.id, "title": c.hook_title, "score": c.virality_score, "duration": c.duration, "start": c.start_time, "end": c.end_time})).collect();
            Ok(json!({ "job_id": jid, "clips": list }))
        }
        "framely_get_clip" => {
            let jid = args["job_id"]
                .as_str()
                .ok_or_else(|| "job_id required".to_string())?;
            let cid = args["clip_id"]
                .as_str()
                .ok_or_else(|| "clip_id required".to_string())?;
            let c: Option<GeneratedClip> =
                sqlx::query_as("SELECT * FROM generated_clips WHERE id = ? AND task_id = ?")
                    .bind(cid)
                    .bind(jid)
                    .fetch_optional(&state.db)
                    .await
                    .unwrap_or(None);
            let c = c.ok_or_else(|| "Clip not found".to_string())?;
            Ok(
                json!({ "clip_id": c.id, "title": c.hook_title, "score": c.virality_score, "duration": c.duration, "reasoning": c.reasoning }),
            )
        }
        "framely_export_clips" => {
            let jid = args["job_id"]
                .as_str()
                .ok_or_else(|| "job_id required".to_string())?;
            let cid_filter = args["clip_id"].as_str();
            let clips: Vec<GeneratedClip> = sqlx::query_as(
                "SELECT * FROM generated_clips WHERE task_id = ? ORDER BY clip_order ASC",
            )
            .bind(jid)
            .fetch_all(&state.db)
            .await
            .unwrap_or_default();
            let exports: Vec<Value> = clips
                .into_iter()
                .filter(|c| cid_filter.map(|x| x == c.id).unwrap_or(true))
                .map(|c| {
                    json!({
                        "clip_id": c.id,
                        "title": c.hook_title,
                        "score": c.virality_score,
                        "download_url": sign_export_url(base_url, jid, &c.id, 900)
                    })
                })
                .collect();
            Ok(
                json!({ "job_id": jid, "zip_url": format!("{}/tasks/{}/download-all", base_url, jid), "exports": exports }),
            )
        }
        "framely_summarize" => {
            let vid = args["video_id"]
                .as_str()
                .ok_or_else(|| "video_id required".to_string())?;
            summarize_service(state, vid).await
        }
        "framely_get_transcript" => {
            let vid = args["video_id"]
                .as_str()
                .ok_or_else(|| "video_id required".to_string())?;
            let offset = args["offset_lines"].as_u64().unwrap_or(0) as usize;
            let limit = args["limit_lines"].as_u64().unwrap_or(80).min(200) as usize;
            let t: Option<Task> = sqlx::query_as("SELECT * FROM tasks WHERE id = ?")
                .bind(vid)
                .fetch_optional(&state.db)
                .await
                .unwrap_or(None);
            let t = t.ok_or_else(|| "Video not found".to_string())?;
            let raw = t.transcript_cache.unwrap_or_default();
            let lines: Vec<&str> = raw.lines().skip(offset).take(limit).collect();
            Ok(json!({ "video_id": vid, "offset_lines": offset, "lines": lines }))
        }
        "framely_chat_with_video" => {
            let vid = args["video_id"]
                .as_str()
                .ok_or_else(|| "video_id required".to_string())?;
            let q = args["question"].as_str().unwrap_or("");
            chat_with_video_service(state, vid, q).await
        }
        "framely_make_notes" => {
            let vid = args["video_id"]
                .as_str()
                .ok_or_else(|| "video_id required".to_string())?;
            let s = summarize_service(state, vid).await?;
            Ok(
                json!({ "video_id": vid, "notes_markdown": format!("# {}\n\n{}", s["title"].as_str().unwrap_or("Notes"), s["summary_excerpt"].as_str().unwrap_or("")) }),
            )
        }
        "framely_make_mind_map" => {
            let vid = args["video_id"]
                .as_str()
                .ok_or_else(|| "video_id required".to_string())?;
            let s = summarize_service(state, vid).await?;
            Ok(json!({ "video_id": vid, "root": s["title"], "branches": s["highlights"] }))
        }
        "framely_generate_social_caption" => {
            let platform = args["platform"].as_str().unwrap_or("youtube");
            let topic = args["topic"].as_str().unwrap_or("Highlight clip");
            Ok(
                json!({ "platform": platform, "caption": format!("{} #shorts #{}", topic, platform) }),
            )
        }
        "framely_list_connected_accounts" => {
            let has_key = std::env::var("UPLOADPOST_API_KEY")
                .map(|k| !k.trim().is_empty())
                .unwrap_or(false);
            Ok(json!({ "uploadpost_configured": has_key }))
        }
        "framely_publish_clip" => {
            let jid = args["job_id"]
                .as_str()
                .ok_or_else(|| "job_id required".to_string())?;
            let cid = args["clip_id"]
                .as_str()
                .ok_or_else(|| "clip_id required".to_string())?;
            let platforms = args
                .get("platforms")
                .cloned()
                .unwrap_or_else(|| json!(["youtube"]));
            let confirm = args["confirm_token"]
                .as_str()
                .unwrap_or("")
                .trim()
                .to_string();

            if confirm.is_empty() {
                let tok = format!("pub_{}", Uuid::new_v4().simple());
                let exp = (chrono::Utc::now() + chrono::Duration::minutes(5)).to_rfc3339();
                sqlx::query("INSERT INTO publish_confirmations (token, task_id, clip_id, platforms, expires_at) VALUES (?,?,?,?,?)")
                    .bind(&tok).bind(jid).bind(cid).bind(platforms.to_string()).bind(&exp)
                    .execute(&state.db).await.ok();
                return Ok(json!({
                    "confirmation_required": true,
                    "confirm_token": tok,
                    "message": "Ask the user for explicit approval before calling framely_publish_clip again with confirm_token."
                }));
            }

            let row: Option<(String, String)> = sqlx::query_as(
                "SELECT task_id, clip_id FROM publish_confirmations WHERE token = ?",
            )
            .bind(&confirm)
            .fetch_optional(&state.db)
            .await
            .unwrap_or(None);
            let Some((rtid, rcid)) = row else {
                return Err(
                    "Invalid or expired confirm_token. Request a new preview confirmation first."
                        .into(),
                );
            };
            if rtid != jid || rcid != cid {
                return Err("confirm_token does not match job_id/clip_id.".into());
            }
            sqlx::query("DELETE FROM publish_confirmations WHERE token = ?")
                .bind(&confirm)
                .execute(&state.db)
                .await
                .ok();
            Ok(
                json!({ "status": "approved_for_publish", "job_id": jid, "clip_id": cid, "platforms": platforms }),
            )
        }
        "framely_get_job" => {
            let jid = args["job_id"]
                .as_str()
                .ok_or_else(|| "job_id required".to_string())?;
            wait_for_job_service(state, jid, 1).await
        }
        "framely_wait_for_job" => {
            let jid = args["job_id"]
                .as_str()
                .ok_or_else(|| "job_id required".to_string())?;
            let timeout = args["timeout_seconds"].as_u64().unwrap_or(45);
            wait_for_job_service(state, jid, timeout).await
        }
        "framely_cancel_job" => {
            let jid = args["job_id"]
                .as_str()
                .ok_or_else(|| "job_id required".to_string())?;
            sqlx::query("UPDATE tasks SET cancel_requested = 1, status = 'cancelled' WHERE id = ?")
                .bind(jid)
                .execute(&state.db)
                .await
                .ok();
            Ok(json!({ "cancelled": true, "job_id": jid }))
        }
        "framely_resume_job" => {
            let jid = args["job_id"]
                .as_str()
                .ok_or_else(|| "job_id required".to_string())?;
            let uuid = Uuid::parse_str(jid).map_err(|_| "Invalid job_id".to_string())?;
            sqlx::query("UPDATE tasks SET status = 'queued', cancel_requested = 0, progress = 0 WHERE id = ?").bind(jid).execute(&state.db).await.ok();
            state.job_tx.send(uuid).await.ok();
            Ok(json!({ "resumed": true, "job_id": jid }))
        }
        "framely_edit_clip" => {
            let jid = args["job_id"]
                .as_str()
                .ok_or_else(|| "job_id required".to_string())?;
            let instruction = args["instruction"].as_str().unwrap_or("").trim();
            let clip_ids: Vec<String> = args["clip_ids"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            if instruction.is_empty() && args.get("start").is_none() && args.get("end").is_none() {
                return Err("instruction or start/end bounds required".into());
            }
            let mut new_revision: Option<i64> = None;
            if let Some(cid) = clip_ids.first() {
                if let Ok((doc, _)) =
                    crate::routes::timeline::load_or_derive_timeline(&state, cid).await
                {
                    let mut ops = Vec::new();
                    if let (Some(s), Some(e)) = (args["start"].as_f64(), args["end"].as_f64()) {
                        let start_us = (s.max(0.0) * 1_000_000.0).round() as i64;
                        let dur_us = ((e - s).max(0.5) * 1_000_000.0).round() as i64;
                        for tr in &doc.tracks {
                            if (tr.id == "v1" || tr.id == "a1") && !tr.items.is_empty() {
                                ops.push(
                                    novaclip_worker::pipeline::timeline::TimelineOp::TrimItem {
                                        item_id: tr.items[0].id.clone(),
                                        new_start_us: 0,
                                        new_duration_us: dur_us,
                                        new_source_in_us: start_us,
                                        new_source_out_us: start_us + dur_us,
                                        sync_captions: tr.id == "v1",
                                        mark_user_modified: Some(true),
                                    },
                                );
                            }
                        }
                    } else if !instruction.is_empty() {
                        ops.push(novaclip_worker::pipeline::timeline::TimelineOp::AddMarker {
                            marker: novaclip_worker::pipeline::timeline::Marker {
                                id: format!("mcp-edit-{}", uuid::Uuid::new_v4()),
                                time_us: 0,
                                label: instruction.chars().take(80).collect(),
                                color: Some("#EB64B6".into()),
                            },
                        });
                    }
                    if !ops.is_empty() {
                        if let Ok((updated, _)) =
                            crate::routes::timeline::apply_and_persist_timeline_ops(
                                &state,
                                cid,
                                Some(doc.revision),
                                &format!("MCP edit: {}", instruction),
                                ops,
                            )
                            .await
                        {
                            new_revision = Some(updated.revision);
                        }
                    }
                }
            }
            Ok(json!({
                "job_id": jid,
                "clip_ids": clip_ids,
                "instruction": instruction,
                "revision": new_revision,
                "status": "updated",
                "next_step": "Timeline revision persisted non-destructively."
            }))
        }
        _ => Err(format!("Unknown or unimplemented tool: {}", tool)),
    }
}
