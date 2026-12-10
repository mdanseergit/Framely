# WP3a Root-Cause Analysis: Clip Quality & ETA Accuracy (`docs/QUALITY_GAP_ANALYSIS.md`)

**Date:** 2026-12-09  
**Source Data:** [`docs/measurements/clip_quality.json`](measurements/clip_quality.json) (54 clips across 9 real public videos), [`docs/PERF_RESULTS.md`](PERF_RESULTS.md), `backend/crates/api/src/bin/framely.rs` (`eval-clips`), `backend/crates/worker/src/pipeline/story.rs`, `backend/crates/worker/src/pipeline/perf.rs`.

---

## 1. Executive Summary of Current Baseline Gaps

| Metric | Current Measured (N6, 54 clips) | WP3a Target | Failing Clips |
|---|---:|---:|---|
| **Clean Sentence Starts** (`starts_clean`) | **88.9%** (48/54) | **>= 98%** | 6 clips (`idx` 1, 2, 3, 4, 10, 11) |
| **Clean Sentence Ends / Pauses** (`ends_clean`) | **87.0%** (47/54) | **>= 98%** | 7 clips (`idx` 3, 5, 6, 7, 8, 9, 11) |
| **Payoff Present** (`payoff_present`) | **87.0%** (47/54) | **>= 90%** | 7 clips (`idx` 3, 5, 6, 7, 8, 9, 11) |
| **Hook Present** (`hook_present`) | **100.0%** (54/54) | **>= 95%** | 0 clips (MET) |
| **Weak Hook Rate** (`weak_hook`) | **11.1%** (6/54) | **< 15%** | 6 clips (`idx` 1, 2, 3, 4, 10, 11 — coupled to `!starts_clean`) |
| **Initial / 10% ETA Error** (`PERF_RESULTS.md`) | **63%–70%** | **~25% after 10% progress** | All 3 reference jobs (`34s vs 115.2s`, `88s vs 240.3s`, `133s vs 421.4s`) |

Out of **54** evaluated clips, **43** passed every check and **11** clips failed at least one check. Below is the complete clip-by-clip audit of all **11 failing clips**, an inspection of **10 passing clips** (which uncovered a real evaluator false-positive bug), and the ETA model diagnosis.

---

## 2. All 11 Failing Clips (Out of 54 Evaluated)

