-- Link access settings (encrypted cookies, browser cookies, PO-token, proxy, quality cap)
CREATE TABLE IF NOT EXISTS link_access_settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    cookies_encrypted TEXT,
    cookies_updated_at TEXT,
    cookies_from_browser TEXT,
    pot_provider_url TEXT,
    ytdlp_proxy TEXT,
    cobalt_api_url TEXT,
    source_height INTEGER NOT NULL DEFAULT 1080,
    max_duration_seconds INTEGER NOT NULL DEFAULT 14400,
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

INSERT OR IGNORE INTO link_access_settings (id, source_height, max_duration_seconds)
VALUES (1, 1080, 14400);

-- Latest per-platform ingest verification snapshot
CREATE TABLE IF NOT EXISTS ingest_platform_status (
    platform TEXT PRIMARY KEY,
    status TEXT NOT NULL,
    ytdlp_version TEXT,
    sample_url TEXT,
    notes TEXT,
    checked_at TEXT NOT NULL DEFAULT (datetime('now'))
);
