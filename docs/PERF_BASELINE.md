# Baseline Pipeline Performance (`docs/PERF_BASELINE.md`)

**Date:** 2026-12-04  
**Host Machine:** CPU: `12th Gen Intel(R) Core(TM) i5-1235U` (12 logical cores) | RAM: `15.7 GB` | GPU: `Intel(R) Iris(R) Xe Graphics`  
**FFmpeg Encoders Detected:** `av1_nvenc`, `av1_qsv`, `av1_amf`, `libx264`, `libx264rgb`, `h264_amf`, `h264_nvenc`, `h264_qsv`  
**Docker Run:** `UNVERIFIED` (Docker Desktop / WSL distros not installed on host).

## 1. Reference Job Timings (Native Unoptimized Sequential Baseline)

| Video | Status | Requested -> Produced Clips | Total Wall | Download | 360p Proxy | Captions | Audio Ext | STT | Analyze | Cut | Reframe | Captions Burn | Peak RAM | Peak CPU% |
|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 10-min Video | completed | 5 -> **5** | 293.3s | 42.1s | 37.9s | 10.4s | 1.5s | - | 2.0s | 54.4s | 78.0s | 65.1s | 848.2 MB | 100% |
| 60-min+ Video (73m) | timed_out | 15 -> **3** | 601.7s | 113.8s | 277.5s | 35.9s | 6.8s | - | 14.3s | - | - | - | 832.7 MB | 100% |
| 2-hour Video (1h56m) | timed_out | 30 -> **9** | 902.7s | 146.0s | 403.9s | 33.4s | 10.8s | - | 26.4s | - | - | - | 942.1 MB | 100% |

## 2. Byte / Frame Counters & Diagnostics
### 10-min Video (`c8fe3756-fd75-46ca-808b-da22f6f28e6b`)
- **Metadata:** duration=637s, words=?, raw_candidates=5, deduped=5, requested=5
- **Download bytes:** 79.8 MB | **360p Proxy bytes (unused by later stages):** 49.3 MB
- **Note:** Completed cleanly.
### 60-min+ Video (73m) (`81c9e7b5-99db-46d7-998c-fba0a88e0524`)
- **Metadata:** duration=4424s, words=?, raw_candidates=28, deduped=15, requested=15
- **Download bytes:** 309.7 MB | **360p Proxy bytes (unused by later stages):** 272.9 MB
- **Note/Error:** `Timed out after 600000ms at 59% (Rendering clip 4 of 15...)`
### 2-hour Video (1h56m) (`5af09b23-8e14-4dce-8492-c3f8f02c208e`)
- **Metadata:** duration=6980s, words=?, raw_candidates=52, deduped=30, requested=30
- **Download bytes:** 285.3 MB | **360p Proxy bytes (unused by later stages):** 241.8 MB
- **Note/Error:** `Timed out after 900000ms at 63% (Rendering clip 10 of 30...)`

## 3. Top 3 Measured Bottlenecks
1. **Sequential Per-Clip 3-to-4 Pass Decode/Encode + Cold Python Reframe (`clip_cut` + `reframe` + `burn_captions`):** Every selected clip runs serially (`for (i, seg)`) with `extract_clip` -> cold Python `reframe` -> CPU `libx264` CRF 18 `burn_captions`, decoding & re-encoding video 3x per clip with zero concurrency.
2. **Upfront Full High-Res Download + Discarded Full-Video 360p Proxy (`download` + `proxy_360p`):** `process_standard_task` downloads the entire 1080p stream up front AND transcodes the entire >10m video to `_proxy_path` even though platform captions + audio-only could have finished selection in seconds and only chosen clip ranges ever needed high-res video.
3. **Unnecessary Full Audio Extraction + Sequential Analysis (`audio_extract` + `analyze`):** Extracts full 16 kHz WAV even after `platform_captions` already succeeded, and runs map-reduce LLM/scoring windows sequentially instead of concurrently over a DAG.
