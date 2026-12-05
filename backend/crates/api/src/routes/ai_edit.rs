use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::post,
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::state::AppState;

pub fn ai_edit_router() -> Router<AppState> {
    Router::new().route("/tasks/{id}/ai-edit", post(ai_edit_handler))
}

const AI_EDIT_SYSTEM_PROMPT: &str = r##"You are an AI video editing assistant. Given a user instruction and available clip IDs, output a JSON object describing the action(s) to perform.

Available actions:
1. {"action": "trim", "clip_id": "<uuid>", "start_offset": <float>, "end_offset": <float>}
   - Trims the clip by removing start_offset seconds from beginning and end_offset seconds from end.
2. {"action": "reframe", "clip_id": "<uuid>", "preset": "talking_head"|"sports"|"pets"|"cars"}
   - Applies AI vertical reframe with subject tracking.
3. {"action": "change_captions", "clip_id": "<uuid>", "style": "default"|"bold"|"vibrant"|"tiktok"|"neon"|"podcast"|"minimal"|"cinematic"|"cyber"|"clean"}
   - Changes caption preset style.
4. {"action": "translate_captions", "clip_id": "<uuid>", "language": "en"|"ko"|"ja"|"zh"|"es"|"fr"|"de"|"pt"}
   - Translates captions to the specified language.
5. {"action": "boost_originality", "clip_id": "<uuid>", "intensity": "light"|"balanced"|"strong"}
   - Applies visual transformations for originality (brightness/contrast/saturation).
6. {"action": "add_meme", "clip_id": "<uuid>", "mood": "<keyword>"}
   - Overlays a reaction emoji matching the mood. Mood options: shocked, funny, sad, angry, love, mindblown, fire, micdrop, clown, flex, sus, cringe, cool, pray, nerd, scared, boring.
7. {"action": "merge", "clip_ids": ["<uuid>", "<uuid>", ...]}
   - Merges multiple clips into one.
8. {"action": "delete", "clip_id": "<uuid>"}
   - Deletes the clip.

You may also output an array of actions if multiple edits are needed.
If the instruction is unclear or impossible, respond with:
{"action": "error", "message": "explanation"}

Return ONLY valid JSON. No markdown, no explanations.
User instruction: "INSTRUCTION_PLACEHOLDER"
Available clip IDs: [CLIP_IDS_PLACEHOLDER]"##;

#[derive(Deserialize)]
struct AiEditRequest {
    clip_ids: Vec<Uuid>,
    instruction: String,
    gemini_api_key: Option<String>,
}

#[derive(Serialize)]
struct AiEditResponse {
    message: String,
    actions_applied: Vec<Value>,
}

async fn ai_edit_handler(
    State(state): State<AppState>,
    Path(task_id): Path<Uuid>,
    Json(req): Json<AiEditRequest>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    execute_ai_edit(
        &state,
        &task_id,
        req.clip_ids,
        req.instruction,
        req.gemini_api_key,
    )
    .await
}

