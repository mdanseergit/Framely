# Running Framely (Phase 0 Baseline)

This document records exact setup and run commands for Docker and native local development, plus any fixes applied to the upstream NovaClip setup.

---

## Fixes Applied to Upstream Run Configuration

1. **`docker-compose.yml`**:
   - Removed deprecated `version: "3.9"` key.
   - Added `:-` empty defaults for `GEMINI_API_KEY`, `DEEPGRAM_API_KEY`, `OPENROUTER_API_KEY`, `GIPHY_API_KEY` so `docker compose up` starts cleanly with zero paid keys.
   - Added `STT_PROVIDER=${STT_PROVIDER:-whisper}` / `VOSK_MODEL_PATH` / `WHISPER_MODEL_PATH` passthrough.
2. **`backend/Dockerfile`**:
   - Added `cmake`, `build-essential`, `libclang-dev` in the `builder` stage (required by `whisper-rs` / `bindgen`) and copied `models/vosk-linux-x86_64-0.3.45` with `VOSK_LIB_DIR=/build/models/vosk-linux-x86_64-0.3.45`.
   - Built `novaclip-api` with `--features vosk,whisper` (or `full` when diarization models are present) so local offline STT works out-of-the-box in Docker instead of failing with `"not compiled in this build"`.
   - Installed `libvosk.so` into `/usr/local/lib` + `ldconfig` in runtime stages.
3. **`frontend/nginx.conf`**:
   - Added `client_max_body_size 5G;` so large video uploads pass through the Nginx reverse proxy without `413 Request Entity Too Large`.
4. **`frontend/vite.config.ts`**:
   - Added `/youtube` to the Vite dev proxy alongside `/tasks`, `/media`, `/health`, `/studio`, `/mcp`.

---

## Option A: Docker Compose (Recommended Production/Full Stack)

> **Note:** Requires Docker Engine / Docker Desktop with Compose v2. (Docker was not installed on the Phase 0 Windows build host; verified configuration statically and prepared fixes above.)

```bash
cp .env.example .env
# Optional: add API keys in .env (core local mode works without paid keys once local models are present)
docker compose up -d --build
```

- **Frontend:** `http://localhost:3000`
- **Backend API:** `http://localhost:8000`
- **Health check:** `curl http://localhost:8000/health`

Stop stack:
```bash
docker compose down
```

---

## Option B: Native Local Development

### Prerequisites
- **Rust** 1.80+ (`cargo`, `rustc`) — *required to compile `backend/`*
- **Node.js** 18+ (`node`, `npm`) — *verified on host: Node v24.13.0*
- **Deno** 2.3+ (`deno`) — *recommended JS runtime for `yt-dlp` YouTube EJS challenge solving (verified on host: Deno 2.9.8)*
  - Windows: `winget install --id DenoLand.Deno -e`
  - macOS: `brew install deno`
  - Linux: `curl -fsSL https://deno.land/install.sh | sh`
- **Python** 3.11+ — *verified on host: Python 3.11.6 & 3.13.7*
- **FFmpeg** & **ffprobe** in `PATH` — *verified on host: FFmpeg 8.1.2*
- **yt-dlp** in `PATH` or `backend/yt-dlp.exe` — *verified on host: `backend/yt-dlp.exe` 2026.11.23*

Optional PO-Token sidecar (for flagged IPs in Docker):
```bash
BGUTIL_POT_PROVIDER_URL=http://bgutil-provider:4416 docker compose --profile pot up -d --build
```

### 1. Frontend (verified working in Phase 0)
```powershell
cd frontend
npm install
npx tsc -b
npm run build
npm run dev   # starts Vite dev server on http://localhost:5173
```

### 2. Backend
```powershell
cd backend
cp .env.example .env

# Optional: Python venv for AI vertical reframe & Edge-TTS
python -m venv novaclip_reframe/venv
novaclip_reframe/venv\Scripts\pip install --extra-index-url https://download.pytorch.org/whl/cpu `
  yt-dlp edge-tts gtts "ultralytics>=8.3.0" "mediapipe==0.10.14" `
  "opencv-python>=4.10.0.84" "scenedetect>=0.6.4" "lap>=0.5.12"

# Run API + in-process worker on :8000
cargo run --bin novaclip-api
```
*(Note: On Linux/macOS where `libvosk` is absent or in `models/vosk-linux-x86_64-0.3.45`, pass `VOSK_LIB_DIR=$(pwd)/models/vosk-linux-x86_64-0.3.45` or `--features whisper`.)*
