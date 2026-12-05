-- Step N: Real Sentence Layer (S1..Sn), Whole-Video Digest, StoryBlueprint & Critic Feedback

CREATE TABLE IF NOT EXISTS video_sentences (
    video_id TEXT NOT NULL,
    transcript_hash TEXT NOT NULL,
    sentences_json TEXT NOT NULL,
    digest_json TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    PRIMARY KEY (video_id, transcript_hash)
);

CREATE TABLE IF NOT EXISTS clip_feedback (
    id TEXT PRIMARY KEY,
    clip_id TEXT NOT NULL,
    task_id TEXT NOT NULL,
    thumb INTEGER NOT NULL,
    reason TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

ALTER TABLE generated_clips ADD COLUMN blueprint_json TEXT;
ALTER TABLE generated_clips ADD COLUMN why_it_works TEXT;
ALTER TABLE generated_clips ADD COLUMN hook_technique TEXT;
ALTER TABLE generated_clips ADD COLUMN outro_type TEXT;
ALTER TABLE generated_clips ADD COLUMN sentence_start_id TEXT;
ALTER TABLE generated_clips ADD COLUMN sentence_end_id TEXT;
ALTER TABLE generated_clips ADD COLUMN critic_passed INTEGER NOT NULL DEFAULT 1;
ALTER TABLE generated_clips ADD COLUMN fatal_flaws_json TEXT;
