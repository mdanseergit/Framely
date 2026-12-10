use crate::routes::media_bin::data_root_for_temp;
use crate::state::AppState;
use axum::{
    body::Body,
    extract::{DefaultBodyLimit, Multipart, Path, State},
    http::{header, HeaderMap, StatusCode},
    routing::{get, head, post},
    Json, Router,
};
use futures::StreamExt;
use novaclip_worker::pipeline::media_ingest::{
    quarantine_file, sanitize_display_filename, sniff_and_validate_upload,
};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::io::{AsyncSeekExt, AsyncWriteExt};

pub fn media_router() -> Router<AppState> {
    Router::new()
        .route("/media/caption-templates", get(get_caption_templates))
        .route("/media/fonts", get(get_fonts))
        .route("/media/broll/status", get(broll_status))
        .route("/media/upload", post(upload_video))
        .route("/api/v1/uploads", post(create_resumable_upload))
        .route(
            "/api/v1/uploads/{id}",
            head(head_resumable_upload)
                .patch(patch_resumable_upload)
                .delete(cancel_resumable_upload),
        )
        .layer(DefaultBodyLimit::max(5 * 1024 * 1024 * 1024))
}

async fn get_caption_templates() -> Json<Value> {
    Json(json!({
        "templates": [
            {"id":"default","name":"Classic Pop","description":"Punchy word-by-word captions with pop highlight","animation":"pop","highlight_color":"#EB64B6"},
            {"id":"bold","name":"Hormozi","description":"Bold impact highlight behind active word","animation":"pop","highlight_color":"#00FF66"},
            {"id":"vibrant","name":"MrBeast","description":"Large yellow text with red pop highlights","animation":"bounce","highlight_color":"#FF2D2D"},
            {"id":"tiktok","name":"TikTok","description":"TikTok-style with pink pop highlights","animation":"pop","highlight_color":"#EB64B6"},
            {"id":"neon","name":"Neon","description":"Glowing neon text with magenta highlights","animation":"pop","highlight_color":"#FF00FF"},
            {"id":"podcast","name":"Podcast","description":"Clean studio podcast captions","animation":"fade","highlight_color":"#FFB800"},
            {"id":"minimal","name":"Minimal","description":"Clean subtle captions with soft pill","animation":"fade","highlight_color":"#FFFFFF"},
            {"id":"cinematic","name":"Cinematic","description":"Warm gold film subtitle look","animation":"fade","highlight_color":"#FFD700"},
            {"id":"cyber","name":"Cyber","description":"High-contrast lime and cyan","animation":"bounce","highlight_color":"#39FF14"},
            {"id":"clean","name":"Boxed","description":"Dark boxed subtitle bar","animation":"pop","highlight_color":"#FFE000"},
            {"id":"typewriter","name":"Typewriter","description":"Mono typewriter reveal","animation":"typewriter","highlight_color":"#EB64B6"},
            {"id":"bounce","name":"Bounce","description":"Energetic bouncing word emphasis","animation":"bounce","highlight_color":"#22D3EE"},
            {"id":"fade","name":"Soft Fade","description":"Smooth editorial fade in","animation":"fade","highlight_color":"#FFFFFF"},
            {"id":"boxed","name":"Brutalist Box","description":"Cream pill with thick black stroke","animation":"pop","highlight_color":"#EB64B6"},
            {"id":"outline","name":"Thick Outline","description":"Heavy black outline for gaming","animation":"pop","highlight_color":"#FFE000"},
            {"id":"retro","name":"Retro Serif","description":"Classic warm cream & pink","animation":"fade","highlight_color":"#EB64B6"},
            {"id":"mono","name":"Studio Mono","description":"Technical monospace caption line","animation":"typewriter","highlight_color":"#22D3EE"},
            {"id":"highlight","name":"Marker","description":"Highlighter strip behind active phrase","animation":"pop","highlight_color":"#FBF3E4"},
            {"id":"gaming","name":"Gaming Killfeed","description":"Ultra-bold uppercase action captions","animation":"bounce","highlight_color":"#FF2D2D"},
            {"id":"editorial","name":"Editorial","description":"Centered calm documentary style","animation":"fade","highlight_color":"#F3E7CF"},
            {"id":"subtitle","name":"Classic SRT","description":"Traditional bottom two-line subtitle","animation":"fade","highlight_color":"#FFFFFF"}
        ]
    }))
}

