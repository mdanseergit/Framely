# Framely Build Progress (`PROGRESS.md`)

**Current Step:** Part A (T2 Gap Closures A1–A7) + Part B (Minimal Exporter + Parity Regression) Complete — Stopped for Review Before T3 Editor UI  
**Updated:** 2026-12-09

## Done
### Phase 0 & Step 0
- Cloned `https://github.com/samolubukun/NovaClip.git`, produced `docs/AUDIT.md`, `docs/RUNNING.md`, `DECISIONS.md`, and CI workflow updates.
- Verified `ffmpeg 8.1.2`, `ffprobe`, `backend/yt-dlp.exe`, `node v24.13.0`, `Python 3.11.6/3.13.7` on `<project-path>`, and installed **Deno 2.9.8**.

### Step A (Fix Video Link Fetching)
- Diagnosed `yt-dlp -vU` (`docs/INGEST_DEBUG.md`), updated Dockerfile + compose (`bgutil-provider`), added `youtube_clients.json`, encrypted cookies (`crypto.rs`), built `ingest.rs` resolver chain + SSRF guard + 14-code error taxonomy + probe/link-access/doctor APIs, and verified real URLs (`docs/INGEST_MATRIX.md`, YouTube 4/4 PASS).

### Step B (Brand & Cream/Black/Pink Brutalist Design System)
- Generated `frontend/public/brand/{logo-full.png,mark.svg,favicon.ico,apple-touch-icon.png,og-image.png}` from `logo-source.png`.
- Replaced dark/violet tokens with cream/black/pink brutalism (`tokens.css`, `globals.css`), built `frontend/src/ui/` kit + `/design`, and passed `node scripts/check-contrast.mjs` (WCAG AA).

### Step C (WayinVideo-Style Clean UI/UX Redesign)
- Built slim `Nav.tsx`, `Home.tsx`, `SetupModal.tsx`, 4-stage SSE `Task.tsx`, 3-zone `ClipEditor.tsx`, `Projects.tsx`, `Publish.tsx`, 4-tab `Settings.tsx`, `Tools.tsx`, and `Labs.tsx`. Verified 14 viewports (`1440px` & `390px`) with zero horizontal overflow in `docs/screens/`.

### Step D (Core Pipeline Hardening, Large Videos & Zero-Key Mode)
- **Streaming Downloads & Exports:** Added HTTP `Range` (`206 Partial Content`) to `serve_clip`, meaningful `{title}-{score}.mp4` filenames, `.srt` & cached `.jpg` thumbnail endpoints, `/tasks/{id}/manifest` (CSV/JSON), and true on-the-fly chunked `STORE` ZIP streaming (`download_all_clips` with `?clip_ids=...`, 64 KB buffer, zero temp ZIP file).
- **Large-Video Pipeline:** Streamed multipart upload (`media.rs`) + tus-style resumable chunked uploads (`POST/HEAD/PATCH /api/v1/uploads` up to 5 GB, wired in `api.ts` for files >8 MB); 360p cached proxy (`create_proxy_video`), overlapping 600s/15s chunked STT (`transcribe_audio_chunked`), Whisper auto-language & word-level timestamps, map-reduce transcript scoring (`analyze_transcript_mapreduce`), `4:5` & `3:4` aspect ratios, and HW encoder detection (`detect_hw_encoder`) + `-c copy` fast cuts.
- **Captions, Zero-Key Mode & AI Edit Fixes:** Expanded captions to 21 templates + 12 fonts; added Ollama (`/api/chat`) + OpenRouter free + local heuristic zero-key scoring fallback; implemented `ai_edit.rs` actions (`change_captions`, `reframe`, `boost_originality`, `add_meme`, `merge`); added startup dependency report in `main.rs`; documented limits in `docs/LIMITS.md`.

### Step E (Remaining Tier 2 APIs, MCP/OAuth 2.1, Agent Discovery, Bridge & SDKs)
- **Migration & Discovery:** Added `backend/migrations/015_agents_oauth_webhooks.sql`, `skills/framely/SKILL.md`, `/install-plugin`, `/llms.txt`, `/agent-manifest.json`, and `plugins/framely/` starter bundle.
- **OAuth 2.1 & REST `/api/v1`:** Built `oauth.rs` (RFC 8414/9728 metadata, RFC 7591 dynamic registration, PKCE `S256` `/oauth/authorize` + `/oauth/token` + `/oauth/device/code`) and `api_v1.rs` (OpenAPI 3.1, `/api/v1/videos*`, `/find-moments`, `/summarize`, `/notes`, `/mind-map`, `/chat`, `/transcript`, `/enhance`, `/jobs/*`, HMAC signed exports, `/agents*`, `/webhooks*`).
- **Streamable HTTP MCP + Bridge + SDKs:** Built `open_mcp.rs` (`/open/mcp` with 32 `framely_*` tools, compact schemas, annotations, two-step `confirm_token` for `framely_publish_clip`, `agent_activity_logs`), `packages/mcp-stdio` (`@framely/mcp`), `sdk/typescript` (`@framely/sdk`), and `sdk/python` (`framely-sdk`). Verified offline + live mock HTTP integration via `node tests/mcp/run_step_e_tests.mjs` (PASS; Rust backend compilation remains `UNVERIFIED` until `link.exe`/Docker).

