<p align="center">
  <img src="assets/branding/framely-banner-animated.svg" alt="Framely — Local-first AI video clipping & agentic editing" width="100%">
</p>

<p align="center">
  <strong>Local-first long-form-to-Shorts workstation & MCP server — zero paid API keys required.</strong>
</p>

<p align="center">
  <a href="#quick-start">Quick Start</a> ·
  <a href="#connect-your-ai-agent">Connect an AI Agent</a> ·
  <a href="#configuration">Configuration</a> ·
  <a href="#verification--roadmap">Verification</a> ·
  <a href="docs/DEVELOPMENT.md">Development</a> ·
  <a href="LICENSE">MIT License</a>
</p>

Framely turns long videos (talks, lectures, podcasts, VODs, local uploads up to 5 GB) into story-complete vertical (`1080x1920`), square (`1:1`), or widescreen (`16:9`) clips on your own hardware. It runs locally with `faster-whisper`, FFmpeg, MediaPipe tracking, and heuristic/Ollama scoring out of the box—or hands creative control to your coding assistant over **54 MCP tools** without copying raw media to a cloud SaaS.

---

## Project Status

| Area | Status | Notes & Evidence |
|---|---|---|
| Core clipping pipeline (`download` → `transcribe` → `story` → `shorts_render`) | **Beta** | Tested locally on Windows GNU (`rustc 1.100.1`), Python + `faster-whisper 1.2.1`, FFmpeg `8.1.2` |
| Web UI (`React 19` + `Vite 6` + `Tailwind 4`) | **Beta** | Lint, TypeScript (`tsc -b`), and production bundle verified in `frontend/` |
| Timeline Editor (`Canvas + Web Audio + JASSUB` shell, behind `timeline_editor` flag) | **Beta** | Preview compositor, multi-track virtualized timeline, Playwright Chrome/Firefox E2E & axe checks passing ([TIMELINE_EDITOR.md](docs/TIMELINE_EDITOR.md)) |
| MCP server (`/open/mcp` + stdio, **54 tools**) & OAuth 2.1/PKCE | **Beta** | Contract-verified in [tests/mcp/run_step_e_tests.mjs](tests/mcp/run_step_e_tests.mjs) |
| Agent installer (`packages/framely-agents`, **13 clients**) | **Unverified** (host GUIs) | Schema-checked against docs (`2026-12-02`) + unit-tested; **not on npm yet** |
| Docker Compose full stack (`:3000`, `:8000`) | **CI Verified** *(local Windows unverified)* | Full Compose build & Quick Start smoke clip passed in [`readme-quickstart` (`2026-12-09`)](https://github.com/mdanseergit/Framely/actions/runs/48266756202/job/148174037083) |
| Windows MSVC build (`x86_64-pc-windows-msvc`) | **Unverified** locally | Host lacked VS Build Tools (`link.exe`); GNU verified locally, MSVC checked in CI |
| `Studio`, `Nova Edit`, `Repurpose`, `YouTube Studio`, `AI Shorts` | **Labs** | Experimental routes present in [frontend/src/main.tsx](frontend/src/main.tsx) |
| `Link-to-Video` (one-click generated video) | **Roadmap** | Planned; not implemented yet |

---

## Why Framely

- **Zero-key local pipeline:** Captions-first transcript validation with `faster-whisper` (`1.2.1`, `base`) fallback passed **20/20** diverse public videos up to `8h09m` ([TRANSCRIBE_RESULTS.md](docs/TRANSCRIBE_RESULTS.md)).
- **Story-complete clip packaging:** Across **54** clips from **9** public videos (`2026-12-05`), independent post-render Whisper checks measured **88.9%** clean sentence starts, **87.0%** clean ends, **100.0%** hook presence (**11.1%** weak), **87.0%** payoffs, **0** sponsor overlaps, and **0** duplicate pairs ([CLIP_QUALITY.md](docs/CLIP_QUALITY.md)).
- **Overlapping DAG throughput:** Targeted section downloads + parallel clip workers (`libx264`) completed a 10m video in **115.2s** (**2.5x** faster than the **293.3s** baseline), a **73m** video in **240.3s** (`15/15` clips), and a **116m** video in **421.4s** (`30/30` clips) ([PERF_RESULTS.md](docs/PERF_RESULTS.md)).
- **30 FFmpeg/ASS templates & up to 30 clips:** Scales target clip count from `3` to **30** based on duration and styles captions with **30** built-in templates across **10** categories.
- **Any AI key or agent-as-brain:** Use zero-key heuristics, local Ollama (`127.0.0.1:11434`), BYO API keys (Gemini, OpenRouter, Deepgram, WaveSpeed, Pexels, Pixabay, Giphy, Upload-Post) encrypted in SQLite, or let an MCP client direct cuts via `prepare` / `commit`.

---

## Architecture & Agent-as-Brain Flow

```mermaid
flowchart LR
  Input["URL or Upload (<= 5 GB)"] --> Ingest["novaclip-api + yt-dlp / Deno"]
  Ingest --> DAG["novaclip-worker DAG"]
  DAG --> Transcribe["transcribe: Captions / faster-whisper / Vosk"]
  Transcribe --> Analyze["analyze + story: Sentences, Hooks, Payoffs"]
  Analyze -->|Zero-key or BYO LLM| Plan["EditBlueprint (up to 30 clips)"]
  Brain["Coding Agent via /open/mcp (54 tools) or stdio"] <-->|prepare / commit| Analyze
  Brain -->|overrides titles, cuts, template| Plan
  Plan --> Reframe["reframe: MediaPipe face/speaker framing"]
  Reframe --> Render["shorts_render: FFmpeg + 30 ASS templates"]
  Render --> Output["Clips (9:16, 1:1, 16:9) + QA checks"]
```

---

## Screenshots

Captured from clean UI views and an end-to-end run on the bundled synthetic sample ([examples/framely-sample-talk.mp4](examples/framely-sample-talk.mp4)):

<table>
  <tr>
    <td><img src="docs/screens/home-1440.png" alt="Framely Home UI"></td>
    <td><img src="docs/screens/results-sample-1440.png" alt="Sample Task Clip Results"></td>
  </tr>
  <tr>
    <td align="center"><sub><strong>Home:</strong> URL/upload bar, preset & brain controls</sub></td>
    <td align="center"><sub><strong>Results:</strong> Generated clips from <code>examples/framely-sample-talk.mp4</code></sub></td>
  </tr>
  <tr>
    <td><img src="docs/screens/editor-sample-1440.png" alt="Framely Clip Editor"></td>
    <td><img src="docs/screens/template-gallery-1440.png" alt="30 Built-in Editing Templates"></td>
  </tr>
  <tr>
    <td align="center"><sub><strong>Clip Editor:</strong> Word captions, layout crop & ASS preview</sub></td>
    <td align="center"><sub><strong>Templates:</strong> 30 built-in presets across 10 categories</sub></td>
  </tr>
</table>

<details>
<summary>Settings UI: Brain, Vision, Speech-to-Text & Encrypted Keys</summary>
<p align="center"><img src="docs/screens/settings-ai-1440.png" alt="Framely AI Settings" width="85%"></p>
</details>

---

## Quick Start

### A. Docker Compose (Recommended when Docker is available)

> **Note:** Live Docker Compose execution was not run on this Windows host (no Docker Desktop) and is marked **Unverified** locally; `.github/workflows/ci.yml` verifies Compose boot + sample job execution on Ubuntu.

```bash
# macOS / Linux
git clone https://github.com/mdanseergit/Framely.git
cd Framely
cp .env.example .env
cp backend/.env.example backend/.env
docker compose up -d --build
```

```powershell
# Windows PowerShell
git clone https://github.com/mdanseergit/Framely.git C:\dev\Framely
Set-Location C:\dev\Framely
Copy-Item .env.example .env
Copy-Item backend\.env.example backend\.env
docker compose up -d --build
```

Optional YouTube PO-token sidecar (`--profile pot` exposes `127.0.0.1:4416`):

```bash
docker compose --profile pot up -d --build
```

Wait for backend health (`http://localhost:8000/healthz`), then open **http://localhost:3000** (nginx UI) or hit the API directly at **http://localhost:8000**.

### B. From Source (Linux / macOS / Windows)

<details>
<summary>Linux / macOS & Windows build instructions (click to expand)</summary>

**Prerequisites:** Rust (`stable`, `rustc` + `cargo`), Node.js `20+`, Python `3.11+` (`faster-whisper`), FFmpeg + FFprobe on `PATH`, and `deno` (required by `yt-dlp` YouTube JS challenges). On Windows, clone into an **ASCII-only path** such as `C:\dev\Framely` to avoid MinGW/Python path issues.

**1. Fetch native media/speech tools (gitignored):**

```bash
# Linux / macOS
chmod +x scripts/fetch-tools.sh
./scripts/fetch-tools.sh
```

```powershell
# Windows PowerShell (default uses Apache-2.0 MediaPipe + Whisper; pass -WithYolo only if you accept AGPL-3.0)
.\scripts\fetch-tools.ps1
```

**2. Copy `.env` defaults & install Python STT / reframing:**

```bash
cp .env.example .env
cp backend/.env.example backend/.env
python -m venv backend/.venv-stt
# Activate venv, then:
pip install faster-whisper "mediapipe>=0.10.15,<0.11" edge-tts
```

**3. Run API + embedded worker and Frontend dev server (2 terminals, or add dedicated worker):**

```bash
# Terminal 1 (API + embedded worker on :8000; pass --no-default-features unless Vosk C libs are installed)
cd backend && cargo run --no-default-features --bin novaclip-api

# Terminal 2 (Vite UI on :5173, proxies API & MCP to :8000)
cd frontend && npm ci && npm run dev
```

*(Optional separate worker binary: `cd backend && cargo run --no-default-features --bin novaclip-worker`)*

*Windows note:* The local GNU toolchain (`stable-x86_64-pc-windows-gnu`, `rustc 1.100.1`) compiled and passed tests in `C:\dev\Framely` using `--no-default-features` (unless Vosk native libs are configured via `VOSK_LIB_DIR`). Windows MSVC is checked in CI.

</details>

---

## First Shorts Walkthrough (Zero-Key Sample)

1. Open **http://localhost:5173** (from source) or **http://localhost:3000** (Docker).
2. Switch **Clip Input** to **Upload file** and upload `examples/framely-sample-talk.mp4` (`1.08 MB`, synthetic spoken narration with zero third-party media).
3. Keep the default **Zero-key local** settings (`STT_PROVIDER=whisper`, `9:16`, auto clip count `3..30`).
4. Click **Generate Shorts**. On a local Windows run (`2026-12-05`), the sample video completed in **28.2s** and produced **4** downloadable MP4 clips with burned-in captions and title hooks.

---

## Connect Your AI Agent

Framely acts as the deterministic video engine (**54 MCP tools**: `32` open tools in `open_mcp.rs` + `22` agent-brain tools in `brain_mcp.rs`) while your coding assistant supplies judgment and direction over Streamable HTTP (`/open/mcp`) or stdio (`packages/mcp-stdio/bin/framely-mcp.mjs`). OAuth 2.1 / PKCE and REST endpoints under `/api/v1` are also built in.

> **Important:** `packages/framely-agents` is **not on npm yet** (`npm view framely-agents` and `@framely/agents` return `404`). Install and run it directly from this repository:

```bash
cd packages/framely-agents
npm ci
npm run build

# Inspect planned changes first, then apply for your installed clients
node dist/cli.js plan --all-detected
node dist/cli.js setup --all-detected --server http://localhost:8000

# Verify server reachability, 54 MCP tools, and written client configs
node dist/cli.js doctor
```

**Copy-paste prompt for your AI assistant:**

```text
Connect to my local Framely MCP server at http://localhost:8000/open/mcp (see skills/framely/SKILL.md).
Inspect my video job, review the prepared story candidates, pick the strongest 3-30 clips with clean hooks and payoffs, apply fitting ASS templates, and render the final Shorts.
```

`packages/framely-agents` handles **13 AI clients** (`claude-code`, `cursor`, `codex`, `windsurf`, `vscode`, `claude-desktop`, `opencode`, `gemini-cli`, `antigravity`, `cline`, `zed`, `kiro`, `openclaw`). Config paths and formats were checked against vendor docs (`2026-12-02`) and unit-tested against synthetic home directories, while live launches inside those 13 desktop/CLI hosts remain **Unverified** — see [docs/CLIENT_MATRIX.md](docs/CLIENT_MATRIX.md).

---

## Configuration

Framely ships synchronized defaults in [.env.example](.env.example) and [backend/.env.example](backend/.env.example) (`35` keys matching `19` core fields + defaults in [backend/crates/api/src/config.rs](backend/crates/api/src/config.rs), verified by `scripts/check-env-drift.mjs`).

<details>
<summary>All 35 environment keys & defaults (click to expand)</summary>

| Variable | Default / Example | Purpose |
|---|---|---|
| `DATABASE_URL` | `sqlite://novaclip.db` | Local SQLite database path |
| `PORT` | `8000` | API listen port |
| `CORS_ORIGINS` | `http://localhost:5173,http://localhost:3000` | Allowed frontend origins |
| `OUTPUT_DIR` | `outputs` | Rendered clip output directory |
| `TEMP_DIR` | `temp` | Scratch & staged download directory |
| `MAX_CONCURRENT_JOBS` | `4` | Parallel pipeline workers |
| `MAX_VIDEO_UPLOAD_BYTES` | `5000000000` | Upload cap (`5 GB`, matches nginx `5G`) |
| `JOB_TIMEOUT_SECONDS` | `10800` | Max job runtime (`3h`) |
| `OLLAMA_BASE_URL` | `http://127.0.0.1:11434` | Local Ollama endpoint for zero-key LLM calls |
| `GEMINI_API_KEY` | *(empty)* | Optional Gemini API key |
| `GEMINI_MODEL` | `gemini-3.1-flash-lite` | Default Gemini text model |
| `GEMINI_THUMBNAIL_MODEL` | `gemini-3.1-flash-image-preview` | Labs thumbnail generation model |
| `OPENROUTER_API_KEY` | *(empty)* | Optional OpenRouter key (over 100 models) |
| `DEEPGRAM_API_KEY` | *(empty)* | Optional remote STT key |
| `STT_PROVIDER` | `whisper` | Default speech backend (`whisper`, `vosk`, `deepgram`) |
| `WHISPER_MODEL_PATH` | `models/ggml-base.bin` | Optional Whisper GGML model path |
| `VOSK_MODEL_PATH` | `models/vosk-model-small-en-us-0.15` | Optional offline Vosk speech model dir |
| `PYANNOTE_SEGMENTATION_MODEL_PATH` | `models/segmentation-3.0.onnx` | Optional speaker diarization segmentation model |
| `PYANNOTE_EMBEDDING_MODEL_PATH` | `models/wespeaker_en_voxceleb_CAM++.onnx` | Optional speaker embedding model |
| `PEXELS_API_KEY` | *(empty)* | Optional stock B-roll key (Labs) |
| `PIXABAY_API_KEY` | *(empty)* | Optional stock B-roll key (Labs) |
| `GIPHY_API_KEY` | *(empty)* | Optional GIF/overlay key (Labs) |
| `UPLOADPOST_API_KEY` | *(empty)* | Optional social publishing key |
| `WAVESPEED_API_KEY` | *(empty)* | Optional AI video key (Labs) |
| `WAVESPEED_TEMP_HOST` | *(empty)* | Optional host URL for hook audio |
| `WAVESPEED_AUDIO_URL` | *(empty)* | Optional override audio URL |
| `WAVESPEED_VIDEO_MODEL` | `bytedance/seedance-v1-pro-fast/text-to-video` | WaveSpeed generation model ID |
| `WAVESPEED_VIDEO_RESOLUTION` | `480p` | WaveSpeed output resolution |
| `WAVESPEED_VIDEO_DURATION` | `5` | WaveSpeed clip seconds |
| `WAVESPEED_CLIP_CONCURRENCY` | `3` | Parallel WaveSpeed requests |
| `SPACES_ENDPOINT` | *(empty)* | Optional S3/Spaces endpoint |
| `SPACES_KEY` | *(empty)* | Optional S3/Spaces access key |
| `SPACES_SECRET` | *(empty)* | Optional S3/Spaces secret key |
| `SPACES_BUCKET_NAME` | *(empty)* | Optional bucket name |
| `SPACES_PUBLIC_URL` | *(empty)* | Optional CDN base URL |

</details>

Optional downloader environment flags (`YTDLP_COOKIES_FILE`, `YTDLP_PROXY`, `BGUTIL_POT_PROVIDER_URL`, `COBALT_API_URL`) can also be passed when fetching authenticated or PO-token-gated URLs.

---

## Link Support Summary

Tested across **29** URLs on `2026-12-01` using `yt-dlp 2026.11.23` + `Deno 2.9.8` ([docs/INGEST_MATRIX.md](docs/INGEST_MATRIX.md), [ingest_matrix.json](docs/measurements/ingest_matrix.json)):

| Outcome | Count | Covered Examples |
|---|---|---|
| **PASS** | `13` | YouTube (short, 60m+, Shorts, Playlist), Facebook Watch, Twitch VOD, Loom, Streamable, Google Drive, OneDrive, Direct `.mp4` / `.m3u8` (HLS), Podcast MP3 |
| **NEEDS-COOKIES** | `1` | Vimeo web client (`YTDLP_COOKIES_FILE` supported) |
| **FAIL** | `15` | Channels/unsupported pages or upstream extractor breakages on test date (TikTok, Instagram Reels hub, Kick offline, etc.); **DRM-protected services are intentionally rejected** |

---

## Repository Layout

```text
Framely/
├── assets/branding/          # Vector mark, wordmark, animated README banner & icons
├── backend/                  # Rust workspace (api, worker, db), migrations, STT & reframe scripts
├── docs/                     # Verified benchmark reports, client matrix, screenshots & facts ledger
├── examples/                 # Bundled zero-copyright synthetic talk video (framely-sample-talk.mp4)
├── frontend/                 # React 19 + Vite + Tailwind brutalist UI
├── packages/
│   ├── framely-agents/       # Agent MCP/skill installer & doctor CLI (13 client adapters)
│   └── mcp-stdio/            # Stdio bridge for MCP clients
├── prompts/                  # Structured story-selection & edit-director prompts
├── scripts/                  # fetch-tools.{sh,ps1}, check-env-drift, check-readme-facts, check-privacy
├── sdk/                      # Python & TypeScript client SDKs
├── skills/framely/           # SKILL.md agent instructions
├── src-tauri/                # Optional Tauri desktop shell
└── tests/                    # Contract, ingest, transcription, perf & story-quality harnesses
```

---

## Development

See [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) and [CONTRIBUTING.md](CONTRIBUTING.md). Local checks run before committing:

```bash
cd backend && cargo fmt --check && cargo check -p novaclip-api --bins --no-default-features && cargo test -p novaclip-worker -p novaclip-db -p novaclip-api --no-default-features
cd ../frontend && npm run lint && npx tsc -b && npm run build
cd .. && node scripts/check-env-drift.mjs && node scripts/check-readme-facts.mjs && node scripts/check-privacy.mjs && node tests/mcp/run_step_e_tests.mjs
```

---

## Troubleshooting

- **Windows MinGW/Python errors on non-ASCII folder names:** Clone to an ASCII path such as `C:\dev\Framely`.
- **`error: linker link.exe not found` on Windows:** Install VS C++ Build Tools for MSVC, or switch to `stable-x86_64-pc-windows-gnu` and build from `C:\dev\Framely\backend` without overriding `CARGO_TARGET_DIR`.
- **`yt-dlp` fails on YouTube JS challenges:** Ensure `deno` (`2.9.8+`) is on `PATH`; for age/login-gated links set `YTDLP_COOKIES_FILE`, and for YouTube bot checks enable Docker `--profile pot`.
- **Rust link errors without Vosk C library:** Pass `--no-default-features` to Cargo, or run `./scripts/fetch-tools.sh --vosk-only` and set `VOSK_LIB_DIR`.

---

## Security & Responsible Use

- Report security issues privately via **GitHub Private Vulnerability Reporting**; see [SECURITY.md](SECURITY.md) for policy details and fallback contact.
- API keys stored in Settings are encrypted before SQLite storage and scrubbed from error logs; `gitleaks` scans every commit and tree (`0` findings).
- Use Framely only with media you own or have permission to repurpose. DRM bypass is unsupported and rejected upfront.

---

## Verification & Roadmap

Every numeric claim in this README maps to an entry in [docs/VERIFICATION.md](docs/VERIFICATION.md) and [docs/README_FACTS.md](docs/README_FACTS.md) and is checked automatically by `scripts/check-readme-facts.mjs`.

**Roadmap:** Implement `Link-to-Video` (Step P), graduate Labs tools (`Studio`, `Nova Edit`, `Repurpose`, `YouTube Studio`), publish `framely-agents` to npm, and expand live host-app verification across the 13 MCP clients.

**Credits & License:** Built on FFmpeg, yt-dlp, Deno, faster-whisper, Vosk, MediaPipe, Axum, SQLx, and React. Licensed under [MIT](LICENSE) — see [NOTICE](NOTICE) and [LICENSES/ASSETS.md](LICENSES/ASSETS.md).