async fn get_fonts(State(_state): State<AppState>) -> Json<Value> {
    Json(json!({
        "fonts": [
            {"name":"THEBOLDFONT","display_name":"The Bold Font","format":"ttf"},
            {"name":"TikTokSans-Regular","display_name":"TikTok Sans Regular","format":"ttf"},
            {"name":"TikTokSans-Bold","display_name":"TikTok Sans Bold","format":"ttf"},
            {"name":"Inter","display_name":"Inter","format":"ttf"},
            {"name":"SpaceGrotesk-Bold","display_name":"Space Grotesk Bold","format":"ttf"},
            {"name":"Montserrat-ExtraBold","display_name":"Montserrat ExtraBold","format":"ttf"},
            {"name":"Anton","display_name":"Anton","format":"ttf"},
            {"name":"BebasNeue","display_name":"Bebas Neue","format":"ttf"},
            {"name":"Poppins-Bold","display_name":"Poppins Bold","format":"ttf"},
            {"name":"Oswald-Bold","display_name":"Oswald Bold","format":"ttf"},
            {"name":"JetBrainsMono-Bold","display_name":"JetBrains Mono","format":"ttf"},
            {"name":"DejaVuSans-Bold","display_name":"DejaVu Sans Bold","format":"ttf"}
        ]
    }))
}

async fn broll_status(State(state): State<AppState>) -> Json<Value> {
    let configured =
        state.config.pexels_api_key.is_some() || state.config.pixabay_api_key.is_some();
    Json(json!({
        "configured": configured,
        "provider": if state.config.pexels_api_key.is_some() { Some("pexels") } else if state.config.pixabay_api_key.is_some() { Some("pixabay") } else { None::<&str> }
    }))
}

/// Streams multipart upload directly to disk chunk-by-chunk (no full-file RAM buffering).
async fn upload_video(
    State(state): State<AppState>,
    mut multipart: Multipart,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let uploads_dir = format!("{}/uploads", state.config.temp_dir);
    tokio::fs::create_dir_all(&uploads_dir).await.ok();

    while let Some(mut field) = multipart.next_field().await.map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": e.to_string()})),
        )
    })? {
        if field.name().unwrap_or("") == "video" {
            let raw_filename = field.file_name().unwrap_or("upload.mp4").to_string();
            let filename = sanitize_display_filename(&raw_filename).map_err(|e| {
                (
                    StatusCode::UNPROCESSABLE_ENTITY,
                    Json(json!({
                        "error": format!("Unsafe filename rejected: {}", e),
                        "code": "unsafe_filename",
                        "quarantined": true
                    })),
                )
            })?;
            let ext = std::path::Path::new(&filename)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("mp4")
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .collect::<String>();
            let ext = if ext.is_empty() {
                "mp4".to_string()
            } else {
                ext
            };
            let unique_name = format!("{}.{}", uuid::Uuid::new_v4(), ext);
            let path = format!("{}/{}", uploads_dir, unique_name);

            let mut file = tokio::fs::File::create(&path).await.map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({"error": e.to_string()})),
                )
            })?;

            let mut total_written: u64 = 0;
            while let Some(chunk) = field.chunk().await.map_err(|e| {
                (
                    StatusCode::BAD_REQUEST,
                    Json(json!({"error": e.to_string()})),
                )
            })? {
                total_written += chunk.len() as u64;
                if total_written > state.config.max_video_upload_bytes {
                    drop(file);
                    tokio::fs::remove_file(&path).await.ok();
                    return Err((
                        StatusCode::PAYLOAD_TOO_LARGE,
                        Json(json!({"error": "File exceeds maximum upload limit"})),
                    ));
                }
                file.write_all(&chunk).await.map_err(|e| {
                    (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(json!({"error": e.to_string()})),
                    )
                })?;
            }
            file.flush().await.ok();
            drop(file);

            if let Err(e) = sniff_and_validate_upload(std::path::Path::new(&path), &filename).await
            {
                let quarantine_dir = data_root_for_temp(&state.config.temp_dir).join("quarantine");
                quarantine_file(std::path::Path::new(&path), &quarantine_dir, &e.to_string()).await;
                return Err((
                    StatusCode::UNPROCESSABLE_ENTITY,
                    Json(json!({
                        "error": format!("Upload failed security check: {}", e),
                        "code": "validation_failed",
                        "quarantined": true
                    })),
                ));
            }

            return Ok(Json(json!({
                "message": "Video uploaded",
                "bytes": total_written,
                "filename": filename,
                "video_path": format!("upload://{}", unique_name)
            })));
        }
    }
    Err((
        StatusCode::BAD_REQUEST,
        Json(json!({"error": "No video field in form"})),
    ))
}