/// Shared NovaEdit implementation — used by the REST route and by the MCP
/// `run_ai_edit` tool. Plans and executes edit actions against the task's clips.
pub async fn execute_ai_edit(
    state: &AppState,
    task_id: &Uuid,
    clip_ids: Vec<Uuid>,
    instruction: String,
    api_key: Option<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let gemini_key = api_key
        .filter(|k| !k.trim().is_empty())
        .or_else(|| {
            std::env::var("GEMINI_API_KEY")
                .ok()
                .filter(|k| !k.trim().is_empty())
        })
        .ok_or_else(|| {
            (
                StatusCode::BAD_REQUEST,
                Json(json!({"error": "Gemini API key required"})),
            )
        })?;

    let gemini_model =
        std::env::var("GEMINI_MODEL").unwrap_or_else(|_| "gemini-3.1-flash-lite".into());

    let clip_ids_str = clip_ids
        .iter()
        .map(|id| id.to_string())
        .collect::<Vec<_>>()
        .join(", ");

    let system_prompt = AI_EDIT_SYSTEM_PROMPT
        .replace("INSTRUCTION_PLACEHOLDER", &instruction)
        .replace("CLIP_IDS_PLACEHOLDER", &clip_ids_str);

    // Call Gemini
    let body = json!({
        "systemInstruction": {
            "parts": [{"text": system_prompt}]
        },
        "contents": [{
            "role": "user",
            "parts": [{"text": instruction}]
        }],
        "generationConfig": {
            "temperature": 0.2,
            "maxOutputTokens": 2048,
            "responseMimeType": "application/json"
        }
    });

    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent?key={}",
        gemini_model, gemini_key
    );

    let client = reqwest::Client::new();
    let response = client
        .post(&url)
        .json(&body)
        .timeout(std::time::Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| {
            (
                StatusCode::BAD_GATEWAY,
                Json(json!({"error": format!("Gemini request failed: {}", e)})),
            )
        })?;

    if !response.status().is_success() {
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        return Err((
            StatusCode::BAD_GATEWAY,
            Json(json!({"error": format!("Gemini error {}: {}", status, text)})),
        ));
    }

    let resp: Value = response.json().await.map_err(|e| {
        (
            StatusCode::BAD_GATEWAY,
            Json(json!({"error": format!("Failed to parse Gemini response: {}", e)})),
        )
    })?;

    let content_text = resp
        .pointer("/candidates/0/content/parts/0/text")
        .and_then(|v| v.as_str())
        .ok_or_else(|| {
            (
                StatusCode::BAD_GATEWAY,
                Json(json!({"error": "No text in Gemini response"})),
            )
        })?;

    let clean = content_text
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();

    let parsed: Value = serde_json::from_str(clean).map_err(|e| {
        (
            StatusCode::BAD_GATEWAY,
            Json(json!({"error": format!("Failed to parse action JSON: {}", e)})),
        )
    })?;

    // Execute actions
    let actions = match parsed {
        Value::Array(ref arr) => arr.clone(),
        Value::Object(_) => vec![parsed.clone()],
        _ => vec![],
    };

    let mut results = Vec::new();
    for action in &actions {
        let action_type = action["action"].as_str().unwrap_or("unknown");
        match action_type {
            "trim" => {
                let clip_id = action["clip_id"].as_str().unwrap_or("");
                // Delegate to existing trim logic via DB update
                let _ = trim_clip_simple(
                    state,
                    task_id,
                    clip_id,
                    action["start_offset"].as_f64().unwrap_or(0.0),
                    action["end_offset"].as_f64().unwrap_or(0.0),
                )
                .await;
                results.push(json!({"action": "trim", "clip_id": clip_id, "status": "applied"}));
            }
            "delete" => {
                let clip_id = action["clip_id"].as_str().unwrap_or("");
                sqlx::query("DELETE FROM generated_clips WHERE id = ? AND task_id = ?")
                    .bind(clip_id)
                    .bind(task_id.to_string())
                    .execute(&state.db)
                    .await
                    .ok();
                results.push(json!({"action": "delete", "clip_id": clip_id, "status": "applied"}));
            }
            "change_captions" => {
                let clip_id = action["clip_id"].as_str().unwrap_or("");
                let style = action["style"].as_str().unwrap_or("default");
                sqlx::query("UPDATE tasks SET caption_template = ?, updated_at = datetime('now') WHERE id = ?")
                    .bind(style)
                    .bind(task_id.to_string())
                    .execute(&state.db)
                    .await
                    .ok();
                let rendered = reburn_captions_simple(state, task_id, clip_id, style)
                    .await
                    .is_ok();
                results.push(json!({"action": "change_captions", "clip_id": clip_id, "style": style, "status": if rendered { "applied" } else { "updated_settings" }}));
            }
            "reframe" => {
                let clip_id = action["clip_id"].as_str().unwrap_or("");
                let preset = action["preset"].as_str().unwrap_or("talking_head");
                let ok = reframe_clip_simple(state, task_id, clip_id, preset)
                    .await
                    .is_ok();
                results.push(json!({"action": "reframe", "clip_id": clip_id, "preset": preset, "status": if ok { "applied" } else { "failed" }}));
            }
            "boost_originality" => {
                let clip_id = action["clip_id"].as_str().unwrap_or("");
                let intensity = action["intensity"].as_str().unwrap_or("balanced");
                let ok = boost_clip_simple(state, task_id, clip_id, intensity)
                    .await
                    .is_ok();
                results.push(json!({"action": "boost_originality", "clip_id": clip_id, "intensity": intensity, "status": if ok { "applied" } else { "failed" }}));
            }
            "add_meme" => {
                let clip_id = action["clip_id"].as_str().unwrap_or("");
                let mood = action["mood"].as_str().unwrap_or("fire");
                let ok = add_emoji_overlay_simple(state, task_id, clip_id, mood)
                    .await
                    .is_ok();
                results.push(json!({"action": "add_meme", "clip_id": clip_id, "mood": mood, "status": if ok { "applied" } else { "failed" }}));
            }
            "merge" => {
                let ids: Vec<String> = action["clip_ids"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| v.as_str().map(|s| s.to_string()))
                            .collect()
                    })
                    .unwrap_or_default();
                let merged_id = merge_clips_simple(state, task_id, &ids).await.ok();
                results.push(json!({"action": "merge", "clip_ids": ids, "merged_clip_id": merged_id, "status": if merged_id.is_some() { "applied" } else { "failed" }}));
            }
            "error" => {
                let msg = action["message"].as_str().unwrap_or("Unknown error");
                return Err((StatusCode::BAD_REQUEST, Json(json!({"error": msg}))));
            }
            _ => {
                results.push(json!({"action": action_type, "status": "unknown_action"}));
            }
        }
    }

    Ok(Json(json!({
        "message": "AI edit actions processed",
        "actions_applied": results
    })))
}

