# Framely Build Progress (`PROGRESS.md`)

**Current Step:** Step A Complete -> Starting Step B (Brand Assets & Cream/Black/Pink Brutalist Design System)  
**Updated:** 2026-12-01

## Done
### Phase 0 & Step 0
- Cloned `https://github.com/samolubukun/NovaClip.git`, produced `docs/AUDIT.md`, `docs/RUNNING.md`, `DECISIONS.md`, and CI workflow updates.
- Verified `ffmpeg 8.1.2`, `ffprobe`, `backend/yt-dlp.exe`, `node v24.13.0`, `Python 3.11.6/3.13.7` on `<project-path>`.
- Installed **Deno 2.9.8** via `winget`.
- Saved `frontend/public/brand/logo-source.png` (`1536x1024` PNG).

### Step A (Fix Video Link Fetching)
- **A1 Diagnosis:** Captured `yt-dlp -vU` output in `docs/INGEST_DEBUG.md` (updated `yt-dlp.exe` from `2026.07.04` to `2026.11.23`; confirmed `deno 2.9.8` JS challenge solving via `yt_dlp_ejs-0.8.0` and `cp1252` path corruption on non-ASCII Windows paths).
- **A2–A8 Implementation:**
  - Updated `backend/Dockerfile` with Deno 2.x, `"yt-dlp[default]"`, and `bgutil-ytdlp-pot-provider`.
  - Updated `docker-compose.yml` with optional `bgutil-provider` service (`profiles: ["pot"]`) and `YTDLP_PROXY` / `BGUTIL_POT_PROVIDER_URL` / `COBALT_API_URL` / `YTDLP_AUTO_UPDATE`.
  - Added `backend/config/youtube_clients.json` (configurable YouTube `player_client` fallback list).
  - Added `backend/migrations/014_ingest_link_access.sql` + `backend/crates/db/src/crypto.rs` (SHA-256 CTR + HMAC-SHA256 at-rest encryption).
  - Built `backend/crates/worker/src/pipeline/ingest.rs` (`LinkResolver` trait: `YtDlpResolver` primary -> `YtDlpResolver` auth/client fallbacks -> optional `CobaltResolver`; SSRF guard; 14-code error taxonomy; 20s metadata probe; resumable/backoff download; `source_height` cap; `cwd` UTF-8 non-ASCII path fix; startup + 24h auto-update; `run_doctor`).
  - Wired `/tasks/probe`, `/api/v1/ingest/probe`, `/api/v1/ingest/support`, `/api/v1/settings/link-access`, `/api/v1/doctor`, `/healthz`, `/readyz`, and Rust `framely` CLI (`backend/crates/api/src/bin/framely.rs`).
- **A9 Verification:**
  - Ran `node scripts/framely-doctor.mjs` -> `HEALTHY` (`ffmpeg`, `yt-dlp 2026.11.23`, `deno 2.9.8`, `ejs_solver` PASS; optional `cookies` / `pot_provider` WARN).
  - Ran `node tests/ingest/run_ingest_matrix.mjs` against real public URLs -> **YouTube 4/4 PASS** (short video, 60+ min MIT OCW lecture, Shorts, Playlist) plus Facebook, Twitch VOD, Streamable, Direct MP4, Direct M3U8, Podcast MP3 PASS; Vimeo `NEEDS-COOKIES`; full results recorded in `docs/INGEST_MATRIX.md` and `backend/data/ingest_matrix.json`.

## UNVERIFIED (Environment Blockers)
- **`cargo check` / `cargo test` (`UNVERIFIED`):** Rust compilation of `novaclip-db`, `novaclip-worker`, `novaclip-api`, and `framely` binary failed at link step with `error: linker 'link.exe' not found` (MSVC C++ Build Tools + Windows SDK not installed on this host).
- **`docker compose up` (`UNVERIFIED`):** Docker Desktop is not installed and `wsl --status` returns `Wsl/E_ACCESS_DENIED`.

## Next
- **Step B:** Generate brand assets (`logo-full.png`, `mark.svg`, `favicon.ico`, `apple-touch-icon.png`, `og-image.png`), replace tokens with cream/black/pink brutalist system, build `frontend/src/ui/` kit + `/design` route + automated WCAG AA contrast check.
- **Step C & D:** WayinVideo-style clean UI redesign + Core Clipper pipeline wiring, streaming ZIP, Range requests, 5 GB resumable upload, zero-key mode.
- **Step E & F:** Tier 2/3 tools, MCP/OAuth, `framely-agents` npm installer, `/get-started` page, showcases/guides/FAQ, and E2E tests.
