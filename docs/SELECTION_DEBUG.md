# Selection Pipeline Diagnosis (`docs/SELECTION_DEBUG.md` — Step N1)

**Date:** 2026-12-05  
**Dataset:** 5 varied public long videos (Podcast/Lecture `FLadXppbuE0`, Interview `x2VHFgyawPE`, Lecture `kCc8FmEb1nY`, Vlog `qVoXtlu7nS4`, Gaming `HIVv5TLrf8g`), plus 4 additional fixtures in `tests/eval/fixtures.json` (sponsor/housekeeping `sjuisARFWn8` & `69lmLakvDdE`, non-English `WsJtUeyvBgk`, auto-captions-only `I72uD8ED73U`, multi-speaker panel `Th8JoIan4dg`).  
**Note on Media Hygiene:** No third-party MP4s are committed to git; local inspection clips live in ignored `data/eval-media/n1_worst/` and can be regenerated with `node tests/eval/regen_n1_worst.mjs`.

## 1. Metric Computation Methodology & Caption-Punctuation Caveats

Every N1 metric in `tests/eval/run_n1_diagnose.mjs` and `tests/eval/run_n1_old_llm.mjs` is computed automatically per clip as follows:

1. **`mid_sentence_start`** *(flagged: sensitive to unpunctuated captions)*:
   - True if the clip's first word begins with a lowercase ASCII letter (excluding `i`, `i'm`, `i've`, `i'd`, `i'll`), **OR** if the immediately preceding cue line in `transcript_cache` does not end with terminal punctuation (`.`, `?`, `!`).
   - *Unpunctuated-caption note:* `FLadXppbuE0` and `kCc8FmEb1nY` have zero manual subtitle tracks (`subs=0`); YouTube auto-captions omit terminal punctuation, which inflates preceding-line incompleteness flags on those two videos. Even ignoring punctuation on lowercase auto-captions, `dedup.rs` and `[MM:SS - MM:SS]` cue-striding cut mid-clause in 28/30 clips.
2. **`mid_sentence_end`** *(flagged: sensitive to unpunctuated captions)*:
   - True if trimmed `transcript_text` does not end with `[.!?]["']?`.
   - *Unpunctuated-caption note:* Auto-captions omit trailing `.`; Step N2 (Whisper punctuation restoration) and Step N6 (independent Whisper re-transcription of rendered audio) eliminate this measurement bias.
3. **`dangling_start`** *(reliable regardless of punctuation)*:
   - Case-insensitive word-boundary match at offset 0 against `^(and|so|but|or|because|then|well|okay|ok|yeah|um|uh|like|actually|basically|meanwhile|however|therefore|anyway|this|that|these|those|it|they|he|she|we|which|where|who)\b`.
4. **`sponsor_or_housekeeping`** *(reliable regardless of punctuation)*:
   - Case-insensitive match anywhere inside the clip against `sponsor|sponsored|promo code|discount code|check the link|link in (the )?description|subscribe|hit the bell|like and subscribe|patreon|merch|shoutout to|brought to you by|use code|sign up for|before we get started`.
5. **`no_clear_payoff`** *(flagged: partially depends on `mid_sentence_end`)*:
   - True if `endsMidSentence` is true, OR clip ends on a trailing article/conjunction/preposition (`and|but|so|or|the|a|an|to|of|in|for|with|that|because|if|when`), OR final sentence has `< 4` words, OR total clip `< 35` words.
6. **`weak_hook`** *(reliable lexical/opening signal)*:
   - True if first word matches `DANGLING_RE`, OR first 6 words `< 18` chars, OR opening 12 words contain zero hook cues (`?`, `!`, digits, or high-signal openers `why|how|never|worst|best|secret|stop|truth|mistake`).

## 2. How the Current Selector Actually Works (Code Inspection)

