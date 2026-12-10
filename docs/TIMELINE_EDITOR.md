# Framely Timeline Editor & Exporter Architecture (`docs/TIMELINE_EDITOR.md`)

**Branch:** `feature/timeline-editor`  
**Feature Flag:** `timeline_editor` (`default ON in dev`, `OFF in release` until full T6/T8 parity completes)  
**Measurements Artifacts:**
- [docs/measurements/diff_fuzz.json](measurements/diff_fuzz.json) (2,000-seed Rust vs TypeScript differential fuzz)
- [docs/measurements/t1_upload_security.json](measurements/t1_upload_security.json) (upload attacks, rotation/mirror proxies & filmstrips, quarantine)
- [docs/measurements/preview_spike_v2.json](measurements/preview_spike_v2.json) (Spike v2 on Chrome + Firefox + 10-min scrub + HEVC/10-bit)
- [docs/measurements/exporter_parity.json](measurements/exporter_parity.json) (Part B minimal exporter vs legacy SSIM + LUFS parity)

---

## 1. Timeline Document & Dual-Engine Verification (T2 + Gap Closures A1–A7)

All timeline edits—whether from UI interactions, legacy HTTP/MCP endpoints, or agent-brain tools—mutate one canonical versioned `Timeline` document (`schemas/timeline.v1.json`) in **integer microseconds** exclusively via validated `TimelineOp` batches with inverse operations (`>= 100` undo steps, `8 MB` undo budget).

| Gate / Closure | Verification & Measured Result |
|---|---|
| **A1. Differential Fuzzing + Golden Vectors** | `node tests/timeline/run_t2_vectors.mjs` (**60** golden vectors covering every op variant + **120-step** undo-all + **500** ASS escape fuzz cases). `node tests/timeline-vectors/fuzz/run_diff_fuzz.mjs` across **2,000 seeds** (**109,935** valid ops): **0 SHA-256 hash mismatches** after every op and after full undo-all, plus **10/10 identical `[E_*]` error codes** on invalid batches. |
| **A2. Rotation & Mirror Normalization** | `sniff_and_validate_upload` reads both `side_data_list` Display Matrix (`rotation` + `display_hflip`) and legacy stream `ROTATE` tags, swaps `SniffedAsset` display dimensions on `90`/`270`, and applies explicit `transpose` in `media_ingest.rs` when FFmpeg `autorotate` ignores MKV legacy tags. Verified pixel-by-pixel marker RGB on **Display-Matrix 90/180/270**, **`-display_hflip`**, and **legacy MKV 90** for both 540p proxies and `160x90` filmstrip tiles (`run_t1_security_tests.mjs`). |
| **A3. Upload Quarantine Hygiene** | Rejected uploads move to `<data>/quarantine/<id>.quarantined` (read-only permissions on Windows, `0o600` on POSIX), are never served by asset routes (`404`), auto-expire at **24h TTL** via a 15-min API background janitor capped at **512 MB**, and inspect/purge cleanly via `/api/v1/admin/quarantine`. |
| **A4. `/ops` Safe Limits** | `POST /api/v1/clips/{id}/timeline/ops` enforces `2 MB` body + `500` ops batch caps (**`413 Payload Too Large`**) and `20` tracks / `5,000` items / `2,000` caption segments (**`422 Unprocessable Entity`** `[E_LIMIT_EXCEEDED]`). |
| **A5. Two-Writer `409` Conflict Rebase** | Stale `expected_revision` returns HTTP `409` with `current_revision` and `serverTimeline`. Both `tests/timeline/run_t2_api_tests.mjs` and `tests/timeline/run_t2_store_rebase_test.mjs` (`rebaseOpsOntoServer` + `dispatchBatch`) verify non-conflicting concurrent edits rebase cleanly onto server state without losing either writer's work. |
| **A6. Preview Spike v2 (Chrome + Firefox)** | Real machine (`i5-1235U`, `Iris Xe`), synthetic high-motion + 10-min `540p -g 15` proxy + HEVC/10-bit proxy decode: Chrome **`0.1 ms`** avg cut gap / `10.9 ms` drift / **`6.9 ms`** 10-min scrub; Firefox 159 **`0.2 ms`** avg cut gap / `32.0 ms` drift / **`7.1 ms`** 10-min scrub / `111.1 ms` multi-track seek + single-video fallback (`?fallback=1`), **`0` page errors**. |
| **A7. Lazy-Loaded JASSUB** | `SpikePreview` (`React.lazy`) + dynamic `await import("jassub")` keep JASSUB (`14.34 kB`), worker glue, and both WASM payloads (`2,054 kB` + `2,198 kB`) out of main app routes (`dist/assets/index-*.js` `694.19 kB -> 693.77 kB` / `194.16 kB` gzip). |

