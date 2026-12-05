use crate::state::AppState;
use axum::{
    extract::{Path, Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::Response,
    routing::get,
    Json, Router,
};
use serde_json::{json, Value};
use std::collections::HashMap;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use uuid::Uuid;

pub fn clips_router() -> Router<AppState> {
    Router::new()
        .route("/tasks/{id}/clips/{clip_id}/file", get(serve_clip))
        .route("/tasks/{id}/clips/{clip_id}/export", get(export_clip))
        .route("/tasks/{id}/clips/{clip_id}/srt", get(serve_clip_srt))
        .route(
            "/tasks/{id}/clips/{clip_id}/thumbnail",
            get(serve_clip_thumbnail),
        )
}

pub fn meaningful_clip_filename(clip: &novaclip_db::GeneratedClip, ext: &str) -> String {
    let raw_title = clip
        .hook_title
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("clip");
    let slug: String = raw_title
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .take(6)
        .collect::<Vec<_>>()
        .join("-");
    let slug = if slug.is_empty() {
        "clip".to_string()
    } else {
        slug
    };
    format!("{}-{}.{}", slug, clip.virality_score, ext)
}

async fn load_clip(
    state: &AppState,
    task_id: Uuid,
    clip_id: Uuid,
) -> Result<novaclip_db::GeneratedClip, (StatusCode, Json<Value>)> {
    sqlx::query_as::<_, novaclip_db::GeneratedClip>(
        "SELECT * FROM generated_clips WHERE id = ? AND task_id = ?",
    )
    .bind(clip_id.to_string())
    .bind(task_id.to_string())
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
    })
}

fn parse_range_header(range_val: &str, total: u64) -> Option<(u64, u64)> {
    let spec = range_val.strip_prefix("bytes=")?;
    let (start_s, end_s) = spec.split_once('-')?;
    if start_s.is_empty() {
        let suffix: u64 = end_s.parse().ok()?;
        let start = total.saturating_sub(suffix);
        return Some((start, total.saturating_sub(1)));
    }
    let start: u64 = start_s.parse().ok()?;
    let end: u64 = if end_s.is_empty() {
        total.saturating_sub(1)
    } else {
        end_s.parse::<u64>().ok()?.min(total.saturating_sub(1))
    };
    if start <= end && start < total {
        Some((start, end))
    } else {
        None
    }
}

/// Serve clip MP4 with HTTP Range (206 Partial Content) support and meaningful filenames.
async fn serve_clip(
    State(state): State<AppState>,
    Path((task_id, clip_id)): Path<(Uuid, Uuid)>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Result<Response, (StatusCode, Json<Value>)> {
    let clip = load_clip(&state, task_id, clip_id).await?;
    let is_download = q.get("download").map(|v| v == "1").unwrap_or(false);
    if is_download && clip.render_status != "final" {
        return Err((
            StatusCode::CONFLICT,
            Json(json!({
                "error": "Final HD clip is still rendering; preview is draft only.",
                "render_status": clip.render_status
            })),
        ));
    }
    let path = std::path::Path::new(&clip.file_path);
    if !path.exists() {
        return Err((
            StatusCode::NOT_FOUND,
            Json(json!({"error": "Clip file not found on disk"})),
        ));
    }

    let mut file = tokio::fs::File::open(path).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
    })?;
    let total_len = file
        .metadata()
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })?
        .len();

    let dl_name = meaningful_clip_filename(&clip, "mp4");
    let disp_kind = if q.get("download").map(|v| v == "1").unwrap_or(false) {
        "attachment"
    } else {
        "inline"
    };
    let content_disp = HeaderValue::try_from(format!("{}; filename=\"{}\"", disp_kind, dl_name))
        .unwrap_or_else(|_| HeaderValue::from_static("inline"));

    if let Some(range_hdr) = headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
        if let Some((start, end)) = parse_range_header(range_hdr, total_len) {
            let chunk_len = end - start + 1;
            file.seek(std::io::SeekFrom::Start(start))
                .await
                .map_err(|e| {
                    (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(json!({"error": e.to_string()})),
                    )
                })?;
            let limited = file.take(chunk_len);
            let stream = tokio_util::io::ReaderStream::new(limited);
            return Response::builder()
                .status(StatusCode::PARTIAL_CONTENT)
                .header(header::CONTENT_TYPE, "video/mp4")
                .header(header::ACCEPT_RANGES, "bytes")
                .header(header::CONTENT_LENGTH, chunk_len.to_string())
                .header(
                    header::CONTENT_RANGE,
                    format!("bytes {}-{}/{}", start, end, total_len),
                )
                .header(header::CONTENT_DISPOSITION, content_disp)
                .body(axum::body::Body::from_stream(stream))
                .map_err(|e| {
                    (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(json!({"error": e.to_string()})),
                    )
                });
        }
        return Response::builder()
            .status(StatusCode::RANGE_NOT_SATISFIABLE)
            .header(header::CONTENT_RANGE, format!("bytes */{}", total_len))
            .body(axum::body::Body::empty())
            .map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({"error": e.to_string()})),
                )
            });
    }

    let stream = tokio_util::io::ReaderStream::new(file);
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "video/mp4")
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, total_len.to_string())
        .header(header::CONTENT_DISPOSITION, content_disp)
        .body(axum::body::Body::from_stream(stream))
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })
}

