-- Phase T2: Versioned Timeline Documents & Compressed Revision History

CREATE TABLE IF NOT EXISTS timelines (
    id TEXT PRIMARY KEY,
    clip_id TEXT NOT NULL UNIQUE,
    task_id TEXT NOT NULL,
    schema_version INTEGER NOT NULL DEFAULT 1,
    revision INTEGER NOT NULL DEFAULT 1,
    document_json TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE INDEX IF NOT EXISTS idx_timelines_task ON timelines(task_id);

CREATE TABLE IF NOT EXISTS timeline_revisions (
    id TEXT PRIMARY KEY,
    timeline_id TEXT NOT NULL,
    revision INTEGER NOT NULL,
    label TEXT NOT NULL DEFAULT 'Edit',
    ops_json TEXT NOT NULL,
    inverse_ops_json TEXT NOT NULL,
    snapshot_blob BLOB,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    UNIQUE(timeline_id, revision)
);

CREATE INDEX IF NOT EXISTS idx_timeline_revisions_tl ON timeline_revisions(timeline_id, revision DESC);
