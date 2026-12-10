use crate::state::AppState;
use axum::{
    extract::{DefaultBodyLimit, Multipart, Path, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::Response,
    routing::{delete, get, post},
    Json, Router,
};
use novaclip_db::MediaAsset;
use novaclip_worker::pipeline::media_ingest::{
    cleanup_quarantine, clear_cache_dirs, dir_total_bytes, evict_cache_to_budget,
    list_quarantine_entries, normalize_media_asset, quarantine_file, sanitize_display_filename,
    sniff_and_validate_upload, stream_sha256_hex, DEFAULT_CACHE_BUDGET_BYTES,
    DEFAULT_QUARANTINE_TTL_SECS, MAX_QUARANTINE_BYTES,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::{Path as FsPath, PathBuf};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use uuid::Uuid;

pub fn media_bin_router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/projects/{id}/assets",
            get(list_project_assets).post(add_project_asset),
        )
        .route(
            "/api/v1/projects/{id}/assets/{asset_id}",
            delete(delete_project_asset),
        )
        .route("/api/v1/assets/{id}", get(get_asset))
        .route("/api/v1/assets/{id}/file", get(serve_asset_file))
        .route("/api/v1/assets/{id}/proxy", get(serve_asset_proxy))
        .route("/api/v1/assets/{id}/filmstrip", get(serve_asset_filmstrip))
        .route("/api/v1/assets/{id}/waveform", get(serve_asset_waveform))
        .route(
            "/api/v1/settings/features",
            get(get_feature_settings).put(put_feature_settings),
        )
        .route("/api/v1/cache/clear", post(clear_cache_route))
        .route("/api/v1/admin/quarantine", get(list_quarantine_admin))
        .route(
            "/api/v1/admin/quarantine/cleanup",
            post(cleanup_quarantine_admin),
        )
        .layer(DefaultBodyLimit::max(5 * 1024 * 1024 * 1024))
}

pub fn data_root_for_temp(temp_dir: &str) -> PathBuf {
    let t = FsPath::new(temp_dir);
    match t.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.join("data"),
        _ => PathBuf::from("data"),
    }
}

pub fn cache_dirs_for_state(state: &AppState) -> Vec<PathBuf> {
    let data = data_root_for_temp(&state.config.temp_dir);
    vec![
        data.join("media_cache"),
        FsPath::new(&state.config.temp_dir).join("sec_dl"),
        FsPath::new(&state.config.temp_dir).join("renders"),
    ]
}

pub async fn load_cache_budget(state: &AppState) -> u64 {
    let row: Option<String> =
        sqlx::query_scalar("SELECT value FROM app_settings WHERE key = 'cache_budget_bytes'")
            .fetch_optional(&state.db)
            .await
            .ok()
            .flatten();
    row.and_then(|v| v.parse::<u64>().ok())
        .filter(|b| *b >= 256 * 1024 * 1024)
        .unwrap_or(DEFAULT_CACHE_BUDGET_BYTES)
}

pub fn default_timeline_editor_enabled() -> bool {
    match std::env::var("FRAMELY_TIMELINE_EDITOR").ok().as_deref() {
        Some("1") | Some("true") | Some("yes") => true,
        Some("0") | Some("false") | Some("no") => false,
        _ => cfg!(debug_assertions),
    }
}

