# Media & Binary Asset Audit (`docs/MEDIA_AUDIT.md`)

**Date:** 2026-12-05  
**Scope:** Full commit history and working tree of clean repository clone (`C:\dev\Framely`, branch `chore/brand-and-docs`) audited via `git filter-repo --analyze` and `git rev-list --objects --all`.

## 1. Stripped Blobs & Third-Party / Non-Redistributable Assets (Removed From All History)

All blobs below were removed across all commits using `git filter-repo --invert-paths` + `--strip-blobs-bigger-than 5M`. Re-verified pack size: **8.79 MiB** total, **0 blobs > 5 MB**.

| Path | Pre-Strip Size (Bytes / MB) | Origin Commit (Pre-Rewrite) | Origin / License Risk | Verdict |
|---|---:|---|---|---|
| `backend/yt-dlp.exe` | 23,627,865 (22.53 MB) / 18,226,085 (17.38 MB) | `913b02a`, `b6e95f9` | Upstream binary executable (Unlicense); should be downloaded at setup/Docker build | **STRIP** |
| `backend/models/vosk-model-small-en-us-0.15/am/final.mdl` | 15,962,575 (15.22 MB) | `00ae882` | Pre-trained Vosk acoustic model (Apache-2.0), large binary > 5 MB | **STRIP** |
| `backend/models/vosk-model-small-en-us-0.15/graph/Gr.fst` | 24,013,795 (22.90 MB) | `00ae882` | Pre-trained Vosk HCLG graph FST (Apache-2.0), large binary > 5 MB | **STRIP** |
| `backend/models/vosk-model-small-en-us-0.15/graph/HCLr.fst` | 22,416,994 (21.38 MB) | `00ae882` | Pre-trained Vosk HCLG graph FST (Apache-2.0), large binary > 5 MB | **STRIP** |
| `backend/models/vosk-model-small-en-us-0.15/ivector/final.ie` | 8,288,887 (7.90 MB) | `00ae882` | Pre-trained Vosk i-vector extractor (Apache-2.0), large binary > 5 MB | **STRIP** |
| Remaining files in `backend/models/vosk-model-small-en-us-0.15/**` | <= 168,048 B each | `00ae882` | Remainder of bundled Vosk English model directory | **STRIP** |
| `backend/models/vosk-linux-x86_64-0.3.45/libvosk.so` (+ folder) | 25,986,496 (24.78 MB) | `296306b` | Compiled native Linux Vosk shared library (Apache-2.0) | **STRIP** |
| `backend/models/vosk-win64-0.3.45/libvosk.dll`, `vosk.dll` | 26,447,872 (25.22 MB) | `660e737` | Compiled native Windows Vosk DLLs (Apache-2.0) | **STRIP** |
| `backend/models/vosk-win64-0.3.45/libstdc++-6.dll` | 26,619,146 (25.39 MB) | `660e737` | MinGW runtime DLL (GPL-3.0 + GCC Runtime Library Exception) | **STRIP** |
| `backend/models/vosk-win64-0.3.45/libvosk.lib`, `vosk.lib` (+ DLLs) | 16,230,308 (15.48 MB) | `660e737` | Windows import libraries & MinGW DLLs | **STRIP** |
| `backend/novaclip_reframe/yolo11n-seg.pt`, `backend/yolo11n-seg.pt` | 6,182,636 (5.90 MB) | `913b02a`, `1f7ea9a` | Ultralytics YOLO11n segmentation weights (**AGPL-3.0**) > 5 MB | **STRIP** |
| `docs/examples/n1_worst/*.mp4` | Up to 5,572,318 B (earlier archive branch) | `fb50fae` | Third-party YouTube evaluation clips; metadata only retained in `worst_10.json` | **STRIP** |
| `docs/screens/results-story-card-{1440,390}.png`, `clip-editor-story-1440.png`, `clip-review-1440.png` | 85 KB – 388 KB | `e035b6d` | UI screenshots containing third-party YouTube video frames (to be regenerated from `examples/framely-sample-talk.mp4`) | **STRIP** |

## 2. Kept Synthetic & First-Party Media Assets (Verified Safe)

Only small media files generated procedurally from original scripts in this repository remain in history:

| Path | Size (Bytes) | First Commit | Generating Script & Original Input | Verdict |
|---|---:|---|---|---|
| `examples/framely-sample-talk.mp4` | 2,603,126 (2.48 MB) | `93ccdc4` | `scripts/make-sample.py` (Pillow cream/black/pink slide PNGs + synthetic `edge-tts` / `ffmpeg` sine wave) | **KEEP** |
| `docs/examples/short-preview-1.jpg` | 18,999 | `8992df5` | Rendered from `examples/framely-sample-talk.mp4` via `tests/brain/run_step_h_i_tests.mjs` (`#L395`) | **KEEP** |
| `docs/examples/short-preview-2.jpg` | 16,409 | `8992df5` | Rendered from `examples/framely-sample-talk.mp4` via `tests/brain/run_step_h_i_tests.mjs` (`#L395`) | **KEEP** |
| `docs/examples/short-preview-3.jpg` | 16,768 | `8992df5` | Rendered from `examples/framely-sample-talk.mp4` via `tests/brain/run_step_h_i_tests.mjs` (`#L395`) | **KEEP** |
| `docs/examples/template-bold-pop.{mp4,jpg}` | 123,945 / 19,807 | `cdfea3a` | `tests/edit/run_step_k_tests.mjs` -> `shorts_render::render_template_sample_clip` (`ffmpeg -f lavfi color=#1A1D24` + `anullsrc` + ASS captions) | **KEEP** |
| `docs/examples/template-editorial-clean.{mp4,jpg}` | 37,698 / 14,396 | `cdfea3a` | Same synthetic `render_template_sample_clip` `lavfi` generator | **KEEP** |
| `docs/examples/template-framely-brutal-pink.{mp4,jpg}` | 63,141 / 28,134 | `cdfea3a` | Same synthetic `render_template_sample_clip` `lavfi` generator | **KEEP** |
| `docs/examples/template-gaming-rage-pop.{mp4,jpg}` | 64,461 / 15,025 | `cdfea3a` | Same synthetic `render_template_sample_clip` `lavfi` generator | **KEEP** |
| `docs/examples/template-headline-ticker.{mp4,jpg}` | 34,487 / 13,746 | `cdfea3a` | Same synthetic `render_template_sample_clip` `lavfi` generator | **KEEP** |
| `docs/examples/template-podcast-duo-clean.{mp4,jpg}` | 44,984 / 15,018 | `cdfea3a` | Same synthetic `render_template_sample_clip` `lavfi` generator | **KEEP** |
