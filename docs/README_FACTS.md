# Verified README Facts (`docs/README_FACTS.md`)

Human-readable summary of [docs/README_FACTS.json](README_FACTS.json). Every claim in `README.md` must trace back to an entry below and pass `node scripts/check-readme-facts.mjs`.

| ID | Summary Claim | Evidence | Status |
|---|---|---|---|
| `stack_frontend` | React `^19.0.0`, Vite `^6.3.5`, TypeScript `^5.8.3`, Tailwind `^4.1.0`, Router `^7.6.2` | `frontend/package.json` | verified |
| `stack_backend_rust` | Rust edition `2021`, Axum `0.8`, SQLx `0.8` (SQLite); Dockerfile `rust:1-slim-bookworm` + `mediapipe>=0.10.15,<0.11`, GNU host `rustc 1.100.1` | `backend/Cargo.toml` | verified |
| `stack_backend_msvc_local` | Windows MSVC local link failed (`link.exe` / VS Build Tools `1602`); GNU compiles in `C:\dev\Framely` | `cargo check` (Win) | **unverified** (covered by CI) |
| `stack_python_media_tools` | Python `3.11+` (`3.11.6`/`3.13.7`), `faster-whisper 1.2.1` (`base`), `ffmpeg 8.1.2`, `yt-dlp 2026.11.23`, `deno 2.9.8` | CLI `--version` | verified |
| `docker_runtime` | Docker ports `3000` (nginx), `8000` (API), optional `4416` (`bgutil-provider`); `readme-quickstart` CI run `48266756202` passed `2026-12-09` | `docker-compose.yml` | **verified** in Ubuntu CI (**unverified** on Windows host) |
| `dev_ports` | Vite dev server `:5173` proxying backend paths to `:8000` | `frontend/vite.config.ts` | verified |
| `env_drift_and_limits` | 35 `.env.example` keys == 19 `config.rs` keys + defaults; `MAX_VIDEO_UPLOAD_BYTES=5000000000` (`5G`) | `scripts/check-env-drift.mjs` | verified |
| `clips_max_30` | Max clips per video scales `3..30` | `backend/crates/worker/src/pipeline/analyze.rs` | verified |
| `templates_30` | 30 built-in FFmpeg/ASS templates across 10 categories | `backend/crates/worker/src/pipeline/templates.rs` | verified |
| `mcp_54_tools` | 54 MCP tools on `/open/mcp` & `framely mcp --stdio` (`32` open + `22` agent-brain), OAuth 2.1/PKCE | `tests/mcp/run_step_e_tests.mjs` | verified |
| `agents_13_clients` | `packages/framely-agents` handles 13 clients (schema-checked, unit-tested, **not on npm yet**); host apps unverified | `npm view` (`404`), `docs/CLIENT_MATRIX.md` | verified (clients **unverified** live) |
| `ingest_matrix_29` | 29 links checked `2026-12-01`: `13 PASS`, `1 NEEDS-COOKIES`, `15 FAIL` | `docs/measurements/ingest_matrix.json` | verified |
| `transcribe_20_of_20` | Zero-key captions-first + Whisper passed `20/20` videos (up to `8h09m`) on `2026-12-03` | `docs/TRANSCRIBE_RESULTS.md` | verified |
| `perf_dag_speedup` | DAG pipeline `libx264` `2026-12-04`: `10m -> 115.2s` (2.5x), `73m -> 240.3s` (15/15), `116m -> 421.4s` (30/30) | `docs/PERF_RESULTS.md` | verified |
| `story_clip_quality_54` | 54 clips / 9 videos (`2026-12-05`): `88.9%` clean start, `87.0%` clean end, `100.0%` hook, `11.1%` weak hook, `87.0%` payoff, `0` sponsor leaks | `docs/measurements/clip_quality.json` | verified |
| `labs_and_roadmap` | Studio, Nova Edit, Repurpose, YouTube Studio, AI Shorts = **Labs**; Link-to-Video = **Roadmap** | `frontend/src/main.tsx` | verified |