#[derive(Deserialize)]
struct CreateUploadReq {
    filename: String,
    total_bytes: u64,
}

#[derive(serde::Serialize, Deserialize)]
struct UploadMeta {
    filename: String,
    stored_name: String,
    total_bytes: u64,
}

/// Tus-style resumable upload creation (supports up to 5 GB).
async fn create_resumable_upload(
    State(state): State<AppState>,
    Json(req): Json<CreateUploadReq>,
) -> Result<(StatusCode, Json<Value>), (StatusCode, Json<Value>)> {
    if req.total_bytes == 0 || req.total_bytes > state.config.max_video_upload_bytes {
        return Err((
            StatusCode::PAYLOAD_TOO_LARGE,
            Json(
                json!({"error": format!("Upload size must be 1..{} bytes", state.config.max_video_upload_bytes)}),
            ),
        ));
    }
    let clean_name = sanitize_display_filename(&req.filename).map_err(|e| {
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({"error": format!("Unsafe filename rejected: {}", e), "code": "unsafe_filename"})),
        )
    })?;
    let ext = std::path::Path::new(&clean_name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let allowed_exts = [
        "mp4", "mov", "mkv", "webm", "avi", "m4v", "mp3", "wav", "m4a", "aac", "ogg", "flac",
        "png", "jpg", "jpeg", "webp", "gif", "ttf", "otf", "woff2", "srt", "vtt", "ass",
    ];
    if !allowed_exts.contains(&ext.as_str()) {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(
                json!({"error": format!("Unsupported or unsafe file extension '.{}'", ext), "code": "unsupported_extension"}),
            ),
        ));
    }

    let uploads_dir = format!("{}/uploads", state.config.temp_dir);
    tokio::fs::create_dir_all(&uploads_dir).await.ok();

    let id = uuid::Uuid::new_v4().to_string();
    let stored_name = format!("{}.{}", id, ext);
    let data_path = format!("{}/{}", uploads_dir, stored_name);
    let meta_path = format!("{}/{}.meta.json", uploads_dir, id);

    tokio::fs::File::create(&data_path).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
    })?;
    let meta = UploadMeta {
        filename: clean_name,
        stored_name: stored_name.clone(),
        total_bytes: req.total_bytes,
    };
    tokio::fs::write(&meta_path, serde_json::to_vec(&meta).unwrap_or_default())
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })?;

    Ok((
        StatusCode::CREATED,
        Json(json!({
            "upload_id": id,
            "offset": 0,
            "total_bytes": req.total_bytes,
            "video_path": format!("upload://{}", stored_name)
        })),
    ))
}

