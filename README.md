<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="brand/exports/sollstice-logo-mono-light-2400.png">
    <source media="(prefers-color-scheme: light)" srcset="brand/exports/sollstice-logo-on-light-2400.png">
    <img src="brand/exports/sollstice-logo-primary-2400.png" alt="Sollstice" width="360">
  </picture>
</p>

<p align="center"><strong>A local-first AI desktop assistant with a memory.</strong><br/>
It sees your screen when you ask, handles desktop tasks with your approval, and talks with you — on your own PC.</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-E8925A?style=flat-square&labelColor=0B0C0E" alt="License: Apache-2.0"></a>
  <a href="#quick-start"><img src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-2A2D33?style=flat-square&labelColor=0B0C0E" alt="Platform: Windows 10/11"></a>
  <a href="https://tauri.app/"><img src="https://img.shields.io/badge/Tauri-2-E8925A?style=flat-square&labelColor=0B0C0E" alt="Built with Tauri 2"></a>
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/Rust-stable-CE6B3D?style=flat-square&labelColor=0B0C0E&logo=rust&logoColor=white" alt="Rust"></a>
  <a href="CHANGELOG.md"><img src="https://img.shields.io/badge/version-v0.1-E8925A?style=flat-square&labelColor=0B0C0E" alt="Version v0.1"></a>
</p>

<p align="center">
  <a href="#quick-start">Quick start</a> ·
  <a href="#why-sollstice">Why Sollstice</a> ·
  <a href="#features">Features</a> ·
  <a href="#privacy-by-design">Privacy</a> ·
  <a href="#architecture">Architecture</a> ·
  <a href="#project-status">Status</a> ·
  <a href="#documentation">Docs</a> ·
  <a href="#contributing">Contributing</a>
</p>

<p align="center">
  <img src="docs/media/home.png" alt="Sollstice Home screen with streaming chat, conversation sidebar and local model badge" width="880">
</p>

> [!NOTE]
> **Local by default.** Sollstice runs on your PC with local Ollama models. There is no Sollstice cloud, no account and no telemetry. Optional cloud voice or AI providers stay off unless you choose them.

---

## Why Sollstice

Sollstice is an original, open-source Windows desktop assistant built with **Rust** (Tauri 2), **React + TypeScript**, **SQLite** and local AI through **Ollama**. The desktop is the engine; the interface is a desktop app and a transparent island on top of your screen.

| | |
| --- | --- |
| **Dynamic Island** | An always-on-top, non-focusable pill at the top centre of the screen. It shows live states (listening, transcribing, thinking, speaking, executing, error), streamed transcript, reply, task plans and controls, then expands into a compact panel with history. Position, display, size, opacity, animations, auto-collapse and more are configurable. |
| **Memory** | Long-term memories stored in SQLite: automatic extraction of up to three durable facts after a local reply, relevance scoring, near-duplicate merging, pinning, editing, full-text search with FTS5 (with a `LIKE` fallback), categories including `instruction` and app-usage counts. |
| **Screen awareness** | On-request capture with a live preview, plus opt-in continuous observation only while continuous conversation is on. It skips Windows security screens, marks password fields, keeps summaries in memory and never records in the background. |
| **Desktop agent** | Real mouse, keyboard, window and Windows UI Automation control through 28 built-in tools, with multi-step plans, verified actions and a blocking approval gate that shows the exact tool and arguments. |
| **Voice** | Offline Whisper speech recognition by default, plus a lightweight Windows recogniser and optional cloud speech. Reply speech uses offline Windows voices or optional Gemini TTS. Hold, continuous, tap and button modes, wake word and instant interruption. |
| **Plugins & MCP** | Rust-first extensions: plugins run as separate processes with explicit permissions, and local or remote MCP servers connect through a built-in client with tool discovery, per-tool switches and tokens in Windows Credential Manager. |

---

## Quick start

**Requirements**

