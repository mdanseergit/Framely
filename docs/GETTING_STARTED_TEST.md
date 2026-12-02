# Getting Started & Agents Test Report (`docs/GETTING_STARTED_TEST.md`)

**Date:** 2026-12-02  
**Commit target:** Step F4 final verification

## 1. Automated Test Results

| Check | Command | Result | Scope & Evidence |
|---|---|---|---|
| Frontend TypeScript + Vite production build | `cd frontend && npx tsc -b && npm run build` | **PASS** | Compiles all routes including `/get-started`, `/showcases`, `/guides`, `/faq`, `/settings?tab=agents`. |
| Step E MCP / OAuth / Stdio Bridge / SDKs | `node tests/mcp/run_step_e_tests.mjs` | **PASS** | Verifies migration `015`, `SKILL.md`, 32 `framely_*` tools in `open_mcp.rs`, OAuth 2.1 + PKCE routes, `@framely/mcp` stdio bridge, `@framely/sdk`, and Python SDK against mock HTTP server. |
| Step F `framely-agents` CLI + Parity + Mock Doctor | `node tests/agents/run_step_f_tests.mjs` | **PASS** | Verifies `clients.json` parity with `frontend/src/data/clients.json`, all 13 clients in synthetic HOME + space/non-ASCII paths, Gemini CLI `httpUrl`, Claude Code `"type": "http"`, Codex TOML, Zed `context_servers`, JSONC comments, timestamped backups, idempotency, duplicate detection, malformed JSON safety, clean `remove`, `doctor --json` (`healthy: true`, `toolCount: 32`), and `doctor --report` HOME anonymization. |
| WCAG AA Contrast Check | `node scripts/check-contrast.mjs` | **PASS** | All 8 foreground/background pairs score `6.53:1` to `17.69:1` (`>= 4.5:1`). |
| Forbidden Color Token Guard | `rg -n "#080808|#0B0B12|#7C5CFF|#FFE000|--fr-primary" frontend/src` | **PASS (0 matches)** | Confirms single-theme Cream/Black/Pink token discipline. |
| Chrome CDP Screenshots + Responsive Overflow + Interactive Keyboard Tabs | `node scripts/capture-screens.mjs` | **PASS** | Captures 24 viewports (`1440px` & `390px`) in `docs/screens/` with `scrollWidth <= innerWidth` across all 12 routes, 13 client cards verified, Gemini CLI `httpUrl` manual snippet verified, `ArrowRight` keyboard tab switch verified. |
| Sample Video Generator | `python -u scripts/make-sample.py` | **PASS** | Generates offline 180-second `examples/framely-sample-talk.mp4` (2542 KB) with 6 Cream/Black/Pink chapter slides and no copyrighted media. |

## 2. UNVERIFIED Items (Honest Environment Limits)
- **Rust backend compilation (`cargo check` / `cargo test`):** **`UNVERIFIED`** on this Windows host because MSVC `link.exe` / Windows SDK are absent (`rustup`/`rustc 1.93.0` present).
- **Docker Compose stack (`docker compose up`):** **`UNVERIFIED`** on this Windows host because Docker Desktop is not installed (`wsl --status` returns `Wsl/E_ACCESS_DENIED`).
- **Live host app testing of the 13 AI clients:** Official config paths and JSON/TOML schemas for all 13 clients were checked against documentation on `2026-12-02` (`docs/CLIENT_MATRIX.md`) and tested against fake HOME directories (`tests/agents/run_step_f_tests.mjs`), while live execution inside each individual host desktop/CLI binary remains **`UNVERIFIED`** (`verified: false` / `Unverified` badge shown in `/get-started`).
