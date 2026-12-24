# Configuration

Sollstice has no required environment variables and no config file in the repository. Everything is stored per user in the application data folder:

```
%APPDATA%\dev.sollstice.app\
  settings.json   user settings (JSON)
  sollstice.db        SQLite database: conversations, messages, memories, actions
  sollstice.db-wal / sollstice.db-shm   SQLite write-ahead log files while running
```

> **Upgrading from the earlier name Sitem.** On first start Sollstice moves the old `%APPDATA%\dev.sitem.app` folder to `%APPDATA%\dev.sollstice.app` (a cross-drive move is done by copying through a temporary folder; if `dev.sollstice.app` already holds files, both folders are left untouched), renames `sitem.db`, `sitem.db-wal` and `sitem.db-shm` to `sollstice.db*`, keeps the old `logs/sitem.log` beside the new `logs/sollstice.log`, changes an old wake word (`hey sitem`, `hey solstice`) to `hey sollstice`, adopts keys stored under `Sitem:<name>` in Windows Credential Manager as `Sollstice:<name>` (the old entry is removed only after the copy succeeds), and deletes an old `Sitem` startup entry. A failed step is logged under Settings → Diagnostics and retried on the next start. No conversation, memory or setting is lost.

Open **Settings** in the app to change options with validation and explanations. This page documents the same options for reference and for editing `settings.json` by hand. A complete example is in [settings.example.json](settings.example.json).

> API keys for AI services are **not** in `settings.json`. The Gemini TTS key (`gemini_api_key`), the optional cloud AI provider key (`cloud_api_key`) and the optional OpenAI-compatible speech key (`openai_api_key`) live in Windows Credential Manager as generic credentials with one target per secret (targets `Sollstice:gemini_api_key`, `Sollstice:cloud_api_key` and `Sollstice:openai_api_key`) and are managed from Settings → Voice and Settings → AI engine.

> Stop Sollstice before editing `settings.json` manually. Invalid JSON is ignored and Sollstice falls back to defaults; missing fields are filled from defaults. Out-of-range values are clamped on load.

## Settings reference

### `general`

| Key | Type | Default | Notes |
| --- | --- | --- | --- |
| `display_name` | string | `""` | Optional name used in greetings and the system prompt. Max 40 characters. |
| `theme` | `"dark"` \| `"light"` \| `"system"` | `"dark"` | `system` follows the Windows app theme. |
| `onboarding_complete` | boolean | `false` | Set to `true` when setup finishes. Setting it to `false` re-opens the walkthrough. |

### `ai`

| Key | Type | Default | Notes |
| --- | --- | --- | --- |
| `ollama_url` | string | `"http://127.0.0.1:11434"` | Ollama base URL. Non-localhost addresses send prompts, screenshots and tool results to that server; Settings warns about this. |
| `model` | string | `""` | Chat model name exactly as Ollama lists it, e.g. `qwen3-vl:2b-instruct-q4_K_M`. Empty means no model selected. |
| `vision_model` | string | `""` | Model used to describe screenshots when the chat model has no vision. Empty means "use the chat model". |
| `utility_model` | string | `""` | Local Ollama model for quiet background jobs such as automatic memory extraction. Empty means "use the chat model". Max 120 characters. Ignored by the cloud provider. On a single-GPU setup, a different utility model can make Ollama swap the chat model out of memory between messages. |
| `provider` | `"ollama"` \| `"openai"` | `"ollama"` | `ollama` keeps chat, tools, memories, context and screenshots on this PC. `openai` sends chat text, history and tool results to the configured OpenAI-compatible endpoint over the internet. |
| `cloud_base_url` | string | `"https://api.openai.com/v1"` | Base URL of the OpenAI-compatible provider. Trailing slash removed. Requests go to `{base_url}/chat/completions`. |
| `cloud_model` | string | `""` | Cloud model name, for example `gpt-4.1-mini`. Required when `provider` is `openai`. |
| `cloud_share_memory` | boolean | `false` | Off by default. When on, saved memories chosen for the chat are included in cloud requests and `remember`/`search_memory` are offered. When off, those two tools are withheld from the cloud model and refused by the backend. |
| `cloud_share_context` | boolean | `false` | Off by default. When on, the active app, window title, open windows and (if enabled) interface elements are included in cloud requests, and `get_desktop_context`/`list_open_apps` are offered. When off, those two tools are withheld and refused. Interface elements are never sent unless both this switch and `context_include_elements` are on. `get_screen_context` is always local-only. |
| `context_enabled` | boolean | `true` | Adds the active application and active window title to requests as a read-only context block. No background collection. |
| `context_include_apps` | boolean | `true` | Also lists visible windows (app name and window title). |
| `context_include_elements` | boolean | `false` | Also lists visible interface controls of the foreground window through read-only Windows UI Automation (up to 25 elements, 8 s timeout, 3 s cache). Slower, so off by default. |
| `temperature` | number | `0.6` | The Settings slider spans 0.0–1.5; loading clamps to 0.0–2.0. Lower is more focused. |
| `num_ctx` | integer | `8192` | Context window in tokens; loading clamps to 1024–131072. 8192 is a sensible default on 8 GB VRAM. |
| `max_steps` | integer | `8` | Model turns per message including tool steps (1–20). |
| `stream` | boolean | `true` | Stream tokens as they arrive. When false the reply appears when complete. |
| `tool_calling` | boolean | `true` | When false, no tools are offered to the model and the composer's Tools switch is unavailable. |
| `system_prompt` | string | `""` | Custom instructions appended to Sollstice's built-in prompt (max 4000 characters). Cannot override safety or approval rules. |

