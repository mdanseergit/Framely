# Multi-stage Rust build
FROM rust:1-slim-bookworm AS builder

ARG INSTALL_VOSK=1
ENV VOSK_VERSION=0.3.45
ENV VOSK_LINUX_SHA256=bbdc8ed85c43979f6443142889770ea95cbfbc56cffb5c5dcd73afa875c5fbb2

RUN apt-get update && apt-get install -y \
    pkg-config libssl-dev libpq-dev cmake build-essential libclang-dev curl unzip \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY migrations ./migrations

# Optionally download and SHA-256 verify Vosk native Linux library at build time (never bundled in git)
RUN mkdir -p /build/models && \
    if [ "$INSTALL_VOSK" = "1" ]; then \
      curl -fsSL "https://github.com/alphacep/vosk-api/releases/download/v${VOSK_VERSION}/vosk-linux-x86_64-${VOSK_VERSION}.zip" -o /tmp/vosk-linux.zip && \
      echo "${VOSK_LINUX_SHA256}  /tmp/vosk-linux.zip" | sha256sum -c - && \
      unzip -q /tmp/vosk-linux.zip -d /build/models && \
      rm -f /tmp/vosk-linux.zip; \
    fi

ENV VOSK_LIB_DIR=/build/models/vosk-linux-x86_64-0.3.45

# Build API & standalone worker with local Vosk (optional) + faster-whisper sidecar in runtime image
RUN if [ "$INSTALL_VOSK" = "1" ]; then \
      cargo build --release -p novaclip-api --no-default-features --features vosk && \
      cargo build --release -p novaclip-worker --no-default-features --features vosk; \
    else \
      cargo build --release -p novaclip-api --no-default-features && \
      cargo build --release -p novaclip-worker --no-default-features; \
    fi

# API runtime (runs the full pipeline in-process, including Python AI reframe)
FROM debian:bookworm-slim AS api

ARG INSTALL_VOSK=1
ENV VOSK_MODEL_SHA256=30f26242c4eb449f948e42cb302dd7a686cb29a3423a8367f99ff41780942498

RUN apt-get update && apt-get install -y \
    libssl3 libpq5 ca-certificates curl unzip ffmpeg python3 python3-pip python3-venv \
    fonts-dejavu-core fonts-noto-color-emoji \
    libgl1 libglib2.0-0 libgomp1 \
    && rm -rf /var/lib/apt/lists/* && \
    curl -fsSL https://deno.land/install.sh | DENO_INSTALL=/usr/local sh && \
    curl -fsSL https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux -o /usr/local/bin/yt-dlp && \
    curl -fsSL https://github.com/yt-dlp/yt-dlp/releases/latest/download/SHA2-256SUMS -o /tmp/yt-dlp.sums && \
    grep " yt-dlp_linux$" /tmp/yt-dlp.sums | sed 's|yt-dlp_linux|/usr/local/bin/yt-dlp|' | sha256sum -c - && \
    chmod +x /usr/local/bin/yt-dlp && rm -f /tmp/yt-dlp.sums && \
    python3 -m venv /app/novaclip_reframe/venv && \
    /app/novaclip_reframe/venv/bin/pip install --no-cache-dir \
        "yt-dlp[default]" \
        bgutil-ytdlp-pot-provider \
        edge-tts gtts \
        faster-whisper \
        numpy>=1.26 \
        "mediapipe>=0.10.15,<0.11" \
        opencv-python>=4.10.0.84 \
        scenedetect>=0.6.4 \
        lap>=0.5.12

WORKDIR /app
COPY --from=builder /build/target/release/novaclip-api ./
COPY --from=builder /build/migrations ./migrations
COPY --from=builder /build/models ./models
RUN if [ "$INSTALL_VOSK" = "1" ] && [ -f /app/models/vosk-linux-x86_64-0.3.45/libvosk.so ]; then \
      cp /app/models/vosk-linux-x86_64-0.3.45/libvosk.so /usr/local/lib/libvosk.so && ldconfig && \
      curl -fsSL https://alphacephei.com/vosk/models/vosk-model-small-en-us-0.15.zip -o /tmp/vosk-model.zip && \
      echo "${VOSK_MODEL_SHA256}  /tmp/vosk-model.zip" | sha256sum -c - && \
      unzip -q /tmp/vosk-model.zip -d /app/models && rm -f /tmp/vosk-model.zip; \
    fi
COPY config ./config
COPY pinterest_scraper.py edge_tts_runner.py ./
COPY scripts ./scripts
COPY novaclip_reframe ./novaclip_reframe
RUN mkdir -p outputs temp/uploads data
ENV PATH="/app/novaclip_reframe/venv/bin:/usr/local/bin:${PATH}"
EXPOSE 8000
CMD ["./novaclip-api"]

# Worker runtime (kept for standalone use / a future compose worker service)
FROM debian:bookworm-slim AS worker
RUN apt-get update && apt-get install -y \
    libssl3 libpq5 ca-certificates curl unzip ffmpeg python3 python3-pip python3-venv fonts-noto-color-emoji \
    && rm -rf /var/lib/apt/lists/* && \
    curl -fsSL https://deno.land/install.sh | DENO_INSTALL=/usr/local sh && \
    curl -fsSL https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux -o /usr/local/bin/yt-dlp && \
    curl -fsSL https://github.com/yt-dlp/yt-dlp/releases/latest/download/SHA2-256SUMS -o /tmp/yt-dlp.sums && \
    grep " yt-dlp_linux$" /tmp/yt-dlp.sums | sed 's|yt-dlp_linux|/usr/local/bin/yt-dlp|' | sha256sum -c - && \
    chmod +x /usr/local/bin/yt-dlp && rm -f /tmp/yt-dlp.sums && \
    python3 -m venv /app/venv && \
    /app/venv/bin/pip install --no-cache-dir \
        "yt-dlp[default]" \
        bgutil-ytdlp-pot-provider \
        edge-tts gtts \
        faster-whisper \
        numpy>=1.26 \
        "mediapipe>=0.10.15,<0.11" \
        opencv-python>=4.10.0.84 \
        scenedetect>=0.6.4 \
        lap>=0.5.12
WORKDIR /app
COPY --from=builder /build/target/release/novaclip-worker ./
COPY config ./config
COPY novaclip_reframe ./novaclip_reframe
COPY pinterest_scraper.py edge_tts_runner.py ./
COPY scripts ./scripts
RUN mkdir -p outputs temp/uploads data
ENV PATH="/app/venv/bin:/usr/local/bin:${PATH}"
CMD ["./novaclip-worker"]
