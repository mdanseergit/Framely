use axum::{routing::get, Router, Json};
use serde_json::json;
use crate::state::AppState;

pub fn health_router() -> Router<AppState> {
    Router::new()
        .route("/health", get(health_check))
        .route("/healthz", get(health_check))
        .route("/readyz", get(ready_check))
        .route("/", get(root))
}

async fn root() -> Json<serde_json::Value> {
    Json(json!({
        "name": "Framely API",
        "version": "0.1.0",
        "docs": "/healthz"
    }))
}

async fn ready_check(
    axum::extract::State(state): axum::extract::State<AppState>,
) -> (axum::http::StatusCode, Json<serde_json::Value>) {
    let db_ok = sqlx::query("SELECT 1").execute(&state.db).await.is_ok();
    let ffmpeg_ok = novaclip_worker::pipeline::ingest::check_ffmpeg_present().await.is_ok();
    let ready = db_ok && ffmpeg_ok;
    let code = if ready {
        axum::http::StatusCode::OK
    } else {
        axum::http::StatusCode::SERVICE_UNAVAILABLE
    };
    (
        code,
        Json(json!({
            "ready": ready,
            "database": db_ok,
            "ffmpeg": ffmpeg_ok
        })),
    )
}

async fn health_check(
    axum::extract::State(state): axum::extract::State<AppState>,
) -> Json<serde_json::Value> {
    let db_ok = sqlx::query("SELECT 1")
        .execute(&state.db)
        .await
        .is_ok();
    Json(json!({
        "status": if db_ok { "healthy" } else { "degraded" },
        "database": if db_ok { "connected" } else { "disconnected" }
    }))
}