**Choosing a model.** Any Ollama chat model works for text. For screen understanding and desktop tasks, pick a model with both vision and tools, such as `qwen3-vl:2b` (small, about 2 GB) or `qwen3-vl:8b` if you have the memory. Text-only tools models such as `qwen3:8b` work with a separate vision model (Sollstice describes the screenshot first). Tool calling quality varies by model; small models may need clearer instructions.

**Desktop context.** When `context_enabled` is on, each request gets a short data block describing the app in front of you (for example a code editor or a browser) and, if `context_include_apps` is on, the visible windows. Sollstice's own window is skipped so the window behind it is reported. With `context_include_elements` on, Sollstice also runs `scripts/context.ps1` (read-only UI Automation) to list up to 25 controls of the foreground window; results are cached for 3 seconds and the script is killed after 8 seconds. Context is collected only when a message is sent or when you press **Preview context** in Settings → Intelligence. It is passed to the local model; for the cloud provider it is sent only when `cloud_share_context` is true.

**Cloud AI provider (optional).** Select **Cloud provider (OpenAI-compatible)** in Settings → AI engine, enter the base URL and model, paste the API key and save it. The key goes to Windows Credential Manager (target `Sollstice:cloud_api_key`); the UI and data exports never include it. Cloud requests carry your messages, history and tool results; screenshots and images are refused because image analysis is local-only. Memories and desktop context are withheld unless you turn on the sharing switches. Automatic memory extraction is skipped while the cloud provider is active. The diagnostics page tests the endpoint and key on demand.

### `privacy`

| Key | Type | Default | Notes |
| --- | --- | --- | --- |
| `allow_screen_capture` | boolean | `true` | Master switch for screen capture and screen tools. When false, capture commands, automatic screen observation and the `screenshot` tool refuse. |
| `hide_window_on_capture` | boolean | `true` | Keeps Sollstice out of the screenshot when it is the foreground window so the app behind is visible. The window stays on screen (Windows 10 version 2004 and later, via `WDA_EXCLUDEFROMCAPTURE`); older systems hide it for the moment of capture. Other Sollstice popups (for example an open context menu) are not excluded. Screen observation and the agent's `screenshot` tool also leave the island out while you work in another app. The key name is unchanged for compatibility. |
| `save_screenshots` | boolean | `false` | When false, screenshot pixels are discarded after the reply; only a marker stays in history. When true, PNG data is stored in the SQLite database. Automatic screen observation pictures and the agent's `screenshot` tool pictures are never saved regardless of this switch. |
| `observe_screen_continuous` | boolean | `false` | **Observe Screen in Continuous Mode** (Settings → Privacy → Screen Observation). When true and continuous conversation is on, Sollstice captures the monitor that holds the active window every `observe_interval_secs` seconds, describes it locally only when the picture or active window changed, reads visible controls with read-only UI Automation and uses the summary as context for the next message. Observation stops, clears its state and its in-memory summary the moment continuous mode ends or is paused. It stays off when the cloud provider is selected without `cloud_share_context` (text only even then; the picture is never shared). Never written to disk. |
| `observe_interval_secs` | integer | `5` | **Screen Observation Frequency**: one of 2, 3, 5, 10, 15 or 30 seconds. Other values snap to the nearest allowed interval on load and save. An unchanged screen is skipped without calling the vision model. |
| `confirm_clicks` | boolean | `true` | Agent `click`, `scroll`, `drag` and `ui_control` actions other than `set_text` ask for approval. |
| `confirm_typing` | boolean | `true` | Agent `type_text`, `press_key` and `ui_control` `set_text` ask for approval. |
| `confirm_launch` | boolean | `true` | Agent `open_application` and `open_url` ask for approval. |
| `confirm_files` | boolean | `true` | Agent `read_file`, `write_file` and `create_folder` ask for approval. |
| `auto_allow_permissions` | boolean | `false` | Auto-Allow Permissions. When true, the approval gate approves routine, non-destructive requests without a dialog: `read_file`, `create_folder`, `open_url` and `open_application` for registered apps. Writes, deletion, clipboard, window changes, terminal, code, executables found on disk, every plugin/MCP tool and unknown tools still ask whenever they need permission; clicks, scrolling, dragging, UI-control actions, typing and key presses are never auto-approved and keep the `confirm_*` switches. Stored in `settings.json`, so the choice applies to new chats and after a restart. Approvals outside this list are one-time decisions. |

