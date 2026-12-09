# Clip Quality Evaluation (`docs/CLIP_QUALITY.md` — Step N6 & WP3a Re-Baseline)

**Date:** 2026-12-09 *(N6 initial: 2026-12-05; WP3a fixed-evaluator re-baseline: 2026-12-09)*  
**Frozen Evaluator (`wp3a-fixed-v2`):** Commit **`820d5c0c4967269bf2b579beb86a86060d5527c2`** (local tag `eval/wp3a-fixed-v2`). Frozen on `2026-12-09`: any future change to evaluator semantics in `text_boundary.rs` or `framely.rs::eval_single_clip_mp4` requires justification from human review labels (`tests/eval/human_labels.json`) or a newly documented failing unit test, a new `evaluator_version`, and a complete re-run of all baselines.  
**Method:** Independent post-render evaluation (`framely eval-clips`): extracts audio from every finished `1080x1920` MP4 clip (54 clips across 9 real public YouTube videos), re-transcribes the rendered audio from scratch using local `faster-whisper (base)` + FFmpeg `silencedetect`, and grades the actual rendered speech using the shared language-aware validator (`text_boundary.rs`: silence never overrides trailing non-terminal tokens, and unpunctuated ends require syntactic completeness + real pause).

## 1. Comparison Matrix (Including Fixed-Evaluator Re-Baseline Before Selector Fixes)

| Pipeline / Selector Mode | Clips | Clean Sentence Start | Clean Sentence End / Pause | Hook Present | Weak Hook Rate | Payoff Present | Sponsor / Housekeeping Overlaps | Avg Score |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| **OLD Zero-Key** (N1, cue striding) | 30 | 6.7% | 6.7% | 30.0% | 70.0% | 3.3% | 0 (base 5) | ~83 |
| **OLD LLM** (N1, raw `[MM:SS]` chunks) | 30 | 6.7% | 16.7% | 16.7% | 83.3% | 10.0% | 0 (base 5) | ~84 |
| **Original N6 Baseline** *(optimistic evaluator; superseded)* | **54** | **88.9%** | **87%** | **100%** | **11.1%** | **87%** | **0** | **89.3** |
| **Fixed-Evaluator Baseline (WP3a 2a, before selector fixes)** | **54** | **87.0%** (47/54) | **77.8%** (42/54) | **100.0%** (54/54) | **22.2%** (12/54) | **77.8%** (42/54) | **0** | **89.3** |
| **NEW Agent-Brain** (MCP `story_prepare/commit`) | Verified live (S1..S5) | Enforces `S1..Sn` & rejects `starts_dangling` (guard ok) | Enforces `ends_incomplete=false` | Required by rubric | Rejects fatal `weak_hook` | Critic-committed (ok) | Excluded by `VideoDigest` (0 zones) | 91 |

### Fixed-Evaluator Re-Baseline Check (Target Assessment Before WP3a Selector Fixes)
Measured by running `framely eval-clips --from-json docs/measurements/clip_quality.json` (`evaluator_version: wp3a-fixed-v2`) into [`docs/measurements/clip_quality_rebaseline.json`](measurements/clip_quality_rebaseline.json):
- **Sentence-aligned starts (Target >= 98%):** **`87.0%`** (`47/54`, down from optimistic `88.9%` after adding multilingual non-English dangling starts such as Spanish `"Y os digo..."`) — **BELOW 98%**.
- **Sentence-aligned ends or clean pause (Target >= 98%):** **`77.8%`** (`42/54`, down `-9.2 pp` from optimistic `87%` after fixing the `tail_pause` override so `"slight deviation from"`, trailing ellipsis `"telling us..."` / `"Uh..."`, `"come on"`, and unpunctuated `"2.07"` fail honestly) — **BELOW 98%**.
- **Hook present (Target >= 95%):** **`100.0%`** (`54/54`) — **MET**.
- **Weak-hook rate (Target < 15%):** **`22.2%`** (`12/54`, up from optimistic `11.1%` after flagging hooks ending on non-terminal prepositions/conjunctions/fragments such as `"that we"`, `"en"`, `"actually"`) — **ABOVE 15% TARGET**.
- **Payoff present (Target >= 90%):** **`77.8%`** (`42/54`, down from optimistic `87%` alongside stricter end completeness) — **BELOW 90%**.
- **Sponsor fixture leaks (Target 0):** **`0`** across 6 clips from `sjuisARFWn8` — **MET**; **Duplicate pairs:** **`0`** — **MET**.

## 2. Three OLD vs NEW Comparisons From the Same Videos

