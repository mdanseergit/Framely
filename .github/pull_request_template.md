<!--
Thank you for contributing to Framely! See CONTRIBUTING.md for workflow details.
-->

## What does this PR do?

<!-- Concise summary of the change and why it is needed. -->

## Related issue(s)

<!-- e.g. Fixes #123 -->

## Type of change

- [ ] Bug fix
- [ ] New feature
- [ ] Performance / pipeline refactor
- [ ] Documentation / branding
- [ ] Tests / CI

## Verification

- [ ] `cd backend && cargo fmt --check`
- [ ] `cd backend && cargo check -p novaclip-api -p novaclip-worker --no-default-features`
- [ ] `cd backend && cargo test -p novaclip-worker -p novaclip-db -p novaclip-api --no-default-features`
- [ ] `cd frontend && npm run lint && npx tsc -b && npm run build`
- [ ] `node scripts/check-env-drift.mjs`
- [ ] `node scripts/check-readme-facts.mjs`
- [ ] `node scripts/check-privacy.mjs`
- [ ] No secrets, API keys, third-party media, or personal paths committed
