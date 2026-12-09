use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Task {
    pub id: String,
    pub status: String,
    pub progress: i32,
    pub progress_message: Option<String>,
    pub source_url: String,
    pub source_title: Option<String>,
    pub source_type: String,
    pub aspect_ratio: String,
    pub num_clips: i32,
    pub font_family: String,
    pub font_size: i32,
    pub font_color: String,
    pub caption_template: String,
    pub add_subtitles: bool,
    pub include_broll: bool,
    pub processing_mode: String,
    pub cut_long_pauses: bool,
    pub pause_threshold_ms: i32,
    pub remove_filler_words: bool,
    /// JSON-encoded Vec<String>, stored as TEXT in SQLite
    pub filtered_words: String,
    pub transcript_cache: Option<String>,
    /// JSON-encoded map, stored as TEXT in SQLite
    pub stage_timings: String,
    pub error_message: Option<String>,
    pub gemini_api_key: Option<String>,
    pub deepgram_api_key: Option<String>,
    pub stt_provider: String,
    pub cancel_requested: bool,
    pub auto_vertical_reframe: bool,
    pub reframe_preset: String,
    pub reframe_frame_skip: i32,
    pub reframe_layout: String,
    pub speaker_active_switch: bool,
    pub split_divider: bool,
    pub originality_boost: String,
    pub translate_language: String,
    pub giphy_api_key: Option<String>,
    /// JSON-encoded StudioPayload for faceless AI video generation
    pub studio_payload: Option<String>,
    pub highlight_color: String,
    pub caption_animation: String,
    pub auto_emojis: bool,
    pub watermark_position: String,
    pub watermark_opacity: f64,
    pub watermark_path: Option<String>,
    /// JSON-encoded NovaEditPayload for agentic editing tasks (source_type = "agentic")
    pub novaedit_payload: Option<String>,
    /// JSON-encoded NovaEditPlan (agentic edit plan / EDL)
    pub edit_plan: Option<String>,
    /// JSON-encoded NovaEditReview (agentic review scores)
    pub review_score: Option<String>,
    /// Selected provider/model identifier for transcript and agent analysis
    pub llm_provider: String,
    /// Per-task OpenRouter key, when supplied by the frontend
    pub openrouter_api_key: Option<String>,
    /// JSON-encoded Nova Repurpose campaign request
    pub repurpose_payload: Option<String>,
    /// JSON-encoded generated Nova Repurpose campaign
    pub repurpose_result: Option<String>,
    pub made_by_agent: bool,
    pub agent_client_name: Option<String>,
    pub brain_mode: String,
    pub workspace_dir: Option<String>,
    pub eta_low_seconds: Option<i32>,
    pub eta_high_seconds: Option<i32>,
    pub first_clip_eta_seconds: Option<i32>,
    pub quality_bar_note: Option<String>,
    pub quality_mode: String,
    pub template_id: String,
    pub intensity: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct GeneratedClip {
    pub id: String,
    pub task_id: String,
    pub clip_order: i32,
    pub filename: String,
    pub file_path: String,
    pub start_time: String,
    pub end_time: String,
    pub duration: f64,
    pub transcript_text: Option<String>,
    pub relevance_score: f64,
    pub virality_score: i32,
    pub hook_score: i32,
    pub engagement_score: i32,
    pub value_score: i32,
    pub shareability_score: i32,
    pub hook_type: Option<String>,
    pub hook_title: Option<String>,
    pub reasoning: Option<String>,
    pub render_status: String,
    pub draft_file_path: Option<String>,
    pub edit_plan_json: Option<String>,
    pub template_id: String,
    pub qa_passed: i64,
    #[sqlx(default)]
    pub blueprint_json: Option<String>,
    #[sqlx(default)]
    pub why_it_works: Option<String>,
    #[sqlx(default)]
    pub hook_technique: Option<String>,
    #[sqlx(default)]
    pub outro_type: Option<String>,
    #[sqlx(default)]
    pub sentence_start_id: Option<String>,
    #[sqlx(default)]
    pub sentence_end_id: Option<String>,
    #[sqlx(default)]
    pub critic_passed: i64,
    #[sqlx(default)]
    pub fatal_flaws_json: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateTask {
    pub source_url: String,
    pub source_type: String,
    pub source_title: Option<String>,
    pub aspect_ratio: String,
    pub num_clips: i32,
    pub font_family: String,
    pub font_size: i32,
    pub font_color: String,
    pub caption_template: String,
    pub add_subtitles: bool,
    pub include_broll: bool,
    pub processing_mode: String,
    pub cut_long_pauses: bool,
    pub pause_threshold_ms: i32,
    pub remove_filler_words: bool,
    pub filtered_words: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskSummary {
    pub id: Uuid,
    pub status: String,
    pub progress: i32,
    pub progress_message: Option<String>,
    pub source_url: String,
    pub source_title: Option<String>,
    pub source_type: String,
    pub clips_count: i64,
    pub created_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct MediaAsset {
    pub id: String,
    pub project_id: String,
    pub kind: String,
    pub display_name: String,
    pub sha256: String,
    pub ext: String,
    pub mime: String,
    pub stored_path: String,
    pub bytes: i64,
    pub duration_ms: Option<i64>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub fps: Option<f64>,
    pub pix_fmt: Option<String>,
    pub is_vfr: i64,
    pub is_hdr: i64,
    pub rotation: i64,
    pub proxy_path: Option<String>,
    pub filmstrip_path: Option<String>,
    pub filmstrip_cols: Option<i64>,
    pub filmstrip_rows: Option<i64>,
    pub waveform_path: Option<String>,
    pub audio_wav_path: Option<String>,
    pub loudness_lufs: Option<f64>,
    pub font_family: Option<String>,
    pub font_license: Option<String>,
    pub status: String,
    pub progress: i64,
    pub error_message: Option<String>,
    pub rights_confirmed: i64,
    #[sqlx(default)]
    pub used_in_count: i64,
    pub created_at: String,
    pub updated_at: String,
}
