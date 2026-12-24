## What changed

<!-- Describe the change and why it is needed. Link related issues with "Fixes #123" when applicable. -->

## Type of change

- [ ] Bug fix
- [ ] New feature
- [ ] Refactor or code quality
- [ ] Documentation or tooling
- [ ] Security hardening

## Checks

- [ ] `npm run typecheck` passes.
- [ ] `npm run build` passes.
- [ ] `cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check` passes.
- [ ] `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` passes.
- [ ] `cargo test --manifest-path src-tauri/Cargo.toml --lib` passes.

## Verification

<!-- State what you verified in the running app and what you could not test. Say when a feature was tested without real hardware, a real microphone or a live cloud key. -->

- Verified:
- Not verified:

## Safety and privacy

- [ ] Approval gates, the file guard and screen observation limits are kept or strengthened.
- [ ] No API keys, tokens, passwords, personal data, local settings, databases or build outputs are included.
- [ ] User-facing docs and `CHANGELOG.md` are updated when behaviour or settings change.
- [ ] Logs, exports and diagnostics do not expose secrets or private content.

## Screenshots (if the interface changed)

<!-- Remove personal content, window titles, conversation names and secrets before attaching images. -->
