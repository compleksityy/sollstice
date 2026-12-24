# Security policy

Sollstice can read your screen and control parts of your desktop with your
approval. We take reports about the approval gate, file guard, credential
handling and data export seriously.

## Reporting a vulnerability

Please do **not** open a public issue for a vulnerability that could be used to
bypass approvals, read protected files, leak API keys or escape the home-folder
file guard.

Instead, use GitHub's private vulnerability reporting on the repository
(**Security → Report a vulnerability**). **Repository owners must enable
private vulnerability reporting before publishing the repository** (GitHub:
**Settings → Security → Code security and analysis → Private vulnerability
reporting**). Private reporting is available only after that setting is on.
This project does not publish a security contact email address, so do not
send reports to an address found outside this repository.

Include:

- affected version or commit;
- steps to reproduce, with the model and settings involved;
- what you expected and what happened;
- any proof-of-concept logs, screenshots or transcripts (remove your own
  secrets first).

We aim to acknowledge reports within 5 working days and to ship a fix or
mitigation for confirmed high-severity issues within 30 days. Credit is given
in the release notes unless you prefer to stay anonymous.

## Scope

In scope:

- bypassing a confirmation gate (`confirm_clicks`, `confirm_typing`,
  `confirm_launch`, `confirm_files`) from a chat message or tool call;
- bypassing the Auto-Allow policy: any action other than `read_file`,
  `create_folder`, `open_url` or a registered-app `open_application` running
  without a confirmation dialog while `privacy.auto_allow_permissions` is on,
  including a write, deletion, clipboard or window change, terminal command,
  code run, executable found on disk or any plugin or MCP tool;
- bypassing the always-ask tools (`delete_path`, `clipboard_read`,
  `clipboard_set`, `manage_window`, `run_command`, `run_code`), or reaching
  `run_command`/`run_code` while they are disabled in Settings;
- bypassing the Screen Observation controls: capturing while
  `observe_screen_continuous` is off, after continuous conversation ends or
  while observation is paused, capturing a Windows security or sign-in screen,
  reading or filling a password field, or sending an observation picture to the
  cloud provider;
- escaping the home-folder restriction in file tools, deleting protected
  locations, or reading blocked credential/browser/SSH/data locations;
- leaking the Gemini API key, the cloud AI provider key (Windows Credential
  Manager) or the optional OpenAI-compatible speech key through exports, logs,
  chat history, the WebView or error messages;
- sending desktop context, window titles, interface elements, memories,
  app-usage data or screenshots to the cloud provider when the matching
  switches are off;
- leaking secrets into automatically extracted memories or the error log;
- launching shells, scripts, installers or arbitrary protocols through
  `open_application` or `open_url`;
- starting a plugin process while it is disabled or before every permission
  its manifest requests has been approved, or keeping one running after a
  needed permission is revoked;
- bypassing the approval dialog for a plugin or MCP tool, or letting a plugin
  weaken its declared approval level for a sensitive tool name;
- a plugin or MCP server receiving Sollstice API keys, chat history, memories,
  screenshots or settings, or desktop context without approved `context.read`
  (or while `cloud_share_context` is off with the cloud provider selected);
- leaking an MCP token (Credential Manager target `Sollstice:mcp_<id>`) through logs,
  exports, the WebView or error messages;
- escaping Sollstice's plugins folder during install or uninstall (path or
  symbolic-link tricks) or installing a folder that breaks the manifest,
  protocol, version or size limits;
- cross-site scripting in the WebView from model output, Markdown, memory
  content, window titles, plugin/MCP tool output or tool arguments.

Out of scope for v0.1:

- attacks that require an already-compromised local account or admin rights;
- the model giving wrong or harmful advice, or a user approving an action that
  is harmful (the gate asks; the decision is yours);
- Windows protected/DRM content appearing in captures (documented limitation);
- denial of service by a local model producing very long output;
- vulnerabilities in Ollama, Windows, WebView2, installed models or optional
  cloud speech providers that are not caused by Sollstice's integration.

## Security model in brief

- **No Sollstice servers, accounts or telemetry.** Network calls go to the Ollama
  address you configure, the Google Gemini API when Gemini TTS is selected,
  optional OpenAI-compatible speech endpoints you configure, an
  OpenAI-compatible AI provider only when `ai.provider = "openai"`, and Ollama
  model downloads. Choosing Gemini TTS sends the text to be spoken and your
  Gemini key to `generativelanguage.googleapis.com`. Choosing an
  OpenAI-compatible speech provider sends text or recorded audio to the base
  URL you configure. Choosing the cloud AI provider sends chat messages,
  conversation history, tool definitions and tool results to
  `ai.cloud_base_url`; screenshots and images are refused for that provider.
  Local Windows voices, recognition and local Ollama stay on the PC.