async fn ingest_validated_asset(
    state: &AppState,
    project_id: &str,
    src_path: &FsPath,
    raw_filename: &str,
    rights_confirmed: bool,
    remove_src: bool,
) -> Result<MediaAsset, (StatusCode, Json<Value>)> {
    let data_root = data_root_for_temp(&state.config.temp_dir);
    let assets_dir = data_root.join("assets");
    let cache_dir = data_root.join("media_cache");
    let quarantine_dir = data_root.join("quarantine");
    tokio::fs::create_dir_all(&assets_dir).await.ok();
    tokio::fs::create_dir_all(&cache_dir).await.ok();

    let display_name = match sanitize_display_filename(raw_filename) {
        Ok(name) => name,
        Err(e) => {
            quarantine_file(src_path, &quarantine_dir, &e.to_string()).await;
            return Err((
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({
                    "error": format!("Rejected unsafe filename: {}", e),
                    "code": "unsafe_filename",
                    "quarantined": true
                })),
            ));
        }
    };

    let sniffed = match sniff_and_validate_upload(src_path, &display_name).await {
        Ok(s) => s,
        Err(e) => {
            quarantine_file(src_path, &quarantine_dir, &e.to_string()).await;
            return Err((
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({
                    "error": format!("File failed security validation: {}", e),
                    "code": "validation_failed",
                    "quarantined": true
                })),
            ));
        }
    };

    let sha256 = stream_sha256_hex(src_path).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
    })?;
    let bytes = tokio::fs::metadata(src_path)
        .await
        .map(|m| m.len() as i64)
        .unwrap_or(0);

    let dest_path = assets_dir.join(format!("{}.{}", sha256, sniffed.ext));
    if !dest_path.exists() {
        if remove_src {
            if tokio::fs::rename(src_path, &dest_path).await.is_err() {
                tokio::fs::copy(src_path, &dest_path).await.map_err(|e| {
                    (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(json!({"error": e.to_string()})),
                    )
                })?;
                tokio::fs::remove_file(src_path).await.ok();
            }
        } else {
            tokio::fs::copy(src_path, &dest_path).await.map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({"error": e.to_string()})),
                )
            })?;
        }
    } else if remove_src {
        tokio::fs::remove_file(src_path).await.ok();
    }

    if sniffed.kind == "font" {
        let safe_proj = project_id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect::<String>();
        let proj_dir_name = if safe_proj.is_empty() {
            "global".to_string()
        } else {
            safe_proj
        };
        let fonts_dir = data_root.join("fonts").join(proj_dir_name);
        tokio::fs::create_dir_all(&fonts_dir).await.ok();
        let font_dest = fonts_dir.join(format!("{}.{}", sha256, sniffed.ext));
        if !font_dest.exists() {
            tokio::fs::copy(&dest_path, &font_dest).await.ok();
        }
    }

    // Content-hash dedupe within project or reuse already normalized cache outputs
    let existing_proj: Option<MediaAsset> = sqlx::query_as(
        "SELECT m.*, 0 as used_in_count FROM media_assets m
         WHERE m.project_id = ? AND m.sha256 = ? LIMIT 1",
    )
    .bind(project_id)
    .bind(&sha256)
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten();

    if let Some(existing) = existing_proj {
        sqlx::query("INSERT OR IGNORE INTO project_sources (project_id, asset_id) VALUES (?, ?)")
            .bind(project_id)
            .bind(&existing.id)
            .execute(&state.db)
            .await
            .ok();
        return Ok(existing);
    }

    let cached_ready: Option<MediaAsset> = sqlx::query_as(
        "SELECT m.*, 0 as used_in_count FROM media_assets m
         WHERE m.sha256 = ? AND m.status = 'ready' LIMIT 1",
    )
    .bind(&sha256)
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten();

    let asset_id = Uuid::new_v4().to_string();
    let dest_str = dest_path.to_string_lossy().to_string();
    let is_vfr = if sniffed.is_vfr { 1i64 } else { 0i64 };
    let is_hdr = if sniffed.is_hdr { 1i64 } else { 0i64 };
    let rights_val = if rights_confirmed { 1i64 } else { 0i64 };

    let (
        init_status,
        init_progress,
        init_proxy,
        init_filmstrip,
        init_cols,
        init_rows,
        init_wave,
        init_wav,
        init_lufs,
    ) = if let Some(ref hit) = cached_ready {
        (
            "ready",
            100i64,
            hit.proxy_path.clone(),
            hit.filmstrip_path.clone(),
            hit.filmstrip_cols,
            hit.filmstrip_rows,
            hit.waveform_path.clone(),
            hit.audio_wav_path.clone(),
            hit.loudness_lufs,
        )
    } else {
        (
            "normalizing",
            10i64,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
        )
    };

    sqlx::query(
        "INSERT INTO media_assets (
            id, project_id, kind, display_name, sha256, ext, mime, stored_path, bytes,
            duration_ms, width, height, fps, pix_fmt, is_vfr, is_hdr, rotation,
            proxy_path, filmstrip_path, filmstrip_cols, filmstrip_rows,
            waveform_path, audio_wav_path, loudness_lufs,
            font_family, font_license, status, progress, rights_confirmed
         ) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
    )
    .bind(&asset_id)
    .bind(project_id)
    .bind(&sniffed.kind)
    .bind(&display_name)
    .bind(&sha256)
    .bind(&sniffed.ext)
    .bind(&sniffed.mime)
    .bind(&dest_str)
    .bind(bytes)
    .bind(sniffed.duration_ms.map(|d| d as i64))
    .bind(sniffed.width.map(|w| w as i64))
    .bind(sniffed.height.map(|h| h as i64))
    .bind(sniffed.fps)
    .bind(&sniffed.pix_fmt)
    .bind(is_vfr)
    .bind(is_hdr)
    .bind(sniffed.rotation as i64)
    .bind(&init_proxy)
    .bind(&init_filmstrip)
    .bind(init_cols)
    .bind(init_rows)
    .bind(&init_wave)
    .bind(&init_wav)
    .bind(init_lufs)
    .bind(&sniffed.font_family)
    .bind(&sniffed.font_license)
    .bind(init_status)
    .bind(init_progress)
    .bind(rights_val)
    .execute(&state.db)
    .await
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
    })?;

    sqlx::query("INSERT OR IGNORE INTO project_sources (project_id, asset_id) VALUES (?, ?)")
        .bind(project_id)
        .bind(&asset_id)
        .execute(&state.db)
        .await
        .ok();

    if cached_ready.is_none() {
        let state_bg = state.clone();
        let aid = asset_id.clone();
        let sha_bg = sha256.clone();
        let dest_bg = dest_path.clone();
        let cache_bg = cache_dir.clone();
        let sniff_bg = sniffed.clone();
        tokio::spawn(async move {
            match normalize_media_asset(&dest_bg, &cache_bg, &sha_bg, &sniff_bg).await {
                Ok(norm) => {
                    let final_stored = norm
                        .sanitized_asset_path
                        .as_ref()
                        .map(|p| p.to_string_lossy().to_string());
                    sqlx::query(
                        "UPDATE media_assets SET
                            stored_path = COALESCE(?, stored_path),
                            proxy_path = ?,
                            filmstrip_path = ?,
                            filmstrip_cols = ?,
                            filmstrip_rows = ?,
                            waveform_path = ?,
                            audio_wav_path = ?,
                            loudness_lufs = ?,
                            status = 'ready',
                            progress = 100,
                            updated_at = datetime('now')
                         WHERE id = ?",
                    )
                    .bind(final_stored)
                    .bind(norm.proxy_path.map(|p| p.to_string_lossy().to_string()))
                    .bind(norm.filmstrip_path.map(|p| p.to_string_lossy().to_string()))
                    .bind(norm.filmstrip_cols)
                    .bind(norm.filmstrip_rows)
                    .bind(norm.waveform_path.map(|p| p.to_string_lossy().to_string()))
                    .bind(norm.audio_wav_path.map(|p| p.to_string_lossy().to_string()))
                    .bind(norm.loudness_lufs)
                    .bind(&aid)
                    .execute(&state_bg.db)
                    .await
                    .ok();
                    let budget = load_cache_budget(&state_bg).await;
                    let dirs = cache_dirs_for_state(&state_bg);
                    evict_cache_to_budget(&dirs, budget);
                }
                Err(e) => {
                    tracing::warn!("Asset {} normalization failed: {}", aid, e);
                    sqlx::query(
                        "UPDATE media_assets SET status = 'failed', progress = 0, error_message = ?, updated_at = datetime('now') WHERE id = ?",
                    )
                    .bind(e.to_string())
                    .bind(&aid)
                    .execute(&state_bg.db)
                    .await
                    .ok();
                }
            }
        });
    }

    let inserted: MediaAsset =
        sqlx::query_as("SELECT m.*, 0 as used_in_count FROM media_assets m WHERE m.id = ?")
            .bind(&asset_id)
            .fetch_one(&state.db)
            .await
            .map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({"error": e.to_string()})),
                )
            })?;

    Ok(inserted)
}

