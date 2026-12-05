# Verification Ledger

This file separates **directly measured or tested claims** in this repository from items that are **unverified in the local Windows environment** (or left to CI / manual validation).

## Verified Locally in `C:\dev\Framely`

| Check | Command / Evidence | Result |
|---|---|---|
| Rust formatting & compile (GNU) | `cd backend && cargo fmt --check`, `cargo check -p novaclip-api --bins --no-default-features` | Pass (`rustc 1.100.1` GNU) |
| Rust unit tests (GNU) | `cd backend && cargo test -p novaclip-worker -p novaclip-db -p novaclip-api --no-default-features` | Pass (`novaclip-worker`: 16 passed; `db`/`api`: exit 0) |
| Frontend lint, types, build | `cd frontend && npm run lint && npx tsc -b && npm run build` | Pass (`0` ESLint errors, Vite dist built) |
| Environment drift | `node scripts/check-env-drift.mjs` | Pass (`35` keys in `.env.example` / `backend/.env.example`, `19` `config.rs` fields, `MAX_VIDEO_UPLOAD_BYTES=5000000000`) |
| MCP contract | `node tests/mcp/run_step_e_tests.mjs` | Pass (`54` `framely_*` tools across `open_mcp.rs` + `brain_mcp.rs`) |
| Brand vector trace & SVG render | `python scripts/trace-brand-assets.py`, `node scripts/verify-branding.mjs` | Pass (`IoU = 0.9296`, `PixelSim = 96.27%`, banner `32.7 KB`) |
| Synthetic sample E2E pipeline | `examples/framely-sample-talk.mp4` (`1.08 MB`, `edge-tts`) | Pass (`28.2s`, `4` clips, `docs/screens/{results-sample,editor-sample}-1440.png`) |
| Secret scan | `gitleaks git --redact --config .gitleaks.toml` & `gitleaks dir` | Pass (`0` findings; 1 allowlisted synthetic doc-comment sample in `.gitleaksignore`) |
| History & blob audit | `git rev-list --objects --all` + `docs/MEDIA_AUDIT.md` | Pass (`0` blobs over `5 MB`, third-party media & screenshots stripped) |

## Historical Pipeline Benchmarks (Measured in Clean Dev Runs)

- **Ingest matrix (2026-12-01):** `docs/measurements/ingest_matrix.json` & [INGEST_MATRIX.md](INGEST_MATRIX.md) — `29` links tested: `13 PASS`, `1 NEEDS-COOKIES`, `15 FAIL`.
- **Transcription matrix (2026-12-03):** [TRANSCRIBE_RESULTS.md](TRANSCRIBE_RESULTS.md) — `20 / 20` public videos up to `8h09m` transcribed cleanly with captions-first + `faster-whisper`.
- **Pipeline throughput (2026-12-04):** [PERF_RESULTS.md](PERF_RESULTS.md) — DAG parallel pipeline (`libx264`): `10m -> 115.2s` (`2.5x`), `73m -> 240.3s` (`15/15` clips), `116m -> 421.4s` (`30/30` clips).
- **Story clip quality (2026-12-05):** `docs/measurements/clip_quality.json` & [CLIP_QUALITY.md](CLIP_QUALITY.md) — `54` clips across `9` videos: `88.9%` clean start, `87.0%` clean end, `100.0%` hook present (`11.1%` weak), `87.0%` payoff present, `0` sponsor leaks.

## Unverified Locally (Tracked Explicitly)

| Item | Reason | Mitigation |
|---|---|---|
| Windows MSVC build (`stable-x86_64-pc-windows-msvc`) | Host lacked VS Build Tools (`link.exe`); silent `winget` install failed (`1602`) | Covered by `windows-check` job in `.github/workflows/ci.yml` |
| Docker Compose full stack (`docker compose up --build`) | Docker daemon / build not run locally inside final pre-push gate | Covered by `readme-quickstart` job in `.github/workflows/ci.yml` |
| Interactive host apps for 13 MCP clients (`framely-agents`) | Client config paths and schemas unit-tested (`tests/agents/run_step_f_tests.mjs`), not launched inside every third-party GUI | Marked `Unverified` in [CLIENT_MATRIX.md](CLIENT_MATRIX.md) and `README.md` |
| `framely-agents` npm package publish | Package exists only in `packages/framely-agents` (`npm view` returns `404`) | Documented as **not on npm yet**; Quick Start uses from-source commands |

See [README_FACTS.md](README_FACTS.md) for the complete claim-by-claim ledger enforced by `scripts/check-readme-facts.mjs`.
