# Sollstice Mobile — iPhone companion app

**Sollstice Mobile** turns an iPhone into a private remote interface for Sollstice Desktop on Windows. It shows and controls the real Windows desktop, chats with the local Ollama models, and drives the existing Sollstice agent (including its approval gate) from anywhere over Tailscale.

Sollstice Desktop stays the engine: Rust owns Ollama access, the agent loop, tools, approvals, SQLite conversations and desktop input. The iPhone is a native SwiftUI client. There is no cloud relay, no Sollstice account and no second agent on the phone.

> **Status — read this first.** The desktop Mobile Access backend and its **Settings → Mobile Access** page were built and verified live on Windows 11 (119/119 API/WebSocket checks, 14/14 desktop UI checks, and release-binary smoke checks; see [What was tested](#7-what-was-tested)). The iPhone app source is in this repository under `mobile/`. Its SwiftUI target compiles and archives in the **iOS IPA** GitHub Actions workflow on `macos-15` with Xcode 16.4: merged-main run [51667852979](https://github.com/compleksityy/sollstice/actions/runs/51667852979) (commit `3ef5fec`) built an **unsigned** `Sollstice-1.0.0-unsigned.ipa` (1,009,944 bytes, SHA-256 `ebaf134498c5760aa5cb056dde398ecb36631d2d23602e7d4d005bb9f6c33665`, uploaded as artifact `Sollstice-Mobile-IPA`, zip 1,008,826 bytes). That IPA is **not signed and cannot be installed on an iPhone**. **No signed IPA exists yet**: signing needs an Apple Developer team, signing certificate and provisioning profile. No simulator run, physical iPhone test or Tailscale cross-network test has happened.

---

## 1. What it does

| Area | iPhone app behaviour |
| --- | --- |
| **Pairing** | Scan the one-time QR code from Sollstice Desktop → Settings → Mobile Access with the camera, or type the PC address, port and 8-digit code. Codes are single-use, expire after 120 seconds and allow 10 attempts. The new per-device token is stored in the iOS Keychain (`kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly`), never in UserDefaults or files. |
| **Connection** | Works over Tailscale (preferred) or the local network. Shows connecting / connected / offline-retrying / disconnected-by-PC states, keeps retrying with backoff after network drops or PC sleep, and lists the connection status in Settings → Connection. |
| **Desktop streaming** | Live Windows screen over `GET /api/screen` (WebSocket, JPEG frames + JSON metadata). Quality 35–90 %, resolution 640/960/1280/1920 px, 5/10/15/20 fps (adjustable live), display picker for multiple monitors, landscape full-screen mode, pause, automatic reconnection, and clear blocked/error states. Frames are decoded in memory only; nothing is recorded or saved. |
| **Mouse** | Tap = click, double-tap = double-click, long-press = right-click, one-finger drag = move the pointer and (on lift) a real drag-and-drop, two-finger drag = scroll (vertical or horizontal, invertible), pointer sensitivity 0.5×–2.0×. Touch points map through the frame metadata to real Windows pixels, including negative/offset origins on multi-monitor setups. |
| **Keyboard** | On-screen panel with sticky Ctrl / Alt / Shift / Win modifiers, Esc, Tab, Enter, Space, Backspace, Del, Ins, arrows, Home, End, PgUp, PgDn, F1–F12 and common shortcuts (Ctrl+C/V/X/Z/Y/A/S/F, Alt+Tab, Alt+F4, Win+D/E/R, Ctrl+Shift+Esc). A text bar types arbitrary text into the focused Windows app. Text and key events are sent to the paired PC and injected into the focused Windows app. |
| **Windows and apps** | List open windows; switch, minimise, maximise, restore, resize to 72 % or close (with confirmation) through Sollstice's existing window manager. Launch registered Windows applications from the Apps panel. |
| **Chat and models** | Lists the PC's Ollama models, shows connection status and switches the model used on the PC. Streams replies token by token, renders Markdown with fenced code blocks and offline syntax highlighting, copy, read aloud, edit-and-resend, regenerate, timestamps, multiple conversations, rename/delete and default conversation — all against the same SQLite database as Sollstice Desktop. |
| **Agent** | Sends prompts through the desktop's existing agent (same tools, plans and approval gate). Shows tool activity and live task plans, raises inline approval cards (Approve once / Deny) with the exact tool, summary, risk and arguments, and can stop a run. |
| **Desktop + AI coordination** | Real manual clicks, typing, scrolling, key presses, window actions and launches cancel active AI runs on the PC (`mobile:manual_control`), and the Desktop tab shows an "AI is acting — touch or type to take control" pill with a Stop AI button. Pointer movement alone does not cancel. |
| **Voice** | Optional speech-to-text with the iOS Speech framework (on-device recognition when available), live transcript, send-now/cancel, continuous conversation and text-to-speech with `AVSpeechSynthesizer`. The microphone is used only while the voice panel is listening and the UI says so. All AI inference still happens on the PC. |
| **Notifications** | Local notifications for task finished, approval needed, PC disconnected/reconnected and task failure. Each category has a switch in Settings. Notifications are skipped when you are already looking at the chat. |
| **Settings** | Connection, Remote desktop, AI, Privacy, Notifications, Appearance and About sections as requested. |

---

## 2. Architecture

```
┌──────────────────────────── iPhone (Sollstice.app) ───────────────────────────┐
│ SwiftUI views: Chat  Desktop  Activity  Settings  Pairing (QR scanner)        │
│ AppState (connection, chat, events, approvals, plans, notifications)          │
│   ├── APIClient ── HTTP + Bearer token ─────────────┐                         │
│   ├── EventSocket ── ws(s) /api/events ─────────────┤                         │
│   ├── ScreenStreamClient ── ws(s) /api/screen ──────┤   JPEG frames + JSON    │
│   ├── RemoteDesktopController ── input/window/launch┤                         │
│   ├── KeychainStore (device token)                  │                         │
│   └── VoiceController (SFSpeechRecognizer, AVSpeech)│                         │
└─────────────────────────────────────────────────────┼─────────────────────────┘
                                                      │
                          Tailscale tailnet (WireGuard, 100.64.0.0/10)
                          or local Wi-Fi / localhost
                                                      │
┌──────────────────────── Windows PC (Sollstice Desktop, Rust) ─────────────────┐
│ mobile/server.rs   axum 0.8 HTTP + WebSocket server, auth middleware          │
│ mobile/remote.rs   manual input, window management, app launch validation     │
│ mobile/mod.rs      runtime: devices, pairing, tokens, activity, screen feeds  │
│       │ reuses the existing desktop engine                                    │
│       ├── commands::send_chat_inner ── agent loop, plans, tools, approvals   │
│       ├── system.rs ── real mouse/keyboard/windows, monitor capture (JPEG)   │
│       ├── db.rs ── conversations, messages, actions (shared SQLite)          │
│       ├── ollama.rs + settings.rs (model list and selection)                  │
│       └── Tauri events forwarded to the phone (chat:*, task:update, …)       │
│ Settings → Mobile Access (src/components/MobileAccessPanel.tsx)               │
└──────────────────────────────────────────────────────────────────────────────┘
```

### Desktop side (`src-tauri/src/mobile/`)

- **`mod.rs`** — `MobileRuntime`: settings, running server handle, bind address, `mobile.json` (atomic write, device records only, SHA-256 token hashes, never plaintext tokens), in-memory pairing session, per-device activity log, run ownership (`run_id → device_id`), active screen stream records, Tailscale detection, Tauri event forwarding (`chat:*`, `task:update`, `computer:action`, `memory:auto_saved`) and `manual_override()` / cancel-on-revoke helpers.
- **`server.rs`** — axum router, bearer-token middleware, all HTTP routes and both WebSockets. Only `GET /api/ping` and `POST /api/pair` are public. All other routes require `Authorization: Bearer <device token>`; WebSockets accept the same header (the app uses the header, never the query string).
- **`remote.rs`** — validates and executes manual input (`move`, `click`, `double`, `right`, `scroll`, `drag`, `type`, `key`), window actions (`focus`, `minimize`, `restore`, `maximize`, `close`, `move`, `resize`) and registered-app launches through the existing `system.rs` / `finder.rs` functions. It never exposes shell, files, code or arbitrary tool calls.

Pairing, session and authentication rules:

- The 8-digit code is generated in memory, expires after **120 s**, is single-use and locks after 10 wrong attempts. It is displayed with a QR code (`sollstice://pair?host=…&port=…&code=…&v=1`).
- `POST /api/pair` returns a random device token **once**. Disk (`mobile.json`) and logs contain only its SHA-256 hash and a short device id.
- Sessions expire after **30 days without use**; expiry is refreshed on authenticated use.
- Revoking a device deletes its record, immediately rejects its HTTP calls with 401, closes its event and screen sockets, and cancels agent runs it started. **Disconnect all** kicks every socket but keeps the pairings; the app stays disconnected until you tap Reconnect (it does not fight the PC by auto-reconnecting).
- Binding modes: `tailscale` (default; finds the PC's Tailscale IPv4 via the CLI or a `100.64.0.0/10` adapter, with clear errors when Tailscale is missing or signed out), `localhost` (loopback only, for same-PC testing) and `custom` (private IP literals only — public IPs are refused). Public exposure is not supported.
- `Settings → Mobile Access` (desktop) starts/stops/rebinds the server when saved, shows the listening address, Tailscale state, live screen-stream indicator, pair button with QR + countdown, paired devices with revoke and Disconnect all, recent connection activity and security notes.

### iPhone app (`mobile/ios/Sollstice/`)

Pure SwiftUI + Apple frameworks; **no third-party packages** and no package manager needed. The source is tracked in this repository. The Xcode 16 project uses a synchronised folder group, so the Swift files under `mobile/ios/Sollstice/` are part of the target.

| File | Responsibility |
| --- | --- |
| `SollsticeApp.swift` | `@main` entry, owns `AppState` and `RemoteDesktopController`. |
| `Theme.swift` | Sollstice palette (ember `#E8925A` dark / `#C25F2B` light, dark `#0B0C0E`, light `#F4F2ED`), brand mark, haptics, date/size formatting. |
| `Models.swift` | Decodable API and event models, tolerant `JSONValue`, `sollstice://pair` link parser. |
| `APIClient.swift` | Authenticated HTTP client, pairing/ping helpers, error mapping. |
| `Sockets.swift` | `EventSocket` (events + heartbeat, kick detection) and `ScreenStreamClient` (frames, config updates, reconnect backoff). |
| `AppState.swift` | Connection/reconnect policy, pairing, conversations, chat, streaming, approvals, plans, notifications, model switching, preferences. |
| `RemoteDesktopController` (`DesktopView.swift`) | Stream lifecycle, frame decoding, view→desktop mapping, pointer throttling, gestures, drag, scroll, key/text input, window and app actions. |
| `DesktopView.swift` / `DesktopSheets.swift` | Desktop tab, full-screen layout, UIKit touch layer, key panel, type bar, Apps and Windows sheets, remote settings sheet. |
| `ChatView.swift` | Chat list, bubbles, streaming bubble, tool activity, plan card, approval card, composer, conversation sheet, edit sheet, voice panel. |
| `MarkdownView.swift` | Offline Markdown parser and syntax-highlighted code blocks with copy. |
| `ActivityView.swift` | Running tasks (with Interrupt), conversations/tasks, recent PC actions. |
| `SettingsView.swift` | Connection, Remote desktop, AI (with installed model list), Privacy, Notifications, Appearance, About. |
| `RootView.swift` | Root switching, tabs, connection banner, pairing screen, QR scanner (AVFoundation). |
| `VoiceController.swift` | Speech recognition, microphone indicator, speech synthesis, continuous mode. |
| `Notifications.swift` | Local notification permission and delivery. |
| `KeychainStore.swift` | Keychain storage for the paired desktop record and token. |
| `Assets.xcassets` | App icon (1024×1024, no alpha) and accent colour. |
| `Info.plist` | Bundle metadata, camera/microphone/speech/local-network usage strings, ATS (`NSAllowsLocalNetworking` plus CIDR `NSExceptionDomains` for tailnet and private ranges), `sollstice` URL scheme, orientations. |

Preferences (quality, resolution, fps, sensitivity, gestures, theme, haptics, notification switches, default conversation) live in `UserDefaults`. Secrets never do.

---

## 3. Network setup (Tailscale recommended)

Sollstice never asks you to forward ports or expose Ollama/desktop APIs to the internet. HTTP between the iPhone and the PC is plain HTTP **inside** the encrypted Tailscale tailnet (WireGuard). Use Tailscale in public networks; do not use `custom` on untrusted Wi-Fi.

1. Install Tailscale on the Windows PC and sign in.
2. Install Tailscale from the App Store on the iPhone and sign in with the **same** account (same tailnet).
3. In Sollstice Desktop open **Settings → Mobile Access**. The card shows the PC's Tailscale address (`100.x.y.z`). Enable **Allow mobile connections**, leave the network on **Tailscale**, port `48321`, then **Save changes**.
4. If Windows Firewall asks, allow Sollstice on **Private** networks (the Tailscale interface is treated as private). If no prompt appears and the phone cannot connect, add an inbound rule for the Sollstice executable on the Tailscale interface, or run a one-time rule for TCP 48321 restricted to the tailnet interface.
5. Turn on Mobile Access, click **Generate pairing QR code**, then scan it in Sollstice Mobile.

The phone can be on mobile data, another Wi-Fi network or another country: it reaches the PC at its Tailscale address. Tailscale must be connected on both devices; if the PC is asleep or Sollstice Desktop is not running, the app shows "PC offline — retrying" and reconnects when it is back.

**Troubleshooting**

| Symptom | Check |
| --- | --- |
| Mobile Access says Tailscale is not installed / has no address | Install Tailscale on the PC, sign in, and confirm `tailscale ip -4` prints a `100.x` address; then save Mobile Access again. |
| Phone cannot reach the PC | Tailscale connected on the phone; both devices in the same tailnet; Mobile Access address and port match the QR code; Windows Firewall allows Sollstice. |
| 401 / returned to the pairing screen | The device was revoked, expired after 30 days unused, or Mobile Access was turned off/rebound. Generate a new QR code. |
| Screen shows "Streaming paused for security" | Windows is on a UAC, sign-in or lock screen. The stream resumes automatically when it closes. |
| Screen shows "Screen access is turned off on the PC" | Enable **Allow screen capture** in Sollstice Desktop → Settings → Privacy. |
| Pairing code rejected | Codes are single-use and expire after 2 minutes; generate a new code. |

---

## 4. Mobile Access API (protocol 1)

Base URL: `http://<pc-tailscale-ip>:<port>`. JSON bodies and replies; errors are `{ "error": "…" }` with HTTP 400/401/403/404/409/500/503.

| Method | Path | Auth | Purpose |
| --- | --- | --- | --- |
| GET | `/api/ping` | no | Reachability, app version, protocol 1. |
| POST | `/api/pair` | no | `{code, name, platform}` → `{device_id, token, device_name, desktop_name}`. |
| GET | `/api/status` | yes | Desktop, server address, AI provider/model, PC privacy switches, session expiry. |
| GET | `/api/models` | yes | Ollama connection status, installed models, selected model. |
| POST | `/api/model` | yes | `{model}` switches the Ollama model on the PC. |
| GET/POST | `/api/conversations` | yes | List / create (`{title?}`). |
| PATCH | `/api/conversations/{id}` | yes | Rename: `{title}`. |
| DELETE | `/api/conversations/{id}` | yes | Delete conversation (refused while a run is active). |
| GET | `/api/conversations/{id}/messages` | yes | Conversation + messages. |
| POST | `/api/chat` | yes | `{conversation_id?, content, use_tools?, use_screen?}` → starts an agent run. |
| POST | `/api/chat/regenerate` | yes | `{conversation_id, use_tools?}`. |
| POST | `/api/chat/edit` | yes | `{conversation_id, message_id, content, use_tools?}` (deletes the message and all after it, then runs again). |
| POST | `/api/chat/{run_id}/cancel` | yes | Stops a run (own runs; 404 for another phone's run). |
| POST | `/api/approvals/{request_id}` | yes | `{approved: true|false}` (403 if the run belongs to another phone). |
| GET | `/api/activity?limit=60` | yes | Recent action-log records and active runs. |
| GET | `/api/monitors` | yes | Monitor list. |
| GET | `/api/remote/state` | yes | Monitors, open windows, active window, cursor, desktop size. |
| POST | `/api/remote/input` | yes | `move` `{x,y}`, `click` `{x,y,button?,double?}`, `scroll` `{x,y,amount,horizontal?}`, `drag` `{x1,y1,x2,y2,button?,duration_ms?}`, `type` `{text}`, `key` `{key}`. |
| POST | `/api/remote/window` | yes | `{action: focus|minimize|restore|maximize|close|move|resize, match, x?,y?,width?,height?}`. |
| POST | `/api/remote/launch` | yes | `{name}` launches a registered Windows application. |

WebSockets:

- **`/api/events`** — JSON envelopes `{event, payload, at}`. Server sends `mobile:hello`, `mobile:keepalive`, `mobile:pong` and forwarded desktop events: `chat:delta`, `chat:thinking`, `chat:tool_start`, `chat:tool_result`, `chat:notice`, `chat:approval`, `chat:approval_resolved`, `chat:done`, `chat:turn_saved`, `task:update`, `conversations:changed`, `computer:action`, `memory:auto_saved`, `mobile:manual_control`, `mobile:paired`, `mobile:resync`, and `mobile:disconnected` (kick). Client may send `"ping"`.
- **`/api/screen`** — server sends `{"type":"ready"}`, then replies to commands: `{"type":"start"|"config","monitor":null|index,"quality":20-95,"max_width":480-1920,"fps":1-20}` and `{"type":"stop"}`. While streaming it sends a JSON `frame` metadata message followed by a binary JPEG message. Other server messages: `started`, `config`, `stopped`, `blocked` (Windows security screen), `error`.

---

### Streaming transport choice: authenticated WebSocket JPEG instead of WebRTC

WebRTC and JPEG-over-WebSocket were both considered for the Windows → iPhone video path. WebRTC offers compressed video codecs, congestion control and lower bandwidth on weak links, but it requires a native WebRTC package (third-party binary), signaling plus ICE/DTLS-SRTP setup and either TURN or tailnet-aware candidate handling, and its benefit could not be verified here without a Mac and a physical iPhone. The version implemented sends JPEG frames over an authenticated WebSocket (`/api/screen`, encrypted by Tailscale WireGuard on a tailnet) with client-driven `start`/`config`/`stop` commands and per-frame metadata. This keeps latency low for desktop control (each frame is encoded and sent as soon as it is captured, with no long-GOP buffering), adds no third-party dependency, shares the same bearer-token auth, privacy switch and security-screen pause as Mobile Access, and reconnects cleanly. The trade-off is bandwidth: the stream is capped at 20 fps, 1920 px wide and configurable JPEG quality (a few Mbit/s on a typical tailnet), which is fine for occasional remote control but heavier than WebRTC on very slow links. WebRTC could be added later behind the same `/api/screen` command interface; it is not implemented in this version.

## 5. Build and install the iOS app

These steps apply to a clone of this repository. `mobile/` and `.github/workflows/ios-ipa.yml` are tracked; `.gitignore` keeps `mobile/build/`, `*.ipa` and signing artefacts out of git.

### Requirements

- A Mac with **macOS 14 or newer** and **Xcode 16 or newer** (iOS 17+ SDK).
- Optional: XcodeGen (`brew install xcodegen`) only if you want to regenerate the project from `mobile/ios/project.yml`.
- For a signed, installable `.ipa`: an **Apple Developer account** with a team ID. A free personal team in Xcode can sign a development build for your own iPhone (the app expires after 7 days). Ad-hoc/TestFlight/App Store exports need a paid Apple Developer Program membership.
- The iPhone's UDID registered in the developer portal for ad-hoc builds, or a connected device for Xcode development installs.
- A physical iPhone (iOS 17+) for camera/QR, microphone/speech and local network tests.

### Option A — GitHub Actions (no Mac needed locally)

`.github/workflows/ios-ipa.yml` runs on `macos-15` with Xcode 16.4 and uploads the `.ipa` and its SHA-256 as the `Sollstice-Mobile-IPA` artifact (kept for 14 days).

- **Automatic proof builds:** a push that changes `mobile/**` or the workflow runs an **unsigned** build.
- **Manual builds:** Actions → **iOS IPA** → Run workflow; choose `development`, `ad-hoc`, `app-store-connect` or `release-testing` and optionally regenerate the project with XcodeGen. With signing secrets it produces a signed `.ipa`; without them it warns and uploads an unsigned `.ipa` that cannot be installed on an iPhone.
- **Signing secrets** (only needed for signed builds):
  - `APPLE_TEAM_ID` — 10-character team ID.
  - `ASC_API_KEY_ID`, `ASC_API_KEY_ISSUER_ID`, `ASC_API_KEY_BASE64` — an App Store Connect API key (`.p8`, base64-encoded). The workflow maps these to the script's `ASC_KEY_ID` / `ASC_ISSUER_ID` names; when running the script locally you can set either pair.
- **Download:** open the workflow run and download the `Sollstice-Mobile-IPA` artifact.
- **Verified unsigned result (2026-12-24):** merged-main run [51667852979](https://github.com/compleksityy/sollstice/actions/runs/51667852979) on `main` (commit `3ef5fec`) succeeded in about 2 min and uploaded `Sollstice-Mobile-IPA` (artifact ID `17800888621`, zip 1,008,826 bytes; expires 2027-01-07): `Sollstice-1.0.0-unsigned.ipa` (1,009,944 bytes, SHA-256 `ebaf134498c5760aa5cb056dde398ecb36631d2d23602e7d4d005bb9f6c33665`) plus its `.sha256` file. The archive contains `Payload/Sollstice.app` (bundle `com.sollstice.mobile`, version 1.0.0 build 1, minimum iOS 17.0) with **no `_CodeSignature` and no provisioning profile** — it is unsigned and not installable.

### Option B — Build on a Mac

```bash
cd mobile/scripts
# Signed development build (install through Xcode → Devices, or Apple Configurator 2):
DEVELOPMENT_TEAM=YOURTEAMID ./build_ipa.sh --method development --clean

# Ad-hoc build for registered devices:
DEVELOPMENT_TEAM=YOURTEAMID ./build_ipa.sh --method ad-hoc

# App Store Connect / TestFlight export:
DEVELOPMENT_TEAM=YOURTEAMID ./build_ipa.sh --method app-store-connect

# Unsigned archive for inspection only (NOT installable):
./build_ipa.sh --unsigned
```

The script archives `Sollstice` in Release for `generic/platform=iOS`, exports the `.ipa` to `mobile/build/Sollstice-1.0.0.ipa`, verifies the code signature with `codesign`, and prints the SHA-256. The unsigned path creates `mobile/build/Sollstice-1.0.0-unsigned.ipa` and clearly labels it as not installable.

You can also open `mobile/ios/Sollstice.xcodeproj` in Xcode, choose your team under **Signing & Capabilities**, select your iPhone, and press Run. If you prefer a freshly generated project: `cd mobile/ios && xcodegen generate` (uses `project.yml`).

### Signing options and exact requirements

| Option | Needs | Output / install |
| --- | --- | --- |
| Xcode personal team (free) | Apple ID signed into Xcode | Development build for your device; expires in 7 days; re-run from Xcode to renew. |
| Apple Developer Program (paid) | Team ID + development certificate + registered device UDID | `--method development`/`ad-hoc` `.ipa`; install via Xcode **Devices and Simulators**, Apple Configurator 2, or a device-management tool. Development/ad-hoc profiles list each device UDID. |
| TestFlight / App Store | Paid team + App Store Connect API key (CI) or Xcode Organizer | `--method app-store-connect` upload; TestFlight for testers or App Store review. |
| Unsigned | Nothing | **Not installable on an iPhone.** Useful only for inspecting the archive; re-signing still needs a certificate and provisioning profile. |

Bundle identifier: **`com.sollstice.mobile`**. Change it in `project.yml` / `project.pbxproj` (`PRODUCT_BUNDLE_IDENTIFIER`) and in App Store Connect if you use a different team, then regenerate the project. Version is `1.0.0` (build `1`) via `MARKETING_VERSION` / `CURRENT_PROJECT_VERSION`.

### First run on the iPhone

1. Install and open Sollstice. Allow Camera when you choose **Scan pairing QR code**; allow Microphone and Speech only if you use voice; allow Notifications when prompted (or from Settings → Notifications).
2. On the PC: Sollstice Desktop → Settings → Mobile Access → enable, Save, **Generate pairing QR code**.
3. Scan the code. The app pings the PC, redeems the code, saves the device token in the Keychain, loads status/models/conversations and opens Chat.
4. Open **Desktop** → **Start live view**; rotate the phone or tap **Full screen** for landscape.

If pairing succeeds but the PC is unreachable, the app stays paired and shows the reconnecting banner. If the device was revoked, the app clears the Keychain token and returns to pairing with an explanation.

---

## 6. Security and privacy properties

- **No public exposure.** Mobile Access binds only to the Tailscale address (or loopback/a private custom IP). `8.8.8.8` and other public addresses are refused. Ollama itself stays on `127.0.0.1` and is never exposed.
- **Every protected endpoint requires a device token.** `/api/ping` and `/api/pair` are the only unauthenticated routes. Tokens are 256-bit random values shown once; only SHA-256 hashes are persisted. Logs never include tokens, pairing codes or typed text.
- **Pairing is short-lived.** 8 digits, 120 s TTL, one use, 10 attempts, in memory only. QR content includes only the private address, port and one-time code.
- **Revocation is immediate.** Revoked devices get 401, their WebSockets are closed, pending approvals are no longer valid for them, and runs they started are cancelled. Other devices cannot approve (403) or cancel (404) a run owned by another phone.
- **Manual control vs AI.** Remote desktop mouse/keyboard/window/launch actions are the user's own hands and go through `remote.rs` (allow-listed system functions only — no shell, files, code or `/api/tools`). Real input cancels active AI runs. AI actions from mobile chat use the existing approval gate and every desktop Privacy switch; the phone never changes those switches and never auto-approves.
- **Screen privacy.** Streaming requires `privacy.allow_screen_capture` on the PC and the local **Allow screen streaming** switch on the iPhone. Security screens (UAC, sign-in, lock) pause streaming and clear the phone's frame. Frames are JPEGs in memory: never written to disk, Photos or logs.
- **Credential storage.** iPhone: Keychain, this-device-only, after first unlock. PC: `mobile.json` in `%APPDATA%\dev.sollstice.app\` contains device ids, names, timestamps and token hashes only.
- **Transport.** Tailscale provides WireGuard encryption and device authentication at the network layer. On a plain local network, HTTP is not encrypted; use Tailscale when you leave home. The iOS app allows cleartext HTTP only to private and tailnet address ranges: `NSAllowsLocalNetworking` plus `NSExceptionDomains` CIDR entries for `100.64.0.0/10` (Tailscale IPv4), `fd7a:115c:a1e0::/48` (Tailscale IPv6), `127.0.0.0/8`, `10.0.0.0/8`, `172.16.0.0/12` and `192.168.0.0/16` (Apple requires explicit IP/CIDR exceptions for `URLSession` from iOS 17). ATS stays enforced for public hosts; nothing is exposed to the internet.
- **Activity and control.** Connections, pairing, revocations, manual actions, model switches and approvals are recorded in the desktop activity log and visible from both Mobile Access and the Activity tab. **Disconnect all** on the PC closes every phone socket and does not auto-reconnect.

---

## 7. What was tested

### Desktop backend and live Mobile Access (Windows 11, live app, 2026-12-24)

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --lib` (all unit tests, including 12 mobile tests), `npm run typecheck`, `npm run build` — passed.
- Live harness against the running app with real Ollama (`qwen3-vl:2b-instruct-q4_K_M`), real mouse/keyboard/clipboard and real screen capture: **119/119 checks passed**. Covered: ping and protocol; 401 without token; pairing (wrong code, single use, attempt lockout, QR SVG, hash-only storage, no token in logs); events WebSocket hello/pong; models list and switching; streaming chat deltas and saved reply; desktop DB sync; regenerate; edit; cancel; activity; multi-device run ownership (403/404); agent `open_application` approval → Calculator really opened → tool_result → final reply; manual override cancelling an AI run; screen WebSocket delivering real 960×540 JPEG frames of a 1920×1080 monitor with metadata and sequence; config changes; stop; screen-capture-off and Use-screen refusals; pointer moves, clicks, drags, scrolls, typed text, clipboard proof (`123+456` + Enter + Ctrl+C → clipboard `579`), keys/shortcuts (Esc, Tab, arrows, F5, Win+Down); refusals for shell actions, `/api/tools`, bad launches, invalid windows/keys and unauthenticated calls; Disconnect all closing sockets but keeping tokens valid; revoke closing sockets and returning 401; disabling stopping the server and closing the port; re-enabling; Tailscale-missing error text and public-IP refusal.
- Desktop UI via WebView2 CDP: **14/14 checks passed** — Settings → Mobile Access tab, live server status and Tailscale guidance, QR generation (SVG shown, one-time code, countdown), backend pairing session active without token fields, cancel code, draft dirty/revert behaviour, no JS exceptions. Screenshot reviewed for layout.
- Release executable smoke test after rebuilding the bundles (`src-tauri/target/release/sollstice.exe`, bundled frontend): **22/22 API/WebSocket checks** (server on 127.0.0.1:48399, ping/401, pairing code + SVG QR, single-use pairing, status and 8 Ollama models, events hello/pong, real streamed reply saved and shared with desktop, monitor list, real 960×540 JPEG frames, active-stream status, mouse move + Esc, hash-only `mobile.json`, revoke → 401) and **10/10 UI checks** (tab, cards, Tailscale guidance, QR + code + countdown, no token fields, Cancel code, device list update, inline Revoke confirmation, revoke removes device row and returns 401, 0 JS exceptions). MSI/NSIS bundles rebuilt unsigned. See [VERIFICATION.md](VERIFICATION.md) eleventh pass.

### iPhone app

- **CI compile and archive (unsigned), 2026-12-24.** Merged-main run [51667852979](https://github.com/compleksityy/sollstice/actions/runs/51667852979) on `macos-15` with Xcode 16.4 (commit `3ef5fec`) ran `xcodebuild archive` for Release `generic/platform=iOS` and `mobile/scripts/build_ipa.sh --unsigned --clean`, producing the unsigned `Sollstice-1.0.0-unsigned.ipa` described in [Build and install](#5-build-and-install-the-ios-app). The first run ([51665987126](https://github.com/compleksityy/sollstice/actions/runs/51665987126), commit `7074e3e`) found two Swift compiler errors (`Models.swift:294`, `Sockets.swift:89`) and one unused-result warning (`AppState.swift:684`); commit `7ea8c9d` fixed them, and the following runs (branch proof and merged `main`) succeeded with no Swift compiler warnings.
- **Not tested on iPhone.** No simulator run, physical iPhone run, code signing, installation, camera QR pairing, Keychain persistence, live streaming and gestures, keyboard input, voice permissions, local notifications, backgrounding/foregrounding, or Tailscale across mobile data happened. Static checks on Windows (balanced delimiters, plist/XML/JSON validity, project and workflow parsing, bash syntax) preceded the CI compile.

### Not verified at all

- A **signed or installable** `.ipa`, installation on an iPhone, a simulator run, or App Store/TestFlight upload. Only the unsigned inspection `.ipa` from CI exists.
- Physical iPhone flows (launch, QR scan, touch gestures, keyboard, voice, notifications, reconnection UI).
- Real Tailscale cross-network connectivity (home broadband ↔ mobile data); Tailscale is not installed on this PC, so only loopback, error messaging and public-IP refusal were verified.
- PC shutdown/restart while a phone is connected (the reconnect/backoff logic is reasoned from code; network-socket failure handling was exercised only by Disconnect all/revoke and server stop/start).
- Behavior with multiple monitors on the phone's picker (monitor enumeration and single-monitor capture were verified on this single-display PC).

---

## 8. Reliability behaviour

| Event | Desktop | iPhone |
| --- | --- | --- |
| Network interruption | Server stays bound; sockets close and streams are removed. | Event socket reports disconnect → "PC offline — retrying (n)" with backoff up to 15 s; screen stream reconnects separately with its own backoff; reconnect on foreground. |
| PC shutdown / restart | On next launch Mobile Access starts if enabled; devices stay paired. | Retries stop failing and connect again automatically; conversations and models reload; notification "PC reconnected" when away. |
| Sollstice crash / exit | Listener stops; in-flight runs die; data stays in SQLite. | Offline banner, automatic retry. |
| Disconnect all on PC | Kicks all sockets, keeps devices. | Shows "Disconnected by your PC"; **does not auto-reconnect** until Reconnect is tapped. |
| Device revoked | Socket closed, token rejected, runs cancelled. | Next request returns 401 → Keychain token cleared → pairing screen explains why. |
| Expired session (30 days unused) | Device record dropped. | Same as revoked (401 → re-pair). |
| Interrupted AI task | Stop from phone sets the run's cancel flag; manual input cancels all active runs; `chat:done` carries `stopped`/`error`. | Stop button in chat/streaming bubble, Interrupt in Activity, "Manual control paused AI" notice, partial reply refreshed from DB. |
| App backgrounded | — | Screen stream stops and the frame is cleared (no sensitive snapshot in the app switcher); event socket reconnects on return; TTS may continue if allowed. |

---

## 9. Files added or changed for mobile

- Rust: `src-tauri/src/mobile/{mod.rs,server.rs,remote.rs}`, `state.rs` (runtime + shutdown), `lib.rs` (module, init, Tauri commands `mobile_status`, `mobile_pairing_begin`, `mobile_pairing_cancel`, `mobile_device_revoke`, `mobile_disconnect_all`), `commands.rs` (`send_chat_inner`, apply mobile settings), `settings.rs` (`MobileSettings`), `system.rs` (`capture_monitor_raw`), `db.rs` (`delete_message_and_after`), `Cargo.toml` (`axum`, `qrcode`, `sha2`, `image` JPEG feature).
- Desktop UI: `src/components/MobileAccessPanel.tsx`, `src/pages/SettingsPage.tsx`, `src/lib/types.ts`, `docs/settings.example.json`.
- iOS (in this repository under `mobile/`): `mobile/ios/Sollstice/**` (17 Swift files, `Info.plist`, `Assets.xcassets`), `mobile/ios/project.yml`, `mobile/ios/Sollstice.xcodeproj/**`, `mobile/scripts/build_ipa.sh`, `.github/workflows/ios-ipa.yml`.
- Docs (in this repository): `docs/MOBILE.md`, updates to `README.md`, `CHANGELOG.md`, `docs/ARCHITECTURE.md`, `docs/CONFIGURATION.md`, `docs/DEPENDENCIES.md`, `docs/VERIFICATION.md`.

No new runtime dependency was added to the iPhone app.

---

## 10. Manual configuration checklist

1. **Apple signing:** team ID, certificate and (for ad-hoc) registered iPhone UDID; for CI, App Store Connect API key secrets. Without these no installable `.ipa` exists.
2. **Build on macOS:** run `mobile/scripts/build_ipa.sh` from a clone with your Apple team, or add the four Apple secrets and run the **iOS IPA** workflow manually for a signed build; install the signed `.ipa` or run from Xcode on the iPhone. The unsigned CI path already works without a Mac (see [Build and install](#5-build-and-install-the-ios-app)).
3. **Tailscale:** install and sign in on the PC and the iPhone (same tailnet). Not installed on this PC at test time.
4. **Windows Firewall:** allow Sollstice on Private networks / the Tailscale interface for the chosen port (default 48321).
5. **Sollstice Desktop:** Settings → Mobile Access → enable, choose Tailscale, save, and confirm the address shown matches the PC's `100.x` IP.
6. **iPhone permissions:** Camera (QR), Microphone + Speech (voice only), Notifications (optional), Local Network (iOS prompts on first connection).
7. **PC privacy choices:** keep **Allow screen capture** on for live view; review Confirmation prompts and Auto-Allow Permissions — Mobile Access never changes or bypasses them.
8. **First device test:** pair, open Desktop, start streaming, test gestures/keyboard/windows/apps, send a chat with the agent on, approve one action, then test switching to mobile data (Tailscale) and revoking the device from the PC.