| # | Video ID (`start–end`, `dur`) | Failed Metrics | Re-Transcribed Opening / Closing Excerpt (`whisper_text`) | Hook Title | Root Cause Classification |
|---:|---|---|---|---|---|
| **1** | `FLadXppbuE0` (`09:47–10:21`, `41.1s`) | `starts_clean`, `weak_hook` | Starts: `"where m, we know that r also equals to square root 2..."` | `"The 1D case R is equal to the square root of two tau D"` | **Boundary-refinement / Reject-gap bug:** `select_refined_sentence_bounds` (`story.rs`) fell back to `nearest` sentence beginning with dangling relative adverb `"where"`, and never rejected/replaced the clip. Also `hook_title` used a cold-open line without fixing audio start. |
| **2** | `FLadXppbuE0` (`54:35–55:03`, `29.9s`) | `starts_clean`, `weak_hook` | Starts: `"It's not moving across on it. It's confined next to this open end..."` | `"Now, what you need to notice here is thing is, you can use"` | **Selector / Refinement fallback:** Opening pronoun `"It's"` triggers `check_starts_dangling` without an in-clip antecedent. Refinement accepted fallback instead of advancing past `"It's..."` or replacing from candidate pool. Plus weak spoken `hook_title`. |
| **3** | `x2VHFgyawPE` (`10:01–10:26`, `24.9s`) | `starts_clean`, `ends_clean`, `payoff_present`, `weak_hook` | Starts: `"that we do interpretability research..."` · Ends: `"...and often we-"` | `"We're trying to do something in bio as well, right?"` | **Caption-timing drift + permissive end fallback:** Selection ran on drifted platform captions before Whisper slice alignment, cutting mid-clause (`"that we..."` start, `"...and often we-"` end), and refinement fallback kept incomplete edges. |
| **4** | `x2VHFgyawPE` (`10:56–11:30`, `33.5s`) | `starts_clean`, `weak_hook` | Starts: `"And we started inthropic, the thing that..."` | `"Does the business model get in the way of the values?"` | **Discourse conjunction leak:** `"And"` remained at word 0 after `snap_bounds_with_neighbors` / caption timing vs rendered audio offset. Needs clean strip + re-check against `starts_dangling`. |
| **5** | `qVoXtlu7nS4` (`04:25–04:53`, `25.1s`) | `ends_clean`, `payoff_present` | Ends: `"...by ticket here first. Okay, so I can stand alone and then buy the ticket"` | `"Do I have to change the train or is it direct?"` | **Evaluator / Noise-floor artifact + missing period:** Complete spoken sentence, but `faster-whisper` omitted final `.` in noisy metro audio and FFmpeg `silencedetect (-32 dB)` missed the acoustic pause under ambient crowd noise. Also weak question payoff (`Do I have to change...`). |
| **6** | `qVoXtlu7nS4` (`05:50–06:15`, `26.9s`) | `ends_clean`, `payoff_present` | Ends: `"...Back then I visited Delhi, Akra and Mumbai"` | `"Can I still make it?"` | **Evaluator missing-period + `-32 dB` threshold artifact:** `"Back then I visited Delhi, Akra and Mumbai"` is syntactically complete; Whisper omitted `.` and street noise stayed > `-32 dB`. Plus weak hook/payoff mismatch. |
| **7** | `qVoXtlu7nS4` (`06:41–07:09`, `34.5s`) | `ends_clean`, `payoff_present` | Ends: `"...There's a very popular and big market around here that I want to visit"` | `"I think only one station, right?"` | **Evaluator missing-period + `-32 dB` artifact:** Complete sentence (`"...that I want to visit"`) flagged incomplete due to missing Whisper punctuation and `-32 dB` threshold under train noise. |
| **8** | `qVoXtlu7nS4` (`20:55–21:22`, `26.6s`) | `ends_clean`, `payoff_present` | Ends: `"...Oh, okay See Not only some but Yeah Okay Yeah, today one I can see the number"` | `"You come to buy this?"` | **Mixed Whisper punctuation / noisy street banter:** Noisy multi-speaker vendor banter leaves weak fragmented ending (`"today one I can see the number"`) that lacks clear closing punctuation/payoff; weak candidate should be filtered or snapped cleanly. |
| **9** | `qVoXtlu7nS4` (`23:38–24:04`, `25.8s`) | `ends_clean`, `payoff_present` | Ends: `"...All right, we also have added some some protein and some carbs into our bag"` | `"Okay. And what is this one right here?"` | **Evaluator missing-period + `-32 dB` artifact:** Complete closing sentence (`"...into our bag"`) lacked trailing `.` from Whisper in street audio > `-32 dB`. |
| **10** | `Th8JoIan4dg` (`16:19–16:45`, `31.3s`) | `starts_clean`, `weak_hook` | Starts: `"They scared off all the other people who might have started Stripe..."` | `"Caused them to leave this like 100"` | **Dangling pronoun + weak fragment hook:** Starts on unresolved `"They"` (`starts_dangling = true`), and hook generator picked a lowercase fragment `"Caused them to leave this like 100"`. |
| **11** | `Th8JoIan4dg` (`30:05–30:37`, `34.3s`) | `starts_clean`, `ends_clean`, `payoff_present`, `weak_hook` | Starts: `"them selves into experts in the tracking industry."` · Ends: `"...anything about trucking it was willing"` | `"What they did is they actually"` | **Mid-word split + incomplete clause fallback:** Pre-refinement bounds sliced through `"themselves"` (`"them selves..."`), ending fallback stopped mid-infinitive (`"...it was willing"`), and hook was a weak incomplete fragment. Must be rejected and replaced. |

---

## 3. Audit of 10 Passing Clips (Verifying Evaluator Calibration)