1. **No whole-video digest:** Neither `analyze_transcript_mapreduce` nor `heuristic_fallback_segments` builds a thesis, speaker list, chapter summary, or non-shortable blacklist (sponsors/outros/banter). Each chunk is scored myopically.
2. **Chunk slicing + raw timestamp prompt (`analyze.rs`):**
   - In LLM mode, transcripts are split only into `~12,000`-char raw blocks of `[MM:SS - MM:SS] cue_text` and the prompt asks the model to copy/guess `start_time` / `end_time` strings rather than stable sentence IDs — forcing raw cue boundaries and `>60m` `MM:SS` ambiguity. (And `captions.rs` groups words into ~15–28s blocks, so even LLM picks tied to block edges cut mid-sentence!)
   - In zero-key mode (or on LLM JSON failure), `heuristic_fallback_segments` walks parsed caption cue lines using a **fixed index stride** (`idx += stride`) and blindly groups consecutive cues until `dur >= 26.0s` or `6` lines.
3. **Post-selection truncation in `dedup.rs`:** `try_insert` subtracts up to `6s` off a candidate's start (`s = ke`) using raw timestamp math when edges overlap, creating mid-sentence starts.

## 3. Empirical Results Across 5 Videos (OLD Zero-Key vs OLD LLM Prompt)

*Note: Zero paid API keys or local Ollama daemon are installed on this machine, so `OLD LLM` was measured by running the legacy `analyze.rs::VIRALITY_SYSTEM_PROMPT` selection contract (selecting ranges strictly from raw `[MM:SS - MM:SS]` chunks) across the exact 5 SQLite transcripts (`docs/measurements/n1_old_llm_baseline.json`).*

| Mode (30 Clips Across 5 Videos) | Mid-Sentence Start | Mid-Sentence End | Dangling Ref Start | Sponsor / Housekeeping | Weak Hook | No Clear Payoff |
|---|---:|---:|---:|---:|---:|---:|
| **OLD Zero-Key (`heuristic_fallback_segments`)** | 93.3% | 93.3% | 13.3% | 0.0% | 70.0% | 96.7% |
| **OLD LLM (`VIRALITY_SYSTEM_PROMPT` raw cues)** | 93.3% | 83.3% | 26.7% | 0.0% | 83.3% | 90.0% |

Per-video breakdown (`OLD Zero-Key` / `OLD LLM`):
- **FLadXppbuE0 (73m, `auto_captions_only`):** Mid-Start `100% / 83%`, Mid-End `100% / 100%`, No-Payoff `100% / 100%`
- **x2VHFgyawPE (70m, Interview):** Mid-Start `100% / 100%`, Mid-End `100% / 100%`, No-Payoff `100% / 100%`
- **kCc8FmEb1nY (1h56m Lecture, `auto_captions_only`):** Mid-Start `100% / 100%`, Mid-End `100% / 83%`, No-Payoff `100% / 83%`
- **qVoXtlu7nS4 (50m Vlog):** Mid-Start `67% / 83%`, Mid-End `83% / 50%`, No-Payoff `83% / 67%`
- **HIVv5TLrf8g (35m Gaming):** Mid-Start `100% / 100%`, Mid-End `83% / 83%`, No-Payoff `100% / 100%`

*Takeaway:* Even an intelligent LLM picking good topics cannot avoid mid-sentence starts/ends when forced to operate on raw 15–28s `[MM:SS - MM:SS]` blocks without sentence IDs (`S1..Sn`), punctuation restoration, or a post-selection Whisper audio boundary snap.

## 4. Root Causes Proved by Logs & Clips

1. **Raw cue-striding & cue-block granularity:** Both `heuristic_fallback_segments` and LLM chunks operate on ~15–28s cue spans rather than true punctuated sentences (`S1..Sn`).
2. **No story arc (`Hook -> Setup -> Body -> Payoff -> Outro`):** Weak openings stay verbatim; incomplete endings cut mid-thought.
3. **No global digest / exclusion filter:** Sponsors, channel intros, and housekeeping are indistinguishable from core content.
4. **No independent Whisper audio-refinement snap:** Unpunctuated YouTube auto-captions introduce timestamp drift and missing sentence punctuation.
5. **Single-pass scoring without a critic:** No fatal-flaw rejection gate exists.

## 5. 10 Worst Example Index (`docs/examples/n1_worst/worst_10.json`, <= 21 Words/Snippet)

All 10 metadata entries, flaws, video IDs, timestamps, and short (<25-word) excerpts are saved in `docs/examples/n1_worst/worst_10.json` (regenerable locally into `data/eval-media/n1_worst/` via `node tests/eval/regen_n1_worst.mjs`).