- **Cloud sharing is opt-in and separate.** Saved memories and desktop context
  (active app, window title, open windows, interface elements) are included in
  cloud requests only when `ai.cloud_share_memory` / `ai.cloud_share_context`
  are on; both default to off. App-usage history is never sent to the cloud
  provider, and automatic memory extraction runs only with local Ollama. When a
  sharing switch is off, the matching data tools (`get_desktop_context`,
  `list_open_apps`, `remember`, `search_memory`) are withheld from the cloud
  model's tool list and refused by the backend if requested; `get_screen_context`
  is local-only, so window titles and pointer context cannot reach the cloud
  provider through a tool call either. The `screenshot` tool is withheld and
  refused with the cloud provider, and automatic screen observation stays off
  unless `ai.cloud_share_context` is on; even then only text (window title,
  controls and the local vision summary) is shared, never the picture. The UI
  and Dynamic Island show a local or internet badge, and Settings explains what
  each provider sends.
- **Approval is enforced in Rust.** The model can only request tools. The agent
  loop calls the approval gate before executing consequential tools and waits
  for the user's decision. Tool arguments shown in the dialog are the exact
  arguments passed to execution. Deny, close, stop or timeout (180 s) cancels.
  Six tools always require approval even when privacy confirmations are off:
  `delete_path`, `clipboard_read`, `clipboard_set`, `manage_window`,
  `run_command` and `run_code`. `run_command` and `run_code` are additionally
  withheld from the model until you enable them in Settings → Intelligence;
  `run_code` shows the exact snippet and language before running.
  **Auto-Allow Permissions** (`privacy.auto_allow_permissions`, off by default)
  is part of the same Rust gate and never a prompt instruction: when on, only
  `read_file`, `create_folder`, `open_url` and `open_application` for
  registered applications skip the dialog. Writes (including `append`),
  deletion, clipboard, window changes, terminal, code, executables found on
  disk and every plugin or MCP tool still require explicit approval; clicks,
  scrolling, dragging, UI-control actions, typing and key presses are never
  auto-approved and keep their existing confirmation switches (  `confirm_clicks`
  for clicks, scroll, drag and UI-control actions other than text;
  `confirm_typing` for typing, key presses and `ui_control` `set_text`). The
  choice is stored in `settings.json`; turning it off restores confirmation for
  every gated action on the next message. Approvals outside the routine list
  are one-time decisions for that call.
