-- Phase T1: Media Bin, Resumable Assets, Security Quarantine & Multi-Source Projects

CREATE TABLE IF NOT EXISTS media_assets (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL DEFAULT 'global',
    kind TEXT NOT NULL, -- video | audio | image | font | subtitle
    display_name TEXT NOT NULL,
    sha256 TEXT NOT NULL,
    ext TEXT NOT NULL,
    mime TEXT NOT NULL,
    stored_path TEXT NOT NULL,
    bytes INTEGER NOT NULL,
    duration_ms INTEGER,
    width INTEGER,
    height INTEGER,
    fps REAL,
    pix_fmt TEXT,
    is_vfr INTEGER NOT NULL DEFAULT 0,
    is_hdr INTEGER NOT NULL DEFAULT 0,
    rotation INTEGER NOT NULL DEFAULT 0,
    proxy_path TEXT,
    filmstrip_path TEXT,
    filmstrip_cols INTEGER,
    filmstrip_rows INTEGER,
    waveform_path TEXT,
    audio_wav_path TEXT,
    loudness_lufs REAL,
    font_family TEXT,
    font_license TEXT,
    status TEXT NOT NULL DEFAULT 'normalizing', -- normalizing | ready | quarantined | failed
    progress INTEGER NOT NULL DEFAULT 0,
    error_message TEXT,
    rights_confirmed INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE INDEX IF NOT EXISTS idx_media_assets_sha256 ON media_assets(sha256);
CREATE INDEX IF NOT EXISTS idx_media_assets_project ON media_assets(project_id);

CREATE TABLE IF NOT EXISTS project_sources (
    project_id TEXT NOT NULL,
    asset_id TEXT NOT NULL,
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    PRIMARY KEY (project_id, asset_id)
);

CREATE TABLE IF NOT EXISTS asset_clip_usage (
    asset_id TEXT NOT NULL,
    clip_id TEXT NOT NULL,
    PRIMARY KEY (asset_id, clip_id)
);

CREATE TABLE IF NOT EXISTS app_settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);