Even with a confirmation switched off, file tools stay inside the home folder with the sensitive-location blocklist, shells/scripts/installers are refused, and every action is logged.

### `mobile`

| Key | Type | Default | Notes |
| --- | --- | --- | --- |
| `enabled` | boolean | `false` | Runs the Mobile Access server for the iPhone app. Saving Settings starts, stops or rebinds it. |
| `port` | integer | `48321` | TCP port on the chosen bind address. Values below 1024 reset to 48321; values above 65535 are clamped. |
| `bind_mode` | `"tailscale"` \| `"localhost"` \| `"custom"` | `"tailscale"` | `tailscale` finds the PC's Tailscale IPv4 (CLI or a 100.64.0.0/10 adapter) and refuses to start with a clear message when Tailscale is missing or signed out. `localhost` binds `127.0.0.1` only. `custom` uses `bind_addr` and accepts private IP literals only. |
| `bind_addr` | string | `""` | Private IP address used when `bind_mode` is `custom` (for example a LAN address for same-network testing). Public IP addresses are refused. |

The desktop Mobile Access server and **Settings → Mobile Access** page ship in this repository; the iPhone app source is in `mobile/` and the **iOS IPA** workflow builds an unsigned inspection `.ipa` (not installable; signed builds need Apple signing credentials). Mobile Access never exposes Ollama or the desktop API to the public internet. The iPhone connects over the encrypted Tailscale tailnet (recommended) or the local network. Pairing uses single-use 8-digit codes that expire after 120 seconds; paired devices and their hashed tokens live in `%APPDATA%\dev.sollstice.app\mobile.json`. Manage everything in **Settings → Mobile Access** (enable, network, QR pairing, paired devices, revoke, Disconnect all, recent activity). See [MOBILE.md](MOBILE.md).

### `voice`

