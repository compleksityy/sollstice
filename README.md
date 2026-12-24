<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="brand/exports/sollstice-logo-mono-light-2400.png">
  <source media="(prefers-color-scheme: light)" srcset="brand/exports/sollstice-logo-on-light-2400.png">
  <img src="brand/exports/sollstice-logo-primary-2400.png" alt="Sollstice" width="360">
</picture>

### A local-first AI desktop assistant with a memory.

**It sees your screen when you ask, handles desktop tasks with your approval,<br>and talks with you — on your own PC.**

[![License: Apache 2.0](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)
[![Platform: Windows](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078D6.svg)](#quick-start)
[![Built with Tauri](https://img.shields.io/badge/built%20with-Tauri%202-24C8DB.svg)](https://tauri.app)
[![Rust](https://img.shields.io/badge/core-Rust-DEA584.svg)](https://www.rust-lang.org)
[![Status: v0.1](https://img.shields.io/badge/status-v0.1-orange.svg)](#project-status)

[Quick start](#quick-start) · [Features](#features) · [Privacy](#privacy-by-design) · [Architecture](#architecture) · [Docs](#documentation) · [Contributing](#contributing)

<img src="docs/media/home.png" alt="Sollstice home screen" width="900">

</div>

> [!NOTE]
> Sollstice runs **locally by default** through [Ollama](https://ollama.com). There is no Sollstice cloud, no account, and no telemetry. Cloud AI and cloud voice providers are optional, off by default, and clearly badged in the UI when selected.

## Why Sollstice?

Most AI assistants live in a browser tab and forget you between sessions. Sollstice lives on your desktop: a floating **Dynamic Island** you summon with a shortcut, a memory that carries across conversations, screen awareness only when you ask for it, and real desktop control that pauses for your approval before anything consequential happens.

|  |  |
| --- | --- |
| 🏝️ **Dynamic Island** | A transparent, always-on-top pill at the top of your screen. Hold `Ctrl+Alt` to talk, tap `Ctrl+Win` for continuous conversation, and watch live states — listening, thinking, speaking, executing — without leaving what you're doing. |
| 🧠 **Memory** | Durable facts are extracted locally after normal replies, scored for relevance, de-duplicated, and stored in SQLite with full-text search. Pin, edit, or delete anything. |
| 👁️ **Screen awareness** | On-request capture and desktop context, plus opt-in screen observation during continuous conversation. Nothing is captured in the background by default, and screenshots never go to a cloud provider. |
| 🖱️ **Desktop agent** | Real mouse, keyboard, window, and UI Automation control with a validated task plan — every consequential action shows the exact tool and arguments in an approval dialog first. |
| 🎙️ **Voice** | Local Whisper speech recognition (offline, full sentences with punctuation) or the Windows recogniser, with local or cloud text-to-speech. Transcripts always spell the name **Sollstice**. |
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

A non-focusable floating pill that expands into a compact panel with streamed transcript and reply, stop/interrupt, conversation context, and expandable history. Position, display, size, opacity, animations, always-on-top, auto-collapse, and startup view are configurable, and the collapsed opener steps aside over fullscreen windows.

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

Streaming chat with local Ollama models (or an optional OpenAI-compatible cloud provider), multiple conversations, Markdown, image attachments, “Use screen” and “Tools” switches, per-step tool cards, and a `Ctrl K` command palette. A badge always shows whether the current model is local or uses the internet.

For multi-step requests the model builds a validated plan with `update_plan`, picks tools, checks results, recovers from failures, and reports what it actually did. Leftover steps raise a notice instead of a silent stop.

</details>

<details>
<summary><strong>Desktop control</strong></summary>

Sollstice operates the PC with the real mouse and keyboard: move, click, double-click, right-click, scroll, drag, type, and press shortcuts; open, focus, minimise, move, resize, and close windows; and find and act on controls through Windows UI Automation with a verified real click as fallback. After covered actions it checks which window is in front and what changed, and the `screenshot` tool lets the agent verify its own work.

<img src="docs/media/approval-gate.png" alt="Sollstice approval dialog showing the exact tool and arguments" width="760">

</details>

<details>
<summary><strong>Tools & permissions</strong></summary>

28 built-in tools across desktop, context, screen, windows, clipboard, files, browser, terminal, code, system, memory, and agent plans. Destructive or consequential tools always ask for approval with the exact path, command, or snippet; terminal and code tools are off by default.

`search_files` covers installed applications and all accessible local drives, and `open_application` resolves installed apps and Start Menu shortcuts instead of guessing. **Auto-Allow Permissions** (off by default) can skip the dialog only for routine, non-destructive requests — writes, deletion, clipboard, window changes, terminal, code, and extension tools still ask.

</details>

<details>
<summary><strong>Plugins & MCP</strong></summary>

Plugins are separate processes (JSON-RPC 2.0 over stdin/stdout) that register AI tools, custom commands, and typed settings. They start only after you enable them and approve every requested permission. MCP servers — local stdio or remote Streamable HTTP — get tool discovery, per-tool switches, status reporting, and tokens in Windows Credential Manager.

Working examples live in [`examples/plugin-notes`](examples/plugin-notes) and [`examples/mcp-word-tools`](examples/mcp-word-tools). See [docs/PLUGINS.md](docs/PLUGINS.md).

</details>

## Privacy by design

- **Local by default.** Chats, memories, settings, and logs live in `%APPDATA%\dev.sollstice.app\`. No Sollstice cloud, no account, no telemetry.
- **Cloud is opt-in and never silent.** Screenshots and images are refused with a cloud provider, automatic memory extraction is skipped, and memories/context are shared only if you turn the matching switches on (both off by default).
- **Screens only when you act.** No hidden background capture. Optional screen observation runs only during continuous conversation, shows an **Observing** chip, keeps its summary in memory only, and clears it when paused or ended.
- **Approval enforced in Rust.** Deny, `Esc`, closing the dialog, stopping the run, or a 180-second timeout cancels the action. A model cannot prompt its way past the gate.
- **Secrets stay out of files and logs.** API keys and MCP tokens live in Windows Credential Manager; the UI only ever shows a masked hint.
- **You can see and remove everything.** Diagnostics, an Activity log, data export, and full data deletion are built in.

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
```

| Path | What's there |
| --- | --- |
| `src-tauri/` | Rust core: agent loop, tools, approval policy, memory, voice, plugins/MCP, overlay, diagnostics |
| `src/` | React 19 + TypeScript interface, including the Dynamic Island |
| `examples/` | Example plugin and example MCP server |
| `brand/` | Original Sollstice logo, palette, and icon assets |
| `docs/` | Architecture, configuration, plugins, credits, verification |

Design choices and security boundaries are in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md); every option is explained in [docs/CONFIGURATION.md](docs/CONFIGURATION.md).

## Project status

Sollstice **v0.1** is a real desktop application, not a mockup, verified on Windows 11 with local Ollama models: Rust tests, `clippy -D warnings`, frontend typecheck and production build, live desktop-agent checks against real apps, and installed-bundle smoke tests. The full verified-vs-unverified list is kept honestly in [docs/VERIFICATION.md](docs/VERIFICATION.md).

Known limitations, briefly:

- **Windows only** in v0.1 (desktop control and local speech use Windows APIs).
- **Unsigned installers** and no auto-updater yet.
- **Wake word** is transcript-based, not a low-power always-on keyword model.
- **Plugins are not sandboxed** — they run with your user rights; install only from sources you trust.
- An iPhone companion app is in development and **not yet published** in this repository.

## Documentation

- [Architecture](docs/ARCHITECTURE.md) — design, data flow, security boundaries
- [Configuration](docs/CONFIGURATION.md) — every setting, with an [example](docs/settings.example.json)
- [Plugins & MCP](docs/PLUGINS.md) — manifest, protocol, permissions
- [Verification](docs/VERIFICATION.md) — what was tested live vs. unit-tested only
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
