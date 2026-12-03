-- Step H & Step I: Brain Protocol persistence, agent badge columns, and Clip QA gate reports

ALTER TABLE tasks ADD COLUMN made_by_agent INTEGER NOT NULL DEFAULT 0;
ALTER TABLE tasks ADD COLUMN agent_client_name TEXT;
ALTER TABLE tasks ADD COLUMN brain_mode TEXT NOT NULL DEFAULT 'hybrid';
ALTER TABLE tasks ADD COLUMN workspace_dir TEXT;

CREATE TABLE IF NOT EXISTS video_transcripts (
    video_id TEXT PRIMARY KEY,
    duration_seconds REAL NOT NULL DEFAULT 0,
    language TEXT NOT NULL DEFAULT 'unknown',
    source TEXT NOT NULL DEFAULT 'unknown',
    words_json TEXT NOT NULL,
    full_text TEXT NOT NULL,
    chapters_json TEXT,
    candidates_json TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS brain_plans (
    id TEXT PRIMARY KEY,
    video_id TEXT NOT NULL,
    plan_kind TEXT NOT NULL,
    version INTEGER NOT NULL DEFAULT 1,
    idempotency_key TEXT,
    payload_json TEXT NOT NULL,
    agent_name TEXT,
    undone INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_brain_plans_idem
    ON brain_plans(video_id, plan_kind, idempotency_key)
    WHERE idempotency_key IS NOT NULL;

CREATE TABLE IF NOT EXISTS clip_qa_reports (
    clip_id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL,
    passed INTEGER NOT NULL,
    checks_json TEXT NOT NULL,
    warnings_json TEXT NOT NULL,
    stats_json TEXT NOT NULL,
    thumbnails_json TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);
