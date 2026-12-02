# Framely Build Progress (`PROGRESS.md`)

**Current Step:** Step C Complete -> Starting Step D (Core Pipeline Hardening, Streaming Downloads, Large Video & Zero-Key Mode)  
**Updated:** 2026-12-02

## Done
### Phase 0 & Step 0
- Cloned `https://github.com/samolubukun/NovaClip.git`, produced `docs/AUDIT.md`, `docs/RUNNING.md`, `DECISIONS.md`, and CI workflow updates.
- Verified `ffmpeg 8.1.2`, `ffprobe`, `backend/yt-dlp.exe`, `node v24.13.0`, `Python 3.11.6/3.13.7` on `<project-path>`, and installed **Deno 2.9.8**.

### Step A (Fix Video Link Fetching)
- Diagnosed `yt-dlp -vU` (`docs/INGEST_DEBUG.md`), updated Dockerfile + compose (`bgutil-provider`), added `youtube_clients.json`, encrypted cookies (`crypto.rs`), built `ingest.rs` resolver chain + SSRF guard + 14-code error taxonomy + probe/link-access/doctor APIs, and verified real URLs (`docs/INGEST_MATRIX.md`, YouTube 4/4 PASS).

### Step B (Brand & Cream/Black/Pink Brutalist Design System)
- Generated `frontend/public/brand/{logo-full.png,mark.svg,favicon.ico,apple-touch-icon.png,og-image.png}` from `logo-source.png`.
- Replaced dark/violet tokens with single-theme cream/black/pink brutalism (`tokens.css`, `globals.css`), built `frontend/src/ui/` kit + `/design`, and passed `node scripts/check-contrast.mjs` (WCAG AA).

### Step C (WayinVideo-Style Clean UI/UX Redesign)
- **Top bar (`Nav.tsx`):** Slim nav with logo, `Home`, `Projects`, `Tools v` dropdown (`Find Moments`, `Game Clips`, `Reframe`, `Captions & Translate`, `Enhance`, `Repurpose`, `Labs`), `Publish`, `Settings` + responsive mobile menu.
- **Home (`Home.tsx`) & Setup (`SetupModal.tsx`):** Mode tabs (`AI Clipping`, `Find Moments`, `Game Clips`, `Summarize`), paste link with instant metadata probe + error-card drag-and-drop fallback, `Upload a file`, 6 recent projects, and WayinVideo-style pre-processing Setup Modal with smart defaults and `"More options"`.
- **Processing & Results (`Task.tsx`):** Calm 4-stage progress card (`Getting your video`, `Listening`, `Finding the best moments`, `Making clips`), chunky segmented `ProgressBar`, collapsed `Details`, incremental clip streaming via SSE, 3-tab layout (`Clips | Transcript | Summary`), hover video preview, `ScoreBadge`, Select mode, Download MP4, Download all (ZIP), and Publish.
- **Clip Editor (`ClipEditor.tsx`):** Full-page 3-zone editor (ranked clips left, player + live hook preview + trim timeline center, single open tab right: `Captions | Layout | Hook | B-roll | Audio | Translate` with visual `Full / Fit / Split / Trio / Grid / PiP` tiles, mobile Drawer).
- **Projects, Publish, Settings, Tools, Labs:** Built `Projects.tsx`, `Publish.tsx`, 4-tab `Settings.tsx` (`Providers | Link access | Agents | Brand Kit` + System Doctor & Link Support matrix), `Tools.tsx`, and `Labs.tsx`.
- **Verification:** `rg` confirmed 0 legacy `#080808/#0B0B12/#7C5CFF/#FFE000/--fr-primary` tokens in `frontend/src/`; `npx tsc -b && npm run build` passed; `scripts/capture-screens.mjs` verified `scrollWidth <= innerWidth` across all 14 viewports (`1440px` and `390px`) and saved screenshots into `docs/screens/`.

## UNVERIFIED (Environment Blockers)
- **`cargo check` / `cargo test` (`UNVERIFIED`):** Rust compilation blocked on this host by missing MSVC `link.exe` / Windows SDK.
- **`docker compose up` (`UNVERIFIED`):** Docker Desktop is not installed and `wsl --status` returns `Wsl/E_ACCESS_DENIED`.

## Next
- **Step D:** Hardening Core Clipper pipeline (5 GB resumable chunked upload streamed to disk, 360p proxy + chunked STT + map-reduce scoring, HTTP Range on `serve_clip`, streaming ZIP without RAM buffering, `.srt`/thumbnail/manifest exports, implementing `ai_edit` stubs, and zero-paid-key Ollama/OpenRouter + local Whisper/Vosk path).
- **Step E & F:** Tier 2/3 tools, MCP/OAuth, `framely-agents` npm installer, `/get-started` page, showcases/guides/FAQ, and E2E tests.
