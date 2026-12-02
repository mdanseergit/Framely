# Framely Large-Video Architecture & Limits (`docs/LIMITS.md`)

## Implemented Limits & Safeguards

| Parameter | Default Limit | Configurable Via |
|---|---|---|
| Max Upload Size | `5,000,000,000` bytes (~5 GB) | `MAX_VIDEO_UPLOAD_BYTES` env |
| Resumable Chunk Size | `8 MiB` (`PATCH /api/v1/uploads/{id}`) | Frontend `api.ts` |
| Max Source Duration | `14,400` seconds (4 hours) | `link_access_settings.max_duration_seconds` |
| Source Download Height Cap | `1080p` | `link_access_settings.source_height` |
| STT Chunk Window | `600s` (10 min) with `15s` overlap | `transcribe.rs::transcribe_audio_chunked` |
| LLM Map-Reduce Window | `8,000` chars (~10 min transcript) | `analyze.rs::analyze_transcript_mapreduce` |
| Job Timeout | `10,800` seconds (3 hours) | `JOB_TIMEOUT_SECONDS` env |
| Concurrent Jobs | `4` | `MAX_CONCURRENT_JOBS` env |

## Streaming & Memory Design

1. **Uploads (`media.rs`):** Both `POST /media/upload` and `PATCH /api/v1/uploads/{id}` stream incoming chunks directly to `tokio::fs::File` on disk. Peak RAM per upload stream stays under ~1 MB regardless of 3–5 GB file size.
2. **Downloads (`ingest.rs`):** `yt-dlp` streams directly to disk (`--http-chunk-size 10M`, `--continue`, exponential retry backoff) and cleans up `.part` files on failure.
3. **360p Analysis Proxy (`download.rs`):** Videos longer than 10 minutes automatically generate a cached `360p` `ultrafast` proxy for lightweight analysis/previews while final clip cuts render from the original source file (`-c copy` when `original` + no overlays, or auto-detected HW H.264 encoder `h264_nvenc` / `h264_videotoolbox` / `h264_vaapi` / `libx264`).
4. **Chunked STT & Map-Reduce Scoring:** Audio > 10 minutes is split into 600s windows with 15s overlap, transcribed chunk-by-chunk, and merged with deduplicated overlap timestamps. Transcripts > 9,000 chars are scored per window and globally reranked across the full timeline.
5. **Streaming ZIP & HTTP Range (`tasks.rs`, `clips.rs`):** `GET /tasks/{id}/clips/{clip_id}/file` supports `206 Partial Content` byte ranges. `GET /tasks/{id}/download-all` (with optional `?clip_ids=...`) streams a `STORE` ZIP archive directly in 64 KB chunks including `.mp4`, `.srt`, `clips.json`, and `clips.csv` with zero temp ZIP files and ~64 KB RAM overhead.

## Verified vs Unverified Benchmarks

- **Verified:** Ingest of a 73.7-minute (`4424s`) 1080p YouTube lecture (`FLadXppbuE0`) probed and downloaded cleanly via `yt-dlp 2026.11.23` + `deno 2.9.8` on this host (`tests/ingest/run_ingest_matrix.mjs`).
- **UNVERIFIED (host lacks MSVC `link.exe` & Docker):** Full end-to-end Rust worker benchmark on a 2-hour 1080p video on a 4-core CPU machine has not yet been timed in runtime on this machine.