| Key | Type | Default | Notes |
| --- | --- | --- | --- |
| `stt_provider` | `"local"` \| `"openai"` | `"local"` | Speech recognition provider. `local` uses the offline Whisper engine on this PC (`whisper.cpp`, see **Local Whisper engine** below). `openai` sends recorded audio to a cloud OpenAI-compatible endpoint. A saved legacy Windows provider value is migrated to `local` when settings load. |
| `stt_model` | `"large-v3-turbo"` \| `"small"` | `"large-v3-turbo"` | Local Whisper model. Large v3 Turbo is the most accurate (about 547 MB); Small is lighter for PCs without a GPU (about 181 MB). Only one model is downloaded until you pick the other. |
| `tts_provider` | `"windows"` \| `"gemini"` \| `"openai"` | `"windows"` | Speech output provider. `gemini` streams Google Gemini TTS audio; `windows` uses installed offline SAPI voices. |
| `tts_enabled` | boolean | `true` | Master switch for spoken output, independent of dictation. When false no provider speaks and replies stay written on the island. |
| `dictation_enabled` | boolean | `true` | Master switch for microphone input, independent of text-to-speech. |
| `input_device_id` | string | `""` | Windows Core Audio endpoint ID of the chosen microphone. Empty follows the Windows default input. Settings → Voice lists active microphones with friendly names and shows the current/default mic; picking one saves it automatically. If the saved device disappears, Sollstice falls back to the Windows default without clearing this value and returns to the saved device when it reconnects. Applies to Local Whisper, the OpenAI-compatible endpoint, continuous listening and wake-word passes. |
| `output_device_id` | string | `""` | Windows Core Audio endpoint ID of the chosen speakers or headphones for speech output. Empty follows the Windows default output. Settings → Voice lists active output devices with friendly names and shows the current/default output; picking one saves it automatically. Applies to every text-to-speech provider (Windows voices, Gemini and OpenAI-compatible). If the saved device disappears, Sollstice falls back to the Windows default without clearing this value and returns to the saved device when it reconnects. |
| `speed` | number | `1.0` | Speaking speed for cloud TTS, 0.5–2.0. For Gemini it also adds a gentle pacing hint to the style; playback rate is applied in the WebView. |
| `voice_only_mode` | boolean | `false` | Keeps spoken replies on even when auto-speak is off, and pairs with continuous conversation for a hands-free voice chat. |
| `vad_silence_ms` | integer | `1200` | Pause before a spoken utterance is treated as finished (300–3000 ms). Used by the Whisper voice activity detection. 1.2 s keeps a natural pause between two sentences in one utterance; lower it for faster turn-taking. |
| `vad_max_seconds` | integer | `15` | Hard cap for one spoken utterance (4–60 s). Also limits one OpenAI-compatible recording clip. |
| `gemini_model` | `"gemini-3.8-flash-tts"` \| `"gemini-3.8-flash-lite-tts"` | `"gemini-3.8-flash-tts"` | Current Gemini TTS models. Flash TTS is the quality-first default; Flash-Lite TTS is the low-latency option. The shut-down Gemini 2.5 preview TTS models are rejected. |
| `gemini_voice` | string | `"Kore"` | One of 30 Gemini prebuilt voices. |
| `gemini_style` | string | `""` | Optional short style hint (for example `warm, calm`). It is added on top of Sollstice's baseline delivery instructions (clear natural delivery, accurate technical terms, every word read as written, nothing added). |
| `voice_name` | string | `""` | Installed Windows voice name; empty uses the system default. |
| `rate` | integer | `0` | −10 to 10 (Windows voice speed). |
| `volume` | integer | `100` | 0–100. Speech output volume for every provider; it changes only the speech signal, never the Windows system volume. |
| `auto_speak` | boolean | `false` | Read each finished reply aloud. Stop with the stop-voice control, `Ctrl+Alt+X`, or by holding `Ctrl+Alt` to talk. In continuous conversation replies are spoken when `tts_enabled` is on, even if `auto_speak` is off. |
| `wake_word_enabled` | boolean | `false` | Enables the wake-word controls and phrase on the Voice page. Listening starts with the Start button there. |
| `wake_word` | string | `"hey sollstice"` | Phrase to look for; stored lower-case, up to 40 characters in the UI. Empty falls back to `hey sollstice`. The older values `hey sitem` and `hey solstice` are migrated to `hey sollstice` on load. |
| `wake_auto_send` | boolean | `false` | If true, the words after the wake phrase are sent immediately. If false they wait in the composer. |
| `openai_base_url` | string | `"https://api.openai.com/v1"` | Any OpenAI-compatible endpoint for speech. |
| `openai_tts_model` | string | `"gpt-4o-mini-tts"` | Cloud TTS model. |
| `openai_tts_voice` | string | `"alloy"` | Cloud TTS voice. |
| `openai_stt_model` | string | `"whisper-1"` | Cloud transcription model. |