async fn head_resumable_upload(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<(StatusCode, [(header::HeaderName, String); 2]), StatusCode> {
    let uploads_dir = format!("{}/uploads", state.config.temp_dir);
    let meta_raw = tokio::fs::read(format!("{}/{}.meta.json", uploads_dir, id))
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;
    let meta: UploadMeta = serde_json::from_slice(&meta_raw).map_err(|_| StatusCode::NOT_FOUND)?;
    let file_meta = tokio::fs::metadata(format!("{}/{}", uploads_dir, meta.stored_name))
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;

    Ok((
        StatusCode::NO_CONTENT,
        [
            (
                header::HeaderName::from_static("upload-offset"),
                file_meta.len().to_string(),
            ),
            (
                header::HeaderName::from_static("upload-length"),
                meta.total_bytes.to_string(),
            ),
        ],
    ))
}

async fn patch_resumable_upload(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Body,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let uploads_dir = format!("{}/uploads", state.config.temp_dir);
    let meta_raw = tokio::fs::read(format!("{}/{}.meta.json", uploads_dir, id))
        .await
        .map_err(|_| {
            (
                StatusCode::NOT_FOUND,
                Json(json!({"error": "Upload session not found"})),
            )
        })?;
    let meta: UploadMeta = serde_json::from_slice(&meta_raw).map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": "Corrupt upload metadata"})),
        )
    })?;

    let offset: u64 = headers
        .get("upload-offset")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);

    let data_path = format!("{}/{}", uploads_dir, meta.stored_name);
    let mut file = tokio::fs::OpenOptions::new()
        .write(true)
        .open(&data_path)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })?;

    let cur_len = file.metadata().await.map(|m| m.len()).unwrap_or(0);
    if offset != cur_len {
        return Err((
            StatusCode::CONFLICT,
            Json(json!({"error": "Offset mismatch", "expected_offset": cur_len})),
        ));
    }

    file.seek(std::io::SeekFrom::Start(offset))
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })?;

    let mut written = offset;
    let mut stream = body.into_data_stream();
    while let Some(chunk_res) = stream.next().await {
        let chunk = chunk_res.map_err(|e| {
            (
                StatusCode::BAD_REQUEST,
                Json(json!({"error": e.to_string()})),
            )
        })?;
        written += chunk.len() as u64;
        if written > meta.total_bytes || written > state.config.max_video_upload_bytes {
            return Err((
                StatusCode::PAYLOAD_TOO_LARGE,
                Json(json!({"error": "Chunk exceeds declared upload size"})),
            ));
        }
        file.write_all(&chunk).await.map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })?;
    }
    file.flush().await.ok();

    let completed = written >= meta.total_bytes;
    if completed {
        tokio::fs::remove_file(format!("{}/{}.meta.json", uploads_dir, id))
            .await
            .ok();
    }

    Ok(Json(json!({
        "upload_id": id,
        "offset": written,
        "total_bytes": meta.total_bytes,
        "completed": completed,
        "filename": meta.filename,
        "video_path": format!("upload://{}", meta.stored_name)
    })))
}

async fn cancel_resumable_upload(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, StatusCode> {
    let safe_id: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    if safe_id.is_empty() {
        return Err(StatusCode::BAD_REQUEST);
    }
    let uploads_dir = format!("{}/uploads", state.config.temp_dir);
    let meta_path = format!("{}/{}.meta.json", uploads_dir, safe_id);
    if let Ok(raw) = tokio::fs::read(&meta_path).await {
        if let Ok(meta) = serde_json::from_slice::<UploadMeta>(&raw) {
            tokio::fs::remove_file(format!("{}/{}", uploads_dir, meta.stored_name))
                .await
                .ok();
        }
        tokio::fs::remove_file(&meta_path).await.ok();
    }
    Ok(Json(json!({ "cancelled": true })))
}