---

## 2. Part B Minimal Exporter Compiler (`export.rs`) & Parity v2 Thresholds

`backend/crates/worker/src/pipeline/timeline/export.rs::export_minimal_timeline` compiles the minimal editorial timeline (`v1` video trim/speed/fit, linked `a1` audio trim/speed/volume/fades, `c1` captions via ASS) into **one single-pass FFmpeg invocation** (preceded on finals by a lightweight audio-only Pass-1 loudness measurement) with:
- `-protocol_whitelist file,pipe -nostdin -y`
- `-filter_complex_script <temp_fc.txt>` inside `current_dir(temp_dir)` (zero user text interpolated into CLI arguments or filter expressions; caption text scrubbed via `escape_ass_text`)
- Shared libass fonts directory (`fonts_dir` override or `C:\Windows\Fonts` on Windows)
- **Two-pass `loudnorm` (`target_lufs` default `-14.0 LUFS`, `target_true_peak` default `-1.5 dBTP`):** Pass 1 measures `input_i`, `input_tp`, `input_lra`, `input_thresh`, and `target_offset` (`linear=true`); clips at or below `-68 LUFS` skip normalization to avoid amplifying silence noise floor, while high-crest/peak-limited speech gracefully limits peaks at `-1.5 dBTP`.
- **Input quirk handling:** Automatically probes legacy MKV stream `ROTATE` tags (ignored by FFmpeg `autorotate`), swaps/transposes upright, tone-maps `10-bit` sources (`yuv420p10le`), and normalizes VFR inputs to constant `30 fps`.
- **Deterministic per-clip cache key:** `sha256(minimal-v2 | canonical_timeline_hash | draft_or_final | denoise | target_lufs | target_tp | sorted_asset_hashes)` -> `<cache_dir>/<clip_id>_<mode>_<hash16>.mp4`.
- **Two-tier media selection:** `draft = true` resolves `asset.proxy` first and encodes half-resolution (`540x960` / `960x540`, `libx264 ultrafast crf 26`); `draft = false` resolves full original source paths and encodes full resolution.

### Regression Parity v2 Thresholds & Measurements

| Threshold | Value | Rationale |
|---|---|---|
| **Visual Parity (`SSIM All`, Captions ON)** | **`>= 0.9500`** | Verifies identical frame crop, scale, blurred fit, orientation, and ASS caption burn-in across H.264/HEVC/10-bit/VFR/rotated inputs. |
| **Audio Duration Delta** | **`<= 120 ms`** | Tight mux rounding tolerance across demuxer `-ss/-t`, VFR CFR normalization, and `trim/atrim` filtergraphs. |
| **Target Loudness (`-14.0 LUFS +/- 1.0`)** | **`[-15.0, -13.0] LUFS`** | Enforced directly against the QA `-14 LUFS` target (`target_true_peak = -1.5 dBTP`), not only against legacy output. |

Measured on `2026-12-09` (`cargo run -p novaclip-worker --bin timeline_parity --no-default-features` — all 10 cases had **Captions ON**):

