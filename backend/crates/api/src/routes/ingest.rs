use axum::{
    extract::State,
    http::StatusCode,
    routing::{delete, get, post, put},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::state::AppState;
use novaclip_worker::load_link_access_options;
use novaclip_worker::pipeline::ingest::{probe_link, run_doctor};

pub fn ingest_router() -> Router<AppState> {
    Router::new()
        .route("/tasks/probe", post(probe_handler))
        .route("/api/v1/ingest/probe", post(probe_handler))
        .route("/api/v1/ingest/support", get(ingest_support_handler))
        .route(
            "/api/v1/settings/link-access",
            get(get_link_access).put(update_link_access),
        )
        .route(
            "/api/v1/settings/link-access/cookies",
            delete(clear_cookies),
        )
        .route("/api/v1/doctor", get(doctor_handler))
}

#[derive(Deserialize)]
struct ProbeReq {
    url: String,
    #[serde(default)]
    allow_playlist: bool,
}

async fn probe_handler(
    State(state): State<AppState>,
    Json(req): Json<ProbeReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let mut opts = load_link_access_options(&state.db, &state.config.temp_dir).await;
    opts.allow_playlist = req.allow_playlist;

    match probe_link(&req.url, &opts).await {
        Ok(res) => Ok(Json(serde_json::to_value(res).unwrap_or_default())),
        Err(err) => Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "error": err })),
        )),
    }
}

async fn get_link_access(
    State(state): State<AppState>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let row: Option<(
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        i32,
        i64,
    )> = sqlx::query_as(
        "SELECT cookies_encrypted, cookies_updated_at, cookies_from_browser, pot_provider_url, ytdlp_proxy, cobalt_api_url, source_height, max_duration_seconds FROM link_access_settings WHERE id = 1",
    )
    .fetch_optional(&state.db)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": e.to_string()}))))?;

    if let Some((cookies_enc, cookies_updated_at, browser, pot, proxy, cobalt, height, max_dur)) =
        row
    {
        Ok(Json(json!({
            "has_cookies": cookies_enc.as_deref().map(|s| !s.is_empty()).unwrap_or(false),
            "cookies_updated_at": cookies_updated_at,
            "cookies_from_browser": browser.unwrap_or_default(),
            "pot_provider_url": pot.unwrap_or_default(),
            "ytdlp_proxy": proxy.unwrap_or_default(),
            "cobalt_api_url": cobalt.unwrap_or_default(),
            "source_height": height,
            "max_duration_seconds": max_dur,
        })))
    } else {
        Ok(Json(json!({
            "has_cookies": false,
            "cookies_from_browser": "",
            "pot_provider_url": "",
            "ytdlp_proxy": "",
            "cobalt_api_url": "",
            "source_height": 1080,
            "max_duration_seconds": 14400
        })))
    }
}

#[derive(Deserialize)]
struct UpdateLinkAccessReq {
    cookies_text: Option<String>,
    cookies_from_browser: Option<String>,
    pot_provider_url: Option<String>,
    ytdlp_proxy: Option<String>,
    cobalt_api_url: Option<String>,
    source_height: Option<i32>,
    max_duration_seconds: Option<i64>,
}

async fn update_link_access(
    State(state): State<AppState>,
    Json(req): Json<UpdateLinkAccessReq>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    if let Some(ref cookies) = req.cookies_text {
        let encrypted = if cookies.trim().is_empty() {
            None
        } else {
            Some(novaclip_db::encrypt_secret(cookies))
        };
        sqlx::query(
            "UPDATE link_access_settings SET cookies_encrypted = ?, cookies_updated_at = datetime('now'), updated_at = datetime('now') WHERE id = 1",
        )
        .bind(encrypted)
        .execute(&state.db)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": e.to_string()}))))?;
    }

    sqlx::query(
        r#"UPDATE link_access_settings SET
            cookies_from_browser = COALESCE(?, cookies_from_browser),
            pot_provider_url = COALESCE(?, pot_provider_url),
            ytdlp_proxy = COALESCE(?, ytdlp_proxy),
            cobalt_api_url = COALESCE(?, cobalt_api_url),
            source_height = COALESCE(?, source_height),
            max_duration_seconds = COALESCE(?, max_duration_seconds),
            updated_at = datetime('now')
           WHERE id = 1"#,
    )
    .bind(req.cookies_from_browser)
    .bind(req.pot_provider_url)
    .bind(req.ytdlp_proxy)
    .bind(req.cobalt_api_url)
    .bind(req.source_height.map(|h| h.clamp(360, 4320)))
    .bind(req.max_duration_seconds.map(|d| d.clamp(60, 43200)))
    .execute(&state.db)
    .await
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
    })?;

    get_link_access(State(state)).await
}

async fn clear_cookies(
    State(state): State<AppState>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    sqlx::query(
        "UPDATE link_access_settings SET cookies_encrypted = NULL, cookies_updated_at = NULL, updated_at = datetime('now') WHERE id = 1",
    )
    .execute(&state.db)
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": e.to_string()}))))?;

    Ok(Json(json!({ "cleared": true })))
}

async fn ingest_support_handler(
    State(state): State<AppState>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let rows: Vec<(String, String, Option<String>, Option<String>, Option<String>, String)> = sqlx::query_as(
        "SELECT platform, status, ytdlp_version, sample_url, notes, checked_at FROM ingest_platform_status ORDER BY platform ASC",
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    if !rows.is_empty() {
        let platforms: Vec<Value> = rows
            .into_iter()
            .map(
                |(platform, status, ytdlp_version, sample_url, notes, checked_at)| {
                    json!({
                        "platform": platform,
                        "status": status,
                        "ytdlp_version": ytdlp_version,
                        "sample_url": sample_url,
                        "notes": notes,
                        "checked_at": checked_at,
                    })
                },
            )
            .collect();
        return Ok(Json(json!({ "platforms": platforms })));
    }

    let candidates = ["data/ingest_matrix.json", "backend/data/ingest_matrix.json"];
    for path in candidates {
        if let Ok(raw) = tokio::fs::read_to_string(path).await {
            if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                return Ok(Json(val));
            }
        }
    }

    Ok(Json(json!({ "platforms": [] })))
}

async fn doctor_handler(State(state): State<AppState>) -> Json<Value> {
    let opts = load_link_access_options(&state.db, &state.config.temp_dir).await;
    let report = run_doctor(&opts).await;
    Json(serde_json::to_value(report).unwrap_or_default())
}
