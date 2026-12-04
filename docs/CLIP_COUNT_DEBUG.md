# Clip Count Cap Investigation (`docs/CLIP_COUNT_DEBUG.md`)

**Date:** 2026-12-04  
**Step:** L1 (Root-cause grep & baseline instrumentation before fixing Step L)

## Root Causes Found in Code & UI

Grep and live inspection of `frontend/src/`, `backend/crates/worker/src/pipeline/{analyze,dedup,transcribe}.rs`, and `backend/crates/worker/src/lib.rs` revealed **six stacked bugs** that restrict long videos to ~2–8 clips:

1. **Frontend UI hardcodes `Auto` = `8` clips and stops at `20` (`frontend/src/components/SetupModal.tsx:78-79, 239-245`):**
   - `const resolvedNumClips = clipCountChoice === "auto" ? 8 : parseInt(clipCountChoice, 10) || 8;` always sends `num_clips: 8` even on a 2-hour or 4-hour video instead of scaling with video duration (`1 clip per 3-4 min`, min `3`, max `30`).
   - The `<Select>` menu only offers `auto`, `5`, `10`, `15`, `20` (no `30` option).
2. **Heuristic fallback hard-caps clips at `20` (`backend/crates/worker/src/pipeline/analyze.rs:359`):**
   - `let target = (num_clips as usize).clamp(1, 20);` discards up to a third of requested clips whenever `num_clips = 30`.
   - Furthermore, `group_size = 3` (`~120` words) with slower speakers or sparse auto-captions often yields spans slightly under `15.0s`, which `dedup.rs` silently drops.
3. **Sequential LLM map-reduce windows silently lose windows under rate limits / token truncation (`analyze.rs:108, 113-126, 203-210`):**
   - `per_window = ((num_clips / windows.len()) + 2).clamp(2, 6)` spreads requests over 20–30 windows (`>8,000` chars each), calling OpenRouter/Gemini sequentially in a `for` loop.
   - OpenRouter calls omit `max_tokens` and `response_format`, so free-tier/default models frequently truncate mid-JSON or hit HTTP 429 across sequential windows; `Err(e) => warn!(...)` skips those windows (`analyze.rs:123`), leaving only the 1–3 windows that succeeded (~2–4 total clips!).
4. **`MM:SS` vs `HH:MM:SS` timestamp mismatch on >60m videos (`transcribe.rs:31-36`, `analyze.rs:57`, `dedup.rs:5-14`):**
   - `seconds_to_mmss(3665)` outputs `"61:05"`, whereas LLMs instructed `MM:SS` frequently emit `"01:01:05"` or strip hours into `"01:05"`, causing segments from >1h into a video to map to `00:01–05:00` and collapse onto the first 5 minutes during dedup.
5. **Over-aggressive `dedup_segments` overlap & duration filtering (`backend/crates/worker/src/pipeline/dedup.rs:28, 34-41`):**
   - Any candidate `< 15.0s` (e.g. `14.5s`) is dropped outright without adjacent-sentence expansion.
   - Zero-overlap rejection (`!(end <= ks || start >= ke)`) rejects even a `0.2s` edge overlap instead of tolerance/trimming, eliminating adjacent highlights in high-density segments.
6. **Zero over-generation pool & no quality-bar disclosure (`analyze.rs` & `worker/src/lib.rs`):**
   - Candidates are not over-generated (`~2x` target) with timeline diversity + hybrid Signal+Brain ranking, nor does the backend/UI surface an honest `"X of N met the quality bar"` option when short/low-density videos contain fewer high-quality moments.
