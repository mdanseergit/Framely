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
                results.push(json!({
                    "action": "merge",
                    "clip_ids": ids,
                    "deprecated": true,
                    "status": "deprecated",
                    "message": "Deprecated: use non-destructive timeline add_item ops instead"
                }));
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
    _task_id: &Uuid,
    clip_id: &str,
    start_offset: f64,
    end_offset: f64,
) -> anyhow::Result<()> {
    let (doc, _) = crate::routes::timeline::load_or_derive_timeline(state, clip_id)
        .await
        .map_err(|e| anyhow::anyhow!("{:?}", e.1 .0))?;
    let start_delta = (start_offset.max(0.0) * 1_000_000.0).round() as i64;
    let end_delta = (end_offset.max(0.0) * 1_000_000.0).round() as i64;
    let mut ops = Vec::new();
    for tr in &doc.tracks {
        if let Some(first) = tr.items.first() {
            if tr.id == "v1" || tr.id == "a1" {
                let new_dur = (first.duration_us - start_delta - end_delta).max(200_000);
                ops.push(novaclip_worker::pipeline::timeline::TimelineOp::TrimItem {
                    item_id: first.id.clone(),
                    new_start_us: 0,
                    new_duration_us: new_dur,
                    new_source_in_us: first.source_in_us + start_delta,
                    new_source_out_us: first.source_in_us + start_delta + new_dur,
                    sync_captions: tr.id == "v1",
                    mark_user_modified: Some(true),
                });
            }
        }
    }
    crate::routes::timeline::apply_and_persist_timeline_ops(
        state,
        clip_id,
        Some(doc.revision),
        "AI Trim (timeline)",
        ops,
    )
    .await
    .map_err(|e| anyhow::anyhow!("{:?}", e.1 .0))?;
    Ok(())
}

async fn reburn_captions_simple(
    state: &AppState,
    _task_id: &Uuid,
    clip_id: &str,
    style_name: &str,
) -> anyhow::Result<()> {
    let (doc, _) = crate::routes::timeline::load_or_derive_timeline(state, clip_id)
        .await
        .map_err(|e| anyhow::anyhow!("{:?}", e.1 .0))?;
    let mut st = doc.caption_style_default.clone();
    st.template_id = style_name.to_string();
    crate::routes::timeline::apply_and_persist_timeline_ops(
        state,
        clip_id,
        Some(doc.revision),
        "Change captions (timeline)",
        vec![
            novaclip_worker::pipeline::timeline::TimelineOp::SetCaptionStyle {
                scope: "all".into(),
                track_id: None,
                segment_id: None,
                speaker: None,
                style: serde_json::to_value(st)?,
                mark_user_modified: None,
            },
        ],
    )
    .await
    .map_err(|e| anyhow::anyhow!("{:?}", e.1 .0))?;
    Ok(())
}

async fn reframe_clip_simple(
    state: &AppState,
    _task_id: &Uuid,
    clip_id: &str,
    preset: &str,
) -> anyhow::Result<()> {
    let (doc, _) = crate::routes::timeline::load_or_derive_timeline(state, clip_id)
        .await
        .map_err(|e| anyhow::anyhow!("{:?}", e.1 .0))?;
    let mut ops = Vec::new();
    if let Some(v_track) = doc.tracks.iter().find(|t| t.id == "v1") {
        for item in &v_track.items {
            let mut tr = item.transform.clone();
            tr.fit = if preset == "fit" || preset == "letterbox" {
                novaclip_worker::pipeline::timeline::FitMode::Fit
            } else {
                novaclip_worker::pipeline::timeline::FitMode::Fill
            };
            ops.push(
                novaclip_worker::pipeline::timeline::TimelineOp::SetItemProps {
                    item_id: item.id.clone(),
                    opacity: None,
                    transform: Some(tr),
                    text: None,
                    style: None,
                    mark_user_modified: Some(true),
                },
            );
        }
    }
    crate::routes::timeline::apply_and_persist_timeline_ops(
        state,
        clip_id,
        Some(doc.revision),
        &format!("Reframe {} (timeline)", preset),
        ops,
    )
    .await
    .map_err(|e| anyhow::anyhow!("{:?}", e.1 .0))?;
    Ok(())
}

