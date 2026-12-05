# Running Framely

This document records verified setup and run commands for Docker and native local development in an ASCII workspace path (such as `C:\dev\Framely` or `~/framely`).

---

## Step 4 Tool & Model Bootstrap (Required After Clean Clone)

Large binaries and ML models are not stored in git history. Run the bootstrap script matching your OS before compiling or running the backend:

- **Windows (PowerShell):**
  ```powershell
  .\scripts\fetch-tools.ps1
  # Optional: include -WithYolo (downloads Ultralytics yolo11n-seg.pt under AGPL-3.0 with license notice)
  ```
- **Linux / macOS (Bash):**
  ```bash
  ./scripts/fetch-tools.sh
  # Optional CI / Vosk-only: ./scripts/fetch-tools.sh --vosk-only
  ```

Both scripts verify official SHA-256 checksums for Vosk (`0.3.45` + `vosk-model-small-en-us-0.15`), `yt-dlp`, and optional `yolo11n-seg.pt`, and cache `faster-whisper` (`base`) into `~/.framely/models/`.

---

## Option A: Docker Compose

> **Status on Windows build host:** `UNVERIFIED` locally (Docker Desktop is not installed on this Windows host; verified via Ubuntu CI `readme-quickstart` job).

```bash
cp .env.example .env
# PowerShell: Copy-Item .env.example .env
docker compose up -d --build
```

Build arg `INSTALL_VOSK=1` (default) downloads and SHA-256-verifies Vosk Linux libraries and `vosk-model-small-en-us-0.15` at image build time; pass `--build-arg INSTALL_VOSK=0` to build Whisper-only.

- **Frontend:** `http://localhost:3000`
- **Backend API:** `http://localhost:8000`
- **Health check:** `curl http://localhost:8000/health`

Stop stack: `docker compose down`

---

## Option B: Native Local Development

### Prerequisites
- **Rust** `stable` (`cargo`, `rustc`)
  - **Windows MSVC toolchain status (`UNVERIFIED` locally):** Running `rustup default stable-x86_64-pc-windows-msvc` on this Windows host failed linking with `error: linker link.exe not found`, and non-interactive Visual Studio 2022 Build Tools install exited `1602` (UAC elevation prompt required). Windows **GNU** toolchain (`stable-x86_64-pc-windows-gnu`, `rustc 1.100.1` + WinLibs MinGW-w64) is **verified** compiling and linking cleanly directly inside an ASCII clone (`C:\dev\Framely\backend`) with `cargo check -p novaclip-api --bins` and `cargo test -p novaclip-worker --no-default-features` (`16 passed`). MSVC compilation is covered in GitHub Actions (`windows-latest`).
- **Node.js** `20+` (`npm`) — *verified on host: Node v24.13.0*
- **Deno** `2.3+` (`deno`) — *recommended JS runtime for `yt-dlp` YouTube EJS challenge solving (verified on host: Deno 2.9.8)*
  - Windows: `winget install --id DenoLand.Deno -e`
  - macOS / Linux: `curl -fsSL https://deno.land/install.sh | sh`
- **Python** `3.11+` — *verified on host: Python 3.11.6 / 3.13.7*
- **FFmpeg** & **ffprobe** in `PATH` — *verified on host: FFmpeg 8.1.2*

### 1. Frontend
```powershell
cd frontend
npm ci
npx tsc -b
npm run build
npm run dev   # http://127.0.0.1:5173
```

### 2. Backend
```powershell
cd backend
Copy-Item .env.example .env

# Python STT sidecar venv
python -m venv .venv-stt
.\.venv-stt\Scripts\python.exe -m pip install faster-whisper numpy edge-tts

# Compile & run API + worker on :8000
cargo run -p novaclip-api --bin novaclip-api
```
*(Note: On Linux/macOS with Vosk downloaded via `./scripts/fetch-tools.sh`, pass `VOSK_LIB_DIR=$(pwd)/models/vosk-linux-x86_64-0.3.45` and `--features vosk,whisper`.)*
