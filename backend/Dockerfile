# Multi-stage Rust build
FROM rust:1.83-slim AS builder

RUN apt-get update && apt-get install -y \
    pkg-config libssl-dev libpq-dev cmake build-essential libclang-dev \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /build
COPY Cargo.toml ./
COPY crates ./crates
COPY migrations ./migrations
COPY models/vosk-linux-x86_64-0.3.45 ./models/vosk-linux-x86_64-0.3.45

ENV VOSK_LIB_DIR=/build/models/vosk-linux-x86_64-0.3.45

# Build API with local Vosk + Whisper STT enabled, and standalone worker
RUN cargo build --release -p novaclip-api --features vosk,whisper && \
    cargo build --release -p novaclip-worker --no-default-features --features vosk,whisper

# API runtime (runs the full pipeline in-process, including Python AI reframe)
FROM debian:bookworm-slim AS api
RUN apt-get update && apt-get install -y \
    libssl3 libpq5 ca-certificates curl unzip ffmpeg python3 python3-pip python3-venv \
    fonts-dejavu-core fonts-noto-color-emoji \
    libgl1 libglib2.0-0 libgomp1 \
    && rm -rf /var/lib/apt/lists/* && \
    curl -fsSL https://deno.land/install.sh | DENO_INSTALL=/usr/local sh && \
    python3 -m venv /app/novaclip_reframe/venv && \
    /app/novaclip_reframe/venv/bin/pip install --no-cache-dir \
        "yt-dlp[default]" \
        bgutil-ytdlp-pot-provider \
        edge-tts gtts \
        ultralytics>=8.3.0 \
        mediapipe==0.10.14 \
        numpy>=1.26 \
        opencv-python>=4.10.0.84 \
        scenedetect>=0.6.4 \
        lap>=0.5.12 \
        torch>=2.2 \
        torchvision>=0.17
WORKDIR /app
COPY --from=builder /build/target/release/novaclip-api ./
COPY --from=builder /build/migrations ./migrations
COPY --from=builder /build/models/vosk-linux-x86_64-0.3.45/libvosk.so /usr/local/lib/libvosk.so
RUN ldconfig
COPY config ./config
COPY pinterest_scraper.py edge_tts_runner.py ./
COPY novaclip_reframe ./novaclip_reframe
COPY models/vosk-model-small-en-us-0.15 ./models/vosk-model-small-en-us-0.15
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
    python3 -m venv /app/venv && \
    /app/venv/bin/pip install --no-cache-dir \
        "yt-dlp[default]" \
        bgutil-ytdlp-pot-provider \
        edge-tts gtts \
        ultralytics>=8.3.0 \
        mediapipe==0.10.14 \
        numpy>=1.26 \
        opencv-python>=4.10.0.84 \
        scenedetect>=0.6.4 \
        lap>=0.5.12 \
        torch>=2.2 \
        torchvision>=0.17
WORKDIR /app
COPY --from=builder /build/target/release/novaclip-worker ./
COPY config ./config
COPY novaclip_reframe ./novaclip_reframe
COPY pinterest_scraper.py edge_tts_runner.py ./
RUN mkdir -p outputs temp/uploads data
ENV PATH="/app/venv/bin:/usr/local/bin:${PATH}"
CMD ["./novaclip-worker"]