async fn trim_clip_simple(
    state: &AppState,
    task_id: &Uuid,
    clip_id: &str,
    start_offset: f64,
    end_offset: f64,
) -> anyhow::Result<()> {
    let clip = sqlx::query_as::<_, novaclip_db::GeneratedClip>(
        "SELECT * FROM generated_clips WHERE id = ? AND task_id = ?",
    )
    .bind(clip_id)
    .bind(task_id.to_string())
    .fetch_optional(&state.db)
    .await?;

    if let Some(clip) = clip {
        let duration = clip.duration - start_offset - end_offset;
        if duration <= 0.0 {
            anyhow::bail!("Trim would produce empty clip");
        }
        let input = std::path::Path::new(&clip.file_path);
        let parent = input.parent().unwrap_or(std::path::Path::new("."));
        let output_name = format!("trim_{}.mp4", Uuid::new_v4().to_string().replace("-", ""));
        let output_path = parent.join(&output_name);

        let status = tokio::process::Command::new("ffmpeg")
            .args([
                "-y",
                "-ss",
                &start_offset.to_string(),
                "-i",
                &clip.file_path,
                "-t",
                &duration.to_string(),
                "-c:v",
                "libx264",
                "-crf",
                "18",
                "-preset",
                "fast",
                "-c:a",
                "aac",
                output_path.to_str().unwrap(),
            ])
            .status()
            .await?;

        if status.success() {
            sqlx::query(
                "UPDATE generated_clips SET file_path = ?, filename = ?, duration = ?, updated_at = datetime('now') WHERE id = ?"
            )
            .bind(output_path.to_str().unwrap())
            .bind(&output_name)
            .bind(duration)
            .bind(clip_id)
            .execute(&state.db).await.ok();
        }
    }
    Ok(())
}