| Case | Source Kind | SSIM All (Y) | Duration Δ | New LUFS (Legacy LUFS) | True Peak | Verdict |
|---|---|---|---|---|---|---|
| `clip1_portrait_fill_captions` | `framely-sample-talk.mp4` (`9:16` fill) | **`0.9854`** (`0.9827`) | `0.0 ms` | **`-14.9`** (`-15.5`) | `-1.5 dBTP` | **PASS** |
| `clip2_portrait_blur_fit_captions` | `framely-sample-talk.mp4` (`9:16` fit) | **`0.9848`** (`0.9828`) | `0.0 ms` | **`-14.5`** (`-15.5`) | `-1.5 dBTP` | **PASS** |
| `clip3_landscape_fit_captions` | `framely-sample-talk.mp4` (`16:9` fit) | **`0.9813`** (`0.9805`) | `0.0 ms` | **`-14.7`** (`-15.6`) | `-1.5 dBTP` | **PASS** |
| `clip4_rotated_display_matrix` | `display_rotation=270` (`9:16`) | **`0.9803`** (`0.9806`) | `0.0 ms` | **`-13.9`** (`-14.1`) | `-9.7 dBTP` | **PASS** |
| `clip5_rotated_legacy_mkv` | MKV `ROTATE=90` (`9:16`) | **`0.9809`** (`0.9824`) | `1.3 ms` | **`-13.9`** (`-14.1`) | `-9.7 dBTP` | **PASS** |
| `clip6_vfr_source` | `15fps/30fps` VFR concat | **`0.9698`** (`0.9735`) | `5.0 ms` | **`-13.9`** (`-14.2`) | `-4.3 dBTP` | **PASS** |
| `clip7_hevc_source` | `libx265` HEVC | **`0.9807`** (`0.9814`) | `0.0 ms` | **`-13.9`** (`-14.1`) | `-9.6 dBTP` | **PASS** |
| `clip8_10bit_source` | `yuv420p10le` 10-bit | **`0.9803`** (`0.9817`) | `0.0 ms` | **`-13.9`** (`-14.1`) | `-9.6 dBTP` | **PASS** |
| `clip9_long_35s` | 34s continuous clip (20 caps) | **`0.9725`** (`0.9738`) | `0.0 ms` | **`-14.0`** (`-14.0`) | `-9.9 dBTP` | **PASS** |
| `clip10_low_loudness_edge` | Quiet `-28 LUFS` speech edge | **`0.9838`** (`0.9847`) | `0.0 ms` | **`-13.9`** (`-16.1`) | `-9.7 dBTP` | **PASS** |

### Known Differences vs Legacy Pipeline (`shorts_render.rs`) & Loudness Edge Cases
1. **Two-pass vs single-pass loudness:** Legacy single-pass `loudnorm` fell short on both `framely-sample-talk.mp4` (`-15.5 LUFS`) and quiet `-28 LUFS` inputs (`-16.1 LUFS`). Two-pass `loudnorm` in `export.rs` brings quiet inputs cleanly to `-13.9 LUFS`; on speech peaks already near `-1.5 dBTP` (`framely-sample-talk.mp4`), `-1.5 dBTP` true-peak protection caps loudness boost at `-14.5..-14.9 LUFS` (within `-14 +/- 1`) without clipping.
2. **Scoped Minimal Features in Part B:** Part B validates core `v1 + a1 + c1` tracks only. Multi-layer overlays (`o1` PiP/images/hook cards), background music ducking (`T5`), and per-template zoom punches/color grades/SFX synthesis remain in legacy `shorts_render.rs` until Phase T5/T6 completes the full multi-track timeline compiler.
3. **Speed Edits Must Scale Linked Audio:** Reducing speed solely on `v1` without scaling linked `a1` holds container duration to the unscaled audio track; updating both `v-0` and linked `a-0` yields exact speed-scaled duration (`4.200s -> 3.321s` at `1.25x`).
