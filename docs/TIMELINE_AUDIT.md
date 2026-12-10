# Framely Timeline Editor — Phase T0 Codebase Audit (`docs/TIMELINE_AUDIT.md`)

**Date:** 2026-12-09  
**Branch:** `feature/timeline-editor` (branched from `origin/main` at `2f9e017`)  
**Scope:** Read-only architecture audit prior to implementing multi-file footage upload (T1) and the CapCut-style multi-track timeline editor (T2–T8).

---

## 1. Clip Storage & Render Pipeline Today

- **Database schema (`backend/crates/db/src/models.rs`, `backend/migrations/`):**
  - `tasks` stores job config, transcript cache (`transcript_cache`), template/intensity defaults, and `stage_timings`.
  - `generated_clips` stores per-clip outputs: `file_path`, `draft_file_path`, `render_status` (`draft` | `final`), `start_time`, `end_time`, `duration`, `transcript_text`, `template_id`, `edit_plan_json` (`017`), `blueprint_json`, `why_it_works`, `hook_technique`, `outro_type`, `sentence_start_id`, `sentence_end_id`, and `qa_passed` (`018`).
  - `clip_edit_versions` (`017`) stores sequential `EditPlan` snapshots per clip, **not** multi-track timelines, assets, or op inverses.
- **`ShortBlueprint` (`backend/crates/worker/src/pipeline/story.rs`):** Holds story-complete segment bounds (`src_start`, `src_end`), `hook` (`technique`, `text`, `alternatives`, `start`, `end`), `outro` (`type`, `text`), `why_it_works`, `scores`, and critic `fatal_flaws`.
- **Templates & `EditPlan` (`backend/crates/worker/src/pipeline/templates.rs`):** Defines 30 declarative presets across 10 categories (`TemplateDefinition`) plus `EditPlan` (`template_id`, `intensity`, `hook_text`, `lower_third_name`, `emphasis_words`, `zoom_cues`, `sfx_cues`, `broll_queries`, `music_mood`, `transition`, `color_grade`, `profanity_mask`, `trim_silences`, `auto_emoji`, `progress_bar`).
- **ASS & FFmpeg Renderer (`backend/crates/worker/src/pipeline/caption.rs`, `shorts_render.rs`):**
  - `caption.rs::build_ass_from_edit_plan` turns `DeepgramWord[]` into `.ass` dialogues with word-level `\k`/`\t` animation, active-word colors, profanity masking, and hook banners.
  - `shorts_render.rs::render_single_pass_clip` compiles one FFmpeg command (`-ss pre_seek -i src -ss post_seek -t dur`) applying center-crop or blurred `fit` scaling, optional punch-in zoom, color grade, fade-in, `drawbox` progress bar, `drawtext` hook/lower-third badges, `ass='...':fontsdir='...'`, synthesized `aeval` SFX cues, `afftdn` noise reduction, and `-14 LUFS` `loudnorm`.
  - **Gap:** Rendering writes directly from `ShortBlueprint` + `EditPlan` with no multi-track composition, no overlay image/audio/PiP items, and no timeline schema.
- **Reframing (`backend/crates/worker/src/pipeline/reframe.rs`, `crop.rs`, `backend/novaclip_reframe/auto_reframe.py`):**
  - `auto_reframe.py` uses MediaPipe (`Apache-2.0`) subject/face tracking to produce cropped MP4s, while `shorts_render.rs` currently renders full-frame center crops (`scale/crop`) or blurred `fit` without preserving cached ±5 s trim handles.

---

## 2. Current Clip Editor UI & Upload Entry Points

- **Editor UI (`frontend/src/pages/ClipEditor.tsx`, 563 lines):**
  - Uses a 3-zone grid: left = clip thumbnail list; center = `<video src={clipFileUrl}>` + HTML hook pill + manual numeric `trimStart`/`trimEnd` `<Input>` fields + `Render exact preview frame` JPEG check button; right = single active tab (`Captions | Layout | Hook | B-roll | Audio | Translate`).
  - **Gaps:** No multi-track timeline, no playhead or scrub ruler, no waveform or filmstrip tracks, no live caption canvas/JASSUB preview, no inline caption text/word editing, no media/audio/image/video overlay insertion, no undo/redo, and no autosave revision history.
- **Home Entry (`frontend/src/pages/Home.tsx`, 472 lines):**
  - Accepts only 1 link or 1 video file (`selectedFile: File | null`) into `SetupModal` for moment selection.
  - **Gaps:** No multi-file drag-and-drop footage upload, no "Just edit this video" option skipping clip selection, no Media Bin per project, and no support for audio, image, font, or subtitle uploads.
- **Frontend Dependencies (`frontend/package.json`):** React `19.0.0`, Vite `6.3.5`, TypeScript `5.8.3`, Tailwind `4.1.0`, `lucide-react`, `framer-motion`, `sonner`. Neither `zustand` nor `jassub` is installed yet.

---

## 3. Current Upload Path & Security Posture

