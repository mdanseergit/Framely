# NovaClip Baseline Audit (`AUDIT.md`)

**Audited upstream:** `https://github.com/samolubukun/NovaClip.git` (`upstream/main`)  
**Audit date:** 2026-12-01  
**Purpose:** Establish exact baseline dependencies, runtime behavior, defects, and gaps before building Framely on top of NovaClip.

---

## 1. Environment & Build Verification Notes

- **Verified locally on this Windows host:**
  - `git` (2.52.0), `node` (v24.13.0), `npm`, `pnpm`, `Python` (3.11.6 & 3.13.7), `ffmpeg` (8.1.2), and `backend/yt-dlp.exe` (2026.07.04) are present.
  - `frontend`: `npm install`, `npx tsc -b`, and `npm run build` (`vite build`) all succeeded cleanly (`dist/` generated in 5.78s).
- **Not installed on this Windows host (blocked live Docker/Cargo execution in Phase 0):**
  - `docker` / Docker Desktop and `rustc` / `cargo` are not installed on this machine, and `wsl` returned `Wsl/E_ACCESS_DENIED`.
  - Consequently, runtime mode statuses below combine **direct static inspection of every backend route, worker pipeline, Dockerfile, and frontend page** plus **verified frontend build/typecheck**. Fixes identified for Docker/Vite/Nginx have been applied and documented in `docs/RUNNING.md`.

---

## 2. Dependency Report (External AI & Third-Party Services)