- Windows 10 or 11 (x64). Sollstice v0.1 targets Windows; desktop input, shortcuts and local speech use Windows APIs.
- [Ollama](https://ollama.com/download) running on the same PC.
- [Node.js](https://nodejs.org/) 22 or newer and npm.
- [Rust](https://rustup.rs/) stable with the MSVC toolchain and Visual Studio C++ Build Tools.
- WebView2 Runtime (already installed on current Windows 10/11; the installer adds it if missing).

**Run from source**

```powershell
git clone https://github.com/compleksityy/sollstice.git
cd sollstice
npm ci
ollama pull qwen3-vl:2b      # small vision + tools model (about 2 GB); or pull another model
npm run tauri:dev
```

The first launch opens a four-step setup walkthrough: welcome, local AI connection and model choice, privacy choices, and voice preferences. Sollstice checks Ollama on `http://127.0.0.1:11434` and lists the models already on your machine.

**Build a desktop release**

```powershell
npm run tauri:build
```

| Output | Path | Notes |
| --- | --- | --- |
| NSIS setup | `src-tauri/target/release/bundle/nsis/Sollstice_0.1.0_x64-setup.exe` | Per-user setup, installs to `%LOCALAPPDATA%\Sollstice`; supports silent install and uninstall with `/S`. About 5 MB (5,110,594 bytes). |
| MSI package | `src-tauri/target/release/bundle/msi/Sollstice_0.1.0_x64_en-US.msi` | Windows Installer package. About 7 MB (6,733,824 bytes). |
| Executable | `src-tauri/target/release/sollstice.exe` | Unpacked desktop executable. |

The installers and executable are **unsigned**, so Windows SmartScreen may warn about them. No auto-updater is configured: install a newer bundle to update. Only Windows x64 bundles are built by default.

<details>
<summary><strong>Useful scripts</strong></summary>

| Command | Purpose |
| --- | --- |
| `npm run dev` | Browser-only interface preview. It shows a "desktop runtime required" panel because the Rust backend is absent. |
| `npm run typecheck` | TypeScript check. |
| `npm run build` | Typecheck and production frontend build. |
| `npm run tauri:dev` | Run the full desktop app with hot reload. |
| `npm run tauri:build` | Build the release executable, NSIS setup and MSI. |
| `npm run brand:export` | Re-export PNGs and desktop icons from the SVG masters in `brand/`. |
| `cargo test --manifest-path src-tauri/Cargo.toml --lib` | Rust unit tests. |

</details>

---

## Features

<details>
<summary><strong>Chat, local models and agent plans</strong></summary>

- **Local or optional cloud AI.** Local Ollama is the default. An optional OpenAI-compatible cloud provider can stream chat and tool calls when you select it; a badge always shows whether the current model is local or uses the internet.
- **Models.** List installed models, pull models with progress and delete them. Choose chat, vision and utility models, temperature, context size, step limit (8 by default), streaming and tool-calling. The Active models card marks each model as local or cloud.
- **Agent loop.** For complex requests the model calls `update_plan` first and updates each step as it works. Plans appear in Home and the Dynamic Island; failed tools return their error so the model can retry or change approach; leftover steps raise a notice instead of a silent stop.
- **Chat workspace.** Streaming replies, Markdown, image attachments, "Use screen" and "Tools" switches, per-step tool cards, stop and approval controls, multiple conversations, a `Ctrl K` command palette and a full setup walkthrough.
- **Memory.** After a normal reply, local Ollama may extract up to three durable facts in the background. Automatic extraction rejects text that looks like a password, API key, token or card number and skips small talk and duplicates. Pinned and relevant memories are added to local requests.

</details>

<details>
<summary><strong>Desktop agent, screen awareness and approvals</strong></summary>

Sollstice can operate the PC with the real mouse and keyboard from typed chat and from voice or continuous mode, with no separate mode to turn on. It moves the cursor, clicks, double-clicks, right-clicks, scrolls, drags, types text and presses shortcuts; opens, focuses, minimises, moves, resizes and closes windows; and finds and acts on controls through Windows UI Automation with a verified real click as a fallback.

- **28 built-in tools:** `get_screen_context`, `get_desktop_context`, `list_open_apps`, `move_mouse`, `click`, `scroll`, `drag`, `ui_control`, `type_text`, `press_key`, `screenshot`, `open_application`, `open_url`, `manage_window`, `clipboard_read`, `clipboard_set`, `list_directory`, `search_files`, `read_file`, `write_file`, `create_folder`, `delete_path`, `run_command`, `run_code`, `system_info`, `remember`, `search_memory` and `update_plan`.
- **Verified actions.** Pointer and window actions read back the result; typing pauses between keys so Windows 11 Notepad and similar controls do not drop characters. `ui_control` supports invoke, click, double-click, right-click, set text, focus, select, toggle, expand and collapse; it prefers UI Automation patterns, falls back to a verified real click at the control centre, refuses off-screen controls and never fills password fields. Repeating the same desktop input after only look-only steps is skipped. After each covered desktop action the agent checks the foreground window, title and pointer and appends them to the tool result.
- **Screen observation and screenshots.** `screenshot` captures the monitor with the active window, reads visible controls and text, and gives the picture to a vision model (or a local vision description to a text-only model). Automatic observation is off by default, runs only while continuous conversation is on, compares a small fingerprint and active window, and keeps its summary in memory only. Security and sign-in screens are skipped, password fields are never read, and the island is left out of captures.
- **Approval gate.** Destructive or consequential actions pause in a blocking dialog with the exact tool name, summary and arguments. Deny, `Esc`, closing the dialog, stopping the run or waiting 180 seconds cancels the action. Permanent deletion, clipboard, window changes, terminal and code tools always ask; terminal and code tools are off by default. Auto-Allow Permissions (off by default) only skips the dialog for home-folder `read_file`, `create_folder`, `open_url` and registered-app `open_application` calls. Clicks, scrolling, dragging, UI-control actions, typing and key presses are never auto-approved.
- **Protected captures.** Manual **Capture**, **Analyse** and chat **Use screen** use the primary monitor. Automatic observation and the agent's `screenshot` use the monitor with the active window (multi-monitor aware, with negative origins for displays left of or above the primary). Windows security and sign-in screens are skipped, password fields are never read, and Sollstice leaves its own window out of captures when it is focused (on Windows 10 version 2004 and later it stays on screen while this happens; older systems hide it briefly). OCR is not used.

![Sollstice approval dialog showing the exact tool, summary and arguments](docs/media/approval-gate.png)

</details>

<details>
<summary><strong>Voice and speech</strong></summary>

- **Speech to text.** Local **Whisper** through `whisper.cpp` (Large v3 Turbo by default or Small, downloaded in Voice settings, fully offline) with live partial text and configurable VAD; the lightweight Windows recogniser; or an optional OpenAI-compatible STT provider (recorded audio is sent to that endpoint). Hold-to-talk, continuous, tap and button modes, auto-send and an optional wake-word listener.
- **Speech output.** Offline Windows SAPI voices, **Google Gemini TTS** (`gemini-3.8-flash-tts` default or `gemini-3.8-flash-lite-tts`, 30 voices, style hint, natural delivery baseline, speed, volume, streaming PCM playback and instant interruption) with your own key, or an optional OpenAI-compatible TTS provider. Gemini TTS is the speech-output system only; it is never used for speech recognition.
- **Conversation.** Voice-only mode, auto-speak replies, continuous conversation and separate dictation and TTS switches. Speech recognition always writes the assistant's name as **Sollstice**, correcting the common word "Solstice". The island and app show clear listening, transcribing and speaking states.
- **Privacy.** Cloud speech is never used unless you select it. The microphone is active only while listening in hold, continuous, tap or button mode, or in the opt-in wake-word listener; the UI shows when it is live or recording.

</details>

<details>
<summary><strong>Plugins and MCP</strong></summary>

- **Plugins** are separate processes (JSON-RPC 2.0 over stdin/stdout) that register AI tools, custom commands and typed settings. They start only after you enable them and approve every requested permission (`context.read`, `network`, `files`, `system`, `clipboard`). Extension tools share the built-in approval gate, action log and Diagnostics.
- **MCP servers** (local stdio or remote Streamable HTTP) connect through a built-in client with tool discovery, per-tool switches, connection status, error reporting and tokens in Windows Credential Manager. Legacy HTTP+SSE, OAuth, resources and prompts are not supported.
- **Working examples:** `examples/plugin-notes` and `examples/mcp-word-tools`. The manifest, protocol, permissions, installation and limits are documented in [docs/PLUGINS.md](docs/PLUGINS.md).

</details>

<details>
<summary><strong>Interface, settings and diagnostics</strong></summary>

- **Pages:** Home, Computer, Memory, Voice, Plugins and Settings (AI engine, Intelligence, General, Privacy, Mobile Access, Island, Shortcuts, Diagnostics, Data & About).
- **Computer page:** on-request capture with a live preview, active-window and pointer context, questions answered by a local vision model, direct pointer, keyboard and app controls, and a transparent activity log.
- **Dynamic Island and shortcuts:** configure position, display, size, opacity, animations, always-on-top, auto-collapse and startup view. Record, clear, restore and test shortcuts in Settings → Shortcuts, which also shows validation and app conflicts.
- **Diagnostics and data:** Settings → Diagnostics shows checks, suggested fixes, recent errors, the tool catalogue and the Activity log. Settings → Data & About shows storage sizes, exports a copy and deletes all chats, memories, action logs, app usage and errors. Launch at Windows sign-in and tray controls are configurable.

</details>

<details>
<summary><strong>Keyboard shortcuts</strong></summary>

| Shortcut | Action |
| --- | --- |
| `Ctrl+Alt` (hold) | Talk; release to send. |
| `Ctrl+Win` (tap) | Toggle continuous conversation. |
| `Ctrl+Alt+Space` | Open or hide the Dynamic Island. |
| `Ctrl+Alt+X` | Interrupt speaking or the running task. |
| `Ctrl+Alt+Shift+M` | Toggle the microphone. |
| `Ctrl+Alt+Shift+S` | Stop the current task. |
| `Ctrl+Alt+H` | Open conversation history. |
| `Ctrl+K` | Open the command palette. |
| `Ctrl+N` | Start a new conversation. |
| `Ctrl+1` … `Ctrl+6` | Go to Home, Computer, Memory, Voice, Settings or Plugins. |
| `Esc` | Dismiss an approval dialog or cancel the pending action. |

Global shortcuts are Windows-only and use one `WH_KEYBOARD_LL` hook. Hold-to-talk and the other defaults still let apps see the same keys; avoid chords your apps use (the editor lists known conflicts). Synthetic key injection is ignored unless `SOLLSTICE_ALLOW_INJECTED_KEYS=1` is set for testing.

</details>

<details>
<summary><strong>Mobile Access and the iPhone companion (in development)</strong></summary>

- **Desktop side (in this repository).** **Settings → Mobile Access** enables a Rust HTTP + WebSocket server (`src-tauri/src/mobile/`) for a paired iPhone: one-time 8-digit pairing codes that expire after 120 seconds and allow 10 attempts, an SVG QR code, per-device tokens stored only as SHA-256 hashes in `mobile.json`, 30-day inactivity expiry, device revocation, Disconnect all and recent activity. Connections bind to Tailscale (preferred), loopback or a custom private IP; public addresses are refused.
- **What the phone can use.** Shared conversations, chat, edit and regenerate, Ollama model listing and switching, the existing agent with plans, approvals and stop, live JPEG screen frames of the chosen monitor, manual mouse/keyboard/window/app control, and manual clicks, drags, scrolling, typing, keys, window actions and launches that cancel active AI runs (pointer hover moves do not). Screen capture respects `privacy.allow_screen_capture` and skips Windows security screens; frames are never stored.
- **iPhone app (not published yet).** The native SwiftUI app is in development in the local `mobile/` folder, which is ignored by `.gitignore` and **not part of this repository**. It has not been compiled and no `.ipa` exists. See [docs/MOBILE.md](docs/MOBILE.md) for the API, protocol, security model and the planned build steps.

</details>

---

## Privacy by design

- **Local by default.** Chats, memories, settings, app-usage counts, the error log, action logs and the diagnostic log live in `%APPDATA%\dev.sollstice.app\` (`sollstice.db`, `settings.json` and `logs\sollstice.log`). Sollstice itself contacts only the Ollama address you configure, model and speech-engine downloads, a remote MCP server you add, and optional cloud providers you select. There is no Sollstice account, cloud or telemetry.
- **Cloud AI is opt-in and never silent.** The default provider is local Ollama. With the cloud provider selected, screenshots and images are refused and automatic memory extraction is skipped. Saved memories, desktop context and app-usage names are sent only when the matching sharing switches are turned on; both are off by default. When a switch is off, the matching tools are withheld from the cloud model and refused by the backend, and `get_screen_context` stays local-only. With the cloud provider, automatic screen observation stays off unless desktop context sharing is on, and only text is shared; the picture itself is never sent and the `screenshot` tool is withheld. Plugins with approved `context.read` are withheld while `cloud_share_context` is off, and desktop context is never attached to their calls. Tool results of extension tools the model calls go to the selected provider, so with the cloud provider they reach that endpoint. The interface and Dynamic Island show a local or internet badge, and Settings explains what each provider sends.
- **Screens are captured only when you act, or in opt-in continuous observation.** There is no hidden background capture. **Settings → Privacy → Screen Observation** has three controls: **Observe Screen in Continuous Mode** (off by default; only runs while continuous conversation is on and stops when it ends), **Screen Observation Frequency** (2, 3, 5, 10, 15 or 30 seconds, default 5) and **Pause Screen Observation** (in Settings, the island and the Home composer). While active, the island shows an **Observing** chip. Each check captures the monitor with the active window, compares a fingerprint and active window, and only on a change reads controls and asks local Ollama for a short description. The newest summary is kept in memory only, is cleared when continuous mode ends or observation is paused, and is sent with the next message. Windows security and sign-in screens are skipped, password fields are marked and never read, and the island is left out of captures. Screenshot pixels are discarded after the reply unless you enable **Save screenshots in chat history**.
- **Context is read-only and on demand.** Active app, window title, open windows and (if enabled) visible controls are read only when you send a message or press **Preview context**. Interface elements come from a read-only Windows UI Automation script with a timeout and cache. Reading controls is off by default, and Sollstice's own window is skipped.
- **Approval is enforced in Rust.** Agent clicks, scrolling, dragging, UI-control actions, typing, key presses, app launches, link opens, file reads and writes, folder creation, clipboard access, window changes and permanent deletion all pass through the backend approval gate. Deletion, clipboard, window, terminal and code tools always ask. Approvals outside the routine Auto-Allow list stay one-time decisions; denials and timeouts cancel the action. A model cannot bypass this gate by prompting.
- **Files stay in your home folder; search covers the PC.** File reads, writes, folder creation and deletion stay inside your home directory and block credential stores, browser profiles, SSH keys and Sollstice's own data folder. `delete_path` removes only one file or one empty folder and never touches the home folder, Sollstice's data or blocked locations. `search_files` covers installed applications, Start Menu shortcuts and all accessible local fixed and removable drives (network drives only on request), uses the Windows Search index first and falls back to a bounded exhaustive walk, returns names and details only, skips junctions and symlinks and reports folders it could not open; `list_directory` returns names and details only. `open_application` resolves installed applications and Start Menu shortcuts instead of guessing, and untrusted executables found on disk always ask for approval, even when `confirm_launch` is off. Terminal and code tools run with your user rights in your home folder with a 25-second limit and are off by default.
- **Secrets stay out of logs and exports.** The Gemini API key and the cloud AI provider key are stored in Windows Credential Manager as generic credentials (target `Sollstice:<name>`, for example `Sollstice:gemini_api_key` and `Sollstice:cloud_api_key`) and are never written to `settings.json`; the interface shows only the last four characters. MCP server tokens are stored the same way (target `Sollstice:mcp_<server id>`), sent only to the configured server URL, and never shown in the WebView (which sees only a masked hint). The optional OpenAI-compatible speech key is kept in `settings.json`, removed from data exports and never logged. Access tokens, cookies and `.env` files are not read by anything Sollstice logs. Plugins and MCP servers never receive Sollstice API keys, chat history, memories or settings; plugin settings are plain text in `settings.json` and are not for secrets.
- **Mobile Access stays on your private network.** Device pairing codes live in memory for 120 seconds; each iPhone receives a random device token once, and Sollstice Desktop stores only its SHA-256 hash and device metadata in `mobile.json`. The paired iPhone is designed to keep its token in the iOS Keychain. Public bind addresses are refused, and Mobile Access logs omit tokens, pairing codes and typed text. Revoking a device rejects it immediately and cancels runs it started.
- **You can see and remove everything.** The Computer page lists recent desktop actions, including denied ones. Settings → Diagnostics shows checks, suggested fixes, errors, the tool catalogue and the Activity log. Settings → Data & About exports a copy and deletes all chats, memories, action logs, app usage and errors.
- **Upgrading from the earlier name Sitem.** On first start, data in `%APPDATA%\dev.sitem.app\` (database with WAL files, settings, downloaded speech models, plugins, logs) moves automatically to `%APPDATA%\dev.sollstice.app\`, `sitem.db` becomes `sollstice.db`, an old wake word is updated to `hey sollstice`, and keys stored under `Sitem:...` in Windows Credential Manager move to `Sollstice:...`. Existing data is never overwritten or merged: if `dev.sollstice.app` already holds files, both folders are left alone. Any failed step is logged and retried on the next start.

Read [SECURITY.md](SECURITY.md) for the threat model and how to report vulnerabilities.

---

## Architecture

Sollstice keeps a clean split between the desktop app, the optional iPhone client, the secure communication layer and the local inference provider. Rust owns the agent loop, tools, approvals, screen capture, voice helpers, SQLite history and the Mobile Access server. The React interface talks to Rust only through typed Tauri commands and events. The iPhone client talks only to Mobile Access over a private Tailscale tailnet, another private network or loopback.

```mermaid
flowchart LR
    subgraph Phone["iPhone — in development, not in this repository"]
        IOS["Sollstice Mobile<br/>SwiftUI"]
    end

    subgraph PC["Sollstice Desktop — Windows PC"]
        UI["React + TypeScript UI<br/>Home, Island, Computer, Memory, Voice, Plugins, Settings"]
        IPC["Tauri IPC commands"]
        AGENT["Agent loop<br/>plans, tools, approvals"]
        OLLAMA["Ollama client"]
        SYS["Desktop and screen control<br/>Win32, UI Automation"]
        DATA["SQLite and settings<br/>conversations, memories, logs"]
        MOBILE["Mobile Access server<br/>axum HTTP and WebSockets"]
    end

    LOCAL["Ollama<br/>127.0.0.1:11434"]
    TAIL["Tailscale or private LAN<br/>loopback for tests"]
    CLOUD["Optional cloud providers<br/>off by default"]

    UI <--> IPC
    IPC <--> AGENT
    IPC <--> DATA
    AGENT <--> OLLAMA
    AGENT <--> SYS
    AGENT <--> DATA
    OLLAMA <--> LOCAL
    MOBILE <--> AGENT
    MOBILE <--> SYS
    MOBILE <--> DATA
    IOS <-->|"pair, chat, events, screen, input"| TAIL
    TAIL <-->|"private network"| MOBILE
    AGENT -.->|"only when selected"| CLOUD
```

| Path | What lives there |
| --- | --- |
| `src-tauri/src/` | Rust backend: Tauri commands, agent loop, Ollama and cloud clients, tools, approvals, screen capture, voice, SQLite, diagnostics and Mobile Access (`src-tauri/src/mobile/`). |
| `src/` | React 19 + TypeScript interface, Zustand store, Dynamic Island overlay and Settings pages. |
| `src-tauri/scripts/` | PowerShell helpers for UI Automation, desktop actions, voice and speech. |
| `examples/` | Example plugin (`plugin-notes`) and MCP server (`mcp-word-tools`). |
| `brand/`, `src-tauri/icons/` | Original Sollstice logo, palette and app icons. |
| `docs/` | Architecture, configuration, plugins, brand, credits, Mobile Access and verification docs. |
| `mobile/` | Local working copy of the iPhone app in development. Ignored by git and not published in this repository yet. |
| `.github/workflows/ci.yml` | CI workflow: frontend typecheck and build, Rust formatting, clippy and tests. |

Design choices, data flow and security boundaries are described in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md). Every user-facing option is explained in [docs/CONFIGURATION.md](docs/CONFIGURATION.md), with an example at [docs/settings.example.json](docs/settings.example.json). The visual identity (Obsidian, Surface, Paper, Ember; Space Grotesk, Inter, JetBrains Mono) and all logo assets are documented in [docs/BRAND.md](docs/BRAND.md).

---

## Project status

Sollstice v0.1 is a working Windows desktop application, not a mockup. It was verified on Windows 11 with Rust 1.100, Node.js 26, Ollama 0.40.25 and `qwen3-vl:2b-instruct-q4_K_M`.

- **Checks:** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --lib` (**190 passed, 0 failed, 1 ignored**), `npm run typecheck` and `npm run build` pass. The CI workflow in `.github/workflows/ci.yml` defines the same frontend and Rust checks.
- **Desktop Mobile Access:** 119/119 API/WebSocket checks with real Ollama, remote input and screen capture; 14/14 desktop UI checks; release-binary smoke test 22/22 API checks and 10/10 UI checks. The release bundles are unsigned: NSIS setup about 5.1 MB (5,110,594 bytes), MSI about 6.7 MB (6,733,824 bytes).
- **iPhone app:** in development. The SwiftUI source, Xcode project, build script and iOS workflow are kept in the local working copy and are **not published in this repository yet**; they were not compiled here and no `.ipa` exists. See [docs/MOBILE.md](docs/MOBILE.md).
- **Full record:** every verification pass, command, result and unverified item is in [docs/VERIFICATION.md](docs/VERIFICATION.md). The full detailed limitation list is in the appendix at the end of that page.

**Known limitations (summary)**

- **Windows only in v0.1.** Screen capture (`xcap`) is cross-platform in principle, but pointer and keyboard control, active-window detection, shortcuts and local speech use Windows APIs and PowerShell.
- **Voice limits.** Local Whisper needs a one-time download of about 1.3 GB with the NVIDIA build (about 0.6 GB without a GPU) and is English-only in this version. The wake word is transcript-based and driven by the Windows recogniser only. Gemini TTS needs your own API key and sends text to Google; live Gemini and cloud providers were tested against local mocks, not live keys.
- **Dynamic Island.** It is a normal always-on-top window that does not take focus or reserve screen space. A borderless fullscreen window counts as fullscreen; a framed maximised window does not. Exclusive-mode games that bypass Windows desktop composition may cover it. Multi-monitor placement and high-DPI paths are covered by unit tests, not live multi-monitor tests.
- **Screen capture limits.** Multi-monitor selection is unit-tested only (one display was tested live). Capture exclusion needs Windows 10 version 2004 or later. Protected content is not guaranteed to be blanked; close password managers and banking pages before capturing your screen.
- **Agent and permissions.** One agent loop runs tools one at a time; plans are not resumed after a restart. Auto-Allow Permissions is narrow and off by default. Interface-element reading is opt-in, elevated windows cannot be reached, and `ui_control` is not a full accessibility-tree navigator. Continuous observation is not a background recorder.
- **Plugins, cloud and release builds.** Plugins and MCP servers run as separate processes with your Windows user rights; they are not sandboxed. MCP supports a static token only, with no OAuth, resources or prompts. Cloud AI is optional and limited. Installers are unsigned and there is no auto-updater. Tauri 2, Tailwind CSS v4, React 19 and `xcap` are fast-moving; pin versions from `package-lock.json` and `Cargo.lock`.

---

## Documentation

| Document | What it covers |
| --- | --- |
| [Architecture](docs/ARCHITECTURE.md) | Components, state, chat and agent loop, approvals, storage, voice, island, shortcuts, Mobile Access design, build and release. |
| [Configuration](docs/CONFIGURATION.md) | Every setting with its default and behaviour; example file at [docs/settings.example.json](docs/settings.example.json). |
| [Verification record](docs/VERIFICATION.md) | What was run and observed in each pass, commands, results, unverified items and the full limitation list. |
| [Mobile Access](docs/MOBILE.md) | Desktop API and protocol, pairing, security model and the iPhone app (in development, not published yet). |
| [Plugins & MCP](docs/PLUGINS.md) | Plugin manifest, JSON-RPC protocol, permissions, MCP client, installation and limits. |
| [Security](SECURITY.md) | Threat model, scope and vulnerability reporting. |
| [Contributing](CONTRIBUTING.md) | Setup, conventions, how to add a tool, plugin or command, and the pull request checklist. |
| [Brand](docs/BRAND.md) | Palette, typography and logo assets. |
| [Research](docs/RESEARCH.md) | Background research notes. |
| [Dependencies](docs/DEPENDENCIES.md) | Rust and npm dependency licences, plus the Apple frameworks used by the unpublished iPhone app. |
| [Credits](docs/CREDITS.md) | Third-party libraries, fonts and licences. |
| [Changelog](CHANGELOG.md) | Release history. |

---

## Contributing

Contributions are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) for development setup, coding guidelines, how to add a tool, plugin or command, and the checks your pull request must pass:

```powershell
npm run typecheck
npm run build
cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --lib
```

Good first areas: additional Ollama model presets, Linux and macOS backends for desktop control, UI Automation tree tools, and installer signing.

If you find a security issue, follow [SECURITY.md](SECURITY.md) instead of opening a public issue with exploit details.

---

## Licence and credits

Sollstice is released under the [Apache License 2.0](LICENSE). You can use, modify and redistribute it, including commercially, with attribution and the licence notice.

Sollstice builds on the work of others. [docs/CREDITS.md](docs/CREDITS.md) and [NOTICE](NOTICE) list the interface libraries (shadcn/ui, Magic UI, Aceternity UI, React Bits, Lucide), fonts, and Rust and npm dependencies with their licences. Aceternity's free components and React Bits' Commons Clause are **not** OSI-approved licences; their usage here is minimal and attributed. No Three.js, Metis code or third-party brand assets are included.

<p align="center"><sub><strong>Independent project.</strong> Sollstice is an original implementation inspired by the idea behind <a href="https://heymetis.org/">Metis</a>. It shares no code, branding or accounts with Metis and is not affiliated with or endorsed by that project.</sub></p>
