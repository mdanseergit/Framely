# Changelog

All notable changes to Framely will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.0] - 2026-12-05 (Initial Public Pre-Release)

### Added
- **Story-Complete Short Selection (`story.rs`):** Stable sentence layer (`S1..Sn`), TextTiling chapter/keyphrase `VideoDigest` with sponsor/housekeeping/intro exclusion zones, `ShortBlueprint` (`Hook | Body | Outro`) selection, rule-based critic gate, and per-clip `faster-whisper` + silence boundary clamping.
- **Zero-Key Transcription & Reliable Ingest (`captions.rs`, `transcribe.rs`, `ingest.rs`):** Captions-first (`JSON3`/`VTT`) -> local `faster-whisper 1.2.1` (`base`, CPU `int8`, Silero VAD) fallback (`20/20` real-video test pass), Deno EJS solver support for `yt-dlp`, SSRF URL validation, and structured error taxonomy.
- **Overlapping DAG Pipeline & Edited 1080x1920 Shorts (`perf.rs`, `templates.rs`, `shorts_render.rs`, `qa.rs`):** Parallel section download + 540p drafts + 1080p calibrated finals + post-render QA gate (`>= 2.1x–2.5x` speedup on 10m–116m benchmarks), **30** built-in FFmpeg/ASS templates across **10** categories, and up to **30** clips per video.
- **Agent-as-Brain MCP & API Surfaces (`open_mcp.rs`, `brain_mcp.rs`, `api_v1.rs`, `oauth.rs`, `packages/framely-agents`):** **54** `framely_*` MCP tools over Streamable HTTP (`/open/mcp`) and stdio (`framely mcp --stdio`), OAuth 2.1/PKCE, REST `/api/v1`, TS/Python SDKs, and schema support for **13** coding-agent clients.
- **Cream/Black/Pink Brutalist UI (`frontend/`):** Streamlined Home, 4-stage Task results (`Hook | Body | Outro` arc bars, `"Why this works"`, thumbs feedback, bulk actions, ZIP export), 3-zone ClipEditor (`Change hook`, `Change ending`), 3-picker encrypted AI Settings (`Brain`, `Vision`, `Speech-to-text`), and interactive 20-clip review checklist (`docs/clip-review.html`).
- **Repo Hygiene & Supply-Chain Tooling:** SHA-256-verified tool bootstrap (`scripts/fetch-tools.{ps1,sh}`), Gitleaks full-history secret scanning, env drift guard (`scripts/check-env-drift.mjs`), and traced animated SVG brand assets (`assets/branding/`).
