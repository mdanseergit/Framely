# Development Guide

This guide covers setting up, building, testing, and verifying **Framely** from source.

## Workspace Layout

- `backend/` — Rust workspace (`novaclip-api`, `novaclip-worker`, `novaclip-db`), SQLite migrations (`backend/migrations/`), Python STT helper (`backend/scripts/faster_whisper_stt.py`), edge-tts helper (`backend/edge_tts_runner.py`), and reframing package (`backend/novaclip_reframe/`).
- `frontend/` — React 19 + Vite 6 + TypeScript + Tailwind 4 UI (`http://localhost:5173` in dev, nginx `:3000` in Docker).
- `packages/framely-agents/` — Zero-dependency TypeScript installer and diagnostics CLI for 13 AI coding clients (`framely-agents`).
- `packages/mcp-stdio/` — Lightweight Node stdio bridge forwarding MCP requests to `/open/mcp`.
- `skills/framely/` — Agent skill definition (`SKILL.md`).
- `src-tauri/` — Optional Tauri v2 desktop wrapper.
- `scripts/` — Repository checks (`check-env-drift.mjs`, `check-readme-facts.mjs`, `check-privacy.mjs`, `fetch-tools.sh`, `fetch-tools.ps1`, `framely-doctor.mjs`).
- `tests/` — Contract, ingest, transcription, performance, edit, LLM, and story-evaluation harnesses.

## Windows Path Note

Keep your local checkout in an **ASCII-only path** (for example `C:\dev\Framely`). Non-ASCII workspace paths cause MinGW/GCC linker and Python path issues during native builds.

If building with the Rust GNU toolchain (`stable-x86_64-pc-windows-gnu`), compile from `C:\dev\Framely\backend` without overriding `CARGO_TARGET_DIR` to a non-ASCII drive/folder. MSVC (`stable-x86_64-pc-windows-msvc`) requires Visual Studio Build Tools (`link.exe`); locally this host did not have VS Build Tools installed (**unverified locally**, checked on `windows-latest` in CI).

## Fetching Native Media & Speech Tools

Framely keeps large binaries, speech weights, and AGPL model weights out of git:

```bash
# macOS / Linux
./scripts/fetch-tools.sh
# Optional Vosk-only for CI/minimal dev
./scripts/fetch-tools.sh --vosk-only
```

```powershell
# Windows PowerShell
.\scripts\fetch-tools.ps1
```

Optional YOLOv11n-seg weights (`AGPL-3.0`, opt-in only) require passing `--with-yolo` (or `-WithYolo` in PowerShell); default reframing uses MediaPipe (`Apache-2.0`). See [LICENSES/ASSETS.md](../LICENSES/ASSETS.md).

## Running Services Locally

Copy environment defaults without adding any LLM keys (zero-key mode works out of the box):

```bash
cp .env.example .env
cp backend/.env.example backend/.env
```

Terminal 1 (API + embedded/dev server on `:8000`):

```bash
cd backend
cargo run --bin novaclip-api
```

Terminal 2 (Worker):

```bash
cd backend
cargo run --bin novaclip-worker
```

Terminal 3 (Frontend on `:5173`, proxying API & MCP traffic to `:8000`):

```bash
cd frontend
npm ci
npm run dev
```

## Verification Checks

Run these before committing:

```bash
# Rust formatting, compile checks, and unit tests
cd backend
cargo fmt --check
cargo check -p novaclip-api --bins --no-default-features
cargo test -p novaclip-worker -p novaclip-db -p novaclip-api --no-default-features

# Frontend lint, TypeScript check, and Vite build
cd ../frontend
npm run lint
npx tsc -b
npm run build

# Repo contract & safety guards
cd ..
node scripts/check-env-drift.mjs
node scripts/check-readme-facts.mjs
node scripts/check-privacy.mjs
node tests/mcp/run_step_e_tests.mjs
```

If Docker and Vosk native libs are available, enable full speech features:

```bash
cd backend
cargo check -p novaclip-api --features vosk,whisper
cargo test -p novaclip-worker --no-default-features --features vosk,whisper
```
