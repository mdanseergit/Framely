# Contributing to Framely

Thanks for contributing to Framely. Follow the checks below so every PR clears CI cleanly.

## Setup (ASCII Workspace Recommended)

Clone into an ASCII-only path (especially on Windows, where non-ASCII paths can break MinGW/MSVC native linkers and Python UTF-8 child process output):

```powershell
git clone https://github.com/mdanseergit/Framely.git C:\dev\Framely
cd C:\dev\Framely
```

Install dependencies and fetch runtime tools/models (not checked into git):

- **Windows:** `.\scripts\fetch-tools.ps1`
- **Linux / macOS:** `./scripts/fetch-tools.sh`

## Branch & Commit Conventions

- Branch off `main` (e.g. `feat/short-topic`, `fix/bug-name`, `docs/section`).
- Keep commits small, focused, and formatted in Conventional Commits (`feat:`, `fix:`, `docs:`, `chore:`, `style:`, `test:`).
- Never commit third-party media, `.db`/`.env`/key files, or any blob over **5 MB** (`docs/MEDIA_AUDIT.md`).

## Required Local Checks Before Opening a PR

1. **Frontend:**
   ```bash
   cd frontend
   npm ci
   npm run lint
   npx tsc -b
   npm run build
   ```
2. **Backend (Rust):**
   ```bash
   cd backend
   cargo fmt --check
   cargo test -p novaclip-worker --no-default-features
   cargo test -p novaclip-db -p novaclip-api --no-default-features
   ```
3. **Repository Guards (Drift, Facts & Secrets):**
   ```bash
   node scripts/check-env-drift.mjs
   node tests/mcp/run_step_e_tests.mjs
   node scripts/check-readme-facts.mjs
   gitleaks git --redact --config .gitleaks.toml
   ```