Inspecting 10 clips marked all-passing in `clip_quality.json` revealed:
- **8/10 genuinely strong, self-contained clips** (`FLadXppbuE0` `idx 1, 3, 4`; `x2VHFgyawPE` `idx 5, 6, 7, 8`; `kCc8FmEb1nY` `idx 10`) — clear opening questions/statements, intact topic arc, complete final takeaway (`"...give you the torque gap"`, `"...And that's a little bit what it feels like."`, `"...make them more efficient and quickly develop products."`, `"...predictions for what comes next"`).
- **1 subtle punctuation/capitalization artifact (`kCc8FmEb1nY` `idx 9`):** Started lowercase `"all at once. That would be..."` (orphan two-word clause leftover before `"That would be..."`) and missed trailing `.` on `"character"` (`"...first trained data characters"`).
- **1 FALSE-POSITIVE evaluator pass caught (`FLadXppbuE0` `idx 2`, `32.2s`):**
  - `whisper_text` ended mid-prepositional phrase: **`"...leading to this kind of slight deviation from"`**!
  - **Why `eval-clips` passed it incorrectly:** `framely.rs` line 648 computed `e_clean = (!check_ends_incomplete(&txt) || tail_pause) && !sents.last().map(|s| s.ends_incomplete && !tail_pause)`. Because the lecturer paused briefly right after saying `"from"`, `tail_pause == true` **overrode** `ends_incomplete == true` and passed a dangling preposition `"from"`!
  - **Fix needed in BOTH `story.rs` & `eval-clips`:** A trailing dangling/non-terminal token (`from`, `to`, `of`, `with`, `by`, `for`, `and`, `but`, `or`, `the`, `a`, `an`, `that`, `which`, `willing`, etc.) is ALWAYS an incomplete end even if followed by acoustic silence!

---

## 4. Root-Cause Audit of Initial ETA Error (63%–70% in `PERF_RESULTS.md`)

Comparing `backend/crates/worker/src/pipeline/perf.rs` (`estimate_upfront_eta` & `LiveEtaTracker`) against actual `docs/PERF_RESULTS.md` stage timings explains the exact `63%–70%` under-prediction:
1. **`estimate_upfront_eta` uses micro-benchmark synthetic `enc_fps` (`152.2 fps`) directly without real filtergraph overhead:** Real single-pass `1080x1920` encodes include scaling/blurred-fit, ASS burn-in, two-pass `loudnorm`, fade transitions, and QA `ffprobe`/detect passes (~`6–10 s/clip` vs `2.1 s/clip` assumed).
2. **Fixed acquisition & section-download constants (`acq_base = 12s/22s`, `section_dl_est = min(clips*2.2, 45s)`):** On real 60m/2h jobs (`PERF_RESULTS.md`), `Probe+Captions` took `31.6–35.0s` and `Section DL` took `32.1–103.7s` — `2x–3x` higher than static constants.
3. **No local per-stage throughput memory & premature progress clamp:** `LiveEtaTracker` starts with `initial_mid_seconds` (`34s`/`88s`/`133s`), never persists observed per-stage rates (`yt_dlp_mb_per_s`, `sec_per_clip_draft`, `sec_per_clip_final`, `whisper_realtime_factor`) into `~/.framely/profile.json` across runs, and tracks draft + final phases together with a fixed `ewma` initialized to `2.1s/clip`.

---

## 5. Human Review Tooling Inventory (`docs/clip-review.html` & `tests/eval/`)

Verified present in `C:\dev\Framely-timeline`:
- `docs/clip-review.html` — self-contained interactive 20-clip reviewer UI (loads clip metadata + `clip_quality.json`, shows `<video>` + `whisper_text` + Good/Bad buttons + reason input + exports `tests/eval/human_labels.json`).
- `tests/eval/fixtures.json` — 10-video benchmark manifest.
- `tests/eval/run_n6_eval.mjs` & `tests/eval/build_n6_reports.mjs` — runs pipeline on fixtures, invokes `framely eval-clips`, builds [`CLIP_QUALITY.md`](CLIP_QUALITY.md), `docs/clip-review.html` manifest, and gitignored `docs/eval-report.html`.
- `tests/eval/human_labels.json` — **not yet present** (awaits user review labels once WP3a re-evaluation renders the 20-clip review sample).