| Service / Binary | Where Called in Codebase | Used By | Required vs Optional | Zero-Key / Free / Local Fallback |
|---|---|---|---|---|
| **Google Gemini API** (`generativelanguage.googleapis.com`) | `pipeline/analyze.rs`, `pipeline/translate.rs`, `pipeline/studio_llm.rs`, `pipeline/nova_edit.rs`, `pipeline/repurpose.rs`, `routes/ai_edit.rs`, `routes/tasks.rs` (`ai_prompt`, `ai_chat`), `routes/youtube_studio.rs` | Clipper scoring, caption translation, Studio script decomposition, Nova Edit, Repurpose copy, YouTube Studio titles/descriptions/thumbnails, MCP tools | **Required in upstream** for translate, `ai_edit`, `ai_prompt`, `ai_chat`, YouTube thumbnails/titles/descriptions; **Optional** for Clipper/Studio/NovaEdit/Repurpose when OpenRouter is selected | **OpenRouter `:free` models** (`openrouter/free`, Gemma 4, Nemotron 3) already partially wired in `analyze.rs` & `studio_llm.rs`; **Ollama / local LLM** missing (to be added in Phase 6). Thumbnail image generation (`gemini-3.1-flash-image-preview`) has no local fallback yet. |
| **OpenRouter API** (`openrouter.ai/api/v1/chat/completions`) | `pipeline/analyze.rs`, `pipeline/studio_llm.rs`, `pipeline/nova_edit.rs`, `pipeline/repurpose.rs`, `routes/tasks.rs` (`generate_studio_script`), `routes/youtube_studio.rs` | Alternative text/vision LLM | **Optional** | Free router/models (`openrouter/free`, free tier); Ollama local fallback planned in Phase 6. |
| **Deepgram API** (`api.deepgram.com/v1/listen`, `/v1/speak`) | `pipeline/transcribe.rs`, `pipeline/tts.rs` | Cloud STT (Nova-3 diarization) & Aura TTS | **Optional** (though `STT_PROVIDER=deepgram` is the upstream default) | **Local STT:** `vosk` (`vosk-model-small-en-us-0.15` bundled) or `whisper-rs` (`ggml-base.bin`) + local diarization via `speakrs`. **Local/free TTS:** `edge-tts` (via `edge_tts_runner.py` / `python -m edge_tts`) or `gtts` fallback. Note: `faster-whisper` / `whisper.cpp` CLI fallback needed because Docker API binary disables `vosk`/`whisper` features by default! |
| **ElevenLabs API** (`api.elevenlabs.io/v1/text-to-speech`) | `pipeline/tts.rs`, `pipeline/wavespeed.rs` (AI Shorts hook audio) | Neural TTS with character-aligned word timestamps | **Optional** | **Edge-TTS** (`edge_tts_runner.py` uses `SubMaker` word/sentence boundaries) or `gtts` fallback. AI Shorts mode prefers ElevenLabs/Deepgram. |
| **WaveSpeed API** (`api.wavespeed.ai/api/v3/...`) | `pipeline/wavespeed.rs`, `lib.rs` (`process_studio_task`) | Studio AI B-Roll (Seedance), AI Shorts (Flux 2 Pro, Talking Photos, InfiniteTalk), Lyria music | **Optional** (required only for `studio` `ai` and `ai-shorts` modes) | **Stock B-roll fallback:** Pexels → black placeholder frames in `wavespeed.rs`; **Music fallback:** SoundHelix sample MP3 URLs. |
| **transfer.sh** (`WAVESPEED_TEMP_HOST`, default `https://transfer.sh`) | `pipeline/wavespeed.rs:270` | Hosts temporary hook audio for WaveSpeed InfiniteTalk lip-sync | **Optional** (AI Shorts premium only) | Falls back to AI Talking Photos if hosting fails. |
| **Pexels API** (`api.pexels.com`) | `pipeline/scraper.rs`, `pipeline/wavespeed.rs` | Stock B-roll video/photo search | **Optional** | Pixabay API → `pinterest_scraper.py` (Playwright/HTTP) → solid color placeholder. |
| **Pixabay API** (`pixabay.com/api`) | `pipeline/scraper.rs` | Stock B-roll video/photo search | **Optional** | `pinterest_scraper.py` fallback. |
| **GIPHY API** | `config`/`tasks` (`giphy_api_key`) | Meme/GIF reaction overlays | **Optional** (declared in DB/UI; `ai_edit.rs` `add_meme` is currently a stub) | Local emoji overlay (`auto_emojis`). |
| **Upload-Post API** (`api.upload-post.com/api`) | `pipeline/uploadpost.rs`, `routes/tasks.rs` (`publish_task_video`), `routes/mcp.rs` (`publish_clip`) | Social publishing to YouTube, TikTok, Instagram | **Optional** | Download MP4/ZIP locally; native OAuth YouTube uploader planned later. |
| **FFmpeg & ffprobe** | `pipeline/{download,clip,caption,crop,reframe,originality,nova_edit,repurpose,tts}.rs` | All audio extraction, clipping, encoding, caption burn-in | **Required (Local)** | System `ffmpeg` in `PATH`. |
| **yt-dlp** (`backend/yt-dlp.exe` or `PATH`) | `pipeline/download.rs`, `routes/youtube_studio.rs` | Downloading YouTube and other link URLs | **Required (Local)** | `yt-dlp` binary / Python package. |
| **Python 3.11+ & CV Stack** (`novaclip_reframe/venv`: `ultralytics`, `mediapipe`, `opencv-python`, `scenedetect`, `lap`, `torch`, `edge-tts`) | `pipeline/reframe.rs`, `novaclip_reframe/auto_reframe.py`, `pipeline/tts.rs`, `pinterest_scraper.py` | AI vertical reframe (`9:16` subject tracking), Edge-TTS, Pinterest scraper | **Optional for center-crop / Deepgram**, **Required for AI reframe & Edge-TTS** | Center-crop FFmpeg fallback in `lib.rs` if reframe fails. |
| **DigitalOcean Spaces** (`SPACES_*`) | `crates/api/src/config.rs` | S3-compatible object storage | **Optional** (env vars read in config, local disk used by default) | Local `outputs/` and `temp/` directories. |

---

## 3. Feature Matrix (NovaClip Upstream Modes)