async fn reburn_captions_simple(
    state: &AppState,
    task_id: &Uuid,
    clip_id: &str,
    style_name: &str,
) -> anyhow::Result<()> {
    let clip = sqlx::query_as::<_, novaclip_db::GeneratedClip>(
        "SELECT * FROM generated_clips WHERE id = ? AND task_id = ?",
    )
    .bind(clip_id)
    .bind(task_id.to_string())
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| anyhow::anyhow!("Clip not found"))?;

    let text = clip.transcript_text.as_deref().unwrap_or("").trim();
    if text.is_empty() {
        return Ok(());
    }
    let words_raw: Vec<&str> = text.split_whitespace().collect();
    let step = clip.duration.max(1.0) / words_raw.len().max(1) as f64;
    let words: Vec<novaclip_worker::pipeline::transcribe::DeepgramWord> = words_raw
        .into_iter()
        .enumerate()
        .map(
            |(i, w)| novaclip_worker::pipeline::transcribe::DeepgramWord {
                word: w.to_string(),
                start: i as f64 * step,
                end: (i + 1) as f64 * step,
                confidence: 1.0,
                punctuated_word: Some(w.to_string()),
                speaker: None,
            },
        )
        .collect();
    let refs: Vec<&novaclip_worker::pipeline::transcribe::DeepgramWord> = words.iter().collect();
    let style = novaclip_worker::pipeline::caption::get_caption_style(
        style_name,
        "THEBOLDFONT",
        44,
        "#FFFFFF",
    );
    let out_dir = std::path::Path::new(&clip.file_path)
        .parent()
        .unwrap_or(std::path::Path::new("."));
    let new_path = novaclip_worker::pipeline::caption::burn_captions(
        std::path::Path::new(&clip.file_path),
        out_dir,
        &refs,
        0.0,
        &style,
        clip.hook_title.as_deref(),
        clip.duration,
        1080,
        1920,
    )
    .await?;
    let fname = new_path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    sqlx::query("UPDATE generated_clips SET file_path = ?, filename = ?, updated_at = datetime('now') WHERE id = ?")
        .bind(new_path.to_string_lossy().to_string())
        .bind(fname)
        .bind(clip_id)
        .execute(&state.db)
        .await
        .ok();
    Ok(())
}

async fn reframe_clip_simple(
    state: &AppState,
    task_id: &Uuid,
    clip_id: &str,
    preset: &str,
) -> anyhow::Result<()> {
    let clip = sqlx::query_as::<_, novaclip_db::GeneratedClip>(
        "SELECT * FROM generated_clips WHERE id = ? AND task_id = ?",
    )
    .bind(clip_id)
    .bind(task_id.to_string())
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| anyhow::anyhow!("Clip not found"))?;
    let input = std::path::Path::new(&clip.file_path);
    let out = input
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .join(format!(
            "reframe_{}.mp4",
            Uuid::new_v4().to_string().replace("-", "")
        ));
    let opts = novaclip_worker::pipeline::reframe::ReframeOptions::default();
    novaclip_worker::pipeline::reframe::apply_vertical_reframe(input, &out, preset, 1, &opts)
        .await?;
    let fname = out
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    sqlx::query("UPDATE generated_clips SET file_path = ?, filename = ?, updated_at = datetime('now') WHERE id = ?")
        .bind(out.to_string_lossy().to_string())
        .bind(fname)
        .bind(clip_id)
        .execute(&state.db)
        .await
        .ok();
    Ok(())
}

async fn boost_clip_simple(
    state: &AppState,
    task_id: &Uuid,
    clip_id: &str,
    intensity: &str,
) -> anyhow::Result<()> {
    let clip = sqlx::query_as::<_, novaclip_db::GeneratedClip>(
        "SELECT * FROM generated_clips WHERE id = ? AND task_id = ?",
    )
    .bind(clip_id)
    .bind(task_id.to_string())
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| anyhow::anyhow!("Clip not found"))?;
    let input = std::path::Path::new(&clip.file_path);
    let out = input
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .join(format!(
            "boost_{}.mp4",
            Uuid::new_v4().to_string().replace("-", "")
        ));
    novaclip_worker::pipeline::originality::apply_originality_boost(input, &out, intensity).await?;
    let fname = out
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    sqlx::query("UPDATE generated_clips SET file_path = ?, filename = ?, updated_at = datetime('now') WHERE id = ?")
        .bind(out.to_string_lossy().to_string())
        .bind(fname)
        .bind(clip_id)
        .execute(&state.db)
        .await
        .ok();
    Ok(())
}