**Cloud speech example.** To use Gemini for speech output: open Settings → Voice, paste an API key from [Google AI Studio](https://aistudio.google.com/api-keys) into the Gemini TTS card and press **Save key securely**, then select **Google Gemini TTS** as the speech output provider. The key goes to Windows Credential Manager; the UI only shows the last four characters afterwards. Gemini receives the text to be spoken and the key on each request. To use OpenAI instead: set `tts_provider` and/or `stt_provider` to `"openai"`, paste the API key into the OpenAI-compatible provider card and save it, keep or change the base URL and models, then save the provider settings. The API key is stored only in Windows Credential Manager (credential `Sollstice:openai_api_key`); it is never written to `settings.json`, logs or exports, and only the last four characters are shown in the UI. To use a local OpenAI-compatible server (for example a Whisper or Kokoro server), change `openai_base_url` to its `/v1` address. Audio leaves the PC only when a cloud provider is selected.

**Local Whisper engine (default).** With `stt_provider = "local"` speech recognition runs entirely on this PC through whisper.cpp v1.9.6. The first time you use it, Sollstice downloads the engine, the NVIDIA CUDA build (only when `nvcuda.dll` shows an NVIDIA driver), the Silero voice activity helper and the selected model into `<data dir>/stt/` (`bin-cpu/`, `bin-cuda/`, `models/`). Downloads are verified by exact byte size; the button in Voice settings shows the progress. Nothing is sent to the internet while transcribing. The microphone is captured as 16 kHz mono PCM with a 500 ms pre-roll and 240 ms of trailing silence, the energy voice activity detector decides when a sentence starts and ends (`vad_silence_ms`, `vad_max_seconds`), live preview text updates about once a second, and the final transcript always comes from the complete utterance. whisper-server runs warm on `127.0.0.1` with a random port and is stopped when Sollstice quits; without an NVIDIA GPU the CPU build is used automatically. To free disk space, delete `<data dir>/stt/`.

**Microphone selection and input test.** Settings → Voice → Speech recognition → Microphone input lists every active Windows capture endpoint from the Core Audio endpoint enumerator, with its stable endpoint ID and friendly name, and marks the Windows default. **Current microphone** shows the chosen device, or the Windows default (with its friendly name when Windows reports one). The choice is saved in `voice.input_device_id`. **Test microphone** opens a live input-level bar (dBFS) through the same browser capture path used by Local Whisper and the OpenAI-compatible endpoint: the saved device's Windows friendly name is matched to the WebView's audio-input label (after a first permission-priming stream) and the matching device is requested; if the device is missing, unmatched or cannot be opened, capture falls back to the Windows default and tells you once. A missing saved device shows a warning in Voice settings and in Diagnostics; the saved ID stays so a reconnected device is used again. The list refreshes on browser `devicechange` events and before a capture when the saved device's friendly name is not known yet. Permission-denied, no-microphone, busy/unavailable and over-constrained failures are reported with a concrete fix. On non-Windows platforms microphone selection is Windows-only; cloud speech uses the browser's default input.

**Speakers and output test.** Settings → Voice → **Speakers and headphones (speech output)** lists every active Windows render endpoint with its friendly name and marks the Windows default. **Current output** shows the chosen device, or the Windows default. The choice is saved in `voice.output_device_id`. Every provider (Windows voices, Gemini and the OpenAI-compatible endpoint) plays through an audio sink bound to that endpoint, and falls back to the Windows default if it disappears. **Output volume** applies to the speech signal for every provider; it never changes the Windows system volume. **Speak test phrase** (Test the voice) plays the phrase through the chosen output; playback, device and server errors appear next to the button and in Diagnostics. On a desktop where the Windows default output is a monitor or a headphone jack with nothing connected, pick the speakers you can hear.

**Wake word tips.** Wake-word listening uses Local Whisper (`stt_provider = "local"`, the default) or the OpenAI-compatible endpoint (`stt_provider = "openai"`) with the chosen microphone. Choose a phrase with three or more syllables that is not common in normal speech. Wake listening pauses while Sollstice is replying, speaking or capturing. Accuracy depends on your microphone. With the OpenAI-compatible endpoint, each listening pass records a short clip and sends it to the endpoint.

### `shortcuts`

All shortcuts are global (they work while another app has focus). Sollstice installs one Windows low-level keyboard hook (`WH_KEYBOARD_LL`) and never polls. An empty string disables an action.

| Key | Type | Default | Behaviour |
| --- | --- | --- | --- |
| `hold_to_talk` | string | `"Ctrl+Alt"` | Modifier-only chord held to dictate. Sollstice arms after 160 ms; release either modifier to send the transcript. Pressing another key while armed cancels hold and runs that chord instead. |
| `continuous_conversation` | string | `"Ctrl+Win"` | Modifier-only chord tapped (press and release without another key) to start or stop a hands-free conversation. |
| `open_island` | string | `"Ctrl+Alt+Space"` | Toggle the Dynamic Island panel (open or close it); shows the main window when the island is disabled. |
| `interrupt` | string | `"Ctrl+Alt+X"` | Stop Sollstice's speech immediately and cancel the reply in progress. |
| `toggle_mic` | string | `"Ctrl+Alt+Shift+M"` | Toggle the microphone. `Ctrl+Alt+M` is not the default because Microsoft Word and PowerPoint insert a comment with it. |
| `stop_task` | string | `"Ctrl+Alt+Shift+S"` | Stop the current task and end continuous conversation. `Ctrl+Alt+S` is not the default because Word splits the window, OneNote stops playback and Edge DevTools saves all. |
| `open_history` | string | `"Ctrl+Alt+H"` | Open the island's conversation history. |

Settings → Shortcuts shows the live registration status, per-action test buttons (the hook maps the configured chord and reports success without running the action), a recorder (press the keys; modifier-only chords can be captured with "Use held modifiers"), manual input, validation against duplicates and Windows-reserved chords, change/remove/restore-default controls and a restore-all button. Shortcuts are suspended while recording. Known conflicts with common applications are listed next to the affected default (`Ctrl+Alt+M` Word/PowerPoint comment, `Ctrl+Alt+S` Word split/OneNote stop/Edge DevTools, `Ctrl+Alt+H` some editors' replace/help) so you can pick another chord.

In-app shortcuts (fixed): `Ctrl+N` new conversation, `Ctrl+K` command palette, `Ctrl+B` toggle sidebar, `Ctrl+1…6` switch pages (Home, Computer, Memory, Voice, Settings, Plugins), `Ctrl+,` Settings, `Esc` stop the current reply when not typing.

### `overlay`

| Key | Type | Default | Notes |
| --- | --- | --- | --- |
| `enabled` | boolean | `true` | Show the Dynamic Island overlay. When false, the main window is shown instead. |
| `position` | string | `"top-center"` | `top-center`, `top-left`, `top-right`, `bottom-center`, `bottom-left`, `bottom-right` or `center`. |
| `monitor` | string | `"primary"` | `primary`, `cursor`, a zero-based monitor index (`0`, `1`, …) or a monitor name from the list in Settings → Island. Unknown values fall back to the primary monitor. Coordinates are physical pixels, so mixed-DPI layouts stay aligned. |
| `size` | string | `"standard"` | `compact`, `standard` or `large`. Scales the pill (58×40 / 70×46 / 88×58) and the expanded panel (420 / 470 / 540 logical pixels wide, history view +90). |
| `opacity` | integer | `96` | 40–100 (%). |
| `animations` | string | `"full"` | `full`, `subtle` or `off`. Reduced-motion Windows settings are always respected. |
| `always_on_top` | boolean | `true` | Keep the island above other windows. |
| `auto_collapse` | boolean | `true` | Collapse to the pill when the island has been idle for the configured delay. |
| `auto_collapse_seconds` | integer | `8` | 3–60 seconds. |
| `launch_at_startup` | boolean | `false` | Launch Sollstice when you sign in to Windows (current-user Run entry managed by `tauri-plugin-autostart`). |
| `startup_view` | string | `"island"` | `island` starts with the floating pill only (after onboarding); `full` also opens the main window. |

### `memory`

| Key | Type | Default | Notes |
| --- | --- | --- | --- |
| `enabled` | boolean | `true` | Master switch for long-term memory. When off, Sollstice neither recalls nor saves memories, and `remember` / `search_memory` are withheld from the model. |
| `auto_extract` | boolean | `true` | After a normal reply, a local model (the utility model, else the chat model) extracts at most three durable facts the user stated. Small talk, questions, secrets, existing memories and near-duplicates are skipped. Never runs with the cloud provider. |
| `max_injected` | integer | `12` | Maximum memories added to one request (clamped to 2–30). Selection ranks pinned memories first, then relevance (word overlap with your message, category, pin, recency). |
| `track_app_usage` | boolean | `true` | Counts which application is in front when you send a message (process name only, never window titles) to learn your frequent apps. Stored locally in `app_usage` and only added to local Ollama requests, never to cloud requests. |

Memory categories: `fact`, `preference`, `project`, `contact`, `instruction` and `note`. Two memories are treated as duplicates when they match after normalisation or their word sets overlap heavily (Dice similarity ≥ 0.8); an automatic or agent memory may be replaced by a longer, more detailed wording, while user-written and pinned memories are never overwritten by an upsert. Text that looks like a secret (passwords, API keys, tokens, card numbers) is rejected for automatic extraction and for the `remember` tool.

### `tools`

| Key | Type | Default | Notes |
| --- | --- | --- | --- |
| `terminal_enabled` | boolean | `false` | Allows the `run_command` tool. Every command always asks for approval and shows the full command; it runs with `cmd.exe /C` inside your home folder with a 25 s limit. |
| `code_execution_enabled` | boolean | `false` | Allows the `run_code` tool (`powershell`, `python` or `node`, 25 s limit, 20 KB limit). Every snippet always asks for approval and shows the exact code. |

### `plugins`

| Key | Type | Default | Notes |
| --- | --- | --- | --- |
| `plugins` | object | `{}` | Per-plugin state keyed by plugin id: `enabled` (boolean; false for every newly installed plugin), `approved_permissions` (array of approved permission names from `context.read`, `network`, `files`, `system`, `clipboard`; unknown names are dropped), `settings` (object of plugin-defined values, stored as plain text — never put secrets here) and `disabled_tools` (array of tool names the user turned off). A plugin starts only when `enabled` is true and every permission its manifest requests is approved. |
| `mcp_servers` | array | `[]` | Configured MCP servers (up to 20): `id` (2–20 lowercase characters, generated when adding), `name`, `transport` (`stdio` or `http`), `command`, `args` (array, up to 20), `url`, `enabled`, `auth_header` (default `Authorization`), `trust_read_only` (default false; skip approval only for tools the server marks `readOnlyHint: true`), `disabled_tools`. Tokens are **not** stored here: they live in Windows Credential Manager as generic credentials (target `Sollstice:mcp_<id>`) and are deleted when the server is removed or the token is cleared. |

Manage both on the Plugins page (`Ctrl 6`). See [PLUGINS.md](PLUGINS.md) for the manifest, protocol, permissions, limits and MCP setup.

### Tool permission model

- **Always asks (even when privacy confirmations are off):** `delete_path` (one file or one empty folder, permanent), `clipboard_read`, `clipboard_set`, `manage_window` (focus, minimise, restore, maximise, close, move and resize), `run_command` and `run_code`.
- **Auto-Allow Permissions (`privacy.auto_allow_permissions`, off by default):** when on, `tools::gate` approves routine, non-destructive built-in calls without a dialog: `read_file`, `create_folder`, `open_url` and `open_application` when `finder::launch_plan` returns `Installed` (registered apps, Start Menu shortcuts with a verified target). Nothing else is auto-approved: `write_file` (including `append`), `delete_path`, `clipboard_read`, `clipboard_set`, `manage_window`, `run_command`, `run_code` and executables found on disk (`FoundFile`) still ask whenever they need permission; `click`, `scroll`, `drag`, `ui_control`, `type_text` and `press_key` are never auto-approved and keep the `confirm_clicks` / `confirm_typing` switches; every plugin, MCP or unknown tool keeps its dialog; and anything refused by the home-folder, sensitive-location, app or screen restrictions stays refused. Only this routine list is remembered: approving any other action is a one-time decision for that call. Auto-Allow is enforced by the same Rust gate as every other confirmation and never bypasses Windows prompts. Turning it off restores the confirmations above; each run reads the setting when it starts.
- **Asks according to `privacy` confirmations:** `click`, `scroll`, `drag` and `ui_control` actions other than `set_text` (invoke, click, double_click, right_click, focus, select, toggle, expand, collapse) follow `confirm_clicks`; `type_text`, `press_key` and `ui_control` `set_text` follow `confirm_typing`; `open_application` and `open_url` follow `confirm_launch`; `read_file`, `write_file` and `create_folder` follow `confirm_files`, unless Auto-Allow Permissions covers that call (see above). In addition, `open_application` **always** asks when the name resolves to an executable found on disk outside the program folders (Program Files, Windows, ProgramData, `AppData\Local\Programs`, WindowsApps), even when `confirm_launch` is off; the path is canonicalised first, so `..` segments cannot fake that location. Registered applications and Start Menu shortcuts with a verified program target follow `confirm_launch`. Shells, terminals, script hosts, registry tools and installers (`cmd`, PowerShell, Windows Terminal, Registry Editor, `mshta`, `msiexec`, …) are refused under every name, including Start Menu titles, and never reach approval.
- **No approval:** `get_screen_context` (local provider only), `screenshot` (local provider only, needs `allow_screen_capture`; it is how the agent looks at the screen to verify its own actions — never saved, and its picture is scaled for the model (768 px on the long side when `num_ctx` is 8192 or less, otherwise 1280 px) or dropped and replaced by a local vision description when it would overflow the model's context window; its control list is compact, capped at 24 controls, and older context is compacted around the picture while one is attached, keeping only the latest tool-call step in full — the 768 px fit was live-verified in a fresh conversation with default settings, and the fallback stays for long histories or large system-prompt additions), `get_desktop_context` (when context is enabled and, for the cloud provider, shared), `list_open_apps` (shared for the cloud provider), `move_mouse`, `list_directory`, `search_files`, `system_info`, `update_plan`, and `remember` / `search_memory` (when memory is enabled and, for the cloud provider, shared). Unavailable data tools are withheld from the model and refused. Read-only file tools stay inside the home folder (except `search_files`, which searches all accessible local drives and installed applications and returns names and paths only) and skip the sensitive-location blocklist; `delete_path` can never touch it either.
- **Extension tools (plugins and MCP servers):** a plugin tool asks for approval unless the plugin declared `"approval": "none"` **and** the tool name contains no sensitive verb (add, delete, write, run, set, send, open, clear, …); MCP tools always ask unless **Trust read-only tools** is on for that server and the server marked the tool `readOnlyHint: true`. Extension tools are never auto-approved by Auto-Allow Permissions: third-party code keeps its explicit confirmation. Every tool has its own switch on the Plugins page; disabled tools are withheld from the model. Plugins with approved `context.read` are withheld when the cloud provider is selected and `cloud_share_context` is off.
- Denials, timeouts (180 s), closing the dialog, stopping the run and cancelling the chat all resolve to "denied".

## Plugins and MCP servers

- **Plugins** are installed from a folder containing `plugin.json` (Plugins → **Install from folder**) or via **Add example plugin** (`examples/plugin-notes` is bundled). They are copied to `<data dir>/plugins/<id>` and start disabled. Approve permissions one by one and turn the plugin on to start it; turn a permission off to stop it and withhold its tools. Each tool has its own switch, commands have buttons, and typed settings are shown inline. Plugin data lives in `<data dir>/plugin-data/<id>`. Removing a plugin deletes its folder and settings entry but keeps that data folder.
- **MCP servers** are added on the same page as **Local · stdio** (command plus one argument per line) or **Remote · Streamable HTTP** (URL, optional auth header name and token). `Trust read-only tools` is off by default. `Add example MCP server` writes `examples/mcp-word-tools/server.mjs` to `<data dir>/mcp-servers/example-words.mjs` and adds it with command `node` (Node.js must be on `PATH`). Local servers run in `<data dir>/mcp/<id>` (`SOLLSTICE_MCP_DATA`). Removing a server deletes its token and keeps its data folder.
- **Secrets:** Sollstice API keys and MCP tokens never reach plugins or MCP servers, and plugin/MCP credentials never go into `settings.json`. Plugin settings are plain text and must not hold secrets. Removing a plugin or server never deletes files outside Sollstice's own plugin/MCP folders, and uninstalling is confined to `<data dir>/plugins`.

## Changing the Ollama address

- **Same PC, different port:** set `ai.ollama_url` in Settings → AI (for example `http://127.0.0.1:11435`) and press **Test connection**.
- **Another machine on your network:** run Ollama there with `OLLAMA_HOST=0.0.0.0 ollama serve`, make sure the firewall allows it, then set `ai.ollama_url` to `http://<host>:11434`. Settings warns that prompts, screenshots and tool results now leave this PC.

## Data management

- **Export:** Settings → Data & About → **Export to Downloads** calls `export_data_file`, which writes `sollstice-export-<timestamp>.json` to your Downloads folder. It includes conversations, messages with image pixels removed, memories and sanitised settings. It does not include API keys, app statistics or the diagnostic log.
- **Clear:** **Clear all data** removes conversations, messages, memories, action logs, recorded app-usage counts and the error log, then refreshes the UI. Settings, plugins, MCP configuration, plugin data folders, saved API keys and MCP tokens in Windows Credential Manager, models stored by Ollama and files outside Sollstice are kept.
- **Diagnostic log:** Sollstice writes a structured log to `%APPDATA%\dev.sollstice.app\logs\sollstice.log` (1.5 MB per file, three rotated copies). It records startup and shutdown, button presses, failed commands, API errors, plugin failures, voice pipeline events and unexpected exceptions, never API keys or passwords. View, filter and copy it under Settings → Diagnostics → **Activity log**, or press **Open log folder**. It is not part of exports and is not deleted by **Clear all data**.
- **Move to another PC:** stop Sollstice, copy `%APPDATA%\dev.sollstice.app` to the same location on the new PC. Models must be pulled again in Ollama. The `stt/` folder (speech engine and models) can be copied too, or downloaded again from Voice settings.

## Developer environment variables

| Variable | Used by | Purpose |
| --- | --- | --- |
| `TAURI_DEV_HOST` | `vite.config.ts` | Optional host for remote device testing during development. Leave unset for normal local development. |
| `SOLLSTICE_GEMINI_BASE_URL` | Rust backend (testing) | Overrides the Gemini API base URL (default `https://generativelanguage.googleapis.com`). Used to point tests at a local mock server. |
| `SOLLSTICE_ALLOW_INJECTED_KEYS` | Shortcut hook (testing) | Set to `1` to let the keyboard hook react to synthetic (`SendInput`) key events on a test machine. Injected events are ignored by default. |
| `SOLLSTICE_CAPTURE_HIDE_WINDOW` | Rust backend (testing) | Set to `1` to force the capture fallback that briefly hides Sollstice's window instead of using `WDA_EXCLUDEFROMCAPTURE`. Used to test the pre-Windows-10-2004 path on a newer system. |
| `SOLLSTICE_PLUGIN_DATA` | Plugin child processes | Set by Sollstice to `<data dir>/plugin-data/<id>`. Store plugin data here. |
| `SOLLSTICE_PLUGIN_DIR` | Plugin child processes | Set by Sollstice to the installed plugin folder. |
| `SOLLSTICE_MCP_DATA` | Local MCP servers | Set by Sollstice to `<data dir>/mcp/<id>`, which is also the server's working folder. |

No API keys are read from environment variables by Sollstice at runtime. Add `.env` files only for your own scripts; they are git-ignored and never read by the application.
