#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BACKEND_DIR="$ROOT_DIR/backend"
MODELS_DIR="$BACKEND_DIR/models"
REFRAME_DIR="$BACKEND_DIR/novaclip_reframe"

VOSK_VERSION="0.3.45"
VOSK_LINUX_SHA256="bbdc8ed85c43979f6443142889770ea95cbfbc56cffb5c5dcd73afa875c5fbb2"
VOSK_MODEL_SHA256="30f26242c4eb449f948e42cb302dd7a686cb29a3423a8367f99ff41780942498"
YOLO_SHA256="55ed65c56c91713d23e8402371c6c49a6fd84f257f7dce452e8d70e41dcbe152"

VOSK_ONLY=0
WITH_YOLO=0
for arg in "$@"; do
  case "$arg" in
    --vosk-only) VOSK_ONLY=1 ;;
    --with-yolo) WITH_YOLO=1 ;;
    *) echo "Unknown option: $arg" >&2; exit 2 ;;
  esac
done

sha256_check() {
  local expected="$1"
  local file="$2"
  if command -v sha256sum >/dev/null 2>&1; then
    echo "$expected  $file" | sha256sum -c -
  else
    echo "$expected  $file" | shasum -a 256 -c -
  fi
}

mkdir -p "$MODELS_DIR"

OS="$(uname -s)"
if [ "$OS" = "Linux" ] && [ ! -d "$MODELS_DIR/vosk-linux-x86_64-${VOSK_VERSION}" ]; then
  echo "[fetch-tools] Downloading Vosk Linux ${VOSK_VERSION}..."
  curl -fsSL "https://github.com/alphacep/vosk-api/releases/download/v${VOSK_VERSION}/vosk-linux-x86_64-${VOSK_VERSION}.zip" -o /tmp/vosk-linux.zip
  sha256_check "$VOSK_LINUX_SHA256" /tmp/vosk-linux.zip
  unzip -q -o /tmp/vosk-linux.zip -d "$MODELS_DIR"
  rm -f /tmp/vosk-linux.zip
fi

if [ "$VOSK_ONLY" = "1" ]; then
  echo "[fetch-tools] --vosk-only complete."
  exit 0
fi

if [ ! -d "$MODELS_DIR/vosk-model-small-en-us-0.15" ]; then
  echo "[fetch-tools] Downloading Vosk small English model (Apache-2.0)..."
  curl -fsSL "https://alphacephei.com/vosk/models/vosk-model-small-en-us-0.15.zip" -o /tmp/vosk-model.zip
  sha256_check "$VOSK_MODEL_SHA256" /tmp/vosk-model.zip
  unzip -q -o /tmp/vosk-model.zip -d "$MODELS_DIR"
  rm -f /tmp/vosk-model.zip
fi

if [ "$OS" = "Linux" ] || [ "$OS" = "Darwin" ]; then
  ASSET="yt-dlp_linux"
  if [ "$OS" = "Darwin" ]; then ASSET="yt-dlp_macos"; fi
  echo "[fetch-tools] Downloading latest yt-dlp ($ASSET, Unlicense) and verifying SHA-256..."
  curl -fsSL "https://github.com/yt-dlp/yt-dlp/releases/latest/download/${ASSET}" -o "$BACKEND_DIR/yt-dlp"
  curl -fsSL "https://github.com/yt-dlp/yt-dlp/releases/latest/download/SHA2-256SUMS" -o /tmp/ytdlp.sums
  EXPECTED_YTDLP=$(grep " ${ASSET}$" /tmp/ytdlp.sums | awk '{print $1}')
  sha256_check "$EXPECTED_YTDLP" "$BACKEND_DIR/yt-dlp"
  chmod +x "$BACKEND_DIR/yt-dlp"
  rm -f /tmp/ytdlp.sums
fi

if [ "$WITH_YOLO" = "1" ]; then
  echo "========================================================================"
  echo "LICENSE NOTICE: Ultralytics YOLO11n-seg weights (yolo11n-seg.pt) are"
  echo "licensed under AGPL-3.0. They are NOT bundled with Framely."
  echo "Review https://github.com/ultralytics/ultralytics/blob/main/LICENSE"
  echo "before redistribution or commercial AGPL deployment."
  echo "========================================================================"
  curl -fsSL "https://github.com/ultralytics/assets/releases/download/v8.3.0/yolo11n-seg.pt" -o "$REFRAME_DIR/yolo11n-seg.pt"
  sha256_check "$YOLO_SHA256" "$REFRAME_DIR/yolo11n-seg.pt"
fi

echo "[fetch-tools] Complete."