| Mode / Surface | Status | Evidence & Critical Bugs Found in Code |
|---|---|---|
| **Clipper (Core)** (`Home.tsx`, `Task.tsx`, `lib.rs::process_standard_task`) | **Working (with gaps)** | End-to-end download → audio extract → STT → LLM virality score → dedup → FFmpeg clip + optional Python reframe + ASS burn-in → SQLite + SSE (`task_progress_sse`) + ZIP download. **Bugs/limits:** (1) `backend/crates/api/Cargo.toml` sets `novaclip-worker` `default-features = false` and `[features] default = []`, so Docker `novaclip-api` builds **without** `vosk`, `whisper`, or `diarize`! (2) `backend/Dockerfile` does not copy `models/vosk-linux-x86_64-0.3.45/libvosk.so` or install `cmake`/`build-essential` needed by `whisper-rs`. (3) `media.rs::upload_video` buffers the entire upload into RAM (`field.bytes().await`). (4) `tasks.rs::download_all_clips` buffers the entire ZIP in RAM (`Vec<u8>`). (5) `clips.rs::serve_clip` lacks HTTP `Range` support. (6) `transcribe.rs` Whisper hardcodes `"en"` (`params.set_language(Some("en"))`) and loads entire PCM into memory without chunking. (7) `analyze.rs` sends the whole transcript in one prompt (breaks on multi-hour videos). (8) `vite.config.ts` dev proxy omits `/youtube`; `nginx.conf` lacks `client_max_body_size`. |
| **AI Edit Chat / Natural Language Clip Editing** (`routes/ai_edit.rs`) | **Flaky / Partially Stubbed** | `trim` and `delete` execute FFmpeg/DB updates; however `change_captions`, `reframe`, `boost_originality`, `add_meme`, and `merge` in `execute_ai_edit` (lines 178–204) only return `"status": "applied"`/`"queued"` JSON without modifying or re-rendering clips. Hardcodes Gemini only. |
| **Nova Studio (Stock / AI B-Roll / AI Shorts)** (`Studio.tsx`, `lib.rs::process_studio_task`, `wavespeed.rs`, `scraper.rs`) | **Flaky (Prototype)** | Functional pipeline with Pexels/Pixabay/Pinterest/WaveSpeed + TTS + FFmpeg concat, but heavy external dependencies (`wavespeed`, `elevenlabs`, `transfer.sh`), brittle word-index matching in `lib.rs:708-748`, and Pinterest scraper fragility. Move under **Labs**. |
| **Nova Edit (Agentic Editor)** (`NovaEdit.tsx`, `pipeline/nova_edit.rs`) | **Flaky (Prototype)** | Multi-stage Director → Approval → Editor → Reviewer flow exists, but relies on external multimodal LLM latency/JSON compliance and lacks NLE transitions/audio mixing. Move under **Labs**. |
| **Nova Repurpose** (`Repurpose.tsx`, `pipeline/repurpose.rs`, `tasks.rs::repurpose_pdf`) | **Working / Prototype** | Re-renders source to per-platform aspect ratios/durations, generates AI copy, and builds a custom ASCII-only PDF (`pdf_escape` strips non-ASCII!). |
| **YouTube Studio** (`YouTubeStudio.tsx`, `routes/youtube_studio.rs`) | **Flaky** | Thumbnails require Gemini image model (`gemini-3.1-flash-image-preview`) with no fallback; video uploads buffered in RAM up to 150 MB; `vite.config.ts` forgot `/youtube` proxy. Move or wrap cleanly under Tools/Packaging & Labs where appropriate. |
| **History** (`History.tsx`, `tasks.rs::list_tasks`) | **Working (N+1)** | Lists tasks and previews, but fetches `api.getTask(t.id)` sequentially in a loop for every completed task to locate the first clip thumbnail! |
| **MCP Server** (`routes/mcp.rs`) | **Working (Prototype)** | Implements JSON-RPC `POST /mcp` with 15 tools (`process_video`, `get_job_status`, `list_clips`, `get_quota`, `add_subtitles`, `publish_clip`, `create_shorts_video`, `run_ai_edit`, `cancel_task`, `resume_task`, `trim_clip`, `delete_clip`, `generate_titles`, `generate_description`, `generate_thumbnail`). **Missing:** Streamable HTTP (`GET`/`POST /open/mcp`), OAuth 2.1 + PKCE + RFC 8414/9728/7591, scopes, API-key bearer auth, stdio bridge, token-budget pagination, prompt-injection safeguards, and Framely tools (`find_moments`, `game_clips`, `summarize`, `chat_with_video`, etc.). |

---

## 4. Gap List Against Framely Build Specification (Section 4–9)