### Pair 1: Let's build GPT: from scratch, in code, spelled out. (`kCc8FmEb1nY`)
- **OLD (`49:50–50:25`, 35s):** Hook `"we got. here have 110. here"` · Flaws: `mid_sentence_start, mid_sentence_end, dangling_start, no_clear_payoff, weak_hook` · Excerpt: _"we got. here have 110. here dot product with these ... doing sums because are ones, but we can also do"_
- **NEW (`14:45–15:16`, 37.2s, `S157..S162`, Score 90):** Hook `"When we actually train a transformer a lot of these data"` · Why it works: _Opens with an engaging question that resolves inside the clip._ · Whisper check: `starts_clean=true, ends_clean=true, payoff=true` · Transcript: _"all at once. That would be computationally very expensive and prohibitive. So when we actually train a transformer on a lot of these datasets, we only work with chunks of the dataset and when we train the trans..."_

### Pair 2: Lecture 15 on Topic 10: Metallic Glass (`FLadXppbuE0`)
- **OLD (`44:19–44:57`, 38s):** Hook `"it, stay there. Right? that's the"` · Flaws: `mid_sentence_start, mid_sentence_end, dangling_start, no_clear_payoff, weak_hook` · Excerpt: _"it, stay there. Right? that's the the definition of similar ... Okay? So for neurons, you give it a stimuli, in"_
- **NEW (`25:12–25:37`, 22.0s, `S284..S290`, Score 89):** Hook `"Is also a jump between two positions, right?"` · Why it works: _Opens with an engaging question that resolves inside the clip._ · Whisper check: `starts_clean=true, ends_clean=true, payoff=true` · Transcript: _"The main difference I won't highlight here is as I said all these parameters like data EA this should be considered as a consumable average while in crystallized solids, these are all world dynamics that we wan..."_

### Pair 3: Inside the Mind of Anthropic CEO Dario Amodei | The Circuit | Extended Interview (`x2VHFgyawPE`)
- **OLD (`14:20–14:48`, 28s):** Hook `"we see the growth rates haven't"` · Flaws: `mid_sentence_start, mid_sentence_end, dangling_start, no_clear_payoff, weak_hook` · Excerpt: _"we see the growth rates haven't inflected at all. If ... traditional software gets replaced and how fast? Yeah. So, you"_
- **NEW (`00:22–00:50`, 31.5s, `S5..S11`, Score 91):** Hook `"How does it feel on the inside?"` · Why it works: _Opens with an engaging question that resolves inside the clip._ · Whisper check: `starts_clean=true, ends_clean=true, payoff=true` · Transcript: _"through moments of unusual pressure. It is all moving so fast, how does it feel on the inside? It's this feeling of like the exponential, like suppose you were to accelerate away from Earth on a spaceship at re..."_

## 3. Per-Video Fixture Breakdown (9 Real Public Videos)

| Fixture | Status | Clips | Clean Pass Rate (Start+End+Payoff) | Quality Bar Note |
|---|---|---:|---:|---|
| `podcast_73m_metallic` (Podcast / Technical Lecture (73m)) | completed | 6 | 4/6 | All requested clips passed |
| `interview_70m_dario` (Interview (70m)) | completed | 6 | 4/6 | All requested clips passed |
| `lecture_116m_gpt` (Lecture (1h56m)) | completed | 6 | 6/6 | All requested clips passed |
| `vlog_50m_kolkata` (Vlog (50m)) | completed | 6 | 1/6 | All requested clips passed |
| `gaming_35m_hermitcraft` (Gaming (35m)) | completed | 6 | 6/6 | All requested clips passed |
| `sponsor_creator_15m` (Creator Tech Review (Sponsor + Housekeeping)) | completed | 6 | 6/6 | All requested clips passed |
| `non_english_es_tedx` (Non-English Talk (Spanish 17m)) | completed | 6 | 6/6 | All requested clips passed |
| `auto_captions_only_17m` (Auto-Captions Only Tutorial (17m)) | completed | 6 | 6/6 | All requested clips passed |
| `multi_speaker_yc_panel` (Multi-Speaker Panel / Talk (32m)) | completed | 6 | 4/6 | All requested clips passed |

## 4. Agent-Brain Protocol Check
```json
{
  "tested": true,
  "video_id": "3af8458a-ea8f-465f-8cab-a1615ff141f2",
  "agent_test_task_id": "3c1fec40-8ddd-4ae3-b182-aba7d9e172fb",
  "chapters_detected": 41,
  "exclusions_detected": 0,
  "sentences_returned": 80,
  "unknown_sentence_id_rejected": true,
  "story_commit_ok": true,
  "committed_span": "S1..S5",
  "critic_commit_ok": true
}
```

## 5. Human Review Checklist
- Open `docs/clip-review.html` (via Vite/local server) to grade 20 random clips Good/Bad + reasons and export `tests/eval/human_labels.json`.
- Open `docs/eval-report.html` locally for playable side-by-side OLD vs NEW MP4 comparisons across the same videos.
