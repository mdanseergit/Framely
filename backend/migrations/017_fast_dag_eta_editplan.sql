-- Step J, K, L, M schema extensions: Draft-then-Final rendering, Honest ETA, Quality bar, Templates, and LLM Gateway

ALTER TABLE tasks ADD COLUMN eta_low_seconds INTEGER;
ALTER TABLE tasks ADD COLUMN eta_high_seconds INTEGER;
ALTER TABLE tasks ADD COLUMN first_clip_eta_seconds INTEGER;
ALTER TABLE tasks ADD COLUMN quality_bar_note TEXT;
ALTER TABLE tasks ADD COLUMN quality_mode TEXT NOT NULL DEFAULT 'fast';
ALTER TABLE tasks ADD COLUMN template_id TEXT NOT NULL DEFAULT 'auto';
ALTER TABLE tasks ADD COLUMN intensity TEXT NOT NULL DEFAULT 'balanced';

ALTER TABLE generated_clips ADD COLUMN render_status TEXT NOT NULL DEFAULT 'final';
ALTER TABLE generated_clips ADD COLUMN draft_file_path TEXT;
ALTER TABLE generated_clips ADD COLUMN edit_plan_json TEXT;
ALTER TABLE generated_clips ADD COLUMN template_id TEXT NOT NULL DEFAULT 'viral';
ALTER TABLE generated_clips ADD COLUMN qa_passed INTEGER NOT NULL DEFAULT 1;

CREATE TABLE IF NOT EXISTS custom_templates (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    category TEXT NOT NULL DEFAULT 'Custom',
    intensity TEXT NOT NULL DEFAULT 'balanced',
    definition_json TEXT NOT NULL,
    preview_path TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS clip_edit_versions (
    id TEXT PRIMARY KEY,
    clip_id TEXT NOT NULL,
    task_id TEXT NOT NULL,
    version INTEGER NOT NULL,
    edit_plan_json TEXT NOT NULL,
    template_id TEXT NOT NULL,
    intensity TEXT NOT NULL,
    undone INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS llm_providers (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    label TEXT NOT NULL,
    base_url TEXT NOT NULL,
    encrypted_api_key TEXT,
    default_model TEXT NOT NULL,
    vision_model TEXT,
    capabilities_json TEXT NOT NULL DEFAULT '{}',
    custom_headers_json TEXT NOT NULL DEFAULT '{}',
    enabled INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS ai_settings (
    key TEXT PRIMARY KEY,
    value_json TEXT NOT NULL,
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS llm_response_cache (
    prompt_hash TEXT PRIMARY KEY,
    provider_id TEXT NOT NULL,
    model TEXT NOT NULL,
    response_json TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);