- **Upload Endpoints (`backend/crates/api/src/routes/media.rs`, `frontend/nginx.conf`, `config.rs`):**
  - Configured limit: `MAX_VIDEO_UPLOAD_BYTES=5000000000` (`5 GB`) synchronized across `config.rs`, `DefaultBodyLimit::max(5 * 1024 * 1024 * 1024)` in `media.rs`, and `client_max_body_size 5G` in `nginx.conf`.
  - **Legacy `POST /media/upload`:** Streams multipart field `"video"` directly to `temp/uploads/{uuid}.{ext}` without buffering the whole file in RAM.
  - **Resumable tus-style `/api/v1/uploads` (`POST`, `HEAD`, `PATCH`):** Streams chunks to disk with `upload-offset` conflict checks, deletes `{id}.meta.json` when finished, and returns `upload://{uuid}.{ext}`.
  - **Security & Pipeline Gaps:**
    - Extensions come from client `filename` sanitization without magic-byte sniffing or `ffprobe` / `fontTools` validation.
    - No SHA-256 content-hash dedupe (`temp/uploads` stores a fresh UUID on every upload).
    - No metadata stripping (`ffmpeg -map_metadata -1`), image/frame bomb checks, rotation/VFR/HDR normalization, or quarantine handling.
    - `Home.tsx` (`api.uploadVideo`) still uses single-POST `/media/upload` instead of resumable chunked `/api/v1/uploads`.

---

## 4. Proxy, Thumbnail, Waveform & Media Serving Support

- **Proxy:** `download.rs::create_proxy_video` builds `{stem}_proxy360.mp4` (`scale=-2:360`, default GOP), but it is unused by the editor and not encoded for 60 fps short-GOP timeline scrubbing (`540p`, `-g 15`).
- **Thumbnails:** Only single-frame clip posters (`/tasks/{id}/clips/{clip_id}/thumbnail`) and 4 QA review JPEGs (`qa.rs`) exist; there is no filmstrip thumbnail sprite generator.
- **Waveforms:** No multi-resolution audio peak extraction exists.
- **Clip Streaming (`backend/crates/api/src/routes/clips.rs`):** `serve_clip` streams files via `ReaderStream` with full `HTTP 206 Partial Content` byte-range support and blocks `?download=1` until `render_status == "final"`.

---

## 5. Cache Keys (`perf.rs`, `story.rs`, `outputs/`)

- `perf.rs` (`cache_key_hex`, `cache_lookup`, `cache_store`) caches **remote source downloads & sections** under `~/.framely/cache` (`10 GB` LRU) by `Sha256(url | variant | range)`.
- `story.rs` caches `video_sentences` and `VideoDigest` in SQLite keyed by `(video_id, transcript_hash)`.
- **Gap:** Rendered clip exports in `outputs/{task_id}/` have **no content-addressed render cache** keyed by timeline JSON + asset hashes + template version, forcing full re-encodes on minor timeline tweaks.

---

## 6. MCP & REST Edit Surface + Legacy Stubs

- **Open MCP (`backend/crates/api/src/routes/open_mcp.rs` + `brain_mcp.rs`, 54 tools):**
  - `framely_edit_clip` (`open_mcp.rs:509`) only mutates `start_time`/`end_time`/`duration` strings in SQLite when explicit numeric `start`/`end` args are passed and ignores natural-language `instruction`.
  - No MCP tools exist for structured timeline queries/ops (`get_timeline`, `apply_timeline_ops`, `add_asset`, `list_assets`, `set_caption_style`, `retime_captions`, `export_clip`, `restore_revision`).
- **REST Stubs in `backend/crates/api/src/routes/tasks.rs` (`1893–1938`):**
  - `split_clip` (`POST .../split`): **Stub** returning `"Split queued"`.
  - `regenerate_clip` (`POST .../regenerate`): **Stub** returning `"Regenerate queued"`.
  - `update_captions` (`PATCH .../captions`): **Stub** ignoring payload `_req` and returning `"Captions updated"`.
  - `merge_clips` (`POST .../clips/merge`): **Stub** returning `"Merge queued"`.
  - `trim_clip` (`PATCH .../clips/{clip_id}`): Destructively trims the already-rendered `.mp4` rather than updating non-destructive timeline source in/out bounds.
- **Legacy AI Edit (`backend/crates/api/src/routes/ai_edit.rs` & `NovaEdit.tsx`):**
  - `reframe`, `change_captions`, `boost_originality`, `add_meme`, and `merge` sequentially re-encode over rendered output MP4s (e.g., double-burning captions, hardcoding `WAIT WHAT?!` `drawtext`, `-c copy` concat). Under Timeline Principle 6, these will be routed through non-destructive Timeline ops or cleanly retired.
- **Story Hook/Outro Route (`backend/crates/api/src/routes/api_v1.rs::story_edit_clip_route`):** Mutates `blueprint_json` + triggers `bulk_edit_route` re-render; will be unified onto the derived `Timeline` document in T2–T6.