#[derive(Deserialize)]
struct AddAssetJson {
    video_path: Option<String>,
    filename: Option<String>,
    rights_confirmed: Option<bool>,
}

async fn add_project_asset(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    req: axum::extract::Request,
) -> Result<(StatusCode, Json<Value>), (StatusCode, Json<Value>)> {
    let ct = req
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_lowercase();

    if ct.starts_with("application/json") {
        let (_parts, body) = req.into_parts();
        let bytes = axum::body::to_bytes(body, 1024 * 1024).await.map_err(|e| {
            (
                StatusCode::BAD_REQUEST,
                Json(json!({"error": e.to_string()})),
            )
        })?;
        let req_json: AddAssetJson = serde_json::from_slice(&bytes).map_err(|e| {
            (
                StatusCode::BAD_REQUEST,
                Json(json!({"error": format!("Invalid JSON: {}", e)})),
            )
        })?;
        let vpath = req_json.video_path.unwrap_or_default();
        let raw_name = vpath.strip_prefix("upload://").unwrap_or(&vpath);
        let safe_stored = FsPath::new(raw_name)
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| {
                (
                    StatusCode::BAD_REQUEST,
                    Json(json!({"error": "Invalid video_path"})),
                )
            })?;
        let full_src = FsPath::new(&state.config.temp_dir)
            .join("uploads")
            .join(safe_stored);
        if !full_src.exists() {
            return Err((
                StatusCode::NOT_FOUND,
                Json(json!({"error": "Uploaded file not found"})),
            ));
        }
        let disp = req_json.filename.unwrap_or_else(|| safe_stored.to_string());
        let asset = ingest_validated_asset(
            &state,
            &project_id,
            &full_src,
            &disp,
            req_json.rights_confirmed.unwrap_or(false),
            true,
        )
        .await?;
        return Ok((StatusCode::CREATED, Json(json!({ "asset": asset }))));
    }

    let mut mp: Multipart =
        <Multipart as axum::extract::FromRequest<AppState>>::from_request(req, &state)
            .await
            .map_err(|e| {
                (
                    StatusCode::BAD_REQUEST,
                    Json(json!({"error": format!("Invalid multipart body: {}", e)})),
                )
            })?;
    let uploads_dir = FsPath::new(&state.config.temp_dir).join("uploads");
    tokio::fs::create_dir_all(&uploads_dir).await.ok();

    let mut tmp_file_path: Option<PathBuf> = None;
    let mut raw_filename = "upload.mp4".to_string();
    let mut rights_confirmed = false;

    while let Some(mut field) = mp.next_field().await.map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": e.to_string()})),
        )
    })? {
        let name = field.name().unwrap_or("");
        if name == "rights_confirmed" {
            let txt = field.text().await.unwrap_or_default();
            rights_confirmed = txt == "true" || txt == "1";
        } else if name == "file" || name == "video" {
            raw_filename = field.file_name().unwrap_or("upload.mp4").to_string();
            let tmp_name = format!("tmp_{}", Uuid::new_v4());
            let path = uploads_dir.join(tmp_name);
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
            tmp_file_path = Some(path);
        }
    }

    let Some(src) = tmp_file_path else {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({"error": "No file field found in multipart upload"})),
        ));
    };

    let asset = ingest_validated_asset(
        &state,
        &project_id,
        &src,
        &raw_filename,
        rights_confirmed,
        true,
    )
    .await?;
    Ok((StatusCode::CREATED, Json(json!({ "asset": asset }))))
}