async fn boost_clip_simple(
    state: &AppState,
    _task_id: &Uuid,
    clip_id: &str,
    intensity: &str,
) -> anyhow::Result<()> {
    let (doc, _) = crate::routes::timeline::load_or_derive_timeline(state, clip_id)
        .await
        .map_err(|e| anyhow::anyhow!("{:?}", e.1 .0))?;
    let mut ops = Vec::new();
    if let Some(v_track) = doc.tracks.iter().find(|t| t.id == "v1") {
        if let Some(first) = v_track.items.first() {
            let scale_boost = if intensity == "strong" || intensity == "hyped" {
                1.08
            } else {
                1.04
            };
            ops.push(
                novaclip_worker::pipeline::timeline::TimelineOp::SetKeyframes {
                    item_id: first.id.clone(),
                    keyframes: vec![
                        novaclip_worker::pipeline::timeline::Keyframe {
                            time_us: 0,
                            prop: "scale".into(),
                            value: 1.0,
                            easing: Some("ease_in_out".into()),
                        },
                        novaclip_worker::pipeline::timeline::Keyframe {
                            time_us: first.duration_us / 2,
                            prop: "scale".into(),
                            value: scale_boost,
                            easing: Some("ease_in_out".into()),
                        },
                    ],
                    preserve_user_modified: Some(true),
                },
            );
        }
    }
    crate::routes::timeline::apply_and_persist_timeline_ops(
        state,
        clip_id,
        Some(doc.revision),
        &format!("Boost originality ({})", intensity),
        ops,
    )
    .await
    .map_err(|e| anyhow::anyhow!("{:?}", e.1 .0))?;
    Ok(())
}

async fn add_emoji_overlay_simple(
    state: &AppState,
    _task_id: &Uuid,
    clip_id: &str,
    mood: &str,
) -> anyhow::Result<()> {
    let (doc, _) = crate::routes::timeline::load_or_derive_timeline(state, clip_id)
        .await
        .map_err(|e| anyhow::anyhow!("{:?}", e.1 .0))?;
    let mut ops = Vec::new();
    if !doc.tracks.iter().any(|t| t.id == "o1") {
        ops.push(novaclip_worker::pipeline::timeline::TimelineOp::AddTrack {
            track: novaclip_worker::pipeline::timeline::Track {
                id: "o1".into(),
                track_type: novaclip_worker::pipeline::timeline::TrackType::Text,
                order: 3,
                name: "Overlays".into(),
                muted: false,
                locked: false,
                hidden: false,
                magnetic: false,
                items: Vec::new(),
                captions: Vec::new(),
            },
            index: None,
        });
    }
    let sym = match mood {
        "shocked" => "WAIT WHAT?!",
        "mindblown" => "MIND BLOWN",
        "fire" => "FIRE MOMENT",
        _ => "HIGHLIGHT",
    };
    ops.push(novaclip_worker::pipeline::timeline::TimelineOp::AddItem {
        track_id: "o1".into(),
        item: novaclip_worker::pipeline::timeline::Item {
            id: format!("overlay-{}", Uuid::new_v4()),
            track_id: "o1".into(),
            start_us: 200_000,
            duration_us: 1_500_000.min(doc.duration_us.max(200_000)),
            asset_id: None,
            source_in_us: 0,
            source_out_us: 1_500_000.min(doc.duration_us.max(200_000)),
            speed: 1.0,
            volume: 0.0,
            fade_in_us: 0,
            fade_out_us: 0,
            opacity: 1.0,
            transform: novaclip_worker::pipeline::timeline::Transform::default(),
            keyframes: Vec::new(),
            transition_in: None,
            linked_group: None,
            flags: novaclip_worker::pipeline::timeline::ItemFlags {
                ai_generated: true,
                user_modified: false,
            },
            text: Some(sym.into()),
            style: Some(json!({ "role": "sticker", "mood": mood })),
        },
    });
    crate::routes::timeline::apply_and_persist_timeline_ops(
        state,
        clip_id,
        Some(doc.revision),
        &format!("Add overlay ({})", mood),
        ops,
    )
    .await
    .map_err(|e| anyhow::anyhow!("{:?}", e.1 .0))?;
    Ok(())
}