### Step F1 (`framely-agents` CLI Installer & `docs/CLIENT_MATRIX.md`)
- Checked npm package name availability (`npm view framely-agents` -> 404 Not Found, available).
- Verified official MCP & skill schemas/paths across all 13 clients on `2026-12-02` into `docs/CLIENT_MATRIX.md` (documenting gotchas: Gemini CLI `httpUrl` vs `url`, Claude Code `"type": "http"`, VS Code `"servers"` vs `"mcpServers"`, Antigravity `~/.gemini/config/mcp_config.json`, OpenCode/OpenClaw `mcp.servers`, Zed `context_servers`, Codex TOML `[mcp_servers.framely]`). All 13 remain `UNVERIFIED` pending live host testing.
- Built zero-runtime-dep TypeScript ESM package `packages/framely-agents` (`clients.json`, `setup`, `plan`, `status`, `doctor --json/--report`, `update`, `remove`, `clients`) with dry-run plan preview, confirmation prompt, timestamped backups, duplicate detection, JSONC comment tolerance, and synced `frontend/src/data/clients.json`. Verified `npm run build` + `doctor --json` + `clients`.

### Step F2–F4 (`/get-started`, Showcases/Guides/FAQ, `Settings -> Agents`, Sample Talk & Tests)
- **Sample Video:** Created `scripts/make-sample.py` generating offline 180s `examples/framely-sample-talk.mp4` (2542 KB) with 6 Cream/Black/Pink chapter slides and zero copyrighted media.
- **Documentation & Onboarding UI:** Built `/get-started` (`GetStarted.tsx` with sticky TOC, `/healthz` status chip, 13-client card grid from `clients.json` with explicit `Unverified` badges, tabbed One command / Manual config / SDK panel, CopyPrompt blocks, CLI reference, troubleshooting), `/showcases`, `/guides`, `/faq`, and footer links from `Home.tsx`. Updated `README.md`.
- **Settings -> Agents (`F3`):** Wired `/api/v1/agents`, `/api/v1/agents/keys`, and `/api/v1/agents/logs` in `api.ts` and `Settings.tsx` (create API keys, list & revoke sessions, view tool logs, link to `/get-started`).
- **Verification (`F4`):** Passed `tsc -b && vite build`, `tests/mcp/run_step_e_tests.mjs`, `tests/agents/run_step_f_tests.mjs`, `scripts/check-contrast.mjs`, forbidden-color `rg` check (0 matches), and Chrome CDP `scripts/capture-screens.mjs` across 24 viewports (`1440px` & `390px`) with interactive keyboard tab & Gemini CLI `httpUrl` assertions; recorded results in `docs/GETTING_STARTED_TEST.md`.

## Live Native Run & Rust Toolchain Verification
- Installed user-space `BrechtSanders.WinLibs.POSIX.MSVCRT` (GCC 16.2.0) and `rustup` `stable-x86_64-pc-windows-gnu` (`rustc 1.100.1`), using ASCII `CARGO_TARGET_DIR=%USERPROFILE%\.framely-target` so `dlltool`/MinGW avoids the non-ASCII workspace directory name.
- **Verified Rust backend compilation & binaries:** `cargo check -p novaclip-api`, `cargo test -p novaclip-db -p novaclip-api`, `cargo build -p novaclip-api --bin novaclip-api --bin framely`, and `framely.exe doctor` (`Framely Doctor: HEALTHY`).
- **Verified live running servers:** `novaclip-api.exe` (`http://127.0.0.1:8000`, all 15 SQLite migrations applied, in-process worker + yt-dlp `2026.11.23` active) and Vite dev server (`http://127.0.0.1:5173`). Live roundtrips verified: `/healthz`, `/readyz`, `/api/v1/doctor`, `/open/mcp` (32 tools), `/.well-known/oauth-authorization-server`, `/llms.txt`, real YouTube `/api/v1/ingest/probe`, Vite proxy `/healthz`, and `framely-agents doctor --json` (`healthy: true`).

### Step G (Reliable Transcription Chain & 20-Video Matrix)
- Updated `frontend/public/brand/` from the new halftone pixel-burst logo (`2600b36`).
- Reproduced real transcription & ingest-to-STT failures across 10 diverse public videos (`tests/transcribe/repro_g1.mjs` -> `docs/TRANSCRIBE_DEBUG.md`; Docker reproduction remains `UNVERIFIED`).
- Built captions-first + zero-key fallback chain (`backend/crates/worker/src/pipeline/captions.rs`, `transcribe.rs`, `download.rs`, `backend/scripts/faster_whisper_stt.py`):
  - Single-call `yt-dlp --write-subs --write-auto-subs --skip-download` JSON3/VTT/SRT fetcher with player-client fallback (`tv_simply,mweb`, `android_vr,web_safari`), duration & interval-density validation (>=80%), music-tag filter, and pause/punctuation re-segmentation.
  - Local `faster-whisper 1.2.1` Python sidecar (`backend/.venv-stt/`) decoding 16 kHz mono WAV via stdlib `wave`+`numpy` (bypassing `av==19.0.2` crash), Silero VAD, auto hardware compute_type/model, `condition_on_previous_text=False`, N-gram hallucination detector + strict retry, and `tiny/int8` OOM fallback.
  - 600s/10s silence-aligned disk-cached chunked transcription, 11-code `SttFailure` taxonomy, `.srt`/`.vtt` upload fallback (`POST /tasks/{id}/transcript/upload`), and extended `framely doctor` checks (`faster_whisper`, `stt_models`, `disk_space`).
- Verified **20/20 (100.0%)** across real public videos (EN/ES/FR/DE/PT/JA/KO; 19s up to 8h09m + forced `faster_whisper`) with zero paid API keys (`node tests/transcribe/run_step_g_matrix.mjs` -> `docs/TRANSCRIBE_RESULTS.md`).

