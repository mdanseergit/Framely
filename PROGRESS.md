# Framely Build Progress (`PROGRESS.md`)

**Current Step:** Step F1 Complete (`framely-agents`) -> Starting Step F2 (`/get-started`, Showcases, Guides, FAQ, Sample Video)  
**Updated:** 2026-12-02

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

## UNVERIFIED (Environment Blockers)
- **`cargo check` / `cargo test` (`UNVERIFIED`):** Rust compilation of backend edits is blocked on this Windows host by missing MSVC `link.exe` / Windows SDK.
- **`docker compose up` (`UNVERIFIED`):** Docker Desktop is not installed and `wsl --status` returns `Wsl/E_ACCESS_DENIED`.

## Next
- **Step F:** `framely-agents` npm CLI installer package (`F1`), `/get-started` + Showcases + Guides + FAQ (`F2`), Settings -> Agents (`F3`), and full tests (`F4`).
