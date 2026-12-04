# Fast DAG Pipeline Results (`docs/PERF_RESULTS.md`)

**Date:** 2026-12-04  
**Architecture:** Overlapping DAG (parallel probe + captions -> audio-only STT fallback -> parallel map-reduce + diversity selection -> parallel `--download-sections` -> 540p parallel Drafts -> 1080p single-pass calibrated Finals + QA)  
**Docker Run:** `UNVERIFIED` (Docker Desktop / WSL not installed on host).

## 1. Before vs After Performance Comparison

| Reference Job | Baseline Wall (J1) | New First Draft | New All Drafts | New Final Wall | Speedup vs Baseline | Clips Produced | Encoder | Initial ETA Mid | ETA Error % |
|---|---:|---:|---:|---:|---:|---:|---|---:|---:|
| 10-min Video | 293.3s | **60.6s** | 65.2s | **115.2s** | **2.5x** | 5/5 | `libx264` | 34s | 70% |
| 60-min+ Video (73m) | >602s (timed out at 3 clips) | **75.7s** | 92.4s | **240.3s** | **>=2.5x (completed all 15)** | 15/15 | `libx264` | 88s | 63% |
| 2-hour Video (1h56m) | >903s (timed out at 9 clips) | **151.3s** | 212.0s | **421.4s** | **>=2.1x (completed all 30)** | 30/30 | `libx264` | 133s | 68% |

## 2. Per-Stage Breakdown (New Pipeline)

| Job | Probe HTTP | Probe+Captions | Analyze+Dedup | Section DL | Drafts Render | Finals Render |
|---|---:|---:|---:|---:|---:|---:|
| 10-min Video | 5.6s | 7.0s | 2.0s | 37.2s | 17.6s | 50.9s |
| 60-min+ Video (73m) | 7.3s | 35.0s | 4.1s | 32.1s | 20.3s | 147.3s |
| 2-hour Video (1h56m) | 6.4s | 31.6s | 8.1s | 103.7s | 68.2s | 209.1s |
