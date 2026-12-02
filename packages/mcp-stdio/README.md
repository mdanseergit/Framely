# @framely/mcp

Stdio-to-Streamable-HTTP bridge for Framely (`/open/mcp`). Useful for MCP clients that only speak local `stdio` transport (for example Claude Desktop or older MCP hosts).

```bash
npx -y @framely/mcp --server http://localhost:8000
```

Options:
- `--server <url>` (or `FRAMELY_URL`) — Framely API base URL (default: `http://localhost:8000`)
- `--token <key>` (or `FRAMELY_API_KEY`) — Optional Bearer API key / OAuth token
