# framely-agents

Connect AI coding assistants, editors, and agent platforms to your self-hosted **Framely** server (`/open/mcp` + `SKILL.md`) in one command.

```bash
npx framely-agents setup
```

## Commands

- `framely-agents setup` — Detect installed clients, show exact planned changes, ask confirmation (`--yes` to skip prompt), create timestamped backups, and install MCP + `SKILL.md`.
- `framely-agents plan` — Dry-run preview of files that would be created or updated.
- `framely-agents doctor [--json] [--report]` — Check Framely server health, `/open/mcp` tools, `ffmpeg`/`yt-dlp`/`deno`, providers, and client configs.
- `framely-agents status` — Show detected clients and whether Framely is configured.
- `framely-agents update` — Refresh Framely MCP entries and `SKILL.md`.
- `framely-agents remove` — Remove only Framely entries & `SKILL.md` while keeping other servers and timestamped backups intact.
- `framely-agents clients` — List all 13 supported clients and their verification status.
