<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/sollstice-logo-mono-light-2400.png">
  <source media="(prefers-color-scheme: light)" srcset="assets/sollstice-logo-on-light-2400.png">
  <img src="assets/sollstice-logo-primary-2400.png" alt="Sollstice" width="360">
</picture>

### A local-first AI desktop assistant with a memory.

**It sees your screen when you ask, handles desktop tasks with your approval,<br>and talks with you — on your own PC.**

[![License: Apache 2.0](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)
[![Platform: Windows](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078D6.svg)](#quick-start)
[![Built with Tauri](https://img.shields.io/badge/built%20with-Tauri%202-24C8DB.svg)](https://tauri.app)
[![Rust](https://img.shields.io/badge/core-Rust-DEA584.svg)](https://www.rust-lang.org)
[![Status: v0.1](https://img.shields.io/badge/status-v0.1-orange.svg)](#project-status)

[Quick start](#quick-start) · [Features](#features) · [Privacy](#privacy-by-design) · [Architecture](#architecture) · [Docs](#documentation) · [Contributing](#contributing)

<img src="assets/home.png" alt="Sollstice home screen" width="900">

</div>

> [!NOTE]
> Sollstice runs **locally by default** through [Ollama](https://ollama.com). There is no Sollstice cloud, no account, and no telemetry. Cloud AI and cloud voice providers are optional, off by default, and clearly badged in the UI when selected.

## Why Sollstice?

Most AI assistants live in a browser tab and forget you between sessions. Sollstice lives on your desktop: a floating **Dynamic Island** you summon with a shortcut, a memory that carries across conversations, screen awareness only when you ask for it, and real desktop control that pauses for your approval before anything consequential happens.

|  |  |
| --- | --- |
| 🏝️ **Dynamic Island** | A transparent, always-on-top pill at the top of your screen. Hold `Ctrl+Alt` to talk, tap `Ctrl+Win` for continuous conversation, and watch live states — listening, thinking, speaking, executing — without leaving what you're doing. |
| 🧠 **Memory** | Durable facts are extracted locally after normal replies, scored for relevance, de-duplicated, and stored in SQLite with full-text search (FTS5 with a `LIKE` fallback) and categories including `instruction`. Pin, edit, or delete anything. |
| 👁️ **Screen awareness** | On-request capture and desktop context, plus opt-in screen observation during continuous conversation. Nothing is captured in the background unless you turn on screen observation, and screenshots never go to a cloud provider. |
| 🖱️ **Desktop agent** | Real mouse, keyboard, window, and UI Automation control with a validated task plan — every consequential action shows the exact tool and arguments in an approval dialog first. |
| 🎙️ **Voice** | Local Whisper speech recognition (offline, full sentences with punctuation) or an OpenAI-compatible speech endpoint, with Windows voices, Google Gemini TTS or OpenAI-compatible text-to-speech. Pick your microphone and speakers or headphones in Voice settings; the choices apply to every voice input and every spoken reply and fall back to the Windows default if a device disappears. Transcripts always spell the name **Sollstice**. |
| 🔌 **Plugins & MCP** | Rust-first plugins as separate processes over JSON-RPC, and a built-in MCP client (stdio + Streamable HTTP) — all behind the same approval gate and action log. |

## Quick start

**Requirements**

- Windows 10 or 11 (x64)
- [Ollama](https://ollama.com/download) running on the same PC
- To build from source: [Node.js](https://nodejs.org) 22+, [Rust](https://rustup.rs) stable (MSVC) with Visual Studio C++ Build Tools
- WebView2 Runtime (already on current Windows 10/11; the installer adds it if missing)

**Run from source**

```powershell
git clone https://github.com/compleksityy/sollstice.git
cd sollstice
npm ci
ollama serve             # if it isn't already running
ollama pull qwen3-vl:2b  # small vision + tools model, about 2 GB
npm run tauri:dev
```

The first launch opens a four-step setup: welcome, local AI connection and model choice, privacy choices, and voice preferences.

**Build a release**

```powershell
npm run tauri:build
```

This produces a per-user NSIS setup (~5 MB) and an MSI (~7 MB) under `src-tauri/target/release/bundle/`. Builds are currently **unsigned**, so Windows SmartScreen may warn, and there is no auto-updater yet.

## Features

<details>
<summary><strong>Dynamic Island & shortcuts</strong></summary>

A non-focusable floating pill that expands into a compact panel with streamed transcript and reply, stop/interrupt, conversation context, and expandable history. Long replies, the prompt line and history entries are never cut off: the prompt wraps, the reply and history cards scroll, the panel follows the stream while a reply is written, and the panel itself scrolls on short displays. Position, display, size, opacity, animations, always-on-top, auto-collapse, and startup view are configurable, and the collapsed opener steps aside over fullscreen windows.

Global shortcuts use one Windows low-level keyboard hook — no polling:

| Shortcut | Action |
| --- | --- |
| Hold `Ctrl+Alt` | Talk (release to send) |
| Tap `Ctrl+Win` | Continuous conversation |
| `Ctrl+Alt+Space` | Toggle the island |
| `Ctrl+Alt+X` | Interrupt |
| `Ctrl+Alt+Shift+M` | Microphone |
| `Ctrl+Alt+Shift+S` | Stop task |
| `Ctrl+Alt+H` | History |

Settings → Shortcuts can record, clear, restore, and test bindings, and shows validation and conflicts.

</details>

<details>
<summary><strong>Chat, agent & plans</strong></summary>

Streaming chat with local Ollama models (or an optional OpenAI-compatible cloud provider), multiple conversations, Markdown, image attachments, “Use screen” and “Tools” switches, per-step tool cards, and a `Ctrl K` command palette. A badge always shows whether the current model is local or uses the internet. Model settings cover temperature, context size, step limit (8 by default), streaming and tool-calling. Each new message starts with a fresh model context: earlier messages stay in the saved conversation but are not sent to the model again, while saved memories still apply. **Delete all chats** in the sidebar clears every conversation and message on this PC after a confirmation step, keeping saved memories, desktop activity and settings.

For multi-step requests the model builds a validated plan with `update_plan`, picks tools, checks results, recovers from failures, and reports what it actually did. Leftover steps raise a notice instead of a silent stop.

</details>

<details>
<summary><strong>Desktop control</strong></summary>

Sollstice operates the PC with the real mouse and keyboard: move, click, double-click, right-click, scroll, drag, type, and press shortcuts; open, focus, minimise, move, resize, and close windows; and find and act on controls through Windows UI Automation with a verified real click as fallback. `ui_control` supports invoke, click, double-click, right-click, set text, focus, select, toggle, expand and collapse; it refuses off-screen controls and never fills password fields. After covered actions it checks which window is in front and what changed, and the `screenshot` tool lets the agent verify its own work. When an app or window name is ambiguous, Sollstice picks the closest executable or window itself instead of asking which one you mean.

<img src="assets/approval-gate.png" alt="Sollstice approval dialog showing the exact tool and arguments" width="760">

</details>

<details>
<summary><strong>Voice & microphone</strong></summary>

Settings → Voice shows the current microphone (or the Windows default and its friendly name) and lists every active Windows input device. Pick a microphone once and it is saved in `settings.json`; Local Whisper, the OpenAI-compatible endpoint, continuous conversation and wake-word listening all use it. If the saved device is unplugged or disappears, Sollstice falls back to the Windows default, warns in Voice settings and Diagnostics, and returns to the saved microphone when it reconnects. The microphone list refreshes on Windows device changes and before a capture when the saved device's friendly name is not known yet.

**Test microphone** shows a live input-level bar (dBFS) for the browser capture path used by Local Whisper and the OpenAI-compatible endpoint. Permission-denied, no-microphone, busy and unavailable errors give the fix in plain words.

**Speakers and headphones** lists every active Windows output device. Pick one once and it is saved in `settings.json`; every spoken reply (Windows voices, Google Gemini TTS and the OpenAI-compatible endpoint), Test voice, auto-speak and continuous replies play through it. If the output disappears, Sollstice falls back to the Windows default and returns to the saved device when it reconnects. **Output volume** changes only the speech signal, never the system volume. **Test voice** speaks a phrase through the chosen output and shows playback, device and provider errors in the page and in Diagnostics.

Speech recognition runs offline through Local Whisper by default or through an OpenAI-compatible endpoint whose API key is stored only in Windows Credential Manager. Speech output uses local Windows voices, Google Gemini TTS or an OpenAI-compatible endpoint. Transcripts always spell the name **Sollstice**.

</details>

<details>
<summary><strong>Tools & permissions</strong></summary>

28 built-in tools across desktop, context, screen, windows, clipboard, files, browser, terminal, code, system, memory, and agent plans. Destructive or consequential tools always ask for approval with the exact path, command, or snippet; terminal and code tools are off by default.

`search_files` covers installed applications, Start Menu shortcuts and all accessible local fixed and removable drives (network drives only on request), uses the Windows Search index first, returns names and details only, skips junctions and symlinks and reports folders it could not open. `open_application` resolves installed apps and Start Menu shortcuts instead of guessing, and untrusted executables found on disk always ask for approval, even when `confirm_launch` is off. **Auto-Allow Permissions** (off by default) can skip the dialog only for routine, non-destructive requests — writes, deletion, clipboard, window changes, terminal, code, and extension tools still ask. Terminal and code tools run with your user rights in your home folder with a 25-second limit.

</details>

<details>
<summary><strong>Plugins & MCP</strong></summary>

Plugins are separate processes (JSON-RPC 2.0 over stdin/stdout) that register AI tools, custom commands, and typed settings. They start only after you enable them and approve every requested permission. MCP servers — local stdio or remote Streamable HTTP — get tool discovery, per-tool switches, status reporting, and tokens in Windows Credential Manager.

Working examples live in [`examples/plugin-notes`](examples/plugin-notes) and [`examples/mcp-word-tools`](examples/mcp-word-tools). See [docs/PLUGINS.md](docs/PLUGINS.md).

</details>

<details>
<summary><strong>Mobile Access (desktop side)</strong></summary>

**Settings → Mobile Access** runs an optional Rust HTTP + WebSocket server (`src-tauri/src/mobile/`) for a paired iPhone: one-time 8-digit pairing codes expire after 120 seconds and allow 10 attempts, an SVG QR code is shown, device tokens are stored only as SHA-256 hashes in `mobile.json` with 30-day inactivity expiry, and devices can be revoked. Connections bind only to Tailscale, another private network or loopback; public addresses are refused. The paired phone can use shared conversations, chat, edit and regenerate, model listing and switching, the agent with plans, approvals and stop, live JPEG screen frames of the chosen monitor, and manual mouse, keyboard, window and app control; manual clicks, drags, scrolling, typing, keys, window actions and launches cancel active AI runs. The paired iPhone is designed to keep its token in the iOS Keychain, and Mobile Access logs omit tokens, pairing codes and typed text.

The **iPhone app source is in [`mobile/`](mobile/)**: SwiftUI views, the Xcode 16 project, XcodeGen spec, app icon, `build_ipa.sh` and the macOS workflow `.github/workflows/ios-ipa.yml`. The **iOS IPA** workflow builds an **unsigned** `.ipa` on GitHub Actions; the merged-main run [51667852979](https://github.com/compleksityy/sollstice/actions/runs/51667852979) uploaded the `Sollstice-Mobile-IPA` artifact (`1,008,826` bytes) with `Sollstice-1.0.0-unsigned.ipa` (`1,009,944` bytes, SHA-256 `ebaf134498c5760aa5cb056dde398ecb36631d2d23602e7d4d005bb9f6c33665`). An unsigned IPA **cannot be installed on an iPhone**. No signed IPA exists yet: signing needs an Apple Developer team, certificate and provisioning profile. See [docs/MOBILE.md](docs/MOBILE.md) for the API, protocol, security model and build/signing steps.

</details>

## Privacy by design

- **Local by default.** Chats, memories, settings, app-usage counts, action logs and the error log live in `%APPDATA%\dev.sollstice.app\` (`sollstice.db`, `settings.json`, `logs\sollstice.log`). No Sollstice cloud, no account, no telemetry. Sollstice contacts only the Ollama address you configure, model and speech-engine downloads, remote MCP servers you add, and optional cloud providers you select.
- **Cloud is opt-in and never silent.** With the cloud provider selected, screenshots, images and `get_screen_context` are unavailable, automatic memory extraction is skipped, and automatic screen observation stays off unless desktop context sharing is on (text only, never the picture). Saved memories and desktop context are shared only when the matching switches are on (both off by default); app-usage history is never sent to the cloud provider. When a switch is off, the matching tools are withheld from the cloud model and refused by the backend, and plugins with approved `context.read` are withheld while `cloud_share_context` is off. Tool results of extension tools the model calls go to the selected provider. The interface and Dynamic Island show a local or internet badge, and Settings explains what each provider sends.
- **Screens only when you act, unless you opt in to continuous observation.** No hidden background capture. **Settings → Privacy → Screen Observation** has three controls: **Observe Screen in Continuous Mode** (off by default; runs only while continuous conversation is on and stops when it ends), **Screen Observation Frequency** (2, 3, 5, 10, 15 or 30 seconds, default 5) and **Pause Screen Observation** (in Settings, the island and the Home composer). While active, the island shows an **Observing** chip. Each check compares a screen fingerprint and active window, and only on a change reads controls and asks local Ollama for a short description; that summary stays in memory only, clears when paused or the conversation ends, and goes with the next message. Windows security and sign-in screens are skipped, password fields are never read, and the island is left out of captures. Screenshot pixels are discarded after the reply unless **Save screenshots in chat history** is on.
- **Approval enforced in Rust.** Agent clicks, scrolling, dragging, UI-control actions, typing, key presses, app launches, link opens, file reads and writes, folder creation, clipboard access, window changes and permanent deletion all pass through the backend approval gate. Deletion, clipboard, window, terminal and code tools always ask. Deny, `Esc`, closing the dialog, stopping the run, or a 180-second timeout cancels the action. A model cannot prompt its way past the gate.
- **Files stay in your home folder.** File reads, writes, folder creation and deletion stay inside your home directory and block credential stores, browser profiles, SSH keys and Sollstice's own data folder. `delete_path` removes only one file or one empty folder and never touches the home folder, Sollstice's data or blocked locations. Terminal and code tools run with your user rights in your home folder with a 25-second limit and are off by default.
- **Secrets stay out of logs and exports.** The Gemini API key and cloud AI provider key live in Windows Credential Manager (`Sollstice:gemini_api_key` and `Sollstice:cloud_api_key`), never in `settings.json`; the interface shows only the last four characters. MCP server tokens use `Sollstice:mcp_<server id>`, are sent only to the configured server URL and are shown in the interface only as a masked hint. The optional OpenAI-compatible speech key lives in Windows Credential Manager (`Sollstice:openai_api_key`), never in `settings.json`; the interface shows only a masked hint (last four characters at most) and it is never logged or exported. Access tokens, cookies and `.env` files are not read by anything Sollstice logs. Plugins and MCP servers never receive Sollstice API keys, chat history, memories or settings; plugin settings are plain text in `settings.json` and are not for secrets.
- **Mobile Access stays on your private network.** Connections bind only to Tailscale, another private network or loopback; public addresses are refused. Logs omit tokens, pairing codes and typed text, and revoking a device rejects it immediately and cancels runs it started.
- **You can see and remove everything.** The Computer page lists recent desktop actions, including denied ones. Settings → Diagnostics shows checks, suggested fixes, errors, the tool catalogue and the Activity log. Settings → Data & About exports a copy and deletes all chats, memories, action logs, app usage and errors.
- **Upgrading from the earlier name Sitem.** On first start, data in `%APPDATA%\dev.sitem.app\` moves to `%APPDATA%\dev.sollstice.app\`, `sitem.db` becomes `sollstice.db`, an old wake word is updated to `hey sollstice`, and keys stored under `Sitem:...` in Windows Credential Manager move to `Sollstice:...`. Existing data is never overwritten or merged: if `dev.sollstice.app` already holds files, both folders are left alone. Any failed step is logged and retried on the next start.

Read [SECURITY.md](SECURITY.md) for the threat model and how to report vulnerabilities.

## Architecture

```mermaid
flowchart LR
    UI["React + TypeScript UI<br/>Home · Island · Voice · Settings"] <-->|Tauri IPC| CORE["Rust core (Tauri 2)<br/>agent loop · approval gate · tools"]
    CORE --> DB[("SQLite<br/>chats · memory · logs")]
    CORE --> OLLAMA["Ollama (local)<br/>chat · vision · memory extraction"]
    CORE -. optional .-> CLOUD["Cloud AI / voice<br/>opt-in, badged"]
    CORE --> DESKTOP["Windows desktop<br/>input · UIA · capture"]
    CORE --> EXT["Plugins & MCP servers<br/>separate processes"]
    CORE --> MOBILE["Mobile Access server<br/>Tailscale · private LAN · loopback"]
    MOBILE -. iPhone app .-> PHONE["iPhone companion<br/>SwiftUI source in mobile/"]
```

| Path | What's there |
| --- | --- |
| `src-tauri/` | Rust core: agent loop, tools, approval policy, memory, voice, plugins/MCP, overlay, diagnostics |
| `src-tauri/src/mobile/` | Mobile Access HTTP + WebSocket server for the paired iPhone |
| `mobile/` | Native SwiftUI iPhone app source, Xcode 16 project, app icon and `build_ipa.sh`; CI builds an unsigned inspection `.ipa` |
| `src/` | React 19 + TypeScript interface, including the Dynamic Island |
| `examples/` | Example plugin and example MCP server |
| `brand/` | Original Sollstice logo, palette, and icon assets |
| `assets/` | Images used by this README (copies of the logo exports and screenshots) |
| `docs/` | Architecture, configuration, plugins, mobile access, research, dependencies, credits, verification |

Design choices and security boundaries are in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md); every option is explained in [docs/CONFIGURATION.md](docs/CONFIGURATION.md).

## Project status

Sollstice **v0.1** is a real desktop application, not a mockup, verified on Windows 11 with local Ollama models. `cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check`, `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`, `cargo test --manifest-path src-tauri/Cargo.toml --lib` (**197 passed, 0 failed, 1 ignored**), `npm run typecheck` and `npm run build` pass. The CI workflow in `.github/workflows/ci.yml` defines the same frontend and Rust checks.

The Mobile Access backend passed 119/119 live API/WebSocket checks with real Ollama, remote input and screen capture, and the Settings → Mobile Access page passed 14/14 UI checks. Release-binary smoke tests passed 22/22 API checks and 10/10 UI checks. The iPhone app source compiles and archives in the **iOS IPA** GitHub Actions workflow on `macos-15` with Xcode 16.4; run [51667852979](https://github.com/compleksityy/sollstice/actions/runs/51667852979) on `main` (commit `3ef5fec`) uploaded artifact `Sollstice-Mobile-IPA` (artifact ID `17800888621`, zip `1,008,826` bytes): **unsigned** `Sollstice-1.0.0-unsigned.ipa` (`1,009,944` bytes, SHA-256 `ebaf134498c5760aa5cb056dde398ecb36631d2d23602e7d4d005bb9f6c33665`), which is not installable. The full verified-vs-unverified list is kept honestly in [docs/VERIFICATION.md](docs/VERIFICATION.md); the detailed per-pass status and limitation record is in its appendix.

Known limitations, briefly:

- **Windows only** in v0.1 (desktop control and local speech use Windows APIs).
- **Unsigned installers** and no auto-updater yet.
- **Wake word** is transcript-based, not a low-power always-on keyword model.
- **Plugins are not sandboxed** — they run with your user rights; install only from sources you trust.
- **Cloud AI and cloud speech** were tested against local mock endpoints, not live vendor endpoints.
- The iPhone companion app source is included in `mobile/`. The **iOS IPA** workflow produces an **unsigned** inspection `.ipa` only; no signed/installable `.ipa` exists yet because Apple signing credentials are not configured.

## Documentation

- [Architecture](docs/ARCHITECTURE.md) — design, data flow, security boundaries
- [Configuration](docs/CONFIGURATION.md) — every setting, with an [example](docs/settings.example.json)
- [Plugins & MCP](docs/PLUGINS.md) — manifest, protocol, permissions
- [Mobile Access](docs/MOBILE.md) — desktop pairing server, API, protocol, security model and iPhone status
- [Verification](docs/VERIFICATION.md) — what was tested live vs. unit-tested only, with the detailed status record in the appendix
- [Research](docs/RESEARCH.md) — Metis, the desktop assistant market, and our design choices
- [Dependencies](docs/DEPENDENCIES.md) — Rust, npm and unpublished iPhone dependency licences
- [Brand](docs/BRAND.md) — logo, palette, typography
- [Credits](docs/CREDITS.md) · [Changelog](CHANGELOG.md) · [Security](SECURITY.md)

## Contributing

Contributions are welcome — see [CONTRIBUTING.md](CONTRIBUTING.md) for setup, guidelines, and the checks a pull request must pass. Good first areas: additional Ollama model presets, Linux/macOS backends for desktop control, UI Automation tree tools, and installer signing.

Found a security issue? Please follow [SECURITY.md](SECURITY.md) instead of opening a public issue with exploit details.

## Licence

Released under the [Apache License 2.0](LICENSE) — use, modify, and redistribute, including commercially, with attribution and the licence notice. Third-party credits are in [docs/CREDITS.md](docs/CREDITS.md) and [NOTICE](NOTICE).

---

<div align="center">

Sollstice is an original, independent open-source project, inspired by the idea behind [Metis](https://heymetis.org).<br>
It shares no code, branding, or accounts with Metis and is not affiliated with or endorsed by that project.

</div>
