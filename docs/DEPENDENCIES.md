# Dependencies and licences

This page lists direct dependencies as declared in `src-tauri/Cargo.toml` and `package.json`. Transitive dependencies are pinned in `src-tauri/Cargo.lock` and `package-lock.json`; their licences are documented by their respective authors. Licences below describe the upstream project's usual terms. If a licence matters to your use, verify it in the dependency itself before redistribution.

## Rust crates (`src-tauri/Cargo.toml`)

| Crate | Version req. | Licence | Purpose |
| --- | --- | --- | --- |
| `tauri` | 2 (feature `tray-icon`) | MIT OR Apache-2.0 | Desktop shell, IPC, window management, system tray icon and menu. |
| `tauri-plugin-autostart` | 2 | MIT OR Apache-2.0 | Optional launch at Windows sign-in (adds/removes the current-user Run entry). The former `tauri-plugin-global-shortcut` was removed in favour of Sollstice's own `WH_KEYBOARD_LL` hook. |
| `tauri-plugin-single-instance` | 2 | MIT OR Apache-2.0 | Prevents a second Sollstice process (for example from the autostart entry) from starting a second island, keyboard hook and database connection; the second launch focuses the existing windows. |
| `serde` | 1 (derive) | MIT OR Apache-2.0 | Command/settings/event serialisation. |
| `serde_json` | 1 | MIT OR Apache-2.0 | JSON for settings, tool arguments, events and exports. |
| `tokio` | 1 (rt-multi-thread, macros, sync, time, process, fs) | MIT | Async runtime for commands, streaming, tools and the persistent speech helper. Dev-only features `net` and `io-util` support the local mock-server tests. |
| `reqwest` | 0.12 (json, stream, rustls-tls, multipart) | MIT OR Apache-2.0 | Ollama HTTP client, cloud speech requests. Uses rustls, not OpenSSL. |
| `futures-util` | 0.3 | MIT OR Apache-2.0 | Streaming helpers for NDJSON chat chunks. |
| `rusqlite` | 0.37 (bundled) | MIT | SQLite access with a bundled SQLite (no system library needed). SQLite itself is public domain. |
| `chrono` | 0.4 (serde) | MIT OR Apache-2.0 | Timestamps. |
| `uuid` | 1 (v4, serde) | MIT OR Apache-2.0 | Conversation, message, memory, run and request ids. |
| `base64` | 0.22 | MIT OR Apache-2.0 | Screenshot and audio transfer between Rust and the WebView; data-URL parsing. |
| `xcap` | 0.11 | MIT | Monitor enumeration and screen capture. |
| `image` | 0.25 (no default features; `png` and `jpeg`) | MIT OR Apache-2.0 | PNG encoding for captures and previews; JPEG encoding for Mobile Access live screen frames. |
| `axum` | 0.8 (no default features; `http1`, `tokio`, `ws`, `query`, `json`) | MIT | HTTP and WebSocket server for Mobile Access (`/api/*`, `/api/events`, `/api/screen`). |
| `qrcode` | 0.14 (no default features; `svg`) | MIT OR Apache-2.0 | Renders the one-time pairing QR code as SVG in Settings → Mobile Access. |
| `sha2` | 0.10 | MIT OR Apache-2.0 | SHA-256 hashing of device tokens before they are stored in `mobile.json`; pairing codes and typed text are never stored. |
| `open` | 5 | MIT | Opening validated `http(s)` URLs in the default browser. |
| `windows-sys` | 0.61 (Windows only; Foundation, UI_Input_KeyboardAndMouse, UI_WindowsAndMessaging, System_Threading, System_DataExchange, System_Memory, Security_Credentials) | MIT OR Apache-2.0 | Active window, cursor position, simulated mouse/keyboard input, window focus, window listing and management, clipboard access, the low-level keyboard hook and Windows Credential Manager. |
| `tauri-build` | 2 (build dependency) | MIT OR Apache-2.0 | Tauri code generation at build time. |

Target-specific: `windows-sys` is only used under `cfg(windows)`. The Linux/macOS desktop input paths are incomplete in v0.1, so those targets are not supported even though the crate graph would compile with stubs.

## iOS app (in development — local `mobile/ios`, not yet published in this repository)

The iPhone app is not part of this repository yet; its source stays in the local `mobile/ios` folder (ignored by git) until it is published. It uses only Apple SDK frameworks and has no Swift Package or CocoaPods dependency: SwiftUI, UIKit, Foundation, Combine, Security (Keychain), AVFoundation, Speech, UserNotifications and CoreGraphics/ImageIO through UIKit. Xcode 16+ and the iOS 17 SDK are required to build. XcodeGen is optional and only used to regenerate the project from `project.yml`.

## npm packages (`package.json`)

### Runtime dependencies