async fn list_project_assets(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let assets: Vec<MediaAsset> = sqlx::query_as(
        "SELECT m.*, COALESCE((SELECT COUNT(DISTINCT u.clip_id) FROM asset_clip_usage u WHERE u.asset_id = m.id), 0) AS used_in_count
         FROM media_assets m
         INNER JOIN project_sources ps ON ps.asset_id = m.id
         WHERE ps.project_id = ?
         ORDER BY ps.sort_order ASC, m.created_at DESC",
    )
    .bind(&project_id)
    .fetch_all(&state.db)
    .await
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
    })?;
    Ok(Json(json!({ "assets": assets })))
}

async fn get_asset(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let asset: MediaAsset = sqlx::query_as(
        "SELECT m.*, COALESCE((SELECT COUNT(DISTINCT u.clip_id) FROM asset_clip_usage u WHERE u.asset_id = m.id), 0) AS used_in_count
         FROM media_assets m WHERE m.id = ?",
    )
    .bind(&id)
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
            Json(json!({"error": "Asset not found"})),
        )
    })?;
    Ok(Json(json!({ "asset": asset })))
}

async fn delete_project_asset(
    State(state): State<AppState>,
    Path((project_id, asset_id)): Path<(String, String)>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    sqlx::query("DELETE FROM project_sources WHERE project_id = ? AND asset_id = ?")
        .bind(&project_id)
        .bind(&asset_id)
        .execute(&state.db)
        .await
        .ok();
    let remaining_links: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM project_sources WHERE asset_id = ?")
            .bind(&asset_id)
            .fetch_one(&state.db)
            .await
            .unwrap_or(0);
    if remaining_links == 0 {
        sqlx::query("DELETE FROM media_assets WHERE id = ?")
            .bind(&asset_id)
            .execute(&state.db)
            .await
            .ok();
    }
    Ok(Json(json!({ "deleted": true })))
}