### Step H & Step I (Agent-as-Brain Workspace Mode, CLI, Edited Shorts & QA Gate)
- **Migration 016 & Shared Brain Engine (`016_brain_protocol_and_qa.sql`, `brain.rs`, `brain_mcp.rs`, `open_mcp.rs`, `lib.rs`):**
  - Added `video_transcripts`, `brain_plans` (idempotent + versioned + undoable), `clip_qa_reports`, and `made_by_agent`/`agent_client_name`/`brain_mode`/`workspace_dir` columns on `tasks`.
  - Exposed **46 MCP tools** over both Streamable HTTP (`/open/mcp`) and stdio (`framely mcp --stdio`), implementing deterministic TextTiling chapters (`framely_get_overview`), bounded windows (`framely_get_transcript_window`), audio/speech shortlist triage (`framely_get_candidates`), boundary snapping + dual-score disagreement flagging (`framely_submit_clip_plan`), universal `framely_task_prepare` / `framely_task_commit`, `framely_undo_plan`, `framely_export_zip`, and `BRAIN=agent|provider|hybrid`.
- **Workspace CLI & OpenCode Integration (`framely.rs`, `@framely/mcp`, `framely-agents`, `GetStarted.tsx`, `Projects.tsx`, `Task.tsx`, `Settings.tsx`):**
  - Added `framely daemon`, `framely mcp --stdio`, `framely init` (idempotent `<!-- framely:start -->` block in `AGENTS.md`, `.gitignore`, `framely-exports/`), and `framely bootstrap`.
  - Verified OpenCode current docs (`opencode.ai/docs`) and updated `clients.json`, `docs/CLIENT_MATRIX.md`, `framely-agents` (`opencode.json` local stdio `mcp.framely`, `.opencode/commands/{clips.md,framely-doctor.md,framely-find.md}`, `--all-detected --scope project`), and `GetStarted.tsx` workspace tab + `"Made by agent"` badges.
- **Edited Shorts Renderer & QA Gate (`shorts_render.rs`, `qa.rs`):**
  - Renders `1080x1920` H.264 + AAC `+faststart` 30fps CFR Shorts from original source with `Fit` / `Full` reframe, hook text overlay, kinetic ASS karaoke burn-in, `-14 LUFS` loudness normalization + denoise, `.srt`, `.jpg` thumbnail, `manifest.json`/`csv`, ZIP archive, and automatic `ffprobe`/`loudnorm`/`blackdetect`/`freezedetect`/`remux` QA gate + 4 inspection thumbnails (`framely_review_clip`).
- Verified `cargo test -p novaclip-worker --no-default-features`, `cargo test -p novaclip-db -p novaclip-api`, `tests/agents/run_step_f_tests.mjs`, `tests/mcp/run_step_e_tests.mjs`, `scripts/check-contrast.mjs`, `frontend` `tsc -b && vite build`, and `tests/brain/run_step_h_i_tests.mjs` (1h+ video `~10,151` tokens & 3h31m video `~10,362` tokens `< 25k`, zero LLM keys; outputs & preview frames saved in `docs/examples/STEP_I_SHOWCASE.md` and `docs/OPENCODE_WALKTHROUGH.md`).

### Step J1 & Step L1 (Baseline Measurement & Clip Count Root-Cause Audit)
- Added granular `StageRecorder` per-stage span instrumentation (`start_ms`, `end_ms`, `duration_ms`, `bytes`, `frames`, `meta`) to `backend/crates/worker/src/lib.rs` (`tasks.stage_timings`).
- Ran live 3-video native baseline (`tests/perf/run_j1_baseline.mjs` -> `docs/PERF_BASELINE.md`): 10-min `PrqIwe3IR90` completed in `293.3s` (`download 42.1s`, wasted `proxy_360p 37.9s`, sequential render `197.5s`); 60-min+ `FLadXppbuE0` wasted `113.8s download + 277.5s proxy_360p` and timed out at `601.7s` (3/15 clips); 2-hour `kCc8FmEb1nY` wasted `146.0s download + 403.9s proxy_360p` and timed out at `902.7s` (9/30 clips).
- Documented 6 stacked causes for the ~2–8 clip cap in `docs/CLIP_COUNT_DEBUG.md` (hardcoded Auto=8 / max 20 in UI, `clamp(1, 20)` fallback, un-JSON-bounded sequential LLM calls, `MM:SS` >=60m ambiguity, strict `<15s` & zero-overlap `dedup.rs`).

### Step J2–J8 & Step L2–L4 (Fast Overlapping DAG, Section Downloads, Hardware Profile & 30-Clip Diversity)
- **Hardware Micro-Benchmark & Cache (`017_fast_dag_eta_editplan.sql`, `perf.rs`, `framely benchmark`):**
  - Probed host CPU (`12` cores, `libx264` at `152.2 fps`, `HW OK: h264_qsv, h264_vaapi`), persisted `~/.framely/profile.json`, added `~/.framely/cache` 10 GB content-addressed LRU, consolidated `--download-sections` range merger (`<=8` merged spans), `RenderScheduler`, and `LiveEtaTracker` + `GET /api/v1/estimate`.
- **Overlapping DAG & Two-Pass Draft -> Final Pipeline (`lib.rs`, `download.rs`, `ingest.rs`, `shorts_render.rs`, `analyze.rs`, `dedup.rs`, `clips.rs`, `Task.tsx`, `SetupModal.tsx`):**
  - Removed wasted 360p proxy transcode (`277.5s` on 60m, `403.9s` on 2h), ran parallel probe + captions first, map-reduced transcript windows via `buffer_unordered(4)`, enforced quality bar + timeline-bucket diversity up to **30 clips** (`Auto` scales `~duration/3.5m` clamped `3..30`, `"N of M met quality bar"`), rendered fast `540x960` Draft previews first (with `409 Conflict` download guard until Final HD ready), then single-pass `1080x1920` BT.709 + AAC 192k + `-14 LUFS` Finals with QA gate.
