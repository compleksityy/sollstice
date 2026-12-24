# Contributing to Sollstice

Thanks for helping improve Sollstice. This guide covers setup, the checks we expect, and the conventions used in the codebase.

## Ground rules

- **No mock data or dead controls.** Every button, switch and navigation item must call real backend functionality or explain why it cannot.
- **Rust first.** Business logic, system integration, AI orchestration and security gates belong in `src-tauri/src`. The React layer should stay a thin, well-designed client of the command API.
- **The approval gate stays in Rust.** Never replace a backend confirmation check with a prompt instruction or a frontend-only guard.
- **Local first and private by default.** New features must not add telemetry, accounts, background capture or silent network calls. Document any new outbound traffic.
- **Do not remove features silently.** If something cannot be finished, leave it out of the UI and document the limitation.
- **Be honest in docs and pull requests.** State what you tested and what you could not test.

## Development setup

Requirements: Windows 10/11 x64, Node.js 22+, Rust stable (MSVC toolchain), Visual Studio C++ Build Tools, WebView2, Ollama.

```powershell
npm ci
ollama serve
ollama pull qwen3-vl:2b
npm run tauri:dev
```

Optional quality checks (run before opening a pull request):

```powershell
npm run typecheck
npm run build
cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --lib
```

The GitHub Actions workflow runs the same checks. Windows is required for the Rust check, clippy and tests because desktop integration is Windows-specific in v0.1.

## Project layout

| Path | Contents |
| --- | --- |
| `src-tauri/src/` | Rust core: commands, agent loop, Ollama client, tools, plugins/MCP (`plugins.rs`, `mcp.rs`, `rpc.rs`), system integration, voice, database, settings. |
| `examples/` | Working extension examples: `plugin-notes/` (protocol 1 plugin) and `mcp-word-tools/server.mjs` (MCP stdio server). |
| `src-tauri/scripts/` | Windows helpers: `voice.ps1` (local speech synthesis and recognition), `context.ps1` (read-only foreground control reader), `inspect_ui.ps1` (read-only UI Automation inspection for screenshots and observation) and `ui_action.ps1` (UI Automation control actions). |
| `src/` | React interface: pages, components, Zustand store, shared types and helpers. |
| `src/components/ui/` | Vendored shadcn/ui, Magic UI and Aceternity components. Keep upstream attribution comments. |
| `brand/` | SVG logo masters; `brand/exports/` holds generated PNGs. |
| `docs/` | Research, architecture, configuration, credits and verification notes. |
| `scripts/` | Repository utility scripts (brand export). |

## Code conventions

### Rust

- Keep modules focused. Commands in `commands.rs` should validate input and delegate to `agent`, `db`, `system`, `tools`, `voice`, `ollama`, `cloud`, `context`, `diagnostics` or `memory`.
- Return `Result<T, String>` with messages that a user can act on. Do not leak secrets, full file contents of protected locations or stack traces.
- User-controlled and model-controlled input is untrusted: validate URLs, application names, paths, model names and numeric ranges at the boundary.
- Any new action with a side effect must be logged through `db.log_action`, and consequential ones must go through the approval gate in `tools.rs`/`agent.rs`.
- Add unit tests for pure logic (parsing, validation, approval summaries, context selection, redaction).
- Run `cargo fmt` and keep `cargo clippy --all-targets -- -D warnings` clean.

### TypeScript and React

- Strict TypeScript; `noUnusedLocals` and `noUnusedParameters` are on. Keep shared types in `src/lib/types.ts` in sync with the Rust models.
- All backend calls go through `src/lib/api.ts` (`call`, `on`) and live in the Zustand store when state is shared between pages.
- Use existing shadcn/ui primitives and Sollstice tokens (`bg-card`, `text-muted-foreground`, `text-ember`, …) rather than introducing new colours or one-off styles.
- Follow the design direction in `docs/BRAND.md`: dark-first, restrained palette, strong typography, no purple/pink gradients, no glassmorphism walls or glowing borders, no unnecessary cards.
- Use Lucide icons; keep stroke widths and sizes consistent.
- Every interactive control needs an accessible name, visible focus style and disabled/busy states. Use `aria-pressed` for toggles and `aria-current` for navigation.
- User-visible strings are plain, specific and free of hype. Errors say what happened and what to do next.

### Adding a tool

