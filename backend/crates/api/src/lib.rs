#![recursion_limit = "256"]
pub mod config;
pub mod routes;
pub mod state;

use axum::Router;
use tower_http::cors::{Any, CorsLayer};
use tower_http::trace::TraceLayer;

pub use config::Config;
pub use state::AppState;

/// Build the full Axum HTTP router shared by `novaclip-api` and `framely daemon`.
pub fn build_app_router(state: AppState) -> Router {
    let origins: Vec<axum::http::HeaderValue> = state
        .config
        .cors_origins
        .iter()
        .filter_map(|o| o.parse().ok())
        .collect();
    let cors = CorsLayer::new()
        .allow_origin(origins)
        .allow_methods(Any)
        .allow_headers(Any);

    Router::new()
        .merge(routes::health_router())
        .merge(routes::ingest_router())
        .merge(routes::tasks_router())
        .merge(routes::clips_router())
        .merge(routes::media_router())
        .merge(routes::media_bin_router())
        .merge(routes::timeline_router())
        .merge(routes::ai_edit_router())
        .merge(routes::youtube_router())
        .merge(routes::mcp_router())
        .merge(routes::oauth_router())
        .merge(routes::api_v1_router())
        .merge(routes::open_mcp_router())
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
