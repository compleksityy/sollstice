# Changelog

All notable changes to Sollstice are documented in this file. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Changed

- **Verification close-out (2026-12-24).** Docs now cite the merged-main **iOS IPA** run [51667852979](https://github.com/compleksityy/sollstice/actions/runs/51667852979) and its verified unsigned artifact. `docs/VERIFICATION.md` adds a sixteenth pass covering the voice overhaul, fresh context, Delete all chats, automatic app/window choice, Dynamic Island fixes and iPhone publication, and corrects the appendix test count to 197 passed, 0 failed, 1 ignored. `.gitignore` covers generic `target/` and database journal files. A tracked-file secrets and personal-data sweep found no credentials, keys, signing artefacts or personal identifiers. No runtime code changed; a signed IPA and physical iPhone tests remain unverified.
- **Documentation privacy cleanup.** Local audio-device names, endpoint GUIDs, monitor model and USB identifiers in `docs/VERIFICATION.md` are replaced with generic labels. Rust test fixtures now use `Test-PC`, `Test iPhone`, dummy endpoint GUIDs and generic speaker names instead of local machine data.
- **Fresh context for every new message.** Each new user message now starts with only that message and the system prompt; earlier turns of the conversation are not sent to the model again, so the AI does not carry over previous chat memory. Earlier messages stay visible and saved in the conversation, and durable saved memories are still injected.
- **Automatic app and window choice.** `open_application` and `manage_window` no longer stop with an "ambiguous" or "several windows match" question: `finder::launch_plan` takes the top-ranked registered app or disk executable, and `system::pick_window_match` picks the closest window by app/executable match, title, foreground state and Z-order. Tool descriptions and the system prompt tell the model to choose the closest match itself, and the window-matching rules have unit tests.
- **Voice and conversation overhaul (December 2026).** Speech recognition is now only **Local Whisper** (offline default) or an **OpenAI-compatible endpoint** (base URL, model and API key). Windows speech recognition was removed from the UI, settings, Rust backend, `voice.ps1`, onboarding, diagnostics and docs; a saved Windows provider value is migrated to `local` when settings load, and the old plaintext `voice.openai_api_key` is moved into Windows Credential Manager and removed from `settings.json`. The OpenAI-compatible speech API key now lives only in Windows Credential Manager (`Sollstice:openai_api_key`); the UI shows a masked hint (last four characters at most) and never reads the key back. Missing Local Whisper or endpoint setup now shows a clear setup prompt, and the microphone button and wake-word Start stay disabled until the selected provider is ready.
- **Speech output routing, device picker and visible errors.** Settings → Voice now lists speakers and headphones with the current/default output, saves the choice in `voice.output_device_id` (empty = Windows default), refreshes on `devicechange` and falls back to the Windows default when a saved device disappears. Every TTS provider (Windows voices, Gemini, OpenAI-compatible), Test voice, auto-speak and continuous replies route through the chosen output via `AudioContext.setSinkId` / `HTMLAudioElement.setSinkId`. Output volume now sits in the shared speakers card for all providers. Silent Gemini/Windows playback failures are fixed: the streaming `AudioContext` is no longer suspended before playback, chunks that fail to decode surface as errors, a sink or context failure is reported instead of ending silently, and the last TTS error is recorded for Diagnostics. `voice.ps1` now reports the voice actually used and whether it fell back. New `list_audio_outputs`, `get_openai_key_status`, `set_openai_api_key`, `clear_openai_api_key`, `record_tts_error` and `record_tts_success` commands.
- **Wake-word listening without Windows speech recognition.** Wake passes now use the chosen microphone: Local Whisper records with `WhisperCapture` (short VAD window) and sends the WAV to `transcribe_whisper`; the OpenAI-compatible endpoint records a 4-second clip and sends it to `transcribe_audio`. `stopWake` cancels the active capture, recorder and stream.
- **General conversation first.** The system prompt now tells Sollstice to answer ordinary conversation directly (stories, questions, explanations, brainstorming, writing, maths, coding) without tools; tools are only for actions or live local state, computer actions stay approval-gated, and the model must not suggest destructive actions casually. The `remember` tool description and memory prompt now say to save a memory only when the user asks to remember something or states a durable preference or instruction, not for code answers or general facts.
- **Removed:** the old streaming speech module, its streaming transcript event, the helper script's streaming and one-shot recognition modes, the local transcription, start and finish commands, the recognition-confidence setting and the Windows speech-recognition provider option. Diagnostics now checks Local Whisper install readiness, OpenAI-compatible endpoint setup, speakers/output, output volume, last TTS error and API key presence in Credential Manager.

### Added

- **iPhone app source and iOS IPA workflow published.** The native SwiftUI iPhone app (`mobile/ios`, 17 Swift files), its Xcode 16 project and XcodeGen spec, app icon, `mobile/scripts/build_ipa.sh`, `mobile/README.md` and `.github/workflows/ios-ipa.yml` are now tracked. `.gitignore` still excludes `mobile/build/`, `*.ipa`, `DerivedData/`, `xcuserdata/`, `*.xcuserstate`, `*.xcarchive`, `*.mobileprovision`, `*.p8`, `*.p12`, `*.cer`, `AuthKey_*.p8` and `mobile.json`. The **iOS IPA** workflow runs an unsigned proof build on pushes that change `mobile/**` or the workflow, and supports manual dispatch (signed when all four Apple secrets exist). CI run [51667852979](https://github.com/compleksityy/sollstice/actions/runs/51667852979) on merged `main` (commit `3ef5fec`, `macos-15`, Xcode 16.4) compiled and archived the app and uploaded the `Sollstice-Mobile-IPA` artifact (artifact ID `17800888621`, zip `1,008,826` bytes): unsigned `Sollstice-1.0.0-unsigned.ipa` (1,009,944 bytes, SHA-256 `ebaf134498c5760aa5cb056dde398ecb36631d2d23602e7d4d005bb9f6c33665`) plus its `.sha256`. It has no code signature or provisioning profile and cannot be installed on an iPhone; no signed IPA exists because Apple signing credentials are not configured. The first CI run (51665987126) found two Swift compile errors (`Models.swift:294`, `Sockets.swift:89`) and one warning (`AppState.swift:684`), fixed in commit `7ea8c9d`.
- **Delete all chats.** A new **Delete all chats** button in the sidebar (with a confirmation dialog that shows the conversation count and notes that saved memories, desktop activity and settings are not affected) removes every conversation and message on this PC. It waits for an in-flight send to register, cancels every run, resets chat state without changing the current page, stays disabled when there are no conversations, and is backed by `db::delete_all_conversations` (transaction over messages and conversations) and the `delete_all_conversations` Tauri command. A chat epoch under the `AppState::chat_epoch` lock stops a send that started before the delete from recreating a conversation, and stale run events and conversation-list refreshes from the old epoch are ignored; continuous conversation or speech stops on delete.
- **Microphone picker, current-mic display and live input test in Voice settings.** Settings → Voice → Speech recognition → Microphone input now lists every active Windows microphone (stable Core Audio endpoint ID, friendly name, Windows default), shows the current microphone or the Windows default by name, and saves a chosen device in `voice.input_device_id` (empty = Windows default). The choice applies to Local Whisper capture, the OpenAI-compatible endpoint, continuous listening and wake-word passes. If the saved microphone disappears or cannot be opened, Sollstice falls back to the Windows default without clearing the saved ID, shows a warning in Voice settings and Diagnostics, and returns to the saved device when it reconnects. A browser `devicechange` listener refreshes the microphone list when Windows adds or removes an input, and a capture whose saved device has no known friendly name refreshes the list once before falling back. The browser capture path (`openMicrophone` in `src/lib/speech.ts`) matches the Windows friendly name to the WebView's audio-input label after a permission-priming stream, stripping Chromium's virtual `Default - ` / `Communications - ` prefixes and USB `(vvvv:pppp)` VID:PID suffixes and preferring the real endpoint over virtual copies; permission-denied, no-microphone, busy/unavailable and over-constrained errors get clear messages. **Test microphone** shows a live input-level bar (dBFS) for the browser capture path used by Local Whisper and cloud STT. New `list_audio_inputs` command; `voice.ps1` gained Core Audio enumeration (`-Mode mics` and `-Mode outputs`) and a `-Mode miccheck` diagnostic probe. The Windows speech-recognition helper paths added in that pass were later removed in the December 2026 voice overhaul above. The Gemini key-missing unit test was made hermetic: it checks the missing-key path directly instead of calling the live API when a key is stored on the test machine.
- **Repository publication prep.** `.gitignore` excludes Apple build/signing artifacts (`*.ipa`, `DerivedData/`, `xcuserdata/`, `*.xcuserstate`, `*.mobileprovision`, `*.p8`, `AuthKey_*.p8`, `mobile.json`) and `mobile/build/`. An earlier revision also excluded the iPhone app; the app source and workflow are now published under `mobile/` and `.github/workflows/` (see the Added entry above). Desktop Mobile Access (`src-tauri/src/mobile/`, `src/components/MobileAccessPanel.tsx`, Settings page) and `docs/settings.example.json` stay tracked.
- **Mobile Access desktop backend and Settings page (iPhone app source is now published under `mobile/`).** A new Rust module (`src-tauri/src/mobile/`) runs an authenticated axum HTTP + WebSocket server for paired iPhones: one-time 8-digit pairing codes (120 s, single use, 10 attempts) with QR SVG, per-device random tokens stored only as SHA-256 hashes in `mobile.json`, 30-day inactivity expiry, immediate revocation, Disconnect all, activity logging, Tailscale detection with private-address-only binding (`tailscale`, `localhost`, `custom`; public IPs refused). Endpoints cover status, models and model switching, shared conversations/messages (create, rename, delete), chat/regenerate/edit/cancel, approvals, activity, monitors, remote state, manual input (move, click, scroll, drag, type, key), window actions and registered-app launch. Events and chat runs reuse the existing agent, plan, approval gate and SQLite history; `send_chat_inner` was extracted from `send_chat`. Live screen streaming over `GET /api/screen` sends JPEG frames with monitor/origin metadata, respects `allow_screen_capture`, pauses on Windows security screens and never stores frames. Real manual input cancels active AI runs (`mobile:manual_control`), and runs are owned per device so other phones cannot approve (403) or cancel (404). Desktop UI: **Settings → Mobile Access** with enable/network/port controls, live status and Tailscale guidance, QR pairing with countdown, paired-device revoke, Disconnect all, screen-stream indicator, recent activity and security notes. New dependencies: `axum` 0.8, `qrcode` 0.14 and `sha2` 0.10; `image` gains the `jpeg` feature. Also adds `docs/MOBILE.md`. The native SwiftUI iPhone app (Chat, Desktop remote control with gestures/keyboard/windows/apps/multi-monitor/full-screen, Activity, Settings, voice via Speech/AVSpeech, local notifications, Keychain storage, QR scanner, Markdown with syntax highlighting), its Xcode 16 project plus XcodeGen spec, app icon, `mobile/scripts/build_ipa.sh` and `.github/workflows/ios-ipa.yml` are now published in `mobile/` with the `.github/workflows/ios-ipa.yml` workflow (see the Added entry above). The desktop backend and UI were verified live; the iOS project was later compiled and archived unsigned in GitHub Actions, and no signed `.ipa` exists.
- **Desktop agent: full mouse, keyboard, window and UI Automation control plus
  continuous screen observation.** Sollstice can now operate the PC directly
  from ordinary typed chats and from voice/continuous mode, with no separate
  mode to turn on. New tools: `scroll` (vertical or horizontal wheel notches at
  a point), `drag` (interpolated real-pointer drag with a verified end
  position), `ui_control` (finds a visible control by accessible name, role or
  automation id through Windows UI Automation and runs `invoke`, `click`,
  `double_click`, `right_click`, `set_text`, `focus`, `select`, `toggle`,
  `expand` or `collapse`; UI Automation patterns are preferred and a real click
  at the control centre is the fallback; password fields are flagged and never
  filled or read) and `screenshot` (fresh privacy-protected capture of the
  active monitor, read-only UI Automation controls and text, a local vision
  description for text-only chat models, and the picture itself for vision chat
  models, scaled to fit the model context: 768 px on the long side for 8192
  tokens or less, otherwise 1280 px; never saved and never sent to the cloud).
  `ui_control` real clicks verify that the target window is in front and owns
  the window under the click point, and refuse off-screen controls.
  `manage_window` gains `close` (normal close request, then verified: reports
  when the app is still open), `move` and `resize` (rectangle read back); all
  window actions still always ask. `move_mouse`, `click`, `scroll` and `drag`
  read the pointer back to confirm it reached its target, `type_text` and
  `press_key` report input Windows refused, and typing pauses between keys so
  Windows 11 Notepad and similar controls do not drop characters. Repeating the
  same desktop input after only look-only steps (a screenshot → click →
  screenshot → click loop) is skipped. After every desktop action the agent loop appends the new
  foreground window, title and pointer (and visible controls when enabled) to
  the tool result, and the model can call `screenshot` to see the result. Only
  the newest screenshot picture stays attached; when a picture would overflow
  the model's context window the agent asks the local vision model for a
  description, emits a notice and retries the step with text. New **Settings →
  Privacy → Screen Observation** card: **Observe Screen in Continuous Mode**
  (`observe_screen_continuous`, off by default), **Screen Observation
  Frequency** (`observe_interval_secs`: 2, 3, 5, 10, 15 or 30 seconds, default
  5), **Pause Screen Observation** (in Settings, the island and the Home
  composer), a status pill, **Check now** and the newest observation. While
  continuous mode runs with observation on, a frontend timer calls the new
  `observe_screen` command; the backend skips Windows security and sign-in
  screens, captures the monitor that holds the active window (multi-monitor
  aware), compares a 32×18 luma fingerprint and the active window and only on
  a change reads controls and asks the local vision model for a short
  description. The summary and fingerprint stay in memory only, are cleared
  when continuous mode ends or observation is paused, and are sent with the
  next message as a data block. Each watching period is a new session: the
  backend refuses automatic checks while the Observe switch is off, never
  reuses a summary from an earlier session, and clears the in-memory frame when
  watching stops or pauses (`forget_observation`). Observation stays off with
  the cloud provider unless desktop context sharing is on, and only text is
  shared even then. The island and its animations are left out of observation
  and `screenshot` captures. The island shows **Observing**, **Watch paused** and a mouse,
  keyboard, UI-control or window chip with a **Pause watch** / **Resume watch**
  button; Home and Voice show the same state. Approval: `scroll`, `drag` and
  `ui_control` actions other than `set_text` follow `confirm_clicks`;
  `ui_control` `set_text` follows `confirm_typing`; `screenshot` needs no
  dialog (local Ollama and screen access only); Auto-Allow Permissions never
  covers any of these new tools. Covered by unit tests for observation change
  detection, security-screen skipping, multi-monitor choice, attachment
  scaling, UI Automation parsing and password refusal, tool policies, approval
  specs, context-overflow detection, and live-tested on Windows 11 (real
  pointer move, clicks, scroll, drag, typing, shortcuts, window focus, resize and
  close, UI Automation `set_text`, observation on/off/pause).
- **Auto-Allow Permissions (Settings → Privacy).** A new Privacy switch,
  off by default, lets the Rust approval gate approve routine, non-destructive
  requests without a dialog. The policy lives in one place, `tools::gate`,
  which the agent loop calls for built-in tools, plugins, MCP servers and any
  future integration. When `privacy.auto_allow_permissions` is on, only
  `read_file`, `create_folder`, `open_url` and `open_application` for
  registered applications (Start Menu apps and Windows app registrations) run
  without asking; each auto-approval writes `[approval] Auto-allowed <tool>`
  to the log. Everything else behaves as before: writes and overwrites
  (`write_file`, even with `append`), deletion, clipboard, window changes,
  terminal commands, code execution, executables found on disk, plugin and
  MCP tools and unknown tools still require explicit approval whenever they
  need permission; clicks, scrolling, dragging, UI-control actions, typing and
  key presses are never auto-approved and keep their existing Ask-before
  switches; file, app, screen and cloud-sharing
  restrictions are untouched. Approvals outside the routine list stay one-time
  decisions. The setting is stored in `settings.json` and remembered across
  sessions; turning it off restores the previous behaviour. The Privacy card
  shows the status (`On`/`Off`), what Auto-Allow covers and what it never
  approves, and Diagnostics marks covered tools as `auto`. Covered by unit
  tests for the gate (routine, protected, refused and extension tools) and for
  settings loading and persistence.
- **The Dynamic Island opener steps aside in fullscreen.** A watcher thread in
  `overlay.rs` checks the foreground window every 300 ms (visible DWM frame
  bounds against its monitor; framed maximised windows are excluded even when
  a Windows build reports screen-sized bounds for them) and emits
  `island:fullscreen` when a fullscreen
  app comes to the front or leaves; `overlay_foreground_fullscreen` returns
  the current state. The collapsed island fades and lifts away (0.2 s), the
  native overlay window is hidden only after that closing animation, and the
  opener fades back in the same way when fullscreen ends. Opening the island
  on purpose still works over a fullscreen app (tray menu, Settings → Island
  → Show island now, the island shortcut, or voice activity): the opener peeks
  for the auto-collapse delay (8 s by default), and an open panel stays until
  it is collapsed or auto-collapses,
  then fades out itself before the window hides. At start-up the opener stays
  hidden while fullscreen is active. See `docs/ARCHITECTURE.md`.
- **Whole-computer search and verified application launching (`finder.rs`).**
  `search_files` now understands optional `path`, `kind` (`all`, `files`,
  `folders`, `apps`), `deep`, `refresh` and `all_drives` arguments. It searches
  installed-application registrations, Start Menu and Desktop shortcuts (a
  built-in `.lnk` parser resolves targets and arguments) and all accessible
  local fixed and removable drives, with mapped network drives on request.
  Home, Desktop, Downloads, Documents, AppData, Program Files, ProgramData and
  the Start Menus are visited first in breadth-first order; junction points and
  symbolic links are skipped, the Windows Search index is tried first, and an
  exhaustive walk (600,000 entries, depth 14, 20 s) is the fallback. Directory
  listings are cached for 45 s (validated by folder modification time), the
  application index for 120 s and results for 20 s; `refresh` and `deep` bypass
  the caches. One clear match is presented with its full path, several matches
  are listed with full paths and a request to ask the user, and no match says
  where the search ran, how many folders could not be accessed and what to try
  next. `open_application` uses the same index: registered apps and verified
  shortcuts launch directly, same-name registrations are merged, real
  duplicates return a list and ask the user, and an executable found on disk
  outside the program folders is untrusted and always needs approval even when
  `confirm_launch` is off. Paths are canonicalised before that check, so a
  `..` segment cannot make a file look as if it sits in Program Files.
  Shortcuts or targets that are scripts, installers or `.url` files are never
  launched, and shells, terminals, script hosts, registry tools and installer
  engines are refused under any name, including Start Menu titles such as
  "Command Prompt", "Windows PowerShell" and "Registry Editor". The launch
  result is checked: an immediate non-zero exit is reported as a failed launch.
- **Speech playback states.** The store tracks `speechState` (`idle`,
  `generating`, `playing`, `ended`, `interrupted`, `error`) and
  `speechErrorKind` (`generation`, `decoding`, `initialisation`, `device`,
  `playback`). The Voice page shows 'Playback finished.' or 'Playback stopped.'
  for the two non-error endings, and the Dynamic Island receives the same
  states.

- **Local Whisper speech recognition (new default).** `voice.stt_provider` is
  now `"local"` and runs whisper.cpp v1.9.6 (b5907) as a warm `whisper-server`
  process on `127.0.0.1`, entirely offline (`stt_engine.rs`, `src/lib/speech.ts`).
  Voice settings has a model picker (`stt_model`: `large-v3-turbo` default, or
  `small`), a one-press download with live progress and byte-size verification,
  and shows whether the engine, the NVIDIA CUDA build, the Silero voice
  activity helper and the selected model are installed. The CUDA build is
  installed only when an NVIDIA driver is present; the CPU build is always
  installed and used as the fallback. Audio is captured as 16 kHz mono PCM with
  echo cancellation, noise suppression and automatic gain control, a 500 ms
  pre-roll buffer and 240 ms of trailing silence, and an adaptive energy voice
  activity detector (`vad_silence_ms`, now 1.2 s by default so a natural pause
  between two sentences stays in one utterance, and `vad_max_seconds`). Live
  preview text appears while you speak (about once a second); the final
  transcript always comes from the complete utterance, and the whole sentence
  is sent once. The warm server runs in a Windows Job Object with
  kill-on-close, so it cannot outlive Sollstice even after an abrupt termination. New
  commands: `transcribe_whisper`, `get_stt_engine_status`, `install_stt_engine`
  (`stt:install_progress` events). The Windows System.Speech speech-recognition path from that release was later removed in the December 2026 voice overhaul; Local Whisper is now the only local provider
  available as a lightweight option. Model comparison, measurements and the
  full pipeline are in `docs/RESEARCH.md` section 6.10.
- **Separate model configuration with an Active models card.** Speech
  recognition (`stt_provider`/`stt_model`), speech output (`tts_provider`,
  `gemini_model`, voices) and the AI conversation model are configured
  independently. A new Active models card on the Voice page and at the top of
  Settings → AI engine shows which model is active for each of the three and
  whether it runs locally on this PC or through a cloud service.
- **Structured diagnostics and an Activity log.** `logging.rs` writes a
  rotating structured log (`<data dir>/logs/sollstice.log`) and keeps a 2000-entry
  ring buffer covering startup and shutdown, button presses, failed backend
  commands, API errors, plugin and MCP failures, voice pipeline events, settings
  changes and unexpected exceptions. Settings → Diagnostics has a new
  **Activity log** viewer with level and category filters, Refresh, Copy and
  Open log folder (`get_diagnostic_logs`, `get_log_info`, `open_log_folder`,
  `log_frontend_event`). The front end logs clicks, uncaught errors, unhandled
  rejections and rejected commands through `src/lib/log.ts`; secrets and
  argument values are never logged.
- **Gemini TTS delivery baseline and speech-ready text.** Every Gemini request
  now sends a baseline style (clear natural delivery, accurate pronunciation of
  technical terms, read every word as written, add no extra words) before the
  optional user style and pace hint; the default model is now
  `gemini-3.8-flash-tts` (quality-first) with `gemini-3.8-flash-lite-tts` as the
  low-latency option. Reply text is normalised for speech: URLs are spoken as
  words, symbols and units (`percent`, `degrees Celsius`, `to`, `and`), and
  abbreviations such as `e.g.` and `etc.` are expanded.
- **Plugins, extensions and MCP ecosystem.** A new Plugins page (`Ctrl 6`) and
  Rust extension core (`plugins.rs`, `mcp.rs`, `rpc.rs`). Plugins are folders
  with a `plugin.json` manifest and an entry command in any language, started
  as separate processes speaking line-delimited JSON-RPC 2.0 (Sollstice Plugin
  Protocol 1); they can register AI tools, custom commands and typed settings
  and receive desktop context when `context.read` is approved. Plugins are
  never auto-trusted: installation leaves them disabled with no permissions
  approved, every requested permission (`context.read`, `network`, `files`,
  `system`, `clipboard`) must be approved before the process starts, and
  revoking one stops it and withholds its tools. MCP servers connect over local
  stdio or remote Streamable HTTP with tool discovery (cursor pagination),
  per-tool switches, connection status, error reporting and optional tokens in
  Windows Credential Manager (`Sollstice:mcp_<id>`; each secret now has its own
  credential target, and keys saved by older builds under the shared `Sollstice`
  target are migrated on first read). Tools are namespaced
  (`plugin__<id>__<tool>`, `mcp__<id>__<tool>`) and every extension call goes
  through the same approval dialog, action log, error log and Diagnostics page
  as built-in tools; plugin tools cannot weaken approval for sensitive tool
  names, and MCP tools ask every time unless "Trust read-only tools" is on for
  that server and the tool declares `readOnlyHint`. New settings section
  `plugins`; new Diagnostics `Plugins` check; the Diagnostics tool list now
  includes extension tools. Bundled working examples: `examples/plugin-notes`
  and `examples/mcp-word-tools`; developer and operator reference in
  `docs/PLUGINS.md`.
- **Desktop context awareness (opt-in details, fully configurable).** On-demand, read-only
  context adds the active application, active window title, visible windows and
  (opt-in) visible interface elements to a request. Elements come from a small
  read-only Windows UI Automation script (`scripts/context.ps1`, 8 s timeout,
  cached 3 s) and Sollstice's own window is skipped. Nothing is collected in the
  background; the live context can be previewed in Settings → Intelligence.
- **Autonomous agent with task plans.** The model can call `update_plan` to break
  a request into steps, mark each step running/done/failed/skipped, recover from
  failed tools and report what was completed. The plan is validated in Rust,
  repeated in the prompt until the task ends, shown in the Dynamic Island and
  Home, and unfinished steps produce a notice instead of a silent stop.
- **Long-term memory upgrades.** Automatic extraction after a normal reply (up
  to three durable facts, local utility model, skipped for small talk, secrets,
  questions and duplicates), relevance scoring (word overlap, category, pin,
  recency), near-duplicate merging (Dice similarity ≥ 0.8), an `instruction`
  category, app-usage counts (process names only), memory tool upsert and
  Settings → Intelligence memory controls.
- **Modular tool ecosystem (24 tools at this step; 28 in the final catalogue).** New: `get_desktop_context`,
  `list_open_apps`, `search_files`, `create_folder`, `delete_path`,
  `clipboard_read`, `clipboard_set`, `manage_window`, `system_info`,
  `run_command`, `run_code` and `update_plan`. Every tool has a group, approval
  level and enabled state; a Tools & permissions card and the Diagnostics page
  show them.
- **Always-ask approval class.** `delete_path`, `clipboard_read`,
  `clipboard_set`, `manage_window`, `run_command` and `run_code` always show an
  approval dialog, even when the privacy confirmations are switched off.
  Terminal and code execution are off by default and must also be enabled in
  Settings → Intelligence. Deletion removes one file or one empty folder only.
- **Optional cloud AI provider (OpenAI-compatible).** `ai.provider = "openai"`
  streams chat and tool calls from a configurable base URL and model. The API
  key is stored in Windows Credential Manager (now target
  `Sollstice:cloud_api_key`), never in `settings.json` or exports. Screenshots are never
  sent to the cloud provider; memories and desktop context are sent only when
  `cloud_share_memory` / `cloud_share_context` are enabled. Automatic memory
  extraction runs only with local Ollama. The UI marks requests as local or
  internet.
- **Self-diagnostics.** A new Settings → Diagnostics page (on demand, no
  polling) checks storage, database, Ollama, models, automation utility model,
  cloud provider and key, speech providers and keys, shortcuts, context,
  memory sharing, recent failed tools and errors. Each check states local vs
  internet scope, explains the problem and suggests a fix; the page lists the
  tool catalog, recent errors and what stays on the PC.
- **Error log and recent app usage.** New SQLite tables `error_log` (newest 200
  entries from chat, model, tool, memory and speech failures) and `app_usage`
  (process-name counts only, no window titles), both cleared by Clear all data.
- **Dynamic Island overlay.** A second always-on-top, transparent, non-focusable
  Tauri window (`overlay`) is the primary voice interface: a collapsed pill with
  the Sollstice mark at the top centre that expands into a panel with live states
  (listening, transcribing, thinking, speaking, executing, error), streamed
  transcript, reply text, stop/interrupt, conversation context and expandable
  history. Position, display, size, opacity, animations, always-on-top,
  auto-collapse, collapse delay and startup view are configured in
  Settings → Island.
- **Google Gemini TTS.** The current `gemini-3.8-flash-lite-tts` (default) and
  `gemini-3.8-flash-tts` models over the v1beta API, with a user-supplied key
  stored in Windows Credential Manager (never in `settings.json`), 30 voices, an
  optional style hint, speed and volume controls, streaming 24 kHz PCM playback
  in the WebView, one-shot WAV for test phrases and instant interruption.
- **Global shortcuts without polling.** One Windows low-level keyboard hook
  (`WH_KEYBOARD_LL`) with a watchdog replaces the global-shortcut plugin. Hold
  `Ctrl+Alt` to talk (160 ms arming, release either key to send), tap `Ctrl+Win`
  to start or stop continuous conversation, plus `Ctrl+Alt+Space` (island),
  `Ctrl+Alt+X` (interrupt), `Ctrl+Alt+Shift+M` (microphone),
  `Ctrl+Alt+Shift+S` (stop task) and `Ctrl+Alt+H` (history). Settings →
  Shortcuts records, clears, restores and tests shortcuts, and shows validation,
  registration status and documented conflicts with common apps.
- **Streaming local speech recognition.** The persistent PowerShell/C# helper
  (historical helper streaming mode, removed in December 2026) emitted partial and final transcripts as JSON lines.
  Configurable voice activity detection (pause before finishing, minimum
  confidence, longest utterance); hold, continuous and button modes; the island
  shows partial words while you speak.
- **Tray, background and startup.** Tray menu (Show Sollstice Island, Open Sollstice,
  Quit), closing the main window hides it while the island stays available, and
  optional launch at Windows sign-in through `tauri-plugin-autostart`.
- **Separate dictation and text-to-speech switches**, voice-only conversation
  mode, an option to quit Sollstice from Settings → General, and a verification pass
  recorded in `docs/VERIFICATION.md`.
- **Single-instance guard.** Launching Sollstice while it is already running (for
  example from the sign-in autostart entry) focuses the existing island and
  main window instead of starting a second process, hook and database
  connection.

### Changed

- **Windows release bundles and final verification pass.** `npm run tauri:build`
  produced the v0.1.0 Windows x64 bundles without errors:
  `Sollstice_0.1.0_x64_en-US.msi` (6,148,096 bytes) and
  `Sollstice_0.1.0_x64-setup.exe` (4,683,868 bytes) in
  `src-tauri/target/release/bundle/`, plus
  `src-tauri/target/release/sollstice.exe` (14,601,728 bytes). All three are
  unsigned (`NotSigned`) and no auto-updater is configured. The NSIS setup was
  installed silently, the installed app passed live checks for chat, the
  Dynamic Island, settings persistence across restart, memory, the Voice page,
  the example plugin and MCP server, and Diagnostics, and it was uninstalled
  afterwards; the MSI payload was checked by administrative extraction only.
  README and `docs/VERIFICATION.md` (Fourteenth pass) record the evidence,
  hashes, remaining limits, the secrets/personal-data sweep and the restored
  state.
- **Screenshot context notes and verification record.** `docs/ARCHITECTURE.md`
  and `docs/CONFIGURATION.md` now describe the compact screenshot control list
  and the image-context compaction, and `docs/VERIFICATION.md` records the
  Thirteenth-pass live re-tests (correcting the Twelfth-pass claim that the
  768 px picture already fit the default context).
- **Documentation reconciled with the code.** Updated README status, limitations and architecture tree, the old "Known limitations" summary in `docs/VERIFICATION.md`, and `docs/ARCHITECTURE.md`, `docs/CONFIGURATION.md`, `docs/PLUGINS.md`, `CONTRIBUTING.md` and `SECURITY.md` for active-monitor capture in observation and `screenshot`, `ui_control` real-control behaviour, island fullscreen and capture-exclusion behaviour, Auto-Allow Permissions, the 28-tool catalogue and groups, continuous observation, 768/1280 px attachment scaling, `Ctrl+1…6`, the `open_island` toggle, export contents, the cloud key credential target, the `SOLLSTICE_CAPTURE_HIDE_WINDOW` test variable and the plugin environment and `initialize` details. Verified `examples/plugin-notes` and `examples/mcp-word-tools` after the Sollstice rename with their Rust integration tests and a standalone Node JSON-RPC run; no example code changed. Live testing gaps are marked as unverified.
- **Open-source repository hygiene.** Added GitHub issue forms for bug reports
  and feature requests and a pull request template that match
  `CONTRIBUTING.md`. Extended `.gitignore` for local `settings.json`,
  `*.sqlite3` databases, certificate and credential files, `.freebuff/` and
  `.cloud-attachments/`, while `docs/settings.example.json` stays tracked.
  Removed the unconfirmed repository URL from `src-tauri/Cargo.toml` and made
  `SECURITY.md` state that the repository owner must enable GitHub private
  vulnerability reporting before reports can be accepted. Removed personal
  paths, machine-specific application names, local conversation titles and
  local data counts from `docs/VERIFICATION.md`, `README.md`, test fixtures
  and the README screenshots; the scrubbed launcher name in the verification
  record is marked as a placeholder.
- **Renamed from Sitem to Sollstice.** The application name, window titles,
  UI text, npm and Cargo packages, library crate (`sollstice_lib`), installer
  and executable names (`sollstice.exe`), bundle identifier
  (`dev.sollstice.app`), data folder, database (`sollstice.db`), log
  (`sollstice.log`), credential targets (`Sollstice:<name>`), command-line
  switches and environment variables (`SOLLSTICE_*`), comments,
  documentation, brand assets and README screenshots now use the new name.
  The wordmark was redrawn to spell SOLLSTICE (500 × 100 units, 16-unit
  stroke) and the horizontal lockup was re-exported; plugin manifests may
  still use `min_sitem_version`, accepted as an alias of
  `min_sollstice_version`.
- **Automatic migration of existing data.** On first start the data folder
  `%APPDATA%\dev.sitem.app` is moved to `%APPDATA%\dev.sollstice.app` (when a
  direct rename is not possible, for example across drives, it is copied
  through a temporary folder first; when the new folder already holds files,
  both folders are left untouched and nothing is merged or overwritten).
  `sitem.db` with its `-wal` and `-shm` files is renamed to `sollstice.db*`;
  if the new folder has no database after an interrupted upgrade, the
  database and `settings.json` are recovered from the old folder without
  overwriting anything. Nothing is deleted unless its replacement is safely in
  place, and every failed step is logged as a warning and retried on the next
  start. An old wake word (`hey sitem`, `hey solstice`) becomes
  `hey sollstice`; secrets stored under the legacy `Sitem:<name>` or shared
  `Sitem` Windows Credential Manager targets are copied to
  `Sollstice:<name>` and the old entry is removed only after that copy
  succeeds; a startup entry left under the old name in
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` is deleted (and the
  entry rewritten under the new name when launch at startup is on). Plugins
  and local MCP servers also receive `SITEM_PLUGIN_DATA`, `SITEM_PLUGIN_DIR`
  and `SITEM_MCP_DATA` alongside the new `SOLLSTICE_*` variables so existing
  extensions still find their data folder. Older settings files are read and
  sanitised as before.
- **Speech recognition always spells the assistant's name Sollstice.**
  Speech-to-text engines write the common word "Solstice". A whole-word,
  case-insensitive correction (`correct_brand_words` in `stt_engine.rs`,
  mirrored in `src/lib/brand.ts`) rewrites it to "Sollstice" while keeping
  the surrounding punctuation and never touching already-corrected text. It
  runs in the local Whisper transcript cleaner (partial and final results),
  in the local and cloud transcription commands, and on the
  frontend in `finalizeTranscript`, live Whisper previews, the
  live partial-text handler and the wake loop, so hold-to-talk, continuous,
  toggle and button dictation all deliver the corrected name to the AI, the
  dictation box and the wake phrase. The optional OpenAI-compatible
  transcription request also sends `prompt: "Sollstice"` as a vocabulary
  hint. The local whisper.cpp engine sends no prompt: a prompt with the
  product name made it mishear words and drop punctuation in evaluation (see
  `docs/RESEARCH.md`).

### Fixed

- **Dynamic Island no longer cuts off replies.** Removed the 5-line WebKit clamp on the island reply and the 4-line clamp on history entries, stopped truncating the reply, command and history text in the island snapshot, and let the prompt line wrap instead of ending in an ellipsis. Short replies still grow the panel to fit; long replies and history items scroll inside their cards with the overlay resized to the measured content, the reply card follows the stream while text arrives and returns to the top when done. The panel is capped to the screen work area and scrolls when content is taller, so the footer and history stay reachable on short displays or high scaling. A live streaming test with a 4,866-character reply showed the complete text and final marker in the reply card, the wrapped prompt line and history; a simulated 560×704 viewport showed the panel scrolling with the footer reachable.
- **768 px screenshots fit the default 8192-token context without the overflow
  fallback.** In live re-testing the first request with a 768×432 picture after
  `screenshot` was 8194 tokens against the 8192-token window (HTTP 400) and
  fell back to a text description. Shorter coordinate schema text, tool
  descriptions, plan guidance and desktop-context text plus a compact
  screenshot control list (up to 24 controls, `@x,y WxH` bounds, focused `*`,
  disabled tag, values capped at 120 characters) reduce the request size.
  Once a picture is attached, `compact_for_image_context` keeps the current
  request, the newest screenshot caption with its picture and only the latest
  tool-call step, shortens earlier turns and caps retained tool output at 1600
  characters, so a looping model cannot push the picture out. Live re-test in
  a fresh conversation with Notepad focused: 20-step run, every request with
  the 768×432 picture returned HTTP 200 at 6788–7454 prompt tokens (first
  picture request 7448), no overflow WARN and no fallback notice (the 2B
  vision model still looped until the step limit). Covered by
  `default_prompt_and_tools_stay_compact_enough_for_768px_screenshot` and
  `image_context_compaction_keeps_newest_picture_and_latest_step_only`.
- **Stale stream when a reply finishes before `send_chat` responds.**
  `handleDone` now records the finished run id in `finishedRuns`, so the later
  `send_chat` response is treated as already ended and does not put a stale
  stream or Stop button back on an idle chat.
- **Screen capture and analysis keep the Sollstice window in place (Windows
  10 version 2004 and later).** Every capture in the Computer tab ("Capture my screen", "Capture
  again", "Analyse screen", the quick questions) and every "Use screen" chat
  used to call `hide()` on the main window, wait, capture, and show it again,
  which looked like the app closing and reopening and took the focus away for
  the duration. On Windows 10 version 2004 and later Sollstice now stays on
  screen: the main window and the island are marked
  `WDA_EXCLUDEFROMCAPTURE` just for the moment the pixels are grabbed, so the
  screenshot, the preview and the vision model still see the app behind it
  while the window never disappears, keeps focus and its position. The
  preview's active-window label names the topmost window behind Sollstice
  instead of Sollstice itself. PNG encoding now runs after the grab, so the
  exclusion is cleared within about 0.2 s. On older Windows the window is still
  hidden for the grab, now always restored (also when a capture fails) and
  shown again before encoding. The privacy switch and onboarding text now say
  "Leave Sollstice out of the screenshot"; the stored setting key is unchanged.
  Captures are serialised in the backend, and the quick questions in the
  Computer tab are disabled while a capture is still running, so two
  overlapping clicks cannot undo each other's exclusion.
- **Expanded island header and footer sizing.** The shortcut hint at the foot
  of the expanded panel (`Ctrl + Alt hold · Ctrl + Win continuous`) held its
  full width and could not yield space, so when the footer row got tight (the
  compact 420 px size, wider button sets such as Interrupt + Stop task, or
  longer custom shortcuts) Talk and Continuous were squeezed into a two-row
  stack beside it; in the older layout the hint itself also ran off the panel
  edge. The buttons now always stay on one row and the hint moves to its own
  right-aligned line when it does not fit beside them, shortening with an
  ellipsis only if one line is still too narrow. In the header, the brand name
  and status line ellipsize cleanly instead of spilling into the microphone
  pill, and the status chips and window buttons move to a second right-aligned
  row only when they cannot fit beside even a shortened brand: one chip in the
  compact size, or both chips at the standard size. At the standard size a
  single chip (Continuous or Voice only) keeps the header on one row by
  shortening the status line with an ellipsis, so continuous and voice-only
  listening do not make the panel taller; in the compact panel the status
  line is capped a little shorter so the header stays on one row for the
  longest status labels with the window buttons. The panel and window height
  follow the wrapped content as before.
- **Translucent black box around the collapsed island and the expanded
  panel.** Two causes. A plain `.island-root button` reset (specificity 0,1,1)
  overrode single-class button rules, which erased the collapsed pill's
  gradient background (leaving only the outline ring around the logo) and the
  secondary button surfaces (Continuous, Send now, icon buttons); the reset is
  now zero-specificity (`:where(button)`). And the large outer drop shadows
  and glows of the pill and panel were cut off by the overlay window, which is
  only a few pixels larger than the island, painting a square-cornered
  translucent dark rectangle around both; the pill and panel now use inset
  rings and inset glows only, and the listening/speaking ring animation stays
  inside the pill.
- **False 'Sollstice could not play the speech audio' error after successful
  playback.** When speech finished naturally, `stopAudioOnly()` cleared
  `audio.src` while the element's `onended`/`onerror` handlers were still
  attached under the same speech request id; the media element fired `error`
  for the removed source and the handler reported a playback failure. Handlers
  are now detached before the source is cleared, each utterance settles once
  (`finish()`), a user stop or `AbortError` counts as `interrupted`, and only a
  real media error with the current request id is shown.
- **Repeated assistant replies after a tool call.** Two causes were found.
  `chat:tool_result` did not carry the saved `message_id`, so the frontend
  created tool messages with an undefined id (the earlier React key warning);
  it now sends `message_id` and the store falls back to `tool_call_id`. The
  agent also re-ran identical tool calls (for example `list_directory` on the
  home folder twice), which made a small local model repeat its previous
  reply; a consecutive repeat of the same call (same name and arguments,
  except `update_plan`) is now skipped with an explanatory result, while a
  call after another tool ran still works. `build_history` now carries
  `tool_call_id` on every tool message. Store event handlers ignore deltas,
  tool events and done events from runs that are not current; events from the
  run that is starting are adopted while `send_chat` is still returning, and a
  run that finishes before `send_chat` resolves is recorded (and its stored
  messages loaded) so the composer never stays in a stale streaming state.
- **Interrupted speech state.** One helper now stops speech for the global
  hotkeys, island interrupt, stop task and microphone toggles, and marks
  `speechState` as `interrupted` when something was actually speaking, so the
  Voice page shows 'Playback stopped.' instead of a stale phase.
- **Microphone resampling aliasing.** Capture now low-pass filters the input
  (63-tap Blackman-windowed sinc, 7.2 kHz cutoff) before linear resampling to
  16 kHz, removing high-frequency content that would otherwise fold into the
  speech band.
- **Smaller reliability fixes.** The Whisper server Job Object is assigned
  immediately after the process starts; the stderr drain no longer slices in
  the middle of a UTF-8 character; cancelling a capture while the microphone
  permission prompt is open no longer shows an error toast; `display_path`
  strips the `\\?\` prefix from tool output; the Voice page's Gemini style hint
  saves on blur or Enter instead of on every keystroke; the Voice page shows
  the credential name as `Sollstice:gemini_api_key`; the no-speech finalize path
  cleans up after itself.
- **Stop now interrupts a streaming reply immediately.** `cloud::chat_stream`
  and `ollama::chat_stream` check the run's cancel flag for every network read
  (`unless_cancelled`), so pressing Stop ends the request at once instead of
  waiting for the next chunk; text already shown is kept and a stopped turn is
  not replaced by a placeholder.
- **Crash containment.** Release builds now use `panic = "unwind"` instead of
  `panic = "abort"`, so a panic in one background task cannot terminate the
  whole app. A panic hook records the message and location in the diagnostic
  log, every mutex in `AppState`, the plugin manager and agent run/approval
  maps recovers from poisoning instead of calling `unwrap()`, and an
  `ErrorBoundary` around the main window and the island shows a readable panel
  with a Reload button if rendering fails. Sliders now put their `aria-label`
  on the focusable thumb, not on the wrapper span, so screen readers and
  keyboard users get the label.
- **Recoverable errors stay in the window.** Failed commands, unavailable
  models, microphone errors (permission denied, no device, device busy),
  missing speech engine files, invalid settings, an unreachable Ollama, a
  missing Gemini key and plugin/MCP start failures produce a clear message or
  toast and a log entry rather than a silent failure or a closed app. Plugin and
  MCP connect, refresh and exit failures are logged. Quitting (tray, Settings or
  closing before onboarding finishes) stops plugin and MCP processes, the warm
  Whisper server and the speech helper.
- **Cloud privacy switches now cover tool calls.** With the cloud provider
  selected, `get_desktop_context` and `list_open_apps` are withheld unless
  desktop-context sharing is on, `remember` and `search_memory` unless memory
  sharing is on, and `get_screen_context` is always local-only. Memory off and
  context off withhold the matching tools too. One helper
  (`tools::tool_block_reason`) drives the tool catalog, the model definitions
  and execution, so they cannot disagree.
- **Home reports cloud mode truthfully.** The warning banner checks the active
  provider's model and connection, the footer says that cloud requests leave
  the PC, Use screen and image attachments explain that screenshots are
  local-only, the model menu shows the cloud model, and the context chip says
  whether context is shared.
- **Diagnostics in cloud mode.** The memory check now says automatic extraction
  is paused with the cloud provider; the sharing checks name the withheld
  tools; a 404/405 on `/models` is a warning about the base URL, not a green
  "connected".
- **Command and code runner.** `run_process` drains stdout/stderr on reader
  threads so large output no longer blocks until the 25 s timeout, caps stored
  output, and stops the process tree on timeout.
- **Desktop element cache** is keyed by the active window, so switching windows
  within 3 seconds cannot pair a new title with old controls; the automatic
  memory note in Settings warns that a different utility model can swap the chat
  model out of GPU memory.

## [0.1.0] — 2026-12-23

The first working release of Sollstice: a local-first AI desktop assistant for
Windows built with Rust, Tauri 2, React and Ollama.

### Added

- **Desktop shell and onboarding.** Frameless Tauri 2 window (1320×860, minimum
  1040×680) with a custom title bar, sidebar, command palette, toasts and a
  four-step setup walkthrough (welcome, local AI, privacy, voice). Setup can be
  re-run from Settings.
- **Local AI through Ollama.** Connection health and version check, installed
  model list with capabilities (vision/tools), model download with live
  progress, model deletion, streaming NDJSON chat, thinking phases, model
  selection for chat and as a vision helper, temperature, context size, step
  budget, streaming and tool-calling switches, and custom instructions.
- **Agent loop with approval gate.** One assistant loop with bounded steps,
  per-run cancellation and a blocking approval dialog enforced in Rust for
  clicks, typing, key presses, app launches, link opens and file access.
  Approvals time out after 180 seconds; denial and closing the dialog cancel
  the action.
- **Twelve tools.** `get_screen_context`, `move_mouse`, `click`, `type_text`,
  `press_key`, `open_application`, `open_url`, `list_directory`, `read_file`,
  `write_file`, `remember` and `search_memory`. Files are confined to the home
  folder with blocks on credential stores, browser profiles, SSH keys and
  Sollstice's data folder. Shells, scripts and installers are refused.
- **Screen vision.** On-request capture of the primary display, active-window
  and pointer context, preview, screen questions answered by a local vision
  model, "Continue in chat" and "Save to memory" actions, and direct desktop
  controls from the Computer page.
- **Persistent memory.** SQLite memories with FTS5 search (LIKE fallback),
  categories, pinning, editing, deletion, agent memory tools, and automatic
  context selection (pinned first, then relevant matches, then recent).
- **Voice.** Offline Windows speech synthesis and recognition via PowerShell
  System.Speech, streaming-friendly chat with auto-speak and interruptible
  playback, global push-to-talk shortcut, button-driven dictation, adjustable
  rate/volume/voice, editable transcripts and an optional wake-word listener.
  Optional OpenAI-compatible speech-to-text and text-to-speech providers with
  a locally stored API key. (Superseded in [Unreleased] by the streaming helper,
  Gemini TTS and the shortcut hook.)
- **Settings.** AI engine, general (name, theme, setup walkthrough), privacy
  (screen and confirmation gates), shortcuts (global push-to-talk and in-app
  shortcuts), and data and about (statistics, export to JSON, delete all data,
  app information).
- **Original brand.** Geometric switchback "S" mark with ember waypoint dot,
  custom wordmark, SVG masters, PNG exports and Tauri desktop icons, plus a
  dark-first theme (Obsidian, Surface, Paper, Ember) and typography system.
- **Documentation and CI.** README, Apache-2.0 licence, NOTICE, contribution
  guide, security policy, architecture, configuration reference, credits,
  dependency overview, verification notes, research document and GitHub
  Actions workflow for frontend and Rust checks.

### Known limitations

- Windows only. Pointer/keyboard control, active-window detection and local
  speech use Windows APIs.
- Only the primary display is captured.
- Wake word is checked after short speech engine passes, not by a low-power
  keyword model.
- Cloud LLM providers, OCR/UI Automation, parallel agents and background
  schedules are not implemented.
- Release installers were not code-signed or published. (Superseded in
  [Unreleased]: Windows x64 NSIS and MSI bundles are now produced, unsigned;
  see the release-bundle entry under Changed.)
