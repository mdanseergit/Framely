# OpenCode + Framely Local Workspace Walkthrough (`docs/OPENCODE_WALKTHROUGH.md`)

**Status:** Configuration schemas, CLI `init`, `.opencode/commands/*.md`, `AGENTS.md` idempotent markers, and full MCP stdio Brain Protocol verified against `framely.exe mcp --stdio` (`tests/brain/run_step_h_i_tests.mjs`). Live execution inside the `opencode` binary itself remains **`UNVERIFIED`** until OpenCode is installed and launched on a target workstation.

## 1. Prerequisites
Ensure local tools (`ffmpeg`, `ffprobe`, `yt-dlp`, `deno`, `faster-whisper`) are ready:
```bash
framely doctor
# Or install missing Whisper model (~150 MB) interactively:
framely bootstrap
```

## 2. One-Command Project Setup
Inside your video editing project folder:
```bash
framely init
npx framely-agents setup --client opencode --scope project --yes
```

This creates/updates cleanly (without overwriting existing instructions):
- `opencode.json` -> `mcp.framely` configured with local stdio (`["framely", "mcp", "--stdio", "--workspace", ".", "--client", "opencode"]`) + `instructions: ["AGENTS.md"]`
- `.opencode/skills/framely/SKILL.md` -> Full Brain Protocol & viral scoring playbook
- `.opencode/commands/{clips.md,framely-doctor.md,framely-find.md}` -> `/clips`, `/framely-doctor`, and `/framely-find` slash commands
- `AGENTS.md` -> Idempotent `<!-- framely:start --> ... <!-- framely:end -->` guardrails block

## 3. Run in OpenCode (Zero LLM API Keys)
Open OpenCode in that project directory and run:
- `/clips https://www.youtube.com/watch?v=...` (or a local `.mp4`/`.mkv`)
- `/framely-find when do they talk about agent memory?`
- `/framely-doctor`

OpenCode uses its own reasoning to inspect compact chapters (`framely_get_overview`), deterministic audio/speech shortlist candidates (`framely_get_candidates`), and bounded transcript windows (`framely_get_transcript_window`), commits snapped clips via `framely_submit_clip_plan`, and renders `1080x1920` H.264/AAC Shorts + `.srt` + `.jpg` thumbnails + `manifest.json/.csv` into `framely-exports/<project>/`.