- **Screen Observation (continuous mode) is local, in memory and visible.**
  Nothing is captured unless `privacy.observe_screen_continuous` is on, screen
  access is allowed, continuous conversation is running and observation is not
  paused; the frontend stops and clears the timer the moment continuous mode
  ends or the window reloads. The backend refuses automatic (session)
  `observe_screen` calls while `observe_screen_continuous` is off, refuses
  when screen access is off or the cloud provider is selected without
  `cloud_share_context` (and never includes the picture for the cloud). Each
  watching period has its own session id, and a stored summary is only reused
  for an unchanged screen inside that session; the frontend calls
  `forget_observation` when observation stops or pauses so the in-memory frame
  is dropped. The
  island shows an **Observing** chip with a pause button and the Home composer
  and Settings card show the state, so observation is never silent. Each check
  skips Windows security and sign-in screens (`consent.exe`, `logonui.exe`,
  `lockapp.exe`, `credentialuibroker.exe`, the UAC secure desktop, "Windows
  Security" sign-in) without taking a picture, clears the stored observation
  and reports that it was skipped. Unchanged screens are not re-described. Only
  the short text summary and a small fingerprint are kept in memory in
  `AppState`; they are cleared when observation stops or is paused, and are
  never written to the database, logs or exports. The picture is described by
  the local Ollama vision model in memory (`OLLAMA` on this PC); read-only UI
  Automation reads visible controls and text of the foreground window, marks
  password fields and never reads or writes their values. While the user works
  in another app, the island is excluded from observation captures.
- **Screenshots leave Sollstice out when enabled.** With
  `privacy.hide_window_on_capture` on, Sollstice's main window and island are
  excluded from captures with `WDA_EXCLUDEFROMCAPTURE` (Windows 10 version 2004
  and later) so they stay visible on screen; on older systems the main window
  is hidden briefly during the grab. Other Sollstice popups (for example an open
  context menu) are not excluded. Protected and DRM content is not guaranteed
  to be blanked.
- **Desktop context is read-only and on demand.** Context is collected only
  when a message is sent or when you press Preview context; there is no
  background watcher. Active app and window titles come from Win32; interface
  elements come from the embedded PowerShell UI Automation script
  (`scripts/context.ps1`), which reads only control names, roles, enabled state
  and bounds (it does not use text or value patterns and never modifies
  anything), writes JSON to stdout, is killed after 8 seconds and is cached
  for 3 seconds. Sollstice's own window is skipped. Context is formatted as a
  labelled data block, not as instructions.
- **Clipboard and window tools are always gated.** Reading the clipboard sends
  its text to the model only after approval. Window management focuses,
  minimises, restores, maximises, closes, moves or resizes one uniquely
  matching window only after approval; closing sends the normal close request
  (an app can still ask to save changes) and reports failure when the window is
  still open. Every mouse and keyboard action moves the real pointer or sends
  real input to the foreground window: `move_mouse` verifies the pointer
  position, `scroll`, `drag`, `type_text` and `press_key` report input Windows
  refused, and typing pauses slightly between keys so controls do not drop
  characters. `ui_control` acts through Windows UI Automation patterns or a
  real click at the control centre; it refuses password fields for `set_text`,
  only reaches windows that are visible and not elevated, and runs hidden
  PowerShell helpers with a timeout. A real UI Automation click verifies first
  that the target window (or another window of the same app, such as its
  pop-up menu) is in front and owns the window under the click point, and it
  refuses controls that are off screen. The `screenshot` tool is read-only, never
  saved and local-only (withheld with the cloud provider).
- **Local console actions are explicit.** Buttons on the Computer page run
  directly because you pressed them; they never run from model output without
  approval.
- **File tools** resolve paths through `resolve_user_path`: the path or its
  nearest existing ancestor is canonicalised (so `..` and symlink tricks cannot
  escape) and it must stay inside the user's home directory. The Sollstice data
  folder is always refused, as are components such as `.ssh`, `.aws`, `.gnupg`,
  `.azure`, `.kube`, `.docker`, `.password-store`, `.bitwarden`, names containing
  "credential", `id_rsa` and `id_ed25519`, plus browser profile folders, Windows
  Credentials, KeePass and VS Code global storage. Writes are text-only and
  capped in size. `search_files` searches names only, skips sensitive folders
  and reparse points, and never opens files. `delete_path` removes a single file
  or a single empty folder, refuses the home folder itself, and cannot touch
  blocked locations; it is never recursive.
- **Commands and code** run with your user rights, not elevated, in your home
  folder with a 25-second timeout and captured, capped output. They are off by
  default and every invocation needs approval with the exact command or
  snippet. Approving a command is equivalent to typing it into a terminal
  yourself; review it before approving.
- **Applications and links.** Only executable names, absolute `.exe` paths and
  `http(s)` URLs are accepted. Shells, scripts, installers and other URL
  schemes are rejected. Windows Store apps (Notepad, Calculator, Paint,
  Snipping Tool) are opened through `shell:AppsFolder`, not PowerShell.
- **Rendering.** Model output is rendered through `react-markdown` without raw
  HTML. HTTP(S) links in replies call Sollstice's `open_url` action only when you
  click them; other link schemes are shown as plain text.
- **Secrets.** The Gemini TTS key and the cloud AI provider key are stored as
  generic credentials in Windows Credential Manager (one target per secret:
  `Sollstice:gemini_api_key` and `Sollstice:cloud_api_key`, local-machine persistence;
  keys saved by older builds under the shared `Sollstice` target are migrated on
  first read) from the Rust backend. They are never written to `settings.json`; the WebView can only
  save, replace, remove or read a masked hint (last four characters) and a
  configured flag. Rust attaches the key to provider requests itself. The
  optional OpenAI-compatible speech key is still stored in plain text in
  `settings.json` under your Windows app-data folder, protected by your OS
  account, and is redacted from exports. None of these keys is placed in
  prompts, logs, diagnostics, memories or action records. Screenshot pixels are
  excluded from exports. Automatic memory extraction rejects text that looks
  like passwords, API keys, tokens, PINs or card numbers, and the error log
  stores short trimmed messages (600 characters) for chat, model, tool, memory
  and speech failures; do not paste secrets into prompts or commands.
- **Global keyboard hook.** Sollstice installs one `WH_KEYBOARD_LL` hook to detect
  its own shortcuts. The callback contains no network or disk access. For a
  recognised chord shortcut it consumes only that chord's final key (the
  triggering key-down, its auto-repeat and its key-up) so the focused app does
  not also act on it; modifier-only hold/tap shortcuts never consume keys and
  every other key passes through untouched. Injected events are ignored unless
  `SOLLSTICE_ALLOW_INJECTED_KEYS=1` is set for development. Windows removes the
  hook when Sollstice exits.