fn parse_range_header(range_val: &str, total: u64) -> Option<(u64, u64)> {
    let spec = range_val.strip_prefix("bytes=")?;
    let (start_s, end_s) = spec.split_once('-')?;
    if start_s.is_empty() {
        let suffix: u64 = end_s.parse().ok()?;
        return Some((total.saturating_sub(suffix), total.saturating_sub(1)));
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

async fn stream_path_with_range(
    path: &FsPath,
    mime: &str,
    headers: &HeaderMap,
) -> Result<Response, (StatusCode, Json<Value>)> {
    if !path.exists() {
        return Err((
            StatusCode::NOT_FOUND,
            Json(json!({"error": "Media file not ready or missing"})),
        ));
    }
    let mut file = tokio::fs::File::open(path).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
    })?;
    let total = file.metadata().await.map(|m| m.len()).unwrap_or(0);
    let range_hdr = headers
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| parse_range_header(s, total));

    let (status, start, end) = match range_hdr {
        Some((s, e)) => (StatusCode::PARTIAL_CONTENT, s, e),
        None => (StatusCode::OK, 0, total.saturating_sub(1)),
    };
    let len = if total == 0 { 0 } else { end - start + 1 };

    let mut buf = vec![0u8; len as usize];
    if len > 0 {
        file.seek(std::io::SeekFrom::Start(start))
            .await
            .map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({"error": e.to_string()})),
                )
            })?;
        file.read_exact(&mut buf).await.map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
        })?;
    }

    let mut resp = Response::new(axum::body::Body::from(buf));
    *resp.status_mut() = status;
    let h = resp.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(mime)
            .unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream")),
    );
    h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    h.insert(
        header::CONTENT_LENGTH,
        HeaderValue::from_str(&len.to_string()).unwrap(),
    );
    if status == StatusCode::PARTIAL_CONTENT {
        h.insert(
            header::CONTENT_RANGE,
            HeaderValue::from_str(&format!("bytes {}-{}/{}", start, end, total)).unwrap(),
        );
    }
    Ok(resp)
}

async fn load_asset_row(
    state: &AppState,
    id: &str,
) -> Result<MediaAsset, (StatusCode, Json<Value>)> {
    sqlx::query_as("SELECT m.*, 0 as used_in_count FROM media_assets m WHERE m.id = ?")
        .bind(id)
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
                Json(json!({"error": "Asset not found"})),
            )
        })
}

async fn serve_asset_file(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, (StatusCode, Json<Value>)> {
    let asset = load_asset_row(&state, &id).await?;
    stream_path_with_range(FsPath::new(&asset.stored_path), &asset.mime, &headers).await
}

async fn serve_asset_proxy(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, (StatusCode, Json<Value>)> {
    let asset = load_asset_row(&state, &id).await?;
    let p = asset.proxy_path.as_deref().unwrap_or(&asset.stored_path);
    let mime = if asset.proxy_path.is_some() {
        "video/mp4"
    } else {
        &asset.mime
    };
    stream_path_with_range(FsPath::new(p), mime, &headers).await
}

async fn serve_asset_filmstrip(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, (StatusCode, Json<Value>)> {
    let asset = load_asset_row(&state, &id).await?;
    let p = asset.filmstrip_path.ok_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            Json(json!({"error": "Filmstrip not ready yet"})),
        )
    })?;
    stream_path_with_range(FsPath::new(&p), "image/jpeg", &headers).await
}

async fn serve_asset_waveform(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Response, (StatusCode, Json<Value>)> {
    let asset = load_asset_row(&state, &id).await?;
    let p = asset.waveform_path.ok_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            Json(json!({"error": "Waveform not ready yet"})),
        )
    })?;
    stream_path_with_range(FsPath::new(&p), "application/json", &headers).await
}

