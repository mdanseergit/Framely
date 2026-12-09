use crate::state::AppState;
use axum::{
    extract::{DefaultBodyLimit, Path, State},
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use novaclip_db::{GeneratedClip, MediaAsset, Task};
use novaclip_worker::pipeline::timeline::{
    apply_batch, derive_timeline_from_clip, regenerate_ai_preserving_user, upgrade_v0_to_v1,
    Timeline, TimelineOp, CURRENT_SCHEMA_VERSION, MAX_OPS_PER_BATCH,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::Write;
use uuid::Uuid;

pub fn timeline_router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/clips/{clip_id}/timeline", get(get_clip_timeline))
        .route(
            "/api/v1/clips/{clip_id}/timeline/ops",
            post(apply_clip_timeline_ops).layer(DefaultBodyLimit::max(2 * 1024 * 1024)),
        )
        .route(
            "/api/v1/clips/{clip_id}/timeline/revisions",
            get(list_timeline_revisions),
        )
        .route(
            "/api/v1/clips/{clip_id}/timeline/restore/{rev}",
            post(restore_timeline_revision),
        )
        .route(
            "/api/v1/clips/{clip_id}/timeline/regenerate",
            post(regenerate_timeline_ai),
        )
}

fn compress_snapshot_bytes(doc: &Timeline) -> Vec<u8> {
    let json_bytes = serde_json::to_vec(doc).unwrap_or_default();
    let cursor = std::io::Cursor::new(Vec::new());
    let mut zw = zip::ZipWriter::new(cursor);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    if zw.start_file("timeline.json", opts).is_ok() && zw.write_all(&json_bytes).is_ok() {
        if let Ok(finished) = zw.finish() {
            return finished.into_inner();
        }
    }
    json_bytes
}

#[derive(Serialize, sqlx::FromRow)]
pub struct RevisionSummaryRow {
    pub id: String,
    pub timeline_id: String,
    pub revision: i64,
    pub label: String,
    pub created_at: String,
    pub has_snapshot: i64,
}

pub async fn load_or_derive_timeline(
    state: &AppState,
    clip_id: &str,
) -> Result<(Timeline, String), (StatusCode, Json<Value>)> {
    let existing: Option<(String, i64, String)> = sqlx::query_as(
        "SELECT document_json, schema_version, task_id FROM timelines WHERE clip_id = ? LIMIT 1",
    )
    .bind(clip_id)
    .fetch_optional(&state.db)
    .await
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
    })?;

    if let Some((doc_json, schema_ver, tid)) = existing {
        let raw_val: Value = serde_json::from_str(&doc_json).map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": format!("Corrupt stored timeline: {}", e)})),
            )
        })?;
        let doc = if schema_ver < CURRENT_SCHEMA_VERSION as i64 {
            upgrade_v0_to_v1(raw_val).map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({"error": e.to_string()})),
                )
            })?
        } else {
            serde_json::from_value(raw_val).map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({"error": e.to_string()})),
                )
            })?
        };
        return Ok((doc, tid));
    }

    let clip: GeneratedClip = sqlx::query_as("SELECT * FROM generated_clips WHERE id = ?")
        .bind(clip_id)
        .fetch_optional(&state.db)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })?
        .ok_or_else(|| {
            (
                StatusCode::NOT_FOUND,
                Json(json!({"error": "Clip not found"})),
            )
        })?;

    let task: Task = sqlx::query_as("SELECT * FROM tasks WHERE id = ?")
        .bind(&clip.task_id)
        .fetch_one(&state.db)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })?;

    let source_asset: Option<MediaAsset> = sqlx::query_as(
        "SELECT m.*, 0 as used_in_count FROM media_assets m
         INNER JOIN project_sources ps ON ps.asset_id = m.id
         WHERE ps.project_id = ?
         ORDER BY ps.sort_order ASC LIMIT 1",
    )
    .bind(&task.id)
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten();

    let words_json_opt: Option<String> =
        sqlx::query_scalar("SELECT words_json FROM video_transcripts WHERE video_id = ? LIMIT 1")
            .bind(&task.id)
            .fetch_optional(&state.db)
            .await
            .ok()
            .flatten();
    let words_vec = words_json_opt.and_then(|s| {
        serde_json::from_str::<Vec<novaclip_worker::pipeline::transcribe::DeepgramWord>>(&s).ok()
    });

    let doc = derive_timeline_from_clip(&clip, &task, words_vec.as_deref(), source_asset.as_ref());
    let doc_json = serde_json::to_string(&doc).unwrap_or_else(|_| "{}".into());
    let snap = compress_snapshot_bytes(&doc);

    sqlx::query(
        "INSERT OR IGNORE INTO timelines (id, clip_id, task_id, schema_version, revision, document_json) VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(&doc.id)
    .bind(clip_id)
    .bind(&task.id)
    .bind(CURRENT_SCHEMA_VERSION as i64)
    .bind(doc.revision)
    .bind(&doc_json)
    .execute(&state.db)
    .await
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
    })?;

    sqlx::query(
        "INSERT OR IGNORE INTO timeline_revisions (id, timeline_id, revision, label, ops_json, inverse_ops_json, snapshot_blob) VALUES (?, ?, ?, ?, '[]', '[]', ?)",
    )
    .bind(Uuid::new_v4().to_string())
    .bind(&doc.id)
    .bind(doc.revision)
    .bind("Initial derived timeline")
    .bind(snap)
    .execute(&state.db)
    .await
    .ok();

    Ok((doc, task.id))
}