async fn export_clip(
    State(state): State<AppState>,
    Path((task_id, clip_id)): Path<(Uuid, Uuid)>,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Response, (StatusCode, Json<Value>)> {
    let preset = params.get("preset").map(|s| s.as_str()).unwrap_or("tiktok");
    let (width, height, bitrate) = match preset {
        "reels" => (1080, 1920, "12M"),
        "shorts" => (1080, 1920, "10M"),
        "square" => (1080, 1080, "10M"),
        _ => (1080, 1920, "10M"),
    };

    let clip = load_clip(&state, task_id, clip_id).await?;
    let temp_output = std::env::temp_dir().join(format!("framely_export_{}.mp4", Uuid::new_v4()));
    let temp_output_str = temp_output.to_string_lossy().to_string();

    let scale = format!(
        "scale={}:{}:force_original_aspect_ratio=decrease:flags=lanczos,pad={}:{}:(ow-iw)/2:(oh-ih)/2,setsar=1",
        width, height, width, height
    );
    let status = tokio::process::Command::new("ffmpeg")
        .args([
            "-y",
            "-i",
            &clip.file_path,
            "-vf",
            &scale,
            "-c:v",
            "libx264",
            "-preset",
            "fast",
            "-crf",
            "18",
            "-maxrate",
            bitrate,
            "-bufsize",
            "20M",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-b:a",
            "192k",
            "-movflags",
            "+faststart",
            &temp_output_str,
        ])
        .status()
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })?;

    if !status.success() {
        tokio::fs::remove_file(&temp_output).await.ok();
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": "Export failed"})),
        ));
    }

    let file = tokio::fs::File::open(&temp_output).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
    })?;
    let mut reader = tokio_util::io::ReaderStream::new(file);
    let temp_for_cleanup = temp_output.clone();

    let stream = async_stream::stream! {
        use futures::StreamExt;
        while let Some(chunk) = reader.next().await {
            yield chunk;
        }
        tokio::fs::remove_file(&temp_for_cleanup).await.ok();
    };

    let dl_name =
        meaningful_clip_filename(&clip, "mp4").replace(".mp4", &format!("-{}.mp4", preset));
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "video/mp4")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", dl_name),
        )
        .body(axum::body::Body::from_stream(stream))
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })
}

pub fn build_clip_srt(clip: &novaclip_db::GeneratedClip) -> String {
    let text = clip.transcript_text.as_deref().unwrap_or("").trim();
    if text.is_empty() {
        return String::new();
    }
    let words: Vec<&str> = text.split_whitespace().collect();
    let total_dur = clip.duration.max(1.0);
    let chunk_size = 7usize;
    let total_chunks = (words.len() + chunk_size - 1) / chunk_size;
    let chunk_dur = total_dur / total_chunks.max(1) as f64;
    let mut out = String::new();
    for (idx, chunk) in words.chunks(chunk_size).enumerate() {
        let s = idx as f64 * chunk_dur;
        let e = ((idx + 1) as f64 * chunk_dur).min(total_dur);
        out.push_str(&format!(
            "{}\n{} --> {}\n{}\n\n",
            idx + 1,
            fmt_srt_ts(s),
            fmt_srt_ts(e),
            chunk.join(" ")
        ));
    }
    out
}

fn fmt_srt_ts(secs: f64) -> String {
    let ms_total = (secs.max(0.0) * 1000.0).round() as u64;
    let h = ms_total / 3_600_000;
    let m = (ms_total % 3_600_000) / 60_000;
    let s = (ms_total % 60_000) / 1_000;
    let ms = ms_total % 1_000;
    format!("{:02}:{:02}:{:02},{:03}", h, m, s, ms)
}

async fn serve_clip_srt(
    State(state): State<AppState>,
    Path((task_id, clip_id)): Path<(Uuid, Uuid)>,
) -> Result<Response, (StatusCode, Json<Value>)> {
    let clip = load_clip(&state, task_id, clip_id).await?;
    let srt = build_clip_srt(&clip);
    let dl_name = meaningful_clip_filename(&clip, "srt");
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/x-subrip; charset=utf-8")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", dl_name),
        )
        .body(axum::body::Body::from(srt))
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })
}

async fn serve_clip_thumbnail(
    State(state): State<AppState>,
    Path((task_id, clip_id)): Path<(Uuid, Uuid)>,
) -> Result<Response, (StatusCode, Json<Value>)> {
    let clip = load_clip(&state, task_id, clip_id).await?;
    let clip_path = std::path::Path::new(&clip.file_path);
    if !clip_path.exists() {
        return Err((
            StatusCode::NOT_FOUND,
            Json(json!({"error": "Clip file not found"})),
        ));
    }
    let thumb_path = clip_path.with_extension("jpg");
    if !thumb_path.exists() {
        let status = tokio::process::Command::new("ffmpeg")
            .args([
                "-y",
                "-ss",
                "1",
                "-i",
                &clip.file_path,
                "-frames:v",
                "1",
                "-q:v",
                "3",
                thumb_path.to_str().unwrap_or_default(),
            ])
            .status()
            .await
            .map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({"error": e.to_string()})),
                )
            })?;
        if !status.success() || !thumb_path.exists() {
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": "Thumbnail generation failed"})),
            ));
        }
    }
    let bytes = tokio::fs::read(&thumb_path).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
    })?;
    let dl_name = meaningful_clip_filename(&clip, "jpg");
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "image/jpeg")
        .header(
            header::CONTENT_DISPOSITION,
            format!("inline; filename=\"{}\"", dl_name),
        )
        .body(axum::body::Body::from(bytes))
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })
}