- **Plugins and MCP servers are separate processes with approvals, not a
  sandbox.** Plugins live in `<data dir>/plugins/<id>`; installing copies a
  folder (at most 300 files and 20 MB, symbolic links refused) after
  validating the manifest, and always leaves the plugin disabled with no
  permissions approved. A plugin process starts only when it is enabled and
  every permission in its manifest (`context.read`, `network`, `files`,
  `system`, `clipboard`) is approved; revoking any needed permission stops it
  and withholds its tools. Each plugin and MCP tool can be switched off. Sollstice
  never sends plugins or MCP servers its API keys, chat history, memories,
  screenshots or `settings.json` content; a plugin gets only its own stored
  settings and, with approved `context.read`, the active app, window title and
  open-window titles. Every plugin and MCP tool call passes through the Rust
  approval gate: the dialog shows the exact arguments, denial and timeouts
  cancel the call, and calls are written to the action log. A plugin's
  `"approval": "none"` declaration is overridden and approval is forced when
  the tool name contains a sensitive verb; MCP tools always ask unless the
  user turned on **Trust read-only tools** for that server and the server
  marked the tool `readOnlyHint: true`. With the cloud provider selected and
  `ai.cloud_share_context` off, plugins with approved `context.read` are
  withheld from the model and desktop context is not attached. Plugin and
  local MCP processes are child processes without a console window; they have
  no access to Sollstice's memory or database, every request has a timeout, and
  disabling, removing or quitting Sollstice stops them. Plugin code runs with the
  user's Windows rights: permissions control when it may run and what Sollstice
  shares with it, not what Windows lets the process do, so install only
  plugins from sources you trust. MCP server tokens are stored in Windows
  Credential Manager (one target per secret, `Sollstice:mcp_<id>`), never in
  `settings.json`, exports or the WebView (only a masked hint), are attached
  only to requests to the configured server URL in its configured header, and
  are deleted when the server is removed or the token is cleared. Plugin
  settings are plain text in `settings.json` and must not hold secrets. Remote
  MCP servers receive the arguments of the tools the user approves, and tool
  results go to whichever model is selected.
- **Diagnostic log.** Sollstice keeps a structured log in memory (2000 entries) and in `<data dir>/logs/sollstice.log` (1.5 MB per file, three rotated copies) to support stability work: startup and shutdown, button labels pressed in Sollstice's own windows, failed Tauri commands, API and plugin errors, voice pipeline events and unexpected exceptions. It never records API keys, MCP tokens, message contents, file contents, audio or screenshots. Frontend command failures send the command name, the error text and the names of the argument keys only, never their values, and the backend strips control characters and caps every field. The log is local only, is not uploaded, is excluded from exports and is not deleted by Clear all data; view, copy or open its folder under Settings → Diagnostics → Activity log.
- **Local speech engine downloads.** The Whisper installer downloads only fixed official URLs (whisper.cpp b5907 CPU and CUDA 12 builds from GitHub, `ggml-silero-v6.2.0.bin` and the chosen Whisper model from Hugging Face), verifies the exact byte size before use and refuses files with the wrong size. Nothing is downloaded until the user presses the download button. The warm `whisper-server` listens on `127.0.0.1` with a random free port only and stops when Sollstice quits; microphone audio is processed locally and is never written to disk or sent anywhere by the local provider.
- **Tauri capabilities.** The WebView can call only the app's registered
  commands and the minimum window permissions needed by the custom title bar
  and the overlay window (`capabilities/overlay.json` allows showing, hiding
  and positioning the overlay only). The production content security policy
  disallows remote scripts and objects.

## Hardening tips

- Keep confirmations on unless you are actively watching an agent task.
- Use a local Ollama address. A remote address sends prompts, screenshots and
  tool results to that machine.
- Close password managers, banking and private windows before capturing your
  screen; protected content is not guaranteed to be blanked.
- Do not store passwords, card numbers or recovery codes in memories. Keep
  automatic extraction on only if you are comfortable with a local model
  reading the exchange; it never sends anything off the PC.
- Leave **Share memories with the cloud provider** and **Share desktop context
  with the cloud provider** off unless you intend to send them. Turn off
  **Read visible interface elements** if your foreground apps show sensitive
  control labels.
- Leave terminal and code execution off unless a task needs them, and read the
  exact command or snippet in the approval dialog before approving.
- Install plugins only from sources you trust and read their code first;
  permissions and approvals are not an OS sandbox. Approve one permission at a
  time, keep plugin tools you do not need switched off, and leave **Trust
  read-only tools** off for MCP servers you do not fully trust. Remove plugins
  and servers you no longer use (removing an MCP server deletes its token). Do
  not put passwords or tokens in plugin settings; they are stored as plain
  text in `settings.json`.
- Treat downloaded models, MCP servers, plugins and third-party speech
  endpoints as you would any other software or online service.