#[derive(Deserialize)]
struct FeatureUpdateReq {
    timeline_editor: Option<bool>,
    cache_budget_bytes: Option<u64>,
    rights_notice_accepted: Option<bool>,
}

async fn read_bool_setting(state: &AppState, key: &str, default_val: bool) -> bool {
    let row: Option<String> = sqlx::query_scalar("SELECT value FROM app_settings WHERE key = ?")
        .bind(key)
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten();
    match row.as_deref() {
        Some("true") | Some("1") => true,
        Some("false") | Some("0") => false,
        _ => default_val,
    }
}

async fn get_feature_settings(
    State(state): State<AppState>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let timeline_editor =
        read_bool_setting(&state, "timeline_editor", default_timeline_editor_enabled()).await;
    let rights_notice_accepted = read_bool_setting(&state, "rights_notice_accepted", false).await;
    let cache_budget_bytes = load_cache_budget(&state).await;
    let cache_used_bytes: u64 = cache_dirs_for_state(&state)
        .iter()
        .map(|d| dir_total_bytes(d))
        .sum();
    Ok(Json(json!({
        "timeline_editor": timeline_editor,
        "rights_notice_accepted": rights_notice_accepted,
        "cache_budget_bytes": cache_budget_bytes,
        "cache_used_bytes": cache_used_bytes,
    })))
}

async fn put_feature_settings(
    State(state): State<AppState>,
    Json(req): Json<FeatureUpdateReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if let Some(te) = req.timeline_editor {
        sqlx::query(
            "INSERT INTO app_settings (key, value, updated_at) VALUES ('timeline_editor', ?, datetime('now'))
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = datetime('now')",
        )
        .bind(if te { "true" } else { "false" })
        .execute(&state.db)
        .await
        .ok();
    }
    if let Some(b) = req.cache_budget_bytes {
        let clamped = b.clamp(512 * 1024 * 1024, 200 * 1024 * 1024 * 1024);
        sqlx::query(
            "INSERT INTO app_settings (key, value, updated_at) VALUES ('cache_budget_bytes', ?, datetime('now'))
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = datetime('now')",
        )
        .bind(clamped.to_string())
        .execute(&state.db)
        .await
        .ok();
        let dirs = cache_dirs_for_state(&state);
        evict_cache_to_budget(&dirs, clamped);
    }
    if let Some(rc) = req.rights_notice_accepted {
        sqlx::query(
            "INSERT INTO app_settings (key, value, updated_at) VALUES ('rights_notice_accepted', ?, datetime('now'))
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = datetime('now')",
        )
        .bind(if rc { "true" } else { "false" })
        .execute(&state.db)
        .await
        .ok();
    }
    get_feature_settings(State(state)).await
}

async fn clear_cache_route(
    State(state): State<AppState>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let dirs = cache_dirs_for_state(&state);
    let cleared = clear_cache_dirs(&dirs);
    Ok(Json(json!({
        "cleared_bytes": cleared,
        "cache_used_bytes": dirs.iter().map(|d| dir_total_bytes(d)).sum::<u64>(),
    })))
}

async fn list_quarantine_admin(
    State(state): State<AppState>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let qdir = data_root_for_temp(&state.config.temp_dir).join("quarantine");
    let entries = list_quarantine_entries(&qdir);
    let total_bytes: u64 = entries.iter().map(|e| e.bytes).sum();
    Ok(Json(json!({
        "count": entries.len(),
        "total_bytes": total_bytes,
        "ttl_hours": DEFAULT_QUARANTINE_TTL_SECS / 3600,
        "max_bytes": MAX_QUARANTINE_BYTES,
        "entries": entries,
    })))
}

async fn cleanup_quarantine_admin(
    State(state): State<AppState>,
    body: Option<Json<Value>>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let ttl_secs = body
        .as_ref()
        .and_then(|v| v.get("ttl_seconds").and_then(|t| t.as_u64()))
        .unwrap_or(DEFAULT_QUARANTINE_TTL_SECS);
    let qdir = data_root_for_temp(&state.config.temp_dir).join("quarantine");
    let (deleted, freed_bytes) = cleanup_quarantine(&qdir, ttl_secs, MAX_QUARANTINE_BYTES);
    Ok(Json(json!({
        "deleted": deleted,
        "freed_bytes": freed_bytes,
    })))
}