1. Add a `ToolSpec` row in `tool_catalog()` in `src-tauri/src/tools.rs` (name, group, description, approval, enabled, note) and the matching JSON schema in `tool_definitions()` with a precise description. Withhold powerful tools behind a setting in `Settings` when they are off by default.
2. Add argument normalisation and a human-readable summary (show the real arguments in the approval dialog).
3. Pick the approval level: `"always"` for destructive or consequential tools (add the name to the always-ask match in `approval_spec()`, which ignores privacy switches); `"policy"` mapped to a `Settings.privacy` confirmation flag plus a row in Settings → Privacy; or `"none"` only for read-only tools.
4. Implement execution in `tools::execute`, using a helper in `system.rs` where practical, with timeouts and output caps. Use `resolve_user_path` for any path a tool touches.
5. Log actions with `db.log_action`; the agent records failed tool results in `error_log`. Add tests for summaries, approval policy, catalog/permission consistency and argument handling.
6. Update the tool list in `README.md`, `docs/ARCHITECTURE.md`, `docs/CONFIGURATION.md` and the system prompt guidance in `agent.rs` if needed. The Diagnostics page reads the catalog automatically.
7. Test the full path in the running app: tool request, approval dialog, approve, deny and timeout/stop.

### Adding a command or event

- Register new commands in `invoke_handler!` in `lib.rs`, add a typed wrapper in `src/lib/types.ts`, and call it through `src/lib/api.ts`.
- Keep event payloads plain JSON-serialisable structs. Emit with `app.emit`. If the payload includes content from model output, never render it as raw HTML.

### Adding a plugin or MCP tool

- Prefer an extension over a core change when a capability can live in its own process. [docs/PLUGINS.md](docs/PLUGINS.md) documents the manifest, protocol 1 methods, permissions, limits and MCP setup.
- Plugin and MCP tools must keep the host approval gate: the agent loop checks `plugins::extension_approval` before `PluginManager::call_extension`, exactly as it checks `tools::approval_spec` before `tools::execute`. Never add a path that calls extension tools without that check, and keep sensitive tool-name verbs forced to `always` in `effective_plugin_approval`.
- Manifest, schema, tool-name and setting validation belongs in `plugins.rs` (`validate_manifest`, `parse_tools`, `parse_commands`, `parse_schema`, `validate_setting_value`, `merged_settings`). MCP transport, handshake, discovery and result extraction belong in `mcp.rs`; JSON-RPC stdio and SSE parsing belong in `rpc.rs`. Commands validate input in `commands.rs` and persist through `state.persist_settings` before calling `state.plugins.sync`.
- Keep protocol changes additive and optional: older peers must ignore unknown fields. Change `PLUGIN_PROTOCOL` only for a breaking change and make the mismatch message explicit. New permissions must be added to the manifest vocabulary, the Plugins page metadata and the docs together.
- Tests: pure validation gets unit tests; runtime changes need the Node-backed integration tests in `plugins.rs`/`mcp.rs` (they start the bundled examples as real child processes). Run the full Rust suite, typecheck and build. Update `docs/PLUGINS.md`, `docs/CONFIGURATION.md` and `CHANGELOG.md` when behaviour or settings change.

## Vendored UI components and licences

- Components from shadcn/ui, Magic UI, Aceternity UI and React Bits must keep their upstream attribution and licence notices. See [NOTICE](NOTICE) and [docs/CREDITS.md](docs/CREDITS.md).
- Do not add 21st.dev or other registry components that require an authenticated account unless the licence is clear and the attribution is recorded. Sollstice's composer is original code for this reason.
- Do not add dependencies with unclear or incompatible licences. Prefer MIT, Apache-2.0, BSD, ISC or OFL. The project is Apache-2.0.

## Pull request checklist

- [ ] The change is focused and described in the PR (what changed and why).
- [ ] `npm run typecheck` and `npm run build` pass.
- [ ] `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test --lib` pass.
- [ ] New behaviour is covered by tests where it is pure logic, and manually verified in the app where it needs a desktop.
- [ ] Security-sensitive changes keep or strengthen the approval gate and file guard, with no secret in logs or exports.
- [ ] Docs and `CHANGELOG.md` are updated for user-facing changes.
- [ ] No API keys, personal data, build outputs or generated caches are committed.
- [ ] The PR states what was verified and what was not (for example, whether voice or screen features were tested with real hardware).

## Commit messages

Use short, imperative subjects that explain why: `Add Confirm gate for file writes`, `Fix vision fallback for text-only chat models`. Group related changes into one commit. Reference issues with `Fixes #123` where applicable.

## Reporting bugs and requesting features

Use the issue templates. For bugs include: Sollstice version or commit, Windows version, Ollama version, model name, steps to reproduce, expected and actual behaviour, and relevant logs or screenshots with personal content removed. Never paste API keys or private screen content.

Security issues: follow [SECURITY.md](SECURITY.md), not a public issue.
