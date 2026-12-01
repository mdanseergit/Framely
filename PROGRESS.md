# Framely Build Progress (`PROGRESS.md`)

**Current Step:** Step 0 Complete -> Starting Step A (Fix Video Link Fetching)  
**Updated:** 2026-12-01

## Done
### Phase 0
- Cloned `https://github.com/samolubukun/NovaClip.git` into workspace root (`upstream` remote preserved).
- Produced `docs/AUDIT.md`, `docs/RUNNING.md`, `DECISIONS.md`, and initial CI workflow updates.
- Verified `frontend` install, `npx tsc -b`, and `vite build`.

### Step 0 (Preconditions)
- **Non-ASCII path check (`<project-path>`):** Recorded in `DECISIONS.md`. Explicitly verified `ffmpeg 8.1.2`, `ffprobe`, and `backend/yt-dlp.exe 2026.07.04` succeed inside `<project-path>`.
- **Toolchain setup:** Installed **Deno 2.9.8** (`deno 2.9.8 (stable, release, x86_64-pc-windows-msvc)`) via `winget`. Verified `node v24.13.0`, `Python 3.11.6` & `3.13.7`, `cargo 1.93.0`, `rustc 1.93.0`.
- **Brand source asset:** Created `frontend/public/brand/logo-source.png` (`1536x1024` PNG) from the uploaded logo image.
- **Checks:** `frontend` `npx tsc -b && npm run build` passed (`dist/` built in 5.48s).

## UNVERIFIED (Environment Blockers)
- **`cargo check` / `cargo test` (`UNVERIFIED`):** `cargo` fetched all 440 workspace crates, but compilation fails at build-script linking with `error: linker 'link.exe' not found` because Visual Studio C++ Build Tools (`link.exe`) and Windows SDK (`C:\Program Files (x86)\Windows Kits\10\Lib`) are not installed on this host (admin/elevation required).
- **`docker compose up` (`UNVERIFIED`):** Docker Desktop is not installed and `wsl --status` returns `Wsl/E_ACCESS_DENIED`.

## Next
- **Step A:** Diagnose YouTube/social link fetching (`yt-dlp -vU`), save `docs/INGEST_DEBUG.md`, fix `yt-dlp` JS runtime/EJS/clients/cookies/PO-token/resolver chain, and verify real platforms into `docs/INGEST_MATRIX.md`.
- **Step B:** Generate brand assets (`logo-full.png`, `mark.svg`, `favicon.ico`, `apple-touch-icon.png`, `og-image.png`), replace tokens with cream/black/pink brutalist system, build `frontend/src/ui/` kit + `/design` route + contrast check.
- **Step C & D:** Redesign UI to WayinVideo-style clean flow + wire Core Clipper pipeline, streaming downloads, large-video support, and zero-key mode.
- **Step E & F:** Remaining Tier 2/3 features, MCP/OAuth, `framely-agents` CLI package, `/get-started` page, showcases/guides/FAQ, and tests.