pub async fn apply_and_persist_timeline_ops(
    state: &AppState,
    clip_id: &str,
    expected_revision: Option<i64>,
    label: &str,
    ops: Vec<TimelineOp>,
) -> Result<(Timeline, Vec<TimelineOp>), (StatusCode, Json<Value>)> {
    let (mut doc, _task_id) = load_or_derive_timeline(state, clip_id).await?;
    let current_rev = doc.revision;
    if let Some(exp) = expected_revision {
        if exp != current_rev {
            return Err((
                StatusCode::CONFLICT,
                Json(json!({
                    "error": format!("Revision conflict: expected {}, current {}", exp, current_rev),
                    "current_revision": current_rev,
                    "timeline": doc,
                })),
            ));
        }
    }

    let ops_json = serde_json::to_string(&ops).unwrap_or_else(|_| "[]".into());
    let batch = apply_batch(&mut doc, expected_revision, ops).map_err(|e| {
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({"error": e.to_string()})),
        )
    })?;

    let inv_json = serde_json::to_string(&batch.inverse_ops).unwrap_or_else(|_| "[]".into());
    let doc_json = serde_json::to_string(&doc).unwrap_or_else(|_| "{}".into());
    let snap: Option<Vec<u8>> = if doc.revision % 10 == 0 || doc.revision == 1 {
        Some(compress_snapshot_bytes(&doc))
    } else {
        None
    };

    let updated = sqlx::query(
        "UPDATE timelines SET schema_version = ?, revision = ?, document_json = ?, updated_at = datetime('now')
         WHERE id = ? AND revision = ?",
    )
    .bind(CURRENT_SCHEMA_VERSION as i64)
    .bind(doc.revision)
    .bind(&doc_json)
    .bind(&doc.id)
    .bind(current_rev)
    .execute(&state.db)
    .await
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
    })?;

    if updated.rows_affected() == 0 {
        return Err((
            StatusCode::CONFLICT,
            Json(json!({"error": "Concurrent update detected; retry with latest revision"})),
        ));
    }

    sqlx::query(
        "INSERT INTO timeline_revisions (id, timeline_id, revision, label, ops_json, inverse_ops_json, snapshot_blob)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(Uuid::new_v4().to_string())
    .bind(&doc.id)
    .bind(doc.revision)
    .bind(label)
    .bind(&ops_json)
    .bind(&inv_json)
    .bind(snap)
    .execute(&state.db)
    .await
    .ok();

    Ok((doc, batch.inverse_ops))
}

async fn get_clip_timeline(
    State(state): State<AppState>,
    Path(clip_id): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let (doc, _tid) = load_or_derive_timeline(&state, &clip_id).await?;
    let revisions_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM timeline_revisions WHERE timeline_id = ?")
            .bind(&doc.id)
            .fetch_one(&state.db)
            .await
            .unwrap_or(1);
    Ok(Json(json!({
        "timeline": doc,
        "revisions_count": revisions_count
    })))
}

#[derive(Deserialize)]
struct ApplyOpsReq {
    expected_revision: Option<i64>,
    label: Option<String>,
    ops: Vec<TimelineOp>,
}

