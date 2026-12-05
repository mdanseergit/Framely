# Security Policy

## Reporting a Vulnerability

**Primary channel (preferred):** Please submit reports privately via **GitHub Private Vulnerability Reporting / Security Advisories** at:

- https://github.com/mdanseergit/Framely/security/advisories/new

**Fallback contact:** If GitHub Security Advisories is unavailable to you, email **danseerz@gmail.com** with `[Framely Security]` in the subject line.

Please include reproduction steps, affected version/commit, and any proof-of-concept details while omitting real API keys or private credentials. You can expect an initial acknowledgment within 72 hours.

## Local Data & Key Handling

- Framely stores task records, encrypted provider credentials (`llm_providers`), and generated clips **locally** by default (SQLite `novaclip.db`, key material in `backend/data/.framely_secret`, media under `backend/outputs/`).
- Provider API keys saved in Settings are encrypted at rest before hitting SQLite and scrubbed from backend error logs via `redact_secrets`.
- Never commit `.env`, `.db`, `.framely_secret`, cookies files, or private keys (`gitleaks` runs across full git history in CI).