### Tier 1 — Core Gaps
1. **Clean 4-Screen UI & Design Tokens:** Upstream `Home.tsx` (1,254 lines) and `Nav.tsx` expose ~20+ dense controls, NovaClip yellow `#FFE000` palette, and 5 top-level prototype tabs. Must replace with Framely `--fr-*` tokens (Inter + Space Grotesk, dark/light theme), slim top bar (`Home, Projects, Tools, Publish, Settings`), 4-screen core flow (Home -> Calm 4-stage SSE Progress -> Results Grid -> Side Drawer Editor), and `Labs` collapse.
2. **Any-Link Ingest & SSRF Hardening:** `download.rs` runs `yt-dlp` only with YouTube-specific ID extraction and no SSRF protection, cookies-file support, multi-link batch paste, or clear private/geo-blocked/age-gated error classification.
3. **Large-File Resumable Upload & Streaming:** `media.rs::upload_video` reads the entire upload into RAM and caps at 1 GB. Need tus-style resumable chunked upload up to 5 GB streamed directly to disk.
4. **Multi-Hour Video Pipeline:** Need 360p proxy generation, overlapping 10-min / 15s-overlap chunked transcription with merged timestamps & speakers, sliding-window candidate detection + map-reduce global rerank, parallel clip rendering bounded by CPU/GPU + HW encoder auto-detect (NVENC/VideoToolbox/VAAPI/libx264), content-hash stage caching, and disk-quota pre-check + temp cleanup.
5. **AI Clipping Controls & Metadata:** Add clip length min/max, content preset (`podcast`, `interview`, `webinar`, `lecture`, `vlog`, `news`, `talking head`), include/exclude keywords, custom instruction, and consistent `Hook / Retention / Emotion / Shareability` sub-scores.
6. **Reframe Layouts:** Upstream supports `single`, `split`, `auto`; need **Full, Fit (blurred background), Split, Trio, Grid, PiP** auto-picked by speaker count and overridable.
7. **Captions:** Upstream has 10 templates and 3 fonts; need 20+ templates, 12+ fonts, typewriter/bounce/fade animations, platform safe-zone guides, and live browser preview.
8. **Downloads & Streaming:** Need HTTP `Range` support in `serve_clip`, on-the-fly streaming ZIP (`download-all`) + selected-clips ZIP, per-clip `.srt`, thumbnail JPG, `clips.csv`/`clips.json` manifest, and `{title}-{score}.mp4` filenames.

### Tier 2 — WayinVideo Parity Gaps
9. **Find Moments:** Natural-language speech + visual timestamped moment search with confidence and "Export as clip".
10. **Game Clipping:** Audio-spike + reaction + kill/score cue detection + gaming caption templates.
11. **Subtitle Translation & Editor:** 100+ languages, editable subtitle list (text + timing), SRT/VTT/ASS import/export, optional translated TTS voice-over.
12. **AI Hook Generator:** 1–3s hook options + "best line first" cold open.
13. **Speech & Video Enhancer:** Denoise + loudness normalize (FFmpeg `afftdn`/`loudnorm`), video denoise/sharpen/deblock/optional 2x upscale.
14. **Video Summary, Transcript, Notes, Mind map, Chat-with-video, Semantic search** (answers citing timestamps).
15. **B-roll insertion from clip editor**, **Packaging** (thumbnails/titles/SEO/social captions), **Publish & schedule calendar**, **Repurpose**, and **Brand Kit & templates**.

### Platform, Providers, Agent Plugin & Verification Gaps
16. **Provider Abstraction & Zero-Key Mode:** Unified registry (`LLM, Vision, STT, TTS, ImageGen, VideoGen, Stock, Publish`), Ollama local LLM, faster-whisper/whisper.cpp fallback, startup dependency report, encrypted/local key storage.
17. **Agent Plugin & Remote MCP (`/open/mcp`):** OAuth 2.1 + PKCE + metadata discovery + dynamic registration + API key + stdio bridge (`npx @framely/mcp`), 25+ `framely_*` tools, `skills/framely/SKILL.md`, `/install-plugin` (`.md`, `/llms.txt`, `/agent-manifest.json`), multi-client packages in `plugins/framely/`, `docs/CLIENT_MATRIX.md`, `Settings -> Agents`.
18. **REST `/api/v1` + OpenAPI 3.1 + CLI (`framely`) + Webhooks + Python/TS SDKs + Security & Automated Tests** (unit, integration, Playwright E2E, MCP contract, OAuth, prompt-injection, token-budget).