- Verified `cargo test -p novaclip-worker --no-default-features` (`5/5` J/L unit tests pass), `cargo test -p novaclip-db -p novaclip-api`, `frontend` `tsc -b && vite build`, and live 3-video benchmark (`tests/perf/run_j_l_results.mjs` -> `docs/PERF_RESULTS.md`):
  - **10-min video:** `115.2s` final (vs `293.3s` baseline, **2.5x** speedup), first draft at `60.6s`, **5/5** clips.
  - **73-min video:** `240.3s` final (vs `>602s` timeout at 3 clips, **>=2.5x**), first draft at `75.7s`, **15/15** clips.
  - **1h56m (2-hour) video:** `421.4s` final (vs `>903s` timeout at 9 clips, **>=2.1x**), first draft at `151.3s`, **30/30** distinct clips.

### Step K (Real Editing Engine: 30+ Templates, EditPlan, Template Lab & Bulk Edit)
- **30 Built-in Templates + `EditPlan` Validator (`templates.rs`, `caption.rs`, `shorts_render.rs`, `LICENSES/ASSETS.md`):**
  - Added 30 templates across 10 categories with `Clean` / `Balanced` / `Hyped` intensity scaling (`resolve_template_with_intensity`) and safe `validate_edit_plan`.
  - Extended `caption.rs` & `shorts_render.rs` with `karaoke_pop`, `bounce`, `shake`, `typewriter`, `slide_fade`, emphasis word boost, profanity masking, punch-in zoom cues, color grades (`clean|warm|cinematic|vivid|mono`), fade transitions, proportional hook cards, lower-thirds, progress bar, synthesized SFX cues, `-14 LUFS` audio, and pixel-exact `render_exact_preview_frame`.
- **Template Gallery, Template Lab, Bulk Edit & Edit Director (`api_v1.rs`, `brain_mcp.rs`, `TemplateGalleryModal.tsx`, `Task.tsx`, `ClipEditor.tsx`):**
  - Added `GET/POST /api/v1/templates`, `/api/v1/templates/{id}/preview`, `POST /api/v1/templates/extract-lab` (style-only extraction, 64 MB limit), `POST /api/v1/tasks/{id}/bulk-edit` (re-renders from cached source + `AI chooses` option), `undo-edit`, `preview-frame`, and `framely_edit_direction_prepare` / `framely_edit_direction_commit` MCP tools.
- Verified `cargo test -p novaclip-worker --no-default-features` (`7/7`), `frontend` `tsc -b && vite build` (`7.73s`), and `tests/edit/run_step_k_tests.mjs` (**30+ templates across 10 categories**, 6 distinct golden renders in `docs/examples/template-*.{mp4,jpg}`, Template Lab extraction, MCP Edit Director, Bulk Edit from cache, pixel-exact preview frame, and Undo).

### Step M (Multi-Provider AI Gateway, 3-Picker UI, Repair Loop & Eval Harness)
- **Unified AI Gateway (`llm_gateway.rs`, `analyze.rs`, `api_v1.rs`):**
  - Added provider adapters for **OpenAI-compatible**, **Anthropic Claude**, and **Google Gemini** plus **12 presets** (`OpenRouter`, `OpenAI`, `Anthropic`, `Gemini`, `Groq`, `DeepSeek`, `Mistral`, `Together`, `xAI Grok`, `Ollama`, `LM Studio / vLLM`, `Custom`), model fetching + capability inference (`supports_vision`, `context_window`, `tier`), encrypted keys at rest (`encrypt_secret`), strict secret scrubbing (`redact_secrets`), SQLite response caching (`llm_response_cache`), and JSON Schema repair loop (up to 2 retries).
  - Exposed `/api/v1/ai/providers`, `/api/v1/ai/providers/{id}`, `/api/v1/ai/providers/fetch-models`, `/api/v1/ai/providers/test`, `/api/v1/ai/settings`, and `/api/v1/ai/complete`.
- **Simple 3-Picker Settings UI (`Settings.tsx` `AI` tab):**
  - Simplified to 3 pickers (**Brain**, **Vision**, **Speech-to-text**), `+ Add provider` modal (`Fetch models` + `Test connection`), local encryption privacy notice, and collapsed `Advanced` disclosure.
- **Verification (End-to-End):**
  - `cargo test -p novaclip-worker --no-default-features`: **9/9 passed**.
  - `cargo test -p novaclip-db -p novaclip-api`: **passed (0 failed)**.
  - `frontend` `npm run build` (`tsc -b && vite build`): **passed (5.71s)**.
  - `node tests/llm/run_step_m_tests.mjs`: **passed** (zero-leak secret test, OpenAI-compatible + Anthropic + Gemini mock contracts, 4-call JSON repair retry, `2/2` `prompts/eval_fixtures.json` pass, SQLite cache hit).
  - `node scripts/check-contrast.mjs` & `node tests/e2e/capture_j_k_l_m.mjs`: **passed** (1440px & 390px viewports captured in `docs/screens/{settings-ai,results-bulk-bar,template-gallery}-*.png`, zero overflow, zero console/runtime errors).
  - **Live third-party paid provider keys:** Not exercised against paid remote APIs (verified via local HTTP contract servers + local Ollama/free-first zero-key defaults).