| Package | Version req. | Licence | Purpose |
| --- | --- | --- | --- |
| `react`, `react-dom` | ^19.3.1 | MIT | Interface rendering. |
| `@tauri-apps/api` | ^2.13.0 | MIT OR Apache-2.0 | `invoke`, `listen` and window APIs. |
| `zustand` | ^5.1.1 | MIT | Application store. |
| `react-markdown` | ^10.1.0 | MIT | Safe Markdown rendering without raw HTML. |
| `remark-gfm` | ^4.0.1 | MIT | Tables, task lists and strikethrough in replies. |
| `lucide-react` | ^1.96.0 | ISC | Icons. |
| `radix-ui` | ^1.9.1 | MIT | Accessible primitives used by shadcn-generated components. |
| `cmdk` | ^1.1.1 | MIT | Command menu primitive. |
| `motion` | ^15.0.3 | MIT | Animation utilities used by generated Magic UI/Aceternity components. |
| `class-variance-authority` | ^0.7.1 | Apache-2.0 | Variant styling for buttons/badges. |
| `clsx` | ^2.1.1 | MIT | Class name joining. |
| `tailwind-merge` | ^3.0.0 | MIT | Tailwind class conflict merging. |
| `@fontsource-variable/inter` | ^5.3.2 | OFL-1.1 (font); MIT (package) | Inter font files. |
| `@fontsource-variable/space-grotesk` | ^5.3.1 | OFL-1.1 (font); MIT (package) | Space Grotesk font files. |
| `@fontsource-variable/jetbrains-mono` | ^5.3.1 | OFL-1.1 (font); MIT (package) | JetBrains Mono font files. |

### Development dependencies

| Package | Version req. | Licence | Purpose |
| --- | --- | --- | --- |
| `vite` | ^8.4.5 | MIT | Frontend dev server and bundler. |
| `@vitejs/plugin-react` | ^6.0.0 | MIT | React support for Vite. |
| `tailwindcss` | ^4.3.5 | MIT | Utility CSS engine. |
| `@tailwindcss/vite` | ^4.3.5 | MIT | Tailwind integration for Vite. |
| `tw-animate-css` | ^1.4.0 | MIT | Animation utility classes used by generated components. |
| `typescript` | ^7.1.2 | Apache-2.0 | Type checking. |
| `@types/react`, `@types/react-dom` | ^19.0.0 | MIT | React type definitions. |
| `@tauri-apps/cli` | ^2.13.1 | MIT OR Apache-2.0 | `tauri dev` and `tauri build`. |

Vendored interface code (shadcn/ui, Magic UI, Aceternity UI, React Bits) is credited in [CREDITS.md](CREDITS.md) and [../NOTICE](../NOTICE).

## External programs and services (not bundled)

| Component | Role | Terms |
| --- | --- | --- |
| [Ollama](https://ollama.com/) | Local model runtime; pulled models are downloaded and stored by Ollama. | Ollama's own licence and model licences. Each model has its own licence (for example Apache-2.0, Llama Community Licence, Gemma Terms). Check the model you download. |
| Windows PowerShell 5.1, System.Speech and Core Audio | Windows audio helper script: lists microphones and speakers, probes microphone levels, and synthesises speech with installed SAPI voices (TTS only; speech recognition uses Local Whisper or an OpenAI-compatible endpoint). | Part of Windows. |
| [Google Gemini TTS API](https://ai.google.dev/gemini-api/docs/speech-generation) | Cloud speech output when the Gemini provider is selected: models `gemini-3.8-flash-lite-tts` and `gemini-3.8-flash-tts` over `v1beta`. Requires the user's own API key from Google AI Studio, stored in Windows Credential Manager. | Google APIs Terms of Service and the Gemini API terms of the user's Google account. |
| Optional OpenAI-compatible speech endpoint | Cloud STT/TTS, only when configured by the user. | The endpoint provider's terms. |
| `xcap`, Win32 APIs, WebView2 | Screen capture, desktop input, rendering. | Covered above or part of Windows. |

## Reproducibility

- `package-lock.json` and `src-tauri/Cargo.lock` are committed so installs resolve the same versions.
- `npm ci` installs exactly the lock file. `cargo build --locked` (used internally by `tauri build` where applicable) respects `Cargo.lock`.
- Node.js 22+ and Rust 1.80+ are required; development used Rust 1.100, Node 26 and npm 11.
- No dependency is fetched at runtime except Ollama models you explicitly download and optional cloud speech requests (Google Gemini or your OpenAI-compatible endpoint).

## Licence hygiene for contributors

1. Prefer MIT, Apache-2.0, BSD, ISC or OFL dependencies.
2. Check the licence of any new UI component before adding it, especially registries that mix free and paid components.
3. Update this file, `NOTICE` and `docs/CREDITS.md` in the same pull request that adds a dependency or vendored component.
4. Do not add a dependency that phones home, collects analytics or requires an account for core functionality.
