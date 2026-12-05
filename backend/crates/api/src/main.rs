use novaclip_api::{build_app_router, AppState, Config};
use novaclip_db::pool::create_pool;
use std::net::SocketAddr;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenv::dotenv().ok();

    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
                "novaclip_api=info,novaclip_worker=info,tower_http=info".into()
            }),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let cfg = Config::from_env()?;

    // Startup dependency report (zero-key vs degraded features)
    let doctor_opts = novaclip_worker::pipeline::ingest::LinkAccessOptions {
        temp_dir: cfg.temp_dir.clone(),
        ..Default::default()
    };
    let doc = novaclip_worker::pipeline::ingest::run_doctor(&doctor_opts).await;
    tracing::info!("=== Framely Startup Dependency Report ===");
    for c in &doc.checks {
        tracing::info!("  [{}] {}: {}", c.status, c.name, c.detail);
    }
    let llm_status = if !cfg.gemini_api_key.is_empty() {
        "Gemini configured"
    } else if !cfg.openrouter_api_key.is_empty() {
        "OpenRouter configured"
    } else {
        "Zero-key mode (Ollama / local heuristic fallback)"
    };
    let stt_status = if !cfg.deepgram_api_key.is_empty() {
        "Deepgram + local Whisper/Vosk"
    } else {
        "Zero-key local Whisper/Vosk"
    };
    tracing::info!(
        "  [INFO] BRAIN: {} | LLM: {} | STT: {} | Max upload: {} MB",
        std::env::var("BRAIN").unwrap_or_else(|_| "hybrid".into()),
        llm_status,
        stt_status,
        cfg.max_video_upload_bytes / 1_000_000
    );
    tracing::info!("=========================================");

    tracing::info!("Connecting to SQLite: {}", cfg.database_url);
    let db = create_pool(&cfg.database_url).await?;

    tracing::info!("Running migrations...");
    sqlx::migrate!("../../migrations")
        .run(&db)
        .await
        .expect("Failed to run migrations");

    let (job_tx, job_rx) = tokio::sync::mpsc::channel::<uuid::Uuid>(256);

    let db_for_worker = db.clone();
    tokio::spawn(async move {
        novaclip_worker::run_worker(db_for_worker, job_rx).await;
    });
    tracing::info!("In-process worker started");

    let state = AppState {
        db,
        job_tx,
        config: cfg,
    };
    let app = build_app_router(state);

    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8000);
    let addr = SocketAddr::from(([0, 0, 0, 0], port));

    tracing::info!("NovaClip API listening on {}", addr);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}