async fn add_emoji_overlay_simple(
    state: &AppState,
    task_id: &Uuid,
    clip_id: &str,
    mood: &str,
) -> anyhow::Result<()> {
    let clip = sqlx::query_as::<_, novaclip_db::GeneratedClip>(
        "SELECT * FROM generated_clips WHERE id = ? AND task_id = ?",
    )
    .bind(clip_id)
    .bind(task_id.to_string())
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| anyhow::anyhow!("Clip not found"))?;
    let badge = match mood {
        "shocked" => "WAIT WHAT?!",
        "mindblown" => "MIND BLOWN",
        "fire" => "FIRE MOMENT",
        _ => "HIGHLIGHT",
    };
    let input = std::path::Path::new(&clip.file_path);
    let out = input
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .join(format!(
            "meme_{}.mp4",
            Uuid::new_v4().to_string().replace("-", "")
        ));
    let vf = format!("drawtext=text='{}':fontsize=42:fontcolor=white:box=1:boxcolor=black@0.75:boxborderw=10:x=(w-text_w)/2:y=120", badge);
    let status = tokio::process::Command::new("ffmpeg")
        .args([
            "-y",
            "-i",
            &clip.file_path,
            "-vf",
            &vf,
            "-c:v",
            "libx264",
            "-preset",
            "fast",
            "-crf",
            "18",
            "-c:a",
            "copy",
            out.to_str().unwrap_or_default(),
        ])
        .status()
        .await?;
    if status.success() {
        let fname = out
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        sqlx::query("UPDATE generated_clips SET file_path = ?, filename = ?, updated_at = datetime('now') WHERE id = ?")
            .bind(out.to_string_lossy().to_string())
            .bind(fname)
            .bind(clip_id)
            .execute(&state.db)
            .await
            .ok();
    }
    Ok(())
}

async fn merge_clips_simple(
    state: &AppState,
    task_id: &Uuid,
    clip_ids: &[String],
) -> anyhow::Result<String> {
    if clip_ids.len() < 2 {
        anyhow::bail!("Need at least 2 clips to merge");
    }
    let mut paths = Vec::new();
    let mut total_dur = 0.0f64;
    for cid in clip_ids {
        if let Some(c) = sqlx::query_as::<_, novaclip_db::GeneratedClip>(
            "SELECT * FROM generated_clips WHERE id = ? AND task_id = ?",
        )
        .bind(cid)
        .bind(task_id.to_string())
        .fetch_optional(&state.db)
        .await?
        {
            paths.push(c.file_path);
            total_dur += c.duration;
        }
    }
    if paths.len() < 2 {
        anyhow::bail!("Not enough valid clips to merge");
    }
    let parent = std::path::Path::new(&paths[0])
        .parent()
        .unwrap_or(std::path::Path::new("."));
    let list_file = parent.join(format!("concat_{}.txt", Uuid::new_v4()));
    let list_body = paths
        .iter()
        .map(|p| format!("file '{}'\n", p.replace('\'', "'\\''")))
        .collect::<String>();
    tokio::fs::write(&list_file, list_body).await?;
    let merged_name = format!("merged_{}.mp4", Uuid::new_v4().to_string().replace("-", ""));
    let merged_path = parent.join(&merged_name);
    let status = tokio::process::Command::new("ffmpeg")
        .args([
            "-y",
            "-f",
            "concat",
            "-safe",
            "0",
            "-i",
            list_file.to_str().unwrap_or_default(),
            "-c",
            "copy",
            merged_path.to_str().unwrap_or_default(),
        ])
        .status()
        .await?;
    tokio::fs::remove_file(&list_file).await.ok();
    if !status.success() {
        anyhow::bail!("FFmpeg merge failed");
    }
    let new_id = Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO generated_clips (id, task_id, clip_order, filename, file_path, start_time, end_time, duration, virality_score, hook_score, engagement_score, value_score, shareability_score, hook_title, reasoning) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
    )
    .bind(&new_id)
    .bind(task_id.to_string())
    .bind(99)
    .bind(&merged_name)
    .bind(merged_path.to_string_lossy().to_string())
    .bind("00:00")
    .bind(format!("{:.0}", total_dur))
    .bind(total_dur)
    .bind(80)
    .bind(20)
    .bind(20)
    .bind(20)
    .bind(20)
    .bind("Merged highlight")
    .bind("Merged via AI Edit")
    .execute(&state.db)
    .await?;
    Ok(new_id)
}
