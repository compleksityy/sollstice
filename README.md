<p align="center">
  <img src="brand/exports/sollstice-logo-primary-2400.png" alt="Sollstice" width="360" />
</p>

<p align="center"><strong>A local-first AI desktop assistant with a memory.</strong><br/>
It sees your screen when you ask, handles desktop tasks with your approval, and talks with you — on your own PC.</p>

<p align="center">
  <a href="#quick-start">Quick start</a> ·
  <a href="docs/ARCHITECTURE.md">Architecture</a> ·
  <a href="docs/MOBILE.md">Mobile</a> ·
  <a href="docs/CONFIGURATION.md">Configuration</a> ·
  <a href="docs/PLUGINS.md">Plugins &amp; MCP</a> ·
  <a href="docs/RESEARCH.md">Research</a> ·
  <a href="#contributing">Contributing</a>
</p>

![Sollstice home screen](docs/media/home.png)

Sollstice is an original, open-source desktop assistant inspired by the idea behind [Metis](https://heymetis.org/): an assistant that lives beside your work, understands your screen and can act on your computer. Sollstice is an independent implementation. It shares no code, branding or accounts with Metis and is not affiliated with or endorsed by that project.

The core is written in **Rust** (Tauri 2) with a React + TypeScript interface, SQLite storage, and local AI through **Ollama**. There is no Sollstice cloud, no account and no telemetry.

---

## What Sollstice does

| Area | Capability |
| --- | --- |
| **Dynamic Island** | The primary interface: a transparent, always-on-top, non-focusable floating pill at the top centre of the screen that expands into a compact panel with live states (listening, transcribing, thinking, speaking, executing, error), streamed transcript, reply, stop/interrupt, conversation context and expandable history. Position, display, size, opacity, animations, always-on-top, auto-collapse and startup view are configurable. |
| **Global shortcuts** | One Windows low-level keyboard hook with no polling: hold `Ctrl+Alt` to talk (release to send), tap `Ctrl+Win` for continuous conversation, `Ctrl+Alt+Space` island, `Ctrl+Alt+X` interrupt, `Ctrl+Alt+Shift+M` microphone, `Ctrl+Alt+Shift+S` stop task, `Ctrl+Alt+H` history. Settings → Shortcuts can record, clear, restore and test shortcuts, and shows validation and app conflicts. |
| **Home** | Streaming chat with local Ollama models (or an optional OpenAI-compatible cloud provider), multiple conversations, Markdown, image attachments, "Use screen" and "Tools" switches, per-step tool cards, stop/approval controls, a live task-plan card and a `Ctrl K` command palette. A badge always shows whether the current model is local or uses the internet. |
| **Agent & plans** | The model can break a request into steps with `update_plan`, pick tools, run several steps in one turn, check results, recover from a failed tool and report what it actually did. The plan is validated in Rust, shown in Home and the Dynamic Island, and leftover steps raise a notice instead of a silent stop. |
| **Desktop agent** | Sollstice can operate the PC with the real mouse and keyboard: it moves the cursor, clicks, double-clicks, right-clicks, scrolls, drags, types text and presses shortcuts, opens, focuses, minimises, moves, resizes and closes windows, and finds and acts on controls through Windows UI Automation (with a real mouse click as a fallback). The same tools are available in typed chat and in voice/continuous mode without a separate mode. After each covered desktop action (not `move_mouse` or `screenshot`) the loop checks which window is in front and what changed and reports it to the model; the `screenshot` tool takes a fresh privacy-protected picture, reads visible controls and text, attaches the picture (or a local vision description when the picture would overflow a small context window) and is how the agent verifies its own actions. |
| **Desktop context** | On-request, read-only awareness of the active application, active window title, visible windows and (opt-in) visible interface controls through Windows UI Automation. It is collected only when you send a message or press **Preview context** in Settings → Intelligence, never in the background. Everything is configurable, and cloud providers receive none of it unless you allow it. |
| **Computer** | On-request capture of the primary display with a live preview, active-window and pointer context, questions answered by a local vision model, and direct pointer/keyboard/app controls. The agent uses the same actions and pauses for approval, unless you turn on Auto-Allow for routine, non-destructive requests. |
| **Memory** | Long-term memories stored in SQLite with automatic extraction of durable facts after a normal reply (local model only, at most three; small talk, secrets and duplicates are skipped), relevance scoring, near-duplicate merging, full-text search (FTS5 with a `LIKE` fallback), categories including `instruction`, pinning, editing and deletion. App-usage counts (process names only) and pinned or relevant memories are added to local requests. |
| **Voice** | **Local Whisper speech recognition** by default (whisper.cpp Large v3 Turbo or Small, downloaded in Voice settings, fully offline, accurate full sentences with punctuation, live partial text in the Dynamic Island, configurable VAD) or the lightweight Windows recogniser, hold / continuous / tap / button modes, reply speech through **Google Gemini TTS** (`gemini-3.8-flash-tts` default or `gemini-3.8-flash-lite-tts`, 30 voices, style hint, natural delivery baseline, speed, volume, streaming PCM playback, instant interruption) or offline Windows voices, separate dictation and text-to-speech switches, voice-only mode, auto-speak, optional wake-word listening, and an optional OpenAI-compatible provider. Speech recognition always writes the assistant's name as **Sollstice**: the common word "Solstice" is corrected in every transcript, in hold-to-talk and continuous modes. |
| **Tools & permissions** | 28 built-in tools across desktop, context, screen, windows, clipboard, files, browser, terminal, code, system, memory and agent plans. Destructive or consequential tools (permanent deletion, clipboard, window changes, commands, code) always ask for approval with the exact path, command or snippet; terminal and code tools are off by default. `search_files` covers installed applications and all accessible local drives, and `open_application` resolves installed applications and Start Menu shortcuts instead of guessing. **Auto-Allow Permissions** in Settings → Privacy (off by default) lets routine, non-destructive requests (home-folder file reads, folder creation, registered app launches and http(s) links) run without a dialog. Writes, deletion, clipboard, window changes, terminal, code, programs found on disk and plugin or MCP tools still ask whenever they need permission; clicks, scrolling, dragging, UI-control actions, typing and key presses are never auto-approved and still follow their Ask-before switches. |
| **Plugins & MCP** | A Plugins page (`Ctrl 6`) with a Rust-first extension system. **Plugins** are separate processes (JSON-RPC 2.0 over stdin/stdout) that register AI tools, custom commands and typed settings; they start only after you enable them and approve every requested permission (`context.read`, `network`, `files`, `system`, `clipboard`). **MCP servers** (local stdio or remote Streamable HTTP) are connected through a built-in MCP client with tool discovery, per-tool switches, connection status, error reporting and tokens in Windows Credential Manager. Extension tools share the built-in approval gate, action log and Diagnostics. Working examples: `examples/plugin-notes` and `examples/mcp-word-tools`. See [docs/PLUGINS.md](docs/PLUGINS.md). |
| **Mobile Access (iPhone companion, in development)** | The desktop side ships in this repository: **Settings → Mobile Access** and the Rust server in `src-tauri/src/mobile/` provide QR pairing with one-time codes, hashed per-device tokens, revocation, Disconnect all, recent activity, shared chat and agent approvals, remote mouse/keyboard/window/app control and live JPEG screen streaming. Connections use **Tailscale** (preferred) or a private local address; public bind addresses are refused. The native SwiftUI iPhone app (Chat, Desktop, Activity, Settings) is in development and **not published in this repository yet** — no installable `.ipa` exists. See [docs/MOBILE.md](docs/MOBILE.md). |
| **Settings** | Active models card (speech recognition, speech output and AI conversation, each marked local or cloud), AI provider (local Ollama or optional cloud), Ollama address and connection test, model list with download progress and delete, chat, vision and utility-model selection, temperature/context/step limits, streaming and tool-calling switches, custom instructions, Intelligence (desktop context with live preview, long-term memory, tools and permissions), theme, privacy gates, shortcut editor, island settings, a Diagnostics page with an Activity log viewer, launch at Windows sign-in, data export, full data deletion and Quit Sollstice. |

### The assistant loop

1. You send a message. If **Use screen** is on, Sollstice captures the primary display at that moment. If desktop context is on, Sollstice also reads the active app, window title and (if allowed) open windows or interface controls at that moment. In continuous mode with **Observe Screen in Continuous Mode** on (Settings → Privacy → Screen Observation), the newest automatic screen observation is added as a data block instead, so you do not have to describe screen changes yourself.
2. The most relevant long-term memories are selected (pinned first, then word overlap, category and recency) and added as a data block, not as instructions.
3. If the chat model supports vision, the screenshot goes straight to it. If not, Sollstice asks a vision model to describe it first. Cloud models never receive screenshots.
4. The local model (or the chosen cloud provider) streams the reply. Tool calls are executed one at a time and shown as cards in the transcript.
5. For complex requests the model calls `update_plan` first and updates each step as it works. Steps appear in Home and the Dynamic Island; failed tools return their error so the model can retry or change approach.
6. Actions that need consent pause in a blocking dialog that shows the **exact tool name, summary and arguments**. Deny, `Esc`, closing the dialog, stopping the run or waiting 180 seconds cancels the action. A model cannot bypass this gate by prompting.
7. Tool results go back to the model until it answers without tools or reaches the step limit (8 by default).
8. After a normal reply, local Ollama may extract up to three durable facts in the background; saved ones appear on the Memory page and as a small notice.

Available built-in tools (28): `get_screen_context`, `get_desktop_context`, `list_open_apps`, `move_mouse`, `click`, `scroll`, `drag`, `ui_control`, `type_text`, `press_key`, `screenshot`, `open_application`, `open_url`, `manage_window`, `clipboard_read`, `clipboard_set`, `list_directory`, `search_files`, `read_file`, `write_file`, `create_folder`, `delete_path`, `run_command`, `run_code`, `system_info`, `remember`, `search_memory`, `update_plan`. `ui_control` prefers Windows UI Automation targets (accessible name, role or automation id; invoke, click, double-click, right-click, set text, focus, select, toggle, expand, collapse) and falls back to a real click at the control centre; `manage_window` focuses, minimises, restores, maximises, closes, moves and resizes windows and reports when an app does not close. Approved plugins and enabled MCP servers add their own tools as `plugin__<id>__<tool>` and `mcp__<id>__<tool>`; they are called through the same approval gate and listed in Settings → Diagnostics.

![Approval gate](docs/media/approval-gate.png)

---

## Quick start

**Requirements**

- Windows 10 or 11 (x64). Sollstice v0.1 targets Windows; desktop input and speech use Windows APIs.
- [Ollama](https://ollama.com/download) running on the same PC.
- [Node.js](https://nodejs.org/) 22 or newer and npm.
- [Rust](https://rustup.rs/) stable with the MSVC toolchain and Visual Studio C++ Build Tools.
- WebView2 Runtime (already installed on current Windows 10/11; the installer adds it if missing).

**Run from source**

```powershell
git clone <your-fork-url> sollstice
cd sollstice
npm ci
ollama serve            # if it is not already running
ollama pull qwen3-vl:2b # small vision + tools model (about 2 GB); or pull another model
npm run tauri:dev
```

The first launch opens a four-step setup walkthrough: welcome, local AI connection and model choice, privacy choices, and voice preferences. Sollstice checks Ollama on `http://127.0.0.1:11434` and lists the models already on your machine.

**Build a desktop release**

```powershell
npm run tauri:build
```

The build writes the app executable to `src-tauri/target/release/sollstice.exe` and two Windows x64 installers:

- `src-tauri/target/release/bundle/nsis/Sollstice_0.1.0_x64-setup.exe` — per-user NSIS setup (installs to `%LOCALAPPDATA%\Sollstice`; supports silent install and uninstall with `/S`).
- `src-tauri/target/release/bundle/msi/Sollstice_0.1.0_x64_en-US.msi` — MSI package.

Code signing is not configured, so the executable and both installers are unsigned and Windows SmartScreen may warn about them. No auto-updater is configured: Sollstice does not check for or download updates, so a newer version needs a manual install of a newer bundle.

**Useful scripts**

| Command | Purpose |
| --- | --- |
| `npm run dev` | Browser-only interface preview. It shows a "desktop runtime required" panel because the Rust backend is absent. |
| `npm run typecheck` | TypeScript check. |
| `npm run build` | Typecheck and production frontend build. |
| `npm run tauri:dev` | Run the full desktop app with hot reload. |
| `npm run tauri:build` | Build release bundles. |
| `npm run brand:export` | Re-export PNGs and desktop icons from the SVG masters in `brand/`. |
| `cargo test --manifest-path src-tauri/Cargo.toml --lib` | Rust unit tests. |

---

## Mobile Access and the iPhone companion (in development)

The Mobile Access desktop side is part of this repository. The native SwiftUI iPhone app is in development and **not published in this repository yet**: the local `mobile/` folder (Swift source, Xcode project, icon, build script) and `.github/workflows/ios-ipa.yml` are excluded by `.gitignore` until they are ready.

- **Desktop (available now):** open **Settings → Mobile Access**, enable mobile connections (Tailscale preferred, or localhost/custom private IP for testing), click **Generate pairing QR code**, and manage paired devices, revocation, Disconnect all and recent activity there. The Rust server is `src-tauri/src/mobile/` (axum HTTP + WebSockets, hashed device tokens, 120-second single-use pairing codes, 30-day inactivity expiry).
- **iPhone app (in development, not in this repository):** the local SwiftUI app has **Chat**, **Desktop**, **Activity** and **Settings**. Pairing tokens stay in the iOS Keychain. Manual desktop control cancels running AI tasks, and the agent keeps its normal approval gate and Privacy switches. Screen frames are decoded in memory only and are never saved.
- **Network:** install Tailscale on the PC and the iPhone, sign in to the same tailnet, choose **Tailscale** in Mobile Access and allow Sollstice on Private networks in Windows Firewall. No port forwarding and no public exposure.
- **Status:** the desktop Mobile Access backend and its desktop UI were built and tested live on Windows 11 (119/119 API/WebSocket checks, 14/14 UI checks, and release-binary smoke checks). The iPhone app has **not been compiled and no `.ipa` exists** because the development machine is Windows with no Xcode, Swift toolchain or Apple signing credentials. Nothing in this public repository can build the iPhone app yet. See [docs/MOBILE.md](docs/MOBILE.md) for the API reference, desktop behaviour, test results and the manual configuration checklist.

---

## How Sollstice handles your data

- **Local by default.** Chats, memories, settings, app-usage counts, the error log, action logs and the diagnostic log live in `%APPDATA%\dev.sollstice.app\` (`sollstice.db`, `settings.json` and `logs/sollstice.log`). Network traffic from Sollstice itself goes to the Ollama address you configure, model and speech-engine downloads, a remote Streamable HTTP MCP server you add, and — only if you select them — a cloud voice provider (text to Gemini or OpenAI-compatible TTS; recorded audio to OpenAI-compatible STT) or the cloud AI provider (chat text, history and tool results). Local Windows voices and recognition stay on the PC. Plugins and local MCP servers are separate processes with your user rights: a plugin's `network` permission is a declaration, not a firewall, so install extensions only from sources you trust. **Upgrading from the earlier name Sitem:** on first start, data in `%APPDATA%\dev.sitem.app\` (database with its WAL files, settings, downloaded speech models, plugins, logs) is moved automatically to `%APPDATA%\dev.sollstice.app\`, `sitem.db` becomes `sollstice.db`, an old wake word is updated to `hey sollstice`, and keys stored under `Sitem:...` in Windows Credential Manager move to `Sollstice:...`. Existing data is never overwritten or merged: if `dev.sollstice.app` already holds files, both folders are left alone; any failed step is logged and retried on the next start.
- **Cloud AI is opt-in and never silent.** The default provider is local Ollama. With the cloud provider selected, screenshots and images are refused and automatic memory extraction is skipped. Saved memories, desktop context and app-usage names are sent only when the matching sharing switches are turned on; both are off by default. When a switch is off, the matching tools (`get_desktop_context`, `list_open_apps`, `remember`, `search_memory`) are withheld from the cloud model and refused by the backend if requested; `get_screen_context` stays local-only. Automatic screen observation stays off with the cloud provider unless desktop context sharing is on, and even then only text (window title, controls and the local vision summary) is sent; the picture itself is never sent to a cloud provider, and the `screenshot` tool is withheld. Plugins with approved `context.read` are withheld from a cloud run while `cloud_share_context` is off, and desktop context is never attached to their calls. Tool results of extension tools the model calls go to the selected provider, so with the cloud provider they reach that endpoint. The UI and the Dynamic Island show a local or internet badge, and Settings explains what each provider sends.
- **Screens are captured only when you act, or when you turn on Screen Observation in continuous mode.** There is no hidden background capture. **Settings → Privacy → Screen Observation** has three controls: **Observe Screen in Continuous Mode** (off by default; only runs while continuous conversation is on and stops the moment it ends), **Screen Observation Frequency** (2, 3, 5, 10, 15 or 30 seconds) and **Pause Screen Observation** (available in Settings, the island and the Home composer). While active, the island shows an **Observing** chip and the Home composer shows a pause button. Each check captures the monitor with the active window, compares a small fingerprint and active window with the previous check, and only when the screen actually changed asks the local Ollama vision model for a short description and reads visible controls and text through read-only Windows UI Automation. The newest summary is kept in memory only (never written to disk), is cleared when continuous mode ends or observation is paused, and is sent with the next message. Windows security and sign-in screens (consent, logon, lock, credential prompts, UAC) are skipped, password fields are marked and their values are never read, and the island is left out of observation captures. Screenshot pixels are discarded after the reply unless you enable **Save screenshots in chat history**. Outside continuous mode only the primary monitor is captured for **Capture** / **Analyse**; observation and the agent's `screenshot` tool use the monitor that holds the active window (multi-monitor aware, negative origins for displays left of or above the primary). When Sollstice is the focused window it is left out of the screenshot so the window behind it is visible (on Windows 10 version 2004 and later it stays on screen while this happens; older systems hide it for the moment of capture).
- **Context is read-only and on demand.** Active app, window title, open windows and (if enabled) visible controls are read only when you send a message or press **Preview context**. Interface elements come from a read-only Windows UI Automation script with a timeout and cache. Reading controls is off by default, and Sollstice's own window is skipped.
- **Approval is enforced in Rust.** Agent clicks, scrolling, dragging, UI-control actions, typing, key presses, app launches, link opens, file reads/writes, folder creation, clipboard access, window changes (including close, move and resize) and permanent deletion all pass through the backend approval gate. Deletion, clipboard, window, terminal and code tools always ask, even if other confirmations are off. Terminal commands and code execution are also disabled until you turn them on in Settings → Intelligence. `Auto-Allow Permissions` (off by default) only removes the dialog for `read_file`, `create_folder`, `open_url` and registered-app `open_application` calls. Writes, deletion, clipboard, window changes, terminal, code, programs found on disk and plugin or MCP tools still ask whenever they need permission, and clicks, scrolling, dragging, UI-control actions, typing and key presses keep their Ask-before switches and are never auto-approved. The choice is saved in `settings.json`, and approvals outside the routine list stay one-time decisions. Denials and timeouts cancel the action.
- **Files stay in your home folder; search covers the PC.** Reading, writing, creating and deleting files stay inside the home directory and always block credential stores, browser profiles, SSH keys and Sollstice's own data folder. `delete_path` removes only one file or one empty folder and can never touch the home folder, Sollstice's data or blocked locations. `search_files` and `list_directory` return names and details only: `search_files` looks across installed applications, Start Menu shortcuts and all accessible local fixed and removable drives (network drives only on request), uses the Windows Search index first and falls back to a bounded exhaustive walk, skips junctions and symlinks, and reports folders it could not open. `open_application` launches registered applications and shortcuts whose target is a verified program; an executable found on disk outside the program folders is treated as untrusted and always asks for approval, even when `confirm_launch` is off. Terminal and code tools run with your user rights in your home folder with a 25-second limit and are off by default.
- **Mobile Access stays on your private network.** Device pairing codes live in memory for 120 seconds; each iPhone receives a random device token once, and Sollstice Desktop stores only its SHA-256 hash and device metadata in `%APPDATA%\dev.sollstice.app\mobile.json`. The phone keeps its token in the iOS Keychain. Mobile Access refuses public bind addresses, never exposes Ollama or the desktop API to the internet, and its logs omit tokens, pairing codes and typed text. Revoking a device rejects it immediately and cancels runs it started.
- **Secrets stay out of logs and exports.** The Gemini API key and the cloud AI provider key are stored by the Rust backend in Windows Credential Manager as generic credentials with one target per secret (target `Sollstice:<name>`, for example `Sollstice:gemini_api_key` and `Sollstice:cloud_api_key`) and never written to `settings.json`; the interface only shows the last four characters. The optional OpenAI-compatible speech key is kept in `settings.json`, removed from data exports and never logged. MCP server tokens are stored the same way as the AI keys (Windows Credential Manager, target `Sollstice:mcp_<server id>`), never in `settings.json`, exports or the WebView (which sees only a masked hint), and are sent only to the configured server URL in its configured header. Plugins and MCP servers never receive Sollstice's API keys, chat history, memories or settings; plugin settings are plain text in `settings.json` and are documented as not for secrets. Automatic memory extraction rejects text that looks like a password, API key, token or card number. Access tokens, cookies and `.env` files are not read by anything Sollstice logs.
- **You can see and remove everything.** The Computer page lists recent desktop actions, including denied ones. Settings → Diagnostics shows checks, suggested fixes, recent errors, the tool catalog and the Activity log (startup, button presses, command failures, voice events and exceptions, stored only on this PC). Settings → Data & About shows storage sizes, exports a copy and deletes all chats, memories, action logs, app usage and errors.

Read [SECURITY.md](SECURITY.md) for reporting vulnerabilities and the full threat model.

---

## Project status and known limitations

Sollstice v0.1 implements the features above as a real desktop application, not a mockup. The following were verified during development on Windows 11 with Rust 1.100, Node 26, Ollama 0.40.25 and `qwen3-vl:2b-instruct-q4_K_M`:

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, 190 Rust unit tests (0 failed, 1 opt-in live whole-PC search test ignored), frontend typecheck and production build all pass.
- The desktop app launches and completes all four onboarding steps, detects Ollama and its models, and persists the selected model.
- Chat streams a reply from the local model; asking Sollstice to open Notepad raised the approval dialog with the exact tool and arguments, and after approval the tool ran and a Notepad window was present.
- Memory add and search worked in the app; the test memory was deleted afterwards (home shows "0 memories saved").
- Screen capture and its activity log worked when triggered from the Computer page. A local voice test entered the speaking state.
- Every main page was viewed in the running app (Home, onboarding, approval dialog, Computer, Memory, Voice, Settings → General).

In the follow-up pass for the Dynamic Island, global shortcuts and Gemini TTS:

- The Dynamic Island pill rendered on screen at the top centre (70×46 px at 925,8 on a 1920×1080 display), stayed above a fullscreen game, expanded on click into the full panel with live state, conversation context and controls, auto-collapsed after idle, and its "Open the full Sollstice window" button showed the main window.
- The Voice page rendered the dictation and text-to-speech switches, VAD sliders, local voice controls and the Gemini key card. Saving a Gemini key in the UI wrote it to Windows Credential Manager (`LegacyGeneric:target=Sitem`, user `gemini_api_key`, under the earlier name; the target is now `Sollstice:gemini_api_key`), kept it out of `settings.json`, and the UI then showed only a masked hint.
- The streaming speech helper was run with a SAPI-synthesised WAV and emitted `ready`, partial transcripts, `final` and `idle`. The island's Talk button started the real microphone recogniser and showed MIC LIVE / LISTENING; with no speech it ended in the "No speech was recognised" state.
- Rust unit tests cover the shortcut engine (hold arming and release, third-key cancel, `Ctrl+Win` tap, chords, stale keys, injected keys, validation and conflict warnings), Gemini request shape, SSE decoding, PCM→WAV wrapping, error mapping, overlay geometry for each position/size/DPI, settings sanitising and credential key cleaning. A mock-server test performs a real HTTP round trip of the Gemini unary path. The live Google endpoint was reached with an invalid key and returned HTTP 400 "API key not valid".

In the fourth pass for plugins, extensions and MCP:

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --lib` (120 passed, 0 failed), `npm run typecheck` and `npm run build` all pass.
- Rust tests cover manifest validation, permission and approval clamping (sensitive tool names cannot declare `none`), settings schema parsing, validation and merging, install/uninstall copy guards, SSE parsing, the stdio JSON-RPC client, the Streamable HTTP MCP client (session id, auth header, SSE answer) against a local mock server, and live Node integration tests that start the bundled Example Notes plugin and Example Words MCP server through `PluginManager`: connect, discovery, tool calls, commands, live settings updates, tool toggles, approval levels, trust read-only, permission revocation, disabled/unapproved states and error reporting for a missing MCP command.
- The Plugins page, the extension approval dialogs, the new Diagnostics `Plugins` check and the updated Sidebar / command palette were typechecked, built and are covered by the Rust tests only on the backend side; they were **not opened in the running app** during this pass. The MCP client was tested against the bundled stdio server and a local mock HTTP server, not against a remote vendor server. These points are listed in [docs/VERIFICATION.md](docs/VERIFICATION.md).

In the sixth pass for audit, filesystem discovery and speech reliability:

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --lib` (142 passed, 0 failed, 1 opt-in live-drive test ignored by default and run separately), `npm run typecheck` and `npm run build` all pass.
- The running app was checked through the DevTools protocol: the agent's own `search_files` tool found a file under `AppData\Local` from a natural request and an exhaustive fallback ('look deeper') walked every fixed drive; `open_application` launched Everything and Calculator, asked which app was meant for 'Visual Studio' (three real matches), refused `cmd`, reported a test executable that exited at once, and opened a copied executable only from its full path. Repeated Windows TTS test phrases finished with 'Playback finished.' and no error, and interrupting showed 'Playback stopped.' Every page, all eight Settings tabs and the Dynamic Island were opened without console errors. After an independent review, shells, terminals and registry tools are refused under every name (including Start Menu titles such as 'Command Prompt' and 'Registry Editor') and the trusted-folder check canonicalises paths first; the rebuilt app confirmed the refusals.
- Not verified at runtime in this pass: live Gemini TTS and cloud speech (no key), real microphone capture (capture code changed only in the resampling filter, which was checked numerically: flat to 5 kHz, −6 dB at 7.2 kHz, below −50 dB from 9 kHz), a second physical drive's removable media, mapped network drives, and live launches of a downloaded file found under `AppData\Local`. See [docs/VERIFICATION.md](docs/VERIFICATION.md).

In the fifth pass for stability and voice quality:

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --lib` (134 passed, 0 failed), `npm run typecheck` and `npm run build` all pass.
- The local Whisper engine was installed from the Voice page in the running app (CPU build, NVIDIA CUDA build, Silero VAD helper and Large v3 Turbo model, about 1.3 GB, with live progress) and transcribed British test sentences through the app's own microphone pipeline with the complete sentence and punctuation. Rust tests cover the transcript cleaner, the logger (ring buffer, sanitising, rotation) and the updated settings and Gemini TTS request shape.
- The Activity log in Settings → Diagnostics showed startup, button clicks, settings changes and speech engine events; Copy worked. The Active models card appeared on the Voice page and in Settings → AI engine and updated when the speech provider changed. Stop interrupted streaming replies immediately.

In the third pass for autonomy, context and intelligence:

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --lib` (103 passed, 0 failed), `npm run typecheck` and `npm run build` all pass.
- Rust unit tests cover memory extraction parsing, secret filtering and duplicate detection, relevance scoring, memory upsert and merge, plan validation and progress, context prompt formatting, the tool catalog and permission levels, provider privacy gating (cloud sharing switches and memory/context off states withhold and refuse the matching tools), `update_plan`, `system_info`, `create_folder`, `search_files`, `delete_path` and memory tools executed through the tool dispatcher, diagnostics checks, settings defaults and sanitising, the error-log cap, app-usage counts, the command runner's large-output handling, and the cloud provider's SSE streaming, tool-call and `/models` 404 paths against a local mock HTTP server.
- The new Settings → Intelligence tab, Settings → Diagnostics page, AI provider card, Home task-plan card and Dynamic Island checklist compiled and built, but were **not opened in the running app** during this pass. The new PowerShell UIA context script was not run against a live foreground app, and the cloud provider was not tested against a live vendor endpoint. These points are listed in [docs/VERIFICATION.md](docs/VERIFICATION.md).

In the rebrand pass for Sollstice (2026-12-24):

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --lib` (148 passed, 0 failed, 1 ignored), `npm run typecheck` and `npm run build` all pass. A repository search finds the old names only in migration code, the speech correction rule, their tests and the docs that describe them.
- The running app migrated the existing Sitem data folder, database, settings and wake word on first start (existing conversations, messages and memories intact before and after). Home, Settings → Data & About and Voice showed the new branding with no old name, the speech test phrase finished with `Playback finished.`, and the README screenshots were recaptured from the new build.
- Speech correction was checked end to end with a synthetic microphone saying "Hey Solstice, what time is it?": hold-to-talk sent "Hey Sollstice" and continuous listening sent "Hey Sollstice! What time is it?" in two listen → reply cycles, with the assistant answering each time. Not verified in this pass: live Gemini or cloud speech, a real stored Gemini key migration, the Windows recogniser, the wake listener and release bundles. See [docs/VERIFICATION.md](docs/VERIFICATION.md).

In the desktop-agent and screen-observation pass (Twelfth pass, 2026-12-24):

- The individual desktop tools were live-tested on Windows 11 against Notepad and the running app (real pointer move, clicks, scroll, drag, typing, shortcuts, window focus, resize and close, UI Automation `set_text` and a real File-menu click), together with the `screenshot` tool and Screen Observation on/off, pause, unchanged-screen skip and updates.
- Not exercised live: a full task completed by the model (the 2B test model looped), multiple monitors, real Windows security or UAC screens, elevated windows, high-DPI or mixed scaling, the `manage_window` move action, and the cloud provider with observation. The post-audit changes (session-owned observation state, foreground and pointer checks in `ClickOn`, the repeated-input guard and 768 px attachment scaling) are covered by unit tests only.

In the final pass for release bundles and verification (2026-12-24):

- `npm run tauri:build` produced the Windows x64 release bundles used for the checks in this pass: `src-tauri/target/release/bundle/nsis/Sollstice_0.1.0_x64-setup.exe` (4,683,868 bytes), `src-tauri/target/release/bundle/msi/Sollstice_0.1.0_x64_en-US.msi` (6,148,096 bytes) and `src-tauri/target/release/sollstice.exe` (14,601,728 bytes). All three report `NotSigned` and no updater is configured. The eleventh-pass rebuild below produced larger bundles; those rebuilt installers were not installed again.
- The NSIS setup was installed silently and the installed app was launched and exercised: chat with the real local Ollama model, Dynamic Island expand and collapse, a Settings change saved and verified again after a restart, memory add/search/delete, the Voice page, the Plugins and MCP pages (the example Notes plugin was added and removed; the example Words MCP server connected with three tools and was removed) and Diagnostics (18 checks: 15 ok, 2 off, 1 warning from older local tool history). The app log had no WARN or ERROR line and the WebView no runtime error. The installer was uninstalled silently afterwards and the original app data restored.
- The MSI was checked by administrative extraction (the payload `PFiles/Sollstice/sollstice.exe` is present), not installed. The whole-repo secrets and personal-data sweep found no real credentials, secrets or personal paths; see [docs/VERIFICATION.md](docs/VERIFICATION.md) for the scope and results.

In the eleventh pass for Mobile Access (2026-12-24):

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --lib` (190 passed, 0 failed, 1 ignored), `npm run typecheck`, `npm run build` and `npm run tauri:build` pass. The rebuilt unsigned installers are NSIS `Sollstice_0.1.0_x64-setup.exe` (5,110,594 bytes) and MSI `Sollstice_0.1.0_x64_en-US.msi` (6,733,824 bytes).
- The desktop Mobile Access backend and **Settings → Mobile Access** page were tested live on Windows 11: 119/119 API/WebSocket checks with real Ollama, remote input and screen capture, 14/14 desktop UI checks, and a release-binary smoke test (22/22 API checks and 10/10 UI checks).
- The native SwiftUI iPhone app, Xcode project, build script and iOS CI workflow are in development in the local working copy and are **not published in this repository yet**; they were not compiled here and no `.ipa` exists. See [docs/MOBILE.md](docs/MOBILE.md) and [docs/VERIFICATION.md](docs/VERIFICATION.md).

What was **not exercised at runtime** — real key presses through the global hook (hold-to-talk, `Ctrl+Win` tap, chords in another app), human speech through the live microphone, audible Gemini TTS playback and interruption in the app, live cloud speech or AI providers (tested against local mocks only), the wake word, autostart and tray-menu actions, island placement on a second monitor, light theme, data export/clear, model pull/delete, image attachments, and installing the MSI package — is listed in [docs/VERIFICATION.md](docs/VERIFICATION.md).

**Known limitations**

- **Windows only in v0.1.** Screen capture (`xcap`) is cross-platform in principle, but pointer/keyboard control, active-window detection and local speech are implemented with Windows APIs and PowerShell.
- **Wake word is transcript-based.** Sollstice listens in short local recognition passes and checks for the phrase after each pass. It is not a low-power always-on keyword model, pauses while Sollstice is replying or speaking, and is currently driven by the Windows recogniser only.
- **Local speech recognition runs Whisper on this PC.** The default engine (whisper.cpp with Whisper Large v3 Turbo) needs a one-time download of about 1.3 GB with the NVIDIA build (about 0.6 GB without a GPU) and is accurate on full sentences, British and other English accents and moderate noise; a GPU makes it much faster (about half a second per sentence on an RTX 3060, several seconds on CPU). Recognition is English-only (`-l en`) in this version, and the Whisper VAD adaptive threshold can miss extremely quiet speech in a very loud room. The lightweight Windows System.Speech recogniser remains selectable; its accuracy on accents and punctuation is limited, and a synthetic-voice WAV was recognised only approximately (confidence 0.35). Local speech output uses the installed SAPI voices.
- **Gemini TTS needs your own API key and sends text to Google.** The key is stored in Windows Credential Manager and only leaves the PC in requests to `generativelanguage.googleapis.com`. Gemini playback was tested at the request/stream level and against a local mock, not with a live key during development. Cloud speech is never used unless you select it. Gemini TTS is the speech-output system only; it is never used for speech recognition.
- **Global shortcuts are Windows-only.** They use one `WH_KEYBOARD_LL` hook. Synthetic key injection is ignored unless `SOLLSTICE_ALLOW_INJECTED_KEYS=1` is set for testing. Hold-to-talk and the other defaults still let apps see the same keys; avoid chords your apps use (the editor lists known conflicts).
- **The Dynamic Island is a normal always-on-top window.** It does not take focus and does not reserve screen space. While a fullscreen window is in front, the collapsed opener fades out and hides; an expanded panel stays visible over fullscreen and fades out when collapsed or auto-collapsed. Opening the island on purpose (tray, Settings → Island → Show island now, the island shortcut or voice) brings the opener back even over fullscreen, where it peeks for the auto-collapse delay (8 s by default) unless the panel is opened. A borderless fullscreen window counts; a framed maximised window does not. The fullscreen watcher polls every 300 ms. Exclusive-mode games that bypass desktop composition (DWM) can still cover the island; that was not tested. Configurable per-monitor placement uses work-area geometry; the expanded panel's height follows its measured content.
- **Capture scope depends on how the screen is captured.** Manual **Capture**, **Analyse** and chat **Use screen** use the primary monitor. Automatic screen observation and the agent's `screenshot` tool capture the monitor that holds the active window (largest overlap, with negative origins for displays left of or above the primary) and leave the island out while another app is in front. Multi-monitor selection is covered by unit tests only, not live hardware.
- **Capture exclusion depends on Windows 10 version 2004 or later.** With `hide_window_on_capture` on, Sollstice's main window and island are excluded with `WDA_EXCLUDEFROMCAPTURE` for the grab so they stay on screen; on older Windows the main window is hidden briefly during capture. Other Sollstice popups (for example an open context menu) are not excluded. This was verified live on Windows 11 at 100% scaling only.
- **One agent, sequential tools.** Tools run one at a time inside one loop; there are no parallel sub-agents or scheduled background workflows. Task plans belong to one run and are not resumed after the app restarts.
- **Plugins are not sandboxed.** Plugins and local MCP servers are separate processes, which isolates crashes and keeps extension code out of Sollstice's memory, but they run with your Windows user rights. Permissions are declarations enforced by the host plus explicit approval gates: they decide when a plugin may run and what Sollstice shares with it, not what the process can do on Windows. Install plugins from sources you trust. MCP supports local stdio and remote Streamable HTTP with a static token; legacy HTTP+SSE, OAuth, resources and prompts are not supported. Protocol 1 has no central registry, signing or marketplace.
- **Cloud AI is optional and limited.** An OpenAI-compatible provider can stream chat and tool calls when you select it, but screenshots and images are local-only, automatic memory extraction and app-usage context are skipped, and it was verified against a local mock server only, not a live vendor endpoint. A remote Ollama address works but sends prompts, screenshots and tool results to that server.
- **Auto-Allow Permissions is narrow and off by default.** When on, it skips the dialog only for home-folder `read_file`, `create_folder`, `open_url` and registered-app `open_application` calls. Writes, deletion, clipboard, window changes, terminal, code, executables found on disk and all plugin/MCP tools still ask whenever they need permission; clicks, scrolling, dragging, UI-control actions, typing and key presses keep their `confirm_clicks` / `confirm_typing` switches and are never auto-approved. Live checks covered `read_file`, `create_folder` and registered Notepad, and dialogs still appeared for delete and overwrite; `open_url` auto-approval and extension tools were covered by unit tests only.
- **Continuous screen observation is not a background recorder.** It runs only while continuous conversation is on, **Observe Screen in Continuous Mode** is on, screen access is allowed, the provider may receive context and observation is not paused. It stops and clears its in-memory state when continuous mode ends, is paused or the window reloads. Each check captures the display with the active window, compares a small fingerprint and active-window key, skips Windows security and sign-in screens, and only on a change reads controls and asks local Ollama for a short description. With the cloud provider it stays off unless desktop context sharing is on, and only text is shared. Live checks covered the settings card, on/off, pause/resume, unchanged-screen skips, updates on app changes and cleanup; multi-monitor and cloud observation were not exercised live.
- **Interface elements are opt-in; `ui_control` acts on real controls.** With interface elements enabled, a read-only PowerShell UI Automation script lists up to 25 controls of the foreground window (8-second timeout, 3-second cache). The agent's `screenshot` tool and automatic observation read controls and text on demand (up to 70 and 50 controls). `ui_control` acts on one control by accessible name, role or automation id: it uses UI Automation patterns first and a verified real click at the control centre as fallback, refuses off-screen controls and never fills password fields. It is not a full accessibility-tree navigator, elevated windows cannot be reached, and `click`, `scroll` and `drag` still use the pointer and screen coordinates. OCR is not used.
- **Screens are on demand outside continuous observation.** The agent works from the newest `screenshot` or attached capture and must take a new one; with observation on it gets an updated summary only when the picture or active window changes.
- **Protected content is not guaranteed to be blanked.** Close password managers, banking pages and other sensitive windows before capturing your screen.
- **Experimental dependencies.** Tauri 2, Tailwind CSS v4, React 19 and `xcap` evolve quickly; pin versions from `package-lock.json` and `Cargo.lock`.
- **Unsigned builds, no auto-updater.** `npm run tauri:build` produces an NSIS setup and an MSI for Windows x64, but they are not code-signed; Windows SmartScreen may warn about the installer and executable. No auto-updater is configured: Sollstice does not check for or download updates, so a new version needs a manual install of a newer bundle. Only Windows x64 bundles are built by default.
- **21st.dev registry requires authentication.** Its registry and CLI returned `403 Authentication required` during research. Sollstice uses no 21st.dev component; the chat composer is original Sollstice code built on shadcn/ui primitives. See [docs/CREDITS.md](docs/CREDITS.md).

For the full list of runtime-verified behaviour versus what was not exercised, see [docs/VERIFICATION.md](docs/VERIFICATION.md).

---

## Architecture at a glance

```
src-tauri/                 Rust core (Tauri 2)
  src/lib.rs               App setup, tray, overlay init, command registration
  src/commands.rs          Tauri IPC commands (the whole backend API, 81 commands)
  src/mobile/              Mobile Access server, pairing, remote input, screen frames ("mod.rs", "server.rs", "remote.rs")
  src/agent.rs             System prompt, history, streaming/tool/approval loop, plans, auto-memory
  src/ollama.rs            Ollama HTTP client: models, streaming chat, pull/delete
  src/cloud.rs             Optional OpenAI-compatible provider: streaming chat and tool calls
  src/tools.rs             28 tool definitions, catalog, approval policy, execution
  src/plugins.rs           Plugin manifests, install, permissions, approval helpers, PluginManager
  src/mcp.rs               MCP client: stdio and Streamable HTTP transports, tool discovery, calls
  src/rpc.rs               Line-delimited JSON-RPC stdio client, SSE parser
  src/plan.rs              Task plan validation, progress and rendering
  src/memory.rs            Memory scoring, selection, duplicate detection, auto extraction
  src/context.rs           Desktop context collector (UIA script, cache, prompt block)
  src/observation.rs       Automatic screen observation and the agent's screenshot inspection
  src/ui.rs                UI Automation helper runner for inspect_ui.ps1 and ui_action.ps1
  src/diagnostics.rs       On-demand self-diagnostics checks and suggestions
  src/system.rs            Screen capture (primary or active monitor), Win32 input, windows, clipboard, file guard, commands, code
  src/finder.rs            Whole-PC file search, application index (shortcuts, registrations), launch planning
  scripts/context.ps1      Read-only UI Automation reader for foreground window controls
  scripts/inspect_ui.ps1   Read-only UI Automation reader for screenshot and observation
  scripts/ui_action.ps1    UI Automation control actions with verified real-click fallback
  src/voice.rs             Local SAPI speech, OpenAI-compatible speech, Gemini TTS
  src/stt.rs               Persistent streaming speech recogniser helper manager
  scripts/voice.ps1        PowerShell/C# SAPI helper (TTS, one-shot STT, stream mode)
  src/stt_engine.rs        Local Whisper engine: installer, warm whisper-server, transcribe, transcript cleaner
  src/logging.rs           Structured diagnostic log (ring buffer, rotating file, panic writer)
  src/shortcuts.rs         WH_KEYBOARD_LL hook, hold/tap detection, validation, tests
  src/overlay.rs           Island geometry, monitors, tray, autostart, startup
  src/secrets.rs           Gemini, cloud AI and MCP server tokens in Windows Credential Manager
  src/db.rs                SQLite schema, conversations, memories (FTS5), actions, error log, app usage
  src/settings.rs          settings.json defaults, sanitisation, atomic writes
src/                     React 19 + TypeScript interface
  store.ts                 Zustand store: events, chat, memory, computer, voice, island
  lib/speech.ts            Whisper audio capture: PCM 16 kHz, energy VAD with pre-roll, WAV, live previews
  lib/log.ts               Frontend diagnostics: click, error and failed-command logging
  components/ActiveModels.tsx  Active speech, voice and chat models with local/cloud badges
  components/ErrorBoundary.tsx Crash boundary with a Reload panel for the main window and island
  island/                  Dynamic Island overlay (collapsed pill, panel, history, CSS)
  pages/                   Home, Computer, Memory, Voice, Plugins, Settings (with DiagnosticsTab)
  components/              Layout, onboarding, approval dialog, ShortcutEditor,
                           IslandSettings, tool cards, voice panels, UI kit
examples/                  plugin-notes/ (Example Notes plugin) and mcp-word-tools/ (example MCP server)
brand/, src-tauri/icons/   Original Sollstice logo, palette and desktop icons
docs/                      Research, architecture, configuration, plugins, credits, verification
```

Design choices, data flow and security boundaries are described in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md). Every user-facing option is explained in [docs/CONFIGURATION.md](docs/CONFIGURATION.md), with an example at [docs/settings.example.json](docs/settings.example.json). The plugin and MCP developer reference (manifest, protocol, permissions, installation, version compatibility, limits) is [docs/PLUGINS.md](docs/PLUGINS.md).

The visual identity (Obsidian, Surface, Paper, Ember; Space Grotesk, Inter, JetBrains Mono) and all logo assets are documented in [docs/BRAND.md](docs/BRAND.md).

---

## Contributing

Contributions are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) for setup, coding guidelines, how to add a tool, and the checks your pull request must pass. Good first areas: additional Ollama model presets, Linux/macOS backends for desktop control, UI Automation tree tools, and installer signing.

If you find a security issue, please follow [SECURITY.md](SECURITY.md) instead of opening a public issue with exploit details.

---

## Licence and credits

Sollstice is released under the [Apache License 2.0](LICENSE). You can use, modify and redistribute it, including commercially, with attribution and the licence notice.

Sollstice builds on the work of others. [docs/CREDITS.md](docs/CREDITS.md) and [NOTICE](NOTICE) list the interface libraries (shadcn/ui, Magic UI, Aceternity UI, React Bits, Lucide), fonts, and Rust/npm dependencies with their licences. Aceternity's free components and React Bits' Commons Clause are **not** OSI-approved licences; their usage here is minimal and attributed. No Three.js, Metis code, or third-party brand assets are included.

**Trademark:** "Metis" is the name of a separate product. Sollstice is not associated with it.