async fn apply_clip_timeline_ops(
    State(state): State<AppState>,
    Path(clip_id): Path<String>,
    Json(req): Json<ApplyOpsReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if req.ops.len() > MAX_OPS_PER_BATCH {
        return Err((
            StatusCode::PAYLOAD_TOO_LARGE,
            Json(json!({
                "error": format!("[E_LIMIT_EXCEEDED] Too many ops in one request ({} > max {})", req.ops.len(), MAX_OPS_PER_BATCH),
                "code": "E_LIMIT_EXCEEDED"
            })),
        ));
    }
    let label = req.label.as_deref().unwrap_or("Edit timeline");
    let (doc, inverse_ops) =
        apply_and_persist_timeline_ops(&state, &clip_id, req.expected_revision, label, req.ops)
            .await?;
    Ok(Json(json!({
        "timeline": doc,
        "revision": doc.revision,
        "inverse_ops": inverse_ops,
    })))
}

async fn list_timeline_revisions(
    State(state): State<AppState>,
    Path(clip_id): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let (doc, _tid) = load_or_derive_timeline(&state, &clip_id).await?;
    let revisions: Vec<RevisionSummaryRow> = sqlx::query_as(
        "SELECT id, timeline_id, revision, label, created_at,
                CASE WHEN snapshot_blob IS NOT NULL THEN 1 ELSE 0 END as has_snapshot
         FROM timeline_revisions
         WHERE timeline_id = ?
         ORDER BY revision DESC
         LIMIT 200",
    )
    .bind(&doc.id)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();
    Ok(Json(json!({ "revisions": revisions })))
}

async fn restore_timeline_revision(
    State(state): State<AppState>,
    Path((clip_id, target_rev)): Path<(String, i64)>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let (doc, _tid) = load_or_derive_timeline(&state, &clip_id).await?;
    if target_rev < 1 || target_rev >= doc.revision {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({"error": "Invalid target revision to restore"})),
        ));
    }

    let inv_rows: Vec<(i64, String)> = sqlx::query_as(
        "SELECT revision, inverse_ops_json FROM timeline_revisions
         WHERE timeline_id = ? AND revision > ? AND revision <= ?
         ORDER BY revision DESC",
    )
    .bind(&doc.id)
    .bind(target_rev)
    .bind(doc.revision)
    .fetch_all(&state.db)
    .await
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
    })?;

    let mut combined_invs: Vec<TimelineOp> = Vec::new();
    for (_r, inv_str) in inv_rows {
        let mut parsed: Vec<TimelineOp> = serde_json::from_str(&inv_str).unwrap_or_default();
        combined_invs.append(&mut parsed);
    }

    let (restored_doc, _) = apply_and_persist_timeline_ops(
        &state,
        &clip_id,
        Some(doc.revision),
        &format!("Restore revision {}", target_rev),
        combined_invs,
    )
    .await?;

    Ok(Json(json!({ "timeline": restored_doc })))
}

#[derive(Deserialize)]
struct RegenerateReq {
    #[serde(default)]
    reset_all: bool,
}

async fn regenerate_timeline_ai(
    State(state): State<AppState>,
    Path(clip_id): Path<String>,
    body: Option<Json<RegenerateReq>>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let reset_all = body.map(|b| b.reset_all).unwrap_or(false);
    let (mut doc, _tid) = load_or_derive_timeline(&state, &clip_id).await?;
    let current_rev = doc.revision;

    let clip: GeneratedClip = sqlx::query_as("SELECT * FROM generated_clips WHERE id = ?")
        .bind(&clip_id)
        .fetch_one(&state.db)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })?;
    let task: Task = sqlx::query_as("SELECT * FROM tasks WHERE id = ?")
        .bind(&clip.task_id)
        .fetch_one(&state.db)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })?;
    let fresh = derive_timeline_from_clip(&clip, &task, None, None);

    if reset_all {
        let rev = doc.revision + 1;
        doc = fresh;
        doc.revision = rev;
    } else {
        regenerate_ai_preserving_user(&mut doc, &fresh);
    }

    let doc_json = serde_json::to_string(&doc).unwrap_or_else(|_| "{}".into());
    sqlx::query(
        "UPDATE timelines SET revision = ?, document_json = ?, updated_at = datetime('now')
         WHERE id = ? AND revision = ?",
    )
    .bind(doc.revision)
    .bind(&doc_json)
    .bind(&doc.id)
    .bind(current_rev)
    .execute(&state.db)
    .await
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
    })?;

    Ok(Json(json!({
        "timeline": doc,
        "reset_all": reset_all
    })))
}
