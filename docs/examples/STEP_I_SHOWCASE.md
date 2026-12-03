# Step H + Step I Real Output Showcase (`docs/examples/STEP_I_SHOWCASE.md`)

**Date:** 2026-12-03  
**Mode:** Pure Local Coding Agent via `framely mcp --stdio` (`BRAIN=agent`, **0 paid LLM API keys**)  

## 1. Real Edited Shorts Rendered (`examples/framely-sample-talk.mp4` + spoken track)
- **Rank #1** `01-local-ai-video-editing-workflow-88.mp4` — Score **88**, QA Passed: **true**, Resolution: **1080x1920 H.264 + AAC +faststart**, Thumbnails: 4
- **Rank #2** `02-how-agents-avoid-dumping-2-hour-transcript-91.mp4` — Score **91**, QA Passed: **true**, Resolution: **1080x1920 H.264 + AAC +faststart**, Thumbnails: 4
- Sample preview frames saved in `docs/examples/short-preview-{1,2,3}.jpg`

## 2. Long Video Brain Protocol Measured Runs
| Video | Duration | Chapters | Candidates | Plans Snapped | Est. Tool Tokens | Elapsed (ms) |
|---|---:|---:|---:|---:|---:|---:|
| 60m+ (`FLadXppbuE0`) | 4380s | 36 | 60 | - | ~10151 | 45150 |
| 3h31m (`7xTGNNLPyMI`) | 12684s | 36 | 60 | 3 | ~10362 | 14816 |

- **Prompt-injection isolation:** Transcript slices fenced in `<video_transcript>...</video_transcript>` with `UNTRUSTED SPOKEN DATA` banner; two-step `confirm_token` enforced on `framely_publish_clip`.