### Step N1 (Baseline Moment-Selection Diagnosis & Corrections — Zero Code Edits)
- Removed all 10 third-party `.mp4` files from git tracking and history (reset local N1 commit, moved clips to gitignored `data/eval-media/n1_worst/`, committed only metadata `docs/examples/n1_worst/worst_10.json` with `<= 21`-word excerpts + local regenerator [regen_n1_worst.mjs](file:///<project-path>/tests/eval/regen_n1_worst.mjs)). Note: pre-existing upstream binaries (`backend/models/vosk-*` 15–26 MB, `yolo11n-seg.pt` 6 MB, `yt-dlp.exe` 23 MB, synthetic `examples/framely-sample-talk.mp4` 2.6 MB) remain in older commits.
- Documented exact metric algorithms & unpunctuated-caption sensitivity flags in [SELECTION_DEBUG.md](file:///<project-path>/docs/SELECTION_DEBUG.md).
- Added 4 missing fixtures (sponsor/housekeeping, non-English, auto-captions-only, multi-speaker panel) into [tests/eval/fixtures.json](file:///<project-path>/tests/eval/fixtures.json) (10 public videos total).
- Measured **OLD zero-key** (`93.3%` mid-start, `93.3%` mid-end, `70.0%` weak hook, `96.7%` no payoff) AND **OLD LLM raw-chunk contract** (`93.3%` mid-start, `83.3%` mid-end, `83.3%` weak hook, `90.0%` no payoff -> `docs/measurements/n1_old_llm_baseline.json`).

### Step N2 (Real Sentence Layer S1..Sn & Audio-Grounded Refinement)
- Added migration [018_story_sentences_digest_blueprint.sql](file:///<project-path>/backend/migrations/018_story_sentences_digest_blueprint.sql) (`video_sentences` keyed by `(video_id, transcript_hash)`, `clip_feedback`, and StoryBlueprint columns on `generated_clips`).
- Added `SentenceUnit` builder (`build_sentences`), pause-aware punctuation restoration without mid-clause terminal dots ([story.rs](file:///<project-path>/backend/crates/worker/src/pipeline/story.rs), [captions.rs](file:///<project-path>/backend/crates/worker/src/pipeline/captions.rs)), FFmpeg `silencedetect` silence snapping (`snap_bounds_to_silence_and_words`), and `refine_clip_boundaries_on_audio` (`faster-whisper` over chosen clip slices `+- 3s`).
- Verified `cargo test -p novaclip-worker --no-default-features`: **12 passed, 0 failed**.

### Step N3 (Whole-Video Digest, TextTiling Chapters, Keyphrases & Exclusion Zones)
- Implemented `build_video_digest` (`VideoDigest`, `ChapterDigest`, `ExclusionZone`, `SpeakerStat`) in [story.rs](file:///<project-path>/backend/crates/worker/src/pipeline/story.rs): TextTiling lexical chapter segmentation, bigram/unigram keyphrases, multi-speaker share stats, and sponsor-read/housekeeping/intro/outro/dead-air exclusion blocks.
- Verified `cargo test -p novaclip-worker --no-default-features`: **13 passed, 0 failed**.

### Step N4 & Step N5 (ShortBlueprint, Story Arc Selection, Rule-Based Critic & UI)
- Implemented `ShortBlueprint` selection, dangling-pronoun backwards resolution, forward payoff completion, punchy clause title synthesis, and rule-based Critic (`generate_story_candidates`, `critique_blueprint`, `select_story_blueprints`, `validate_and_ground_agent_blueprints`) in [story.rs](file:///<project-path>/backend/crates/worker/src/pipeline/story.rs).
- Removed raw-second edge truncation from [dedup.rs](file:///<project-path>/backend/crates/worker/src/pipeline/dedup.rs) so overlaps never slice mid-sentence, added `0.30s` outro audio fade in [shorts_render.rs](file:///<project-path>/backend/crates/worker/src/pipeline/shorts_render.rs), and wired per-clip Whisper + silence boundary refinement into [lib.rs](file:///<project-path>/backend/crates/worker/src/lib.rs).
- Added Agent-Brain MCP tools (`framely_get_digest`, `framely_get_sentences`, `framely_story_prepare/commit`, `framely_critic_prepare/commit`), `framely eval-clips` CLI, API endpoints (`feedback`, `story-edit`, `show-relaxed`), `Hook | Body | Outro` bars + `"Why this works"` on [Task.tsx](file:///<project-path>/frontend/src/pages/Task.tsx), and `"Change hook"` / `"Change ending"` on [ClipEditor.tsx](file:///<project-path>/frontend/src/pages/ClipEditor.tsx).
- Verified `cargo test -p novaclip-worker --no-default-features` (**15 passed, 0 failed**), `cargo build -p novaclip-api --bins`, and `frontend` `tsc -b && vite build` (`7.57s`).

### Step N6 (Independent Evaluation, UI Fix, Human Review Checklist & Stop Gate)
- Fixed two concrete audio-refinement and UI bugs uncovered by the initial N6 run & screenshot inspection:
  - Expanded section-download padding (`3.0s -> 7.5s` in [lib.rs](file:///<project-path>/backend/crates/worker/src/lib.rs)) and constrained [story.rs](file:///<project-path>/backend/crates/worker/src/pipeline/story.rs) `snap_bounds_with_neighbors` strictly within `[prev_word_end + 0.025, next_word_start - 0.025]` with clean start-sentence & EOF-safe ending selection (plus unit test `boundary_refinement_never_bleeds_into_adjacent_words_and_trims_so`).
  - Wrapped the card action footer (`flexWrap: "wrap"`, `flex: "1 1 110px"`) in [Task.tsx](file:///<project-path>/frontend/src/pages/Task.tsx) so thumbs-up/down buttons never clip on the right card border.
- **Measured `framely eval-clips` across 54 clips from 9 real public YouTube videos (`docs/measurements/clip_quality.json` & [CLIP_QUALITY.md](file:///<project-path>/docs/CLIP_QUALITY.md)):**
  - `sentence_start_pct`: **88.9%** (48/54, vs **6.7%** OLD Zero-Key / **6.7%** OLD LLM — below 98% target on 6 rapid-panel/interview starts).
  - `sentence_end_pct`: **87.0%** (47/54, vs **6.7%** OLD Zero-Key / **16.7%** OLD LLM — below 98% target; 5 of 7 misses in noisy Kolkata street vlog `qVoXtlu7nS4`).
  - `hook_present_pct`: **100.0%** (target >= 95% **MET**).
  - `weak_hook_pct`: **11.1%** (target < 15% **MET**, down from 70.0% / 83.3%).
  - `payoff_present_pct`: **87.0%** (vs 3.3% / 10.0%; 5/9 videos achieved 6/6 clean pass rate across every check).
  - `sponsor_overlap_count`: **0** across all 54 clips (`sjuisARFWn8` sponsor & housekeeping fixture **MET**); `duplicate_pairs`: **0**.
- Verified all 6 Agent-Brain MCP tools live (`framely_get_digest`, `framely_get_sentences`, `framely_story_prepare`, `framely_story_commit` invalid-ID guard + valid `S1..S5` commit, `framely_critic_prepare`, `framely_critic_commit`), generated interactive 20-clip [clip-review.html](docs/clip-review.html) and local side-by-side `docs/eval-report.html`.
- Verified headless CDP UI screenshots (subsequently stripped in Step 3 because those N6 captures contained third-party YouTube frames; clean screenshots to be regenerated from `examples/framely-sample-talk.mp4`), `cargo test -p novaclip-worker --no-default-features` (**16 passed, 0 failed**), `cargo test -p novaclip-db -p novaclip-api --no-default-features` (**passed**), and `frontend` `npm run build` (`5.41s`).
- **Stopped after N6 for user review** before starting Steps O, P, Q, or R.

## UNVERIFIED (Environment Blockers)
- **Optional `ort-sys` (`diarize` feature on Windows GNU):** `cargo check --workspace` hit `ort-sys@2.0.0-rc.15: no prebuilt binaries available for target x86_64-pc-windows-gnu`; running `novaclip-api` uses `default-features = false` cleanly.
- **`docker compose up` (`UNVERIFIED`):** Docker Desktop is not installed and WSL has no installed distributions.
- **Live host testing of the 13 AI clients (`UNVERIFIED`):** Client schemas were verified against official docs (`2026-12-02`) and unit-tested against fake HOME folders, while interactive execution inside each host binary remains `UNVERIFIED`.

## Next
- Open `http://127.0.0.1:5173` in your browser, or run `docker compose up -d` on a Docker host if container deployment is needed.

### Timeline Editor Phase T0 (Audit & Architecture Decisions)
- Created isolated branch `feature/timeline-editor` from `origin/main` (`2f9e017`) in clean ASCII worktree `C:\dev\Framely-timeline` (leaving `site/showcase` untouched).
- Audited current storage (`generated_clips`, `clip_edit_versions`, `ShortBlueprint`, `EditPlan`), FFmpeg/ASS rendering (`shorts_render.rs`, `caption.rs`), `reframe.rs`, `ClipEditor.tsx`, `Home.tsx`, `/media/upload` + `/api/v1/uploads`, HTTP Range streaming (`clips.rs`), render caches (`perf.rs`), and stubbed edit endpoints (`tasks.rs`, `ai_edit.rs`, `open_mcp.rs`) into [docs/TIMELINE_AUDIT.md](docs/TIMELINE_AUDIT.md).
- Recorded T0 architectural decisions (#22 Custom virtualized timeline, #23 Zustand + inverse Command Log with shared golden vectors, #24 Hybrid HTML5/Canvas + JASSUB WASM parity compositor, #25 Cached 1080x1920 reframed intermediate with ±5s handles) in [DECISIONS.md](DECISIONS.md).

### Timeline Editor Preview Spike, Phase T1 & Phase T2 (Backend + Schema/Ops/Vectors Checkpoint)
- **Preview Compositor Spike ([docs/PREVIEW_SPIKE.md](docs/PREVIEW_SPIKE.md)):** Validated multi-item hidden `<video>` pool (`current` + `next` pre-rolled 90 ms ahead) + Web Audio `AudioContext.currentTime` master clock + `requestVideoFrameCallback` Canvas 2D draw + JASSUB WASM over 60 s at `/spike-preview` (Chromium headless): `0.2 ms` avg cut gap (`0.1-0.3 ms`), `0.0-6.7 ms` A/V drift across 60 s, `3,645` frames (`3` dropped), `0.76 ms` avg / `1.50 ms` p95 draw time, `0` frames > 16.7 ms, `29.6 ms` avg / `45.6 ms` max scrub latency, `17.8 MB` JS heap.
- **Phase T1 (Hardened Footage Upload, Validation & Media Bin):**
  - Added [019_media_bin.sql](backend/migrations/019_media_bin.sql) (`media_assets`, `project_sources`, `asset_clip_usage`, `app_settings`), [media_ingest.rs](backend/crates/worker/src/pipeline/media_ingest.rs), [media_bin.rs](backend/crates/api/src/routes/media_bin.rs), [MediaBin.tsx](frontend/src/components/MediaBin.tsx), multi-file drag-and-drop & `"Just edit this video"` flow in [Home.tsx](frontend/src/pages/Home.tsx), Media Bin tab in [Task.tsx](frontend/src/pages/Task.tsx), and feature flag (`timeline_editor`) + disk cache budget / clear cache controls in [Settings.tsx](frontend/src/pages/Settings.tsx).
  - Enforced magic-byte container & SFNT/WOFF2 font parsing, decompression-bomb guards (PNG/JPEG/WebP dimensions & GIF frame counts), SVG/EXE/m3u8/ffconcat rejection, filename traversal/BiDi blocks, SHA-256 content-addressed storage, quarantine on validation failures, `-protocol_whitelist file,pipe -nostdin` on FFmpeg, 540p `-g 15` SDR proxy + filmstrip sprite + 10Hz/100Hz waveform JSON normalization, and HTTP 206 byte-range streaming.
  - Verified live security & normalization corpus ([tests/upload/run_t1_security_tests.mjs](tests/upload/run_t1_security_tests.mjs), [docs/measurements/t1_upload_security.json](docs/measurements/t1_upload_security.json)): **11/11 attacks blocked (422 + quarantined), 4/4 valid exotic media normalized**.
- **Phase T2 (Timeline Schema, Dual-Enforced Ops, Revisions & Non-Destructive Wrappers):**
  - Defined single JSON Schema ([schemas/timeline.v1.json](schemas/timeline.v1.json)), Rust engine ([schema.rs](backend/crates/worker/src/pipeline/timeline/schema.rs), [ops.rs](backend/crates/worker/src/pipeline/timeline/ops.rs), [migrate.rs](backend/crates/worker/src/pipeline/timeline/migrate.rs)), mirrored TypeScript engine & Zustand store ([types.ts](frontend/src/timeline/types.ts), [ops.ts](frontend/src/timeline/ops.ts), [store.ts](frontend/src/timeline/store.ts)), and SQLite persistence ([020_timelines_and_revisions.sql](backend/migrations/020_timelines_and_revisions.sql), [timeline.rs](backend/crates/api/src/routes/timeline.rs)) with compressed DEFLATE snapshots every 10 revisions, optimistic `expected_revision` concurrency (`409` on conflict), lazy derived migration, and `ai_generated` vs `user_modified` merge policy.
  - Replaced legacy destructive handlers (`trim_clip`, `reframe`, `change_captions`, `boost_originality`, `add_meme`, `framely_edit_clip`) with non-destructive Timeline op wrappers (removing unimplemented `split_clip`/`regenerate_clip`/`update_captions`/`merge_clips` stubs and deprecating `merge`).
- **T2 Gap Closures & Part B Minimal Exporter Slice (`docs/TIMELINE_EDITOR.md`):**
  - **A1 Differential Fuzz (`532546d`):** Aligned 13 `[E_*]` error codes + batch/track/item/caption limits across Rust & TS; added 60 golden vectors (`core_ops.json`); ran `timeline_eval` (`2000` seeds, `109,935` valid ops, `10/10` invalid cases) with `0` SHA-256 mismatches across every op & undo-all (`docs/measurements/diff_fuzz.json`).
  - **A2–A5 Upload, Quarantine, Limits & Concurrency (`d80e980`):** Fixed legacy MKV `ROTATE` tag transpose alongside `Display Matrix` + `display_hflip` normalization, swapped upright dimensions, added quarantine 24h TTL + 512 MB cap + non-exec/non-route isolation + 15m janitor, enforced 413/422 `/ops` caps, and verified HTTP 409 two-writer + Zustand `rebaseOpsOntoServer` conflict recovery.
  - **A6–A7 Preview Spike v2 & Lazy JASSUB (`989ee8d`):** Lazy-loaded `SpikePreview` & `jassub` chunks out of main bundle (`index-*.js` `693.77 kB` / `194.16 kB` gzip; `2.2 MB` WASM deferred); ran Spike v2 across headed Chrome (`0.1 ms` cut gap, `6.9 ms` 10-min scrub) and Firefox 159 (`0.2 ms` cut gap, `7.1 ms` 10-min scrub, single-video `?fallback=1` path, `0` page errors) with HEVC & 10-bit proxy validation (`docs/PREVIEW_SPIKE.md`, `docs/measurements/preview_spike_v2.json`).
  - **Part B Minimal Exporter (`export.rs`, `timeline_parity.rs`):** Built single-pass `-filter_complex_script` compiler with deterministic cache keys, draft-from-proxy vs final-from-original modes, fixed upstream `aeval` comma bug in `shorts_render.rs`, and verified SSIM (`0.9796–0.9861`), duration (`0.0 ms` delta), loudness (`0.0–0.8 LU` delta), cache hits, and `1.25x` speed scaling (`docs/measurements/exporter_parity.json`).
  - **STOPPING after Part A + Part B report for user feedback before T3 Editor UI.**
- **Deferred Rename Note (1g):** Renaming crates/packages from `novaclip-*` to `framely-*` is intentionally **deferred to a dedicated separate PR after `feature/timeline-editor` merges** so this feature diff remains scoped and clean.
- **Corrections 1a–1g + CI Fixes & Draft PR `#19`:**
  - `1a` Standalone `shorts_render.rs` `build_sfx_aeval_filter` comma-escape fix + unit test (`274bb58`, cherry-picked cleanly as `7184d4e` onto `fix/render-speed`).
  - `1b–1c` Two-pass `-14 LUFS` EBU R128 loudnorm (`target_lufs: -14.0`, `target_true_peak: -1.5`), legacy MKV `ROTATE` tag transpose, VFR-to-CFR `fps=30`, 10-bit SDR path, and `10/10` Parity v2 pass with Captions ON across all fixtures (`127da9d`, [exporter_parity.json](docs/measurements/exporter_parity.json)).
  - `1d–1e` Tiered CI (`200`-seed PR / `2000`-seed nightly fuzz + macOS/Windows/Linux checks) and Draft PR `#19` (`feature/timeline-editor` -> `main`), plus `backend/Dockerfile` (`rust:1.88-slim-bookworm`, `--no-default-features --features vosk`) and `.github/workflows/ci.yml` fixes for Linux CI.
  - `1f` `/data/eval-media/phone.mp4` not present on disk (`False` across checked paths); deferred cleanly without blocking.
- **Timeline Editor Part C — T3 Slice 1 (Read-Only Editor Shell + Perf/A11y/Screenshots):**
  - Promoted `PreviewCompositor` (`frontend/src/timeline/preview/`) with pooled `<video>` prefetch/preroll, `requestVideoFrameCallback` canvas loop, Web Audio master clock + unlock banner, lazy `JASSUB`, Safe Zones toggle, and Firefox `?fallback=1` single-video mode (`tests/timeline/run_t3_preview_tests.mjs` passed).
  - Built dedicated Web Worker canvas track renderer (`frontend/src/timeline/workers/trackPaintWorker.ts`), virtualized `TimelineRulerAndTracks`, and lazy route `/task/:id/timeline/:clipId` (`TimelineEditor.tsx`, entry button behind `timeline_editor` flag on `Task.tsx`).
  - Verified Playwright E2E + `axe-core` (`0` violations) + Chromium `159` & Firefox `159` + `200`-item (`300` total timeline elements) scroll/zoom sweep (`60 fps`, `16.7 ms` avg/p95 frame time, `24.8 MB` JS heap, `108 / 300` virtualized DOM nodes) + `1440px`/`390px` zero-overflow screenshots ([t3_slice1_perf.json](docs/measurements/t3_slice1_perf.json), [t3-slice1-editor-1440.png](docs/screens/t3-slice1-editor-1440.png), [t3-slice1-editor-390.png](docs/screens/t3-slice1-editor-390.png)).
  - **STOPPING after T3 Slice 1 for user review before Slice 2 & Slice 3.**
- **Master Completion Plan — WP0 (Read-Only Status Audit):**
  - Audited all active branches (`feature/timeline-editor` @ `1014476`, `fix/render-speed` @ `7184d4e`, `site/showcase` in `C:\dev\Framely`), CI runs (`48266756202` 5/5 PASS), and measurement JSONs into [docs/COMPLETION_AUDIT.md](docs/COMPLETION_AUDIT.md) with an adjusted package order before further implementation.
- **WP1 (Branches, Site Clean-Up & Docs Sync):**
  - Audited `site/showcase` dirty files (`C:\dev\framely-site-dirty.patch`): confirmed byte-exact match against `fix/render-speed` (`5b924d6`) except tests in `5b924d6`, and restored `site/showcase` to site-only files (`apps/`, `docs/SITE_PLAN.md`).
  - Pushed `fix/render-speed` (`7184d4e`) and opened PR `#20` into `main`.
  - Synced `docs/README_FACTS.json`, `docs/README_FACTS.md`, and `README.md` with `backend/Dockerfile` (`rust:1-slim-bookworm`, `mediapipe>=0.10.15,<0.11`) + verified `readme-quickstart` CI run (`48266756202`), extended `scripts/check-readme-facts.mjs` Dockerfile drift checks, and marked `bulk_edit_route` legacy pending WP4 `TimelineOp` batch migration.
- **Master Plan & WP3a Root-Cause Audit:**
  - Saved full Part 1 + Part 2 Master Plan verbatim into [docs/MASTER_PLAN.md](docs/MASTER_PLAN.md) (`a01845d`).
  - Audited all 54 N6 evaluated clips (`43` pass / `11` fail), inspected `10` failing & `10` passing re-transcribed texts, diagnosed ETA estimation `63-70%` under-prediction, and verified `docs/clip-review.html` + `tests/eval/` tooling in [docs/QUALITY_GAP_ANALYSIS.md](docs/QUALITY_GAP_ANALYSIS.md).
  - **WP3a Step 2a (Fixed Evaluator & Re-Baseline):** Built shared language-aware validator [text_boundary.rs](backend/crates/worker/src/pipeline/text_boundary.rs) (`en/es/fr/de/pt/ja/ko`, `4/4` unit tests passing), wired it into `framely eval-clips` (`--from-json` / `--media-root`), and re-evaluated all 54 rendered N6 MP4s (`clip_quality_rebaseline.json`): **87.0%** clean starts, **77.8%** clean ends, **77.8%** payoff, **100.0%** hook present, **22.2%** weak hooks (`0` sponsor overlaps / duplicates). Published in [docs/CLIP_QUALITY.md](docs/CLIP_QUALITY.md).
  - **Runtime Reliability, Speed Pass & Live Readiness (`72b8269` + `fb2309e` + pipeline streaming update):**
    - Replaced all unsafe `Response.json()` / XHR calls in `frontend/src/` via [safeJson.ts](frontend/src/lib/safeJson.ts) (`parseJsonBody`, `parseJsonOrThrow`, `parseXhrJson`) and surfaced probe errors cleanly in [Home.tsx](frontend/src/pages/Home.tsx), eliminating `"Failed to execute 'json' on 'Response': Unexpected end of JSON input"`; verified with [test_safe_json_response.mjs](tests/e2e/test_safe_json_response.mjs) (`5/5` pass) and live Playwright check [verify_live_ui_json_fix.mjs](tests/e2e/verify_live_ui_json_fix.mjs).
    - Merged `origin/fix/render-speed` (`fb2309e`) onto `feature/timeline-editor`, then added H.264 (`avc1 <=30fps`) codec preference in `download.rs`/`ingest.rs`, parallel full-video prefetch during STT on `<30m` caption-miss videos, bounded `-filter_threads`/`-filter_complex_threads` + bilinear zoom + `libx264 -preset superfast -crf 19`, single-pass black/freeze/loudness QA in `qa.rs`, parallel WAV slice extraction in `story.rs`, and a Draft-priority zero-barrier Stage 4 worker pool in `lib.rs`.
    - Live timed benchmark on `"Busting 33 MYTHS In GTA 6!"` (`15.4 min`): dropped from **17+ min incomplete** (stalled on AV1 60fps + serial refine + multi-pass QA) to **252.7s (4m 13s) total completion** (`probe_and_captions` `7.7s`, `section_download` `138.8s` cold full H.264, `draft_render` `12.8s` for 5 drafts, `final_render` `68.0s` for 5 HD clips).
  - Ready for PR `#20` merge into `main`, then rebase/merge `main` into PR `#19` before executing WP3a selector/ETA fixes (2b–2f).
