# Verification record — v0.1.0

This page records what was actually run and observed for Sollstice v0.1.0, and what was not. It is written to be checkable: commands, environment and results. Do not treat a feature as verified beyond what this page states.

## Environment

- Windows 11 x64, 3840×1080 desktop (two monitors).
- Rust 1.100.0 (MSVC), Node.js 26.8.1, npm 11.19.0.
- Ollama 0.40.25 at `http://127.0.0.1:11434` with 8 local models.
- Selected chat/vision model during testing: `qwen3-vl:2b-instruct-q4_K_M`.
- App data: `%APPDATA%\dev.sollstice.app\` (`settings.json`, `sollstice.db`).
- Date of this pass: 2026-12-23.

## Automated checks

| Command | Result |
| --- | --- |
| `cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check` | Pass (after running `cargo fmt --all`). |
| `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | Pass, 0 warnings. 11 initial lints were fixed. |
| `cargo test --manifest-path src-tauri/Cargo.toml --lib` | Pass: 33 passed, 0 failed in the first pass; 72 passed, 0 failed after the follow-up pass below (39 tests added for shortcuts, overlay geometry, streaming recognition and Gemini TTS). |
| `npm run typecheck` | Pass. |
| `npm run build` | Pass. One Vite warning about a chunk larger than 500 kB (single bundle); not an error. |
| `node -e "JSON.parse(fs.readFileSync('docs/settings.example.json'))"` | Valid JSON; includes `output_device_id` and contains no recognition-confidence setting or speech API key field. |

The workflow in `.github/workflows/ci.yml` runs the same frontend and Rust checks. It was written for this first pass and had not run on GitHub at that time; later pushes to `main` have run it successfully (for example run [51664040635](https://github.com/compleksityy/sollstice/actions/runs/51664040635)).

## Sixteenth pass: voice overhaul, chat/island fixes and iPhone publication (2026-12-24)

This pass closes the gap after the fifteenth pass (microphone picker, 194 tests). It records the work merged after that pass, the merged-main iOS build, current automated checks and the repository sweep. Detailed records follow in the three sections below.

| Work stream | Commit(s) | Evidence and limits |
| --- | --- | --- |
| Voice, audio-device and conversation overhaul | `5a8f39c` | Automated checks passed at the time with 195 tests. Live debug/release checks covered output routing, microphone and output pickers, Local Whisper and a local OpenAI-compatible mock endpoint. Real vendor speech endpoints, human speech through a physical microphone and some UI error paths stayed unverified (detail record below). |
| Fresh context per message; Delete all chats; automatic app/window choice; unclipped Dynamic Island replies | `c921a24` | Automated checks passed at the time with 197 tests. Live checks covered fresh-context requests, Delete all chats (including during streaming), automatic open/close and long-reply/command wrapping. A pending-send delete and a clean multi-window close through the local model were not reproduced live (detail record below). |
| iPhone app source, unsigned iOS workflow and publication | `7074e3e`, `7ea8c9d`, `97970ea`, `3ef5fec` | Merged to `main` at `3ef5fec`. Runs on `main`: **iOS IPA** [51667852979](https://github.com/compleksityy/sollstice/actions/runs/51667852979) succeeded and **CI** [51667852936](https://github.com/compleksityy/sollstice/actions/runs/51667852936) succeeded. The first iOS run failed on two Swift compiler errors, fixed in `7ea8c9d` (detail record below). A signed/installable IPA and physical iPhone/simulator behavior remain unverified. |
| Docs, ignore rules and privacy close-out | close-out commit | README, CHANGELOG, MOBILE and `mobile/README.md` cite the merged-main run and verified artifact. `.gitignore` excludes mobile build output, `*.ipa`, signing artefacts, local settings, databases, `dist/`, `target/`, `node_modules/` and `.freebuff/`. The sweep of 199 tracked files (169 text, 30 binary) found no credentials, private keys, signing artefacts or personal identifiers; five Windows user-path pattern hits are generic placeholders (`you`, `<user>`, `example`). |

### Current automated checks (Windows 11, 2026-12-24)

| Command | Result |
| --- | --- |
| `cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check` | Pass. |
| `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | Pass, 0 warnings. |
| `cargo test --manifest-path src-tauri/Cargo.toml --lib` | Pass: **197 passed, 0 failed, 1 ignored** (198 tests; the ignored test is the opt-in live whole-PC search). |
| `npm run typecheck` | Pass. |
| `npm run build` | Pass (production bundle built in about 0.7 s; existing dynamic-import and chunk-size notices, no error). |
| GitHub Actions **CI**, run [51667852936](https://github.com/compleksityy/sollstice/actions/runs/51667852936) on `main` at `3ef5fec` | Success: Frontend (typecheck and build) and Rust (fmt, clippy, tests). |
| GitHub Actions **iOS IPA**, run [51667852979](https://github.com/compleksityy/sollstice/actions/runs/51667852979) on `main` at `3ef5fec` | Success on `macos-15`, Xcode 16.4 (~2 min): `xcodebuild archive`, unsigned packaging and artifact upload passed; no Swift compiler warnings. Artifact downloaded and checked: **unsigned**, `Sollstice-1.0.0-unsigned.ipa` 1,009,944 bytes, SHA-256 `ebaf134498c5760aa5cb056dde398ecb36631d2d23602e7d4d005bb9f6c33665`. |

This pass ran automated checks and artifact verification only. It did not repeat the live UI, voice, microphone or Ollama scenarios; the three detail records below hold the live evidence and limits for those streams. Signed IPA/Apple signing, physical iPhone/simulator tests and Tailscale over mobile data remain unverified.

## Sixteenth pass detail: iPhone app publication and unsigned iOS CI build (2026-12-24)

The native SwiftUI iPhone app (`mobile/`) and its macOS workflow (`.github/workflows/ios-ipa.yml`) were published on branch `publish-ios-ipa`, merged to `main` at commit `3ef5fec`, and compiled on GitHub Actions. The merged-main workflow produced an **unsigned** inspection `.ipa`. No signed or installable `.ipa` exists, and no physical iPhone or simulator run happened.

### Changes covered

- **Published source and workflow.** `mobile/` has 27 files: 17 Swift sources, `Info.plist`, the asset catalog with a 1024×1024 RGB app icon, the Xcode 16 project and shared scheme, `project.yml`, `README.md` and `scripts/build_ipa.sh`. `.github/workflows/ios-ipa.yml` is tracked. `.gitignore` excludes `mobile/build/`, `*.ipa`, `DerivedData/`, `xcuserdata/`, `*.xcuserstate`, `*.xcarchive`, `*.mobileprovision`, `*.p8`, `*.p12`, `*.cer`, `AuthKey_*.p8`, `mobile.json`, local `settings.json` (except `docs/settings.example.json`), databases, `dist/`, `target/`, `node_modules/` and `.freebuff/`.
- **Workflow trigger and secret scope.** Pushes that change `mobile/**` or the workflow run an unsigned proof build (`FORCE_UNSIGNED` is true on `push`); manual `workflow_dispatch` keeps the export-method, XcodeGen and signed/unsigned choices. Signed builds require all four Apple secrets; the secrets are passed only to the signing-detection, API-key preparation and signed-build steps, not to the whole job. `.gitignore` also excludes `*.xcarchive`, `*.p12` and `*.cer`.
- **Privacy sweep.** Local device names, audio endpoint GUIDs, monitor model and USB identifiers in `docs/VERIFICATION.md` were replaced with generic labels. Rust test fixtures now use `Test-PC`, `Test iPhone`, dummy endpoint GUIDs, generic speaker names and neutral example IPs. The sweep was re-run on the final `main` tree: 199 tracked files (169 text, 30 binary), with no credentials, private keys, signing artefacts or personal identifiers. Five Windows user-path pattern hits are placeholders (`you`, `<user>`, `example`). No `.ipa`, signing, database or local-settings file is tracked.
- **Docs made current.** README, CHANGELOG, MOBILE, ARCHITECTURE, CONFIGURATION, DEPENDENCIES and `mobile/README.md` explain that the app source is published, that CI builds an unsigned `.ipa`, and that signing is still missing.

### Automated checks

| Command / run | Result |
| --- | --- |
| `cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check` | Pass. |
| `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | Pass, 0 warnings. |
| `cargo test --manifest-path src-tauri/Cargo.toml --lib` | Pass: 197 passed, 0 failed, 1 ignored (run after the Rust test fixture renames). |
| `npm run typecheck` and `npm run build` | Pass. |
| `bash -n mobile/scripts/build_ipa.sh` | Pass. |
| Local file checks | `ios-ipa.yml` and `project.yml` parse as YAML; `Info.plist` and the shared scheme parse as XML; asset `Contents.json` files parse as JSON; `git diff --check` clean. |
| GitHub Actions **iOS IPA**, run [51665987126](https://github.com/compleksityy/sollstice/actions/runs/51665987126) (commit `7074e3e`) | **Failed** at the Swift compile step: `Models.swift:294` conditional binding on non-optional `String`; `Sockets.swift:89` optional chaining on already-unwrapped `EventSocket`; warning `AppState.swift:684` unused result. |
| Compile fixes (commit `7ea8c9d`) | `let s = SollsticeFormat.bytes(size)`; `self.handleSocketEnded(socket, error: error)`; `_ = await createConversationIfNeeded()`. |
| GitHub Actions **iOS IPA**, run [51667852979](https://github.com/compleksityy/sollstice/actions/runs/51667852979) (merged `main`, commit `3ef5fec`) | **Success** on `macos-15`, Xcode 16.4, about 2 min. The unsigned archive step and artifact upload step passed; the successful log has no Swift compiler warnings. A branch proof run before the merge also succeeded. |

### Unsigned IPA artifact (downloaded and inspected)

- Artifact: **`Sollstice-Mobile-IPA`** (artifact ID `17800888621`, uploaded 2026-12-24 21:14 UTC, expires 2027-01-07, 14-day retention; API download 1,008,826 bytes). It contains `Sollstice-1.0.0-unsigned.ipa` and `Sollstice-1.0.0-unsigned.ipa.sha256`.
- IPA: **1,009,944 bytes** (`986 KiB`), SHA-256 **`ebaf134498c5760aa5cb056dde398ecb36631d2d23602e7d4d005bb9f6c33665`**; the included `.sha256` file and a local hash match, and `unzip -t` reports no errors.
- Contents: 8 archive entries — two directory entries (`Payload/`, `Payload/Sollstice.app/`) and 6 files under `Payload/Sollstice.app`: the `Sollstice` executable (1,965,032 bytes), `Info.plist`, `PkgInfo`, `Assets.car` (compiled asset catalog) and two app-icon PNGs (`AppIcon60x60@2x.png` 10,048 bytes, `AppIcon76x76@2x~ipad.png` 13,482 bytes). `Info.plist` reports bundle `com.sollstice.mobile`, version `1.0.0` (build `1`), minimum iOS `17.0`, executable `Sollstice`.
- Signing status: **unsigned**. The build ran `mobile/scripts/build_ipa.sh --unsigned --clean` (`CODE_SIGNING_ALLOWED=NO`, `CODE_SIGNING_REQUIRED=NO`, `CODE_SIGN_IDENTITY=""`, `DEVELOPMENT_TEAM=""`). The archive has **zero** `_CodeSignature`, `embedded.mobileprovision`, `CodeResources` or `SC_Info` entries. It cannot be installed on an iPhone.
- `*.ipa` and signing artefacts remain gitignored and are not committed.

### Not verified and remaining blockers

- **Signed/installable IPA.** No Apple Developer team ID, signing certificate, provisioning profile, registered device UDID or App Store Connect API key is configured. The signed workflow path (`xcodebuild -exportArchive`, `codesign` verification) and any App Store Connect/TestFlight upload were not run. Signing needs a paid Apple Developer Program team plus certificate/profile (or a free personal team in Xcode on a Mac for one device, valid 7 days); CI signing additionally needs repository secrets `APPLE_TEAM_ID`, `ASC_API_KEY_ID`, `ASC_API_KEY_ISSUER_ID` and `ASC_API_KEY_BASE64`.
- **iPhone runtime behaviour.** No simulator or physical iPhone run: unverified are install/launch, camera QR pairing, Keychain storage, live screen streaming and gestures, remote keyboard/window/app actions, voice permissions, local notifications, background/foreground reconnection and Tailscale over mobile data.
- **Artifact lifetime.** GitHub keeps the artifact for 14 days; this artifact expires on 2027-01-07. Re-run the **iOS IPA** workflow (push to `mobile/**` or manual dispatch) to produce a new artifact and hash.

## Sixteenth pass detail: fresh context, delete all chats, automatic app/window choice and unclipped island replies (2026-12-24)

This pass made each new user message use a fresh model context, added a sidebar **Delete all chats** action with confirmation, removed the "Ambiguous" and "Several windows match" questions in favour of automatic best-match selection, and fixed Dynamic Island truncation. The live checks ran on the debug build (`src-tauri/target/debug/sollstice.exe`) through the WebView2 CDP port 9223. The user's database and `settings.json` were backed up before testing and restored after each live session: 26 conversations, 242 messages, 21 memories and 90 actions before and after restore, with `ai.ollama_url` back at `http://127.0.0.1:11434` and the saved voice settings unchanged.

### Automated checks

| Command | Result |
| --- | --- |
| `cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check` | Pass. |
| `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | Pass, 0 warnings. |
| `cargo test --manifest-path src-tauri/Cargo.toml --lib` | Pass: 197 passed, 0 failed, 1 ignored. New tests cover fresh context (`a_new_message_starts_with_only_that_message`), prompt guidance (`prompt_tells_the_model_to_choose_apps_and_windows_itself`), automatic window ranking (`window_matching_prefers_the_app_and_picks_the_best_match`), app candidate ranking (`candidate_ranking_picks_the_verified_executable_first`) and delete-all data safety (`delete_all_conversations_keeps_other_data`). |
| `npm run typecheck` | Pass. |
| `npm run build` | Pass. |

### Live verification (debug build)

| Area | Observed |
| --- | --- |
| Fresh context per message | A local Node mock Ollama on `http://127.0.0.1:11439` (temporarily set as `ai.ollama_url`) logged every `/api/chat` request. In a new conversation, the first message was `OLD-CONVERSATION-SECRET: remember this first message.` and the second was `SECOND_MESSAGE_TEST please answer fresh.` The mock log for the second request showed `messages=2 nonSystem=1 roles=system,user lastUser="SECOND_MESSAGE_TEST please answer fresh." oldUserInContext=false`; the first and the long-reply requests showed the same `messages=2` shape. The main window still showed both earlier user messages and replies from the first turn, so earlier chat stays visible and saved while the model gets only the new message and the system prompt. The automatic memory-extraction background calls also sent only the current exchange. |
| Delete all chats | The sidebar button **Delete all chats** was enabled with 27 conversations. It opened the dialog `Delete all chats?` with `All 27 conversations and their messages will be removed from this computer. This cannot be undone. Saved memories, desktop activity and settings are not affected.` and the buttons `Keep chats` and `Delete all chats`. `Keep chats` closed the dialog and kept all 27 conversations. Confirming cleared the sidebar to `CONVERSATIONS 0` with `No conversations yet. Start one above — it stays on this PC.`, disabled the button, returned Home to the greeting, and left the database with 0 conversations and 0 messages; the 21 memories and 90 actions were unchanged. Sending a message after the delete created 1 conversation with 2 messages, re-enabled the button, and produced the same `messages=2` model request. |
| Dynamic Island long reply | The mock streamed a 4,866-character reply in 55-character chunks. While streaming, 36 samples had `scrollTop > 0`; the last streaming sample had `scrollTop=1318`, `clientHeight=340`, `scrollHeight=1658` (gap 0, so the card auto-followed the stream). After completion the reply card held all 4,866 characters including `END-OF-LONG-REPLY-MARKER`, with `clientHeight=340`, `scrollHeight=1677`, `scrollTop=0`, computed `-webkit-line-clamp: none` and `overflow-y: auto`; the island window was 470×547 with the panel bottom 6 px above the window edge. Opening history gave a 560×821 window with the panel bottom 6 px above the edge; the 4,866-character history item had `clamp: none` and included the final marker. The main window also showed the complete reply. |
| Open and close without asking (real Ollama, `qwen3-vl:2b-instruct-q4_K_M`) | `Open Notepad.` in a new chat called `get_desktop_context` and then `open_application` with `notepad`; it did not ask which executable to use, Notepad opened (PID 18140), and the reply reported it opened. `Close Notepad.` showed the approval dialog `ACTION NEEDS YOUR APPROVAL — Change a window — Close the window matching "notepad.exe"` with `MANAGE_WINDOW { "action": "close", "match": "notepad.exe" }`; after **Approve once** the tool reported `Closed window "*Untitled - Notepad" (Notepad.exe)` and no Notepad process remained. `Close PowerShell.` showed `MANAGE_WINDOW { "action": "close", "match": "Windows PowerShell 5.1" }`; after approval it reported closing `Windows PowerShell 5.1` (`WindowsTerminal.exe`). Neither close returned a "Several windows match" error or asked the user to choose a window. |
| Delete all chats during an active reply (after the audit fixes) | On the rebuilt debug build with the mock streaming a long reply, the conversation was streaming; the Memory page was then opened from the sidebar and **Delete all chats** was confirmed (dialog said `All 28 conversations...`). After 1.8 s and again after 5.2 s the sidebar showed 0 conversations and `No conversations yet`, the button was disabled, the Memory page stayed open, there was no Stop or Working control, and no error toast appeared. The database had 0 conversations and 0 messages, with memories 21 and actions 90 unchanged, and the log recorded `Reply stopped by the user after 1 step(s)`. |
| Dynamic Island command line and short work area (after the audit fixes) | With a 218-character prompt, the island `You` line wrapped to 67 px height at 420 px width (`whiteSpace: normal`, `overflow: visible`, `textOverflow: clip`, `scrollWidth == clientWidth`) and showed the full last words of the prompt. History kept the full user text and the full 4,866-character reply with `clamp: none`. In a simulated 560×704 viewport with `--island-max-h: 690px` (the value computed for a short screen), the panel was 690 px tall with `scrollHeight=845`, `overflowY: auto`, panel bottom 11 px above the viewport edge, and after scrolling the panel to its end the footer controls were visible inside the panel (footer 654–683 inside panel 3–693). |
| Delete all chats while `send_chat` is still pending | Attempted live with **Use screen** on (screen capture in flight) and an immediate sidebar click during the rebuild; the sidebar click did not open the dialog while the capture hid the window, so the pending-send timing path was not reproduced live. The backend epoch lock, the store's wait for `pendingSendChat`, and stale-run guards pass fmt, clippy, typecheck and the lib tests; the streaming-delete check above covers the epoch and stale-event path. |
| Multi-window close through the real model | Not reproduced cleanly. Two Paint windows (`mspaint.exe`, both `Untitled - Paint`) were opened. The local 2B model first tried `ui_control` on the wrong app, and when told to use `manage_window` it sent `match: "msedgewebview2.exe"` (it picked a window titled `Hatch` from the desktop context) instead of Paint; that approval was granted by the test script and the next Paint request was denied. The two Paint windows were then closed by the test harness. This is a local-model choice error; the backend ranking of duplicate windows is covered by `window_matching_prefers_the_app_and_picks_the_best_match`. Side effects of the misdirected model calls during these tests (the closed `Hatch` window, an `OpenWith` `Pick an application` dialog and a left-over PowerShell window) were noted and the test-launched windows were closed. |

### Release build (after the audit fixes)

`npm run tauri:build` succeeded without errors after the audit fixes. Outputs (unsigned):

| File | Bytes | SHA-256 |
| --- | --- | --- |
| `src-tauri/target/release/sollstice.exe` | 16,026,624 | `09236fc469674e4afa70bdfdf9f894ded92ba977c4ce5a1dd4c5b0ea8d2fb259` |
| `src-tauri/target/release/bundle/nsis/Sollstice_0.1.0_x64-setup.exe` | 5,114,872 | `1e5cbb7306b18cdb2bbd1e7539b4d69b36acfcf1a942bbdcce4f8f11a3a5989f` |
| `src-tauri/target/release/bundle/msi/Sollstice_0.1.0_x64_en-US.msi` | 6,733,824 | `48aa582d4d584958775adf9b1e4379bc9a8c8e6cce4ef4f797ff549044d45f31` |

## Sixteenth pass detail: voice, audio-device and conversation overhaul (2026-12-24)

This pass removed Windows speech recognition everywhere, made Local Whisper (offline default) and an OpenAI-compatible endpoint the only speech-recognition providers, moved the OpenAI-compatible speech key into Windows Credential Manager, added input and output device pickers with persisted fallback, fixed silent text-to-speech and made its errors visible in Voice settings and Diagnostics, tightened general conversation, and updated the docs, release executable and installers.

### Automated checks

| Command | Result |
| --- | --- |
| `cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check` | Pass. |
| `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | Pass, 0 warnings. |
| `cargo test --manifest-path src-tauri/Cargo.toml --lib` | Pass: 195 passed, 0 failed, 1 ignored. New tests cover OpenAI-compatible speech key storage helpers, output-device payload parsing, settings migration of legacy fields (a saved Windows STT provider becomes `local` and legacy key/confidence fields are removed from the saved file), and the existing voice/agent/tools suites were updated. |
| `npm run typecheck` | Pass. |
| `npm run build` | Pass (same single-chunk warning as before). |
| `node -e "JSON.parse(fs.readFileSync('docs/settings.example.json'))"` | Pass; includes `output_device_id` and has no recognition-confidence field or speech API key field. |
| Repository grep for the removed Windows recognition identifiers, streaming event and helper modes, removed commands and the dropped confidence field | Zero matches in UI, backend, helper script, README and docs. The only remaining legacy literals are the settings migration code/unit tests (they feed a legacy file and assert it is rewritten to `local`) and the removal notes in the changelog and this record. |

### Root causes fixed

- **Silent speech output.** The Windows default render endpoint on the test PC was `Headphones (USB microphone)` (the microphone's USB headphone jack, with nothing connected), so speech played into an endpoint nobody could hear. Test voice also suspended the Gemini `AudioContext` around `setSinkId` and scheduled chunks into it, and several failure paths (non-running context, unexpected `ended`, chunk decode errors) could finish without a visible error. Speech output is now routed to the chosen output device through `AudioContext.setSinkId` (Gemini streaming) or `HTMLAudioElement.setSinkId` (Windows WAV and OpenAI-compatible audio), with automatic fallback to the Windows default; missing/failed contexts, decode errors, sink failures and provider errors are surfaced in the Voice page and recorded for Diagnostics through `record_tts_error`.
- **Windows speech recognition dependency.** Speech-to-text and wake-word passes used a persistent `System.Speech` recognition helper process that was weak on accents, punctuation and technical words. It was removed from the UI, settings, backend, helper script, onboarding, diagnostics and docs; wake passes now use `WhisperCapture` (Local Whisper) or a 4-second `MediaRecorder` clip (OpenAI-compatible endpoint) with the chosen microphone.
- **Plaintext speech key.** The OpenAI-compatible speech key lived in `settings.json`. It now lives only in Windows Credential Manager (`Sollstice:openai_api_key`); `Settings::load` moves a legacy plaintext key there and removes the legacy fields from the saved file. The UI shows only a masked hint (last four characters at most).
- **General conversation.** The system prompt now tells the model to answer ordinary conversation directly without tools and never to suggest destructive actions casually. The `remember` tool description and memory prompt now say to save a memory only when the user asks to remember something or states a durable preference/instruction, not for code answers or general facts.

### Live verification (debug build, rebuilt release build, and a local OpenAI-compatible mock endpoint)

Environment: Windows 11 x64, a USB microphone, 3 active inputs and 5 active outputs (`Headphones (USB microphone)` default, `Digital output (onboard audio)`, `Speakers (USB audio device)`, `Headphones (Wireless microphone)`, `Monitor speakers (HDMI audio)`). A Core Audio `IAudioMeterInformation` sampler measured render-endpoint peaks during playback; Chromium fake-audio capture was used to feed synthesized speech into the microphone path for STT and wake tests.

| Area | Observed |
| --- | --- |
| Helper script | `voice.ps1 -Mode outputs` returned all 5 render endpoints with IDs and the default; `-Mode mics` returned 3 capture endpoints; `-Mode voices` returned 2 SAPI voices; `-Mode tts` synthesized a WAV and reported `requested`, `voice` and `fell_back:false`; `-Mode miccheck` opened the default microphone (`ok:true`, 9 callbacks, 28800 bytes, no re-arm errors). |
| Device pickers | Voice settings showed `Current microphone: Microphone (USB microphone) (Windows default)` and `Current output: Headphones (USB microphone) (Windows default)`. The input list offered Windows default plus all 3 microphones; the output list offered Windows default plus all 5 outputs. Selecting `Speakers (USB audio device)` saved `voice.output_device_id = {0.0.0.00000000}.{example-output}` in `settings.json`. |
| Gemini streaming TTS and routing | With the chosen speakers selected, Test voice (Gemini `gemini-3.8-flash-lite-tts`) created an `AudioContext` in state `running` with `sinkId` equal to the browser's chosen output device and played about 5.5 s; the page showed `Playback finished.` and the island moved `phase-speaking` → `phase-idle`. The Core Audio sampler measured `selected_peak=0.9502`, `default_peak=0.0000`. |
| Windows SAPI TTS, volume and stop | With the output provider set to Local Windows voices, Test voice synthesized a 6.4 s WAV and played it through an `HTMLAudioElement` whose `sinkId` was the chosen speakers; the island showed `phase-speaking` and returned to `phase-idle`; the sampler measured `selected_peak=0.7159`, `default_peak=0.0000`. The output volume slider changed 100% → 80% with the keyboard and saved `volume: 80`. Clicking Stop speaking during playback produced `Playback stopped.`, paused the media element and returned the island to idle. |
| Auto-speak | With auto-speak on, sending `Reply with exactly one short sentence: Auto speak is working.` produced a direct one-sentence answer and the island moved `phase-thinking` → `phase-speaking` (showing the answer) → `phase-idle`; auto-speak was turned off afterwards. |
| Device fallback | With deliberately missing saved input and output IDs, Voice settings showed `(Windows default fallback)` with the saved-device warning for both pickers. Test microphone opened the Windows default `Default - Microphone (USB microphone)` stream and showed the fallback sentence; Test voice played through the Windows default output with `default_peak=0.7034`, `selected_peak=0.0000`, and the saved IDs were kept. Both IDs were cleared afterwards. |
| Missing-provider prompts | Selecting the OpenAI-compatible STT provider with no key showed two alerts (`Speech recognition is not set up yet…` and `The OpenAI-compatible endpoint is not ready…`), disabled the microphone button (`Set up the OpenAI-compatible speech endpoint first`) and disabled wake-word Start with its setup tooltip. Selecting the OpenAI-compatible TTS provider with no key disabled Test voice and showed `Save the OpenAI-compatible speech provider API key above to test this voice.` |
| Key storage and error visibility | Saving a placeholder key in the OpenAI-compatible card showed `Key saved · ••••1234`, cleared the input and wrote nothing to `settings.json` (no `api_key` field in the saved file). With base URL `http://127.0.0.1:9/v1`, Test voice showed `Could not reach the speech provider: error sending request for url (http://127.0.0.1:9/v1/audio/speech)`. Diagnostics then showed `Last speech playback`: `The last spoken reply failed: Could not reach the speech provider…` with the suggested fix. The placeholder key was removed (`No key saved`), the base URL restored and the output provider set back to Gemini; the Gemini key was untouched. |
| Local Whisper STT transcript | With a synthesized speech clip fed through the browser fake-audio input (`Hello Sollstice. Please answer with one short sentence about the ocean.`), the microphone test captured the input and the Voice-page microphone button ran Local Whisper (CUDA): partial transcripts appeared each second, the final transcript was `Hello Sollstice! Please answer with one short sentence about the ocean.` (brand spelling corrected; 306 ms final), and the text landed in the editable transcript box. |
| Wake word without Windows speech recognition | With wake phrase `sollstice`, Start was enabled and showed `Listening for “sollstice”`. A Local Whisper wake pass heard the phrase, auto-sent the remainder (the fake clip looped, so a second pass repeated it) and the chat answered `Hello, Sollstice! The ocean is vast and mysterious…`; clicking Stop ended wake listening and showed `Wake listening is off` with `Last heard: …`. |
| General conversation | With local `qwen3-vl:2b-instruct-q4_K_M`: a three-sentence lighthouse-keeper story was answered directly with no tool call; `Why is the sky blue? Explain in two short sentences.` was answered directly with no tool call; `What is 17 * 23? Answer with just the number.` returned `391` with no tool call. A coding question was answered with code; in the first conversation the model also called `remember` once (repeating an earlier conversation pattern). After the memory prompt/tool wording was tightened, a fresh conversation on the rebuilt release executable answered `Write a Python function that reverses a string. Only show the code.` with `def reverse_string(s): return s[::-1]` in 1 step and no tool call. See the note on the old conversation below. |
| Approval-gated Notepad | With `confirm_launch` temporarily set to true, `Open Notepad.` produced the approval dialog `ACTION NEEDS YOUR APPROVAL — Open an application — Launch “notepad” (Windows app) — EXACT REQUEST · OPEN_APPLICATION { "name": "notepad" }`. Clicking `Approve once` opened Notepad (new process, active window, tool card `Opened notepad`) and the assistant replied that Notepad was opened. `confirm_launch` and the other privacy values were restored afterwards. |
| Diagnostics | Settings → Diagnostics ran live and showed: 2 local Windows voices available (TTS only; recognition uses Local Whisper or an endpoint); microphone input using the Windows default with its name; selected output `Speakers (USB audio device)` with routing note; speech volume 80%; STT provider Local Whisper installed (`large-v3-turbo`); TTS provider Gemini with a saved Credential Manager key; last speech playback; Gemini key saved; OpenAI-compatible speech key not saved. |
| Settings migration | The pre-test settings file and a unit-test fixture with a legacy Windows STT value, confidence field and plaintext speech key field were loaded by the new executables; the saved file was rewritten without the removed confidence or key fields, with `stt_provider: "local"` and a new `output_device_id`. The original user values (Gemini TTS, Local Whisper, wake phrase `jarvis`, volume 100, auto-speak off, default input/output, privacy switches off) were confirmed in the saved file afterwards. |
| OpenAI-compatible endpoint round-trips (local mock) | A local Node mock served `http://127.0.0.1:8799/v1` and required `Authorization: Bearer` with the test key. The OpenAI-compatible key was saved in the Voice page (`Key saved · ••••4242`), and `settings.json` held neither the key nor an `api_key` field. **TTS:** Test voice sent `POST /v1/audio/speech` with valid auth, `model: gpt-4o-mini-tts`, `voice: alloy`, `response_format: mp3` and the 72-character phrase; the mock returned a WAV body (`audio/wav`). Playback finished (page showed `Playback finished.`), and the Core Audio sampler measured `default_peak=0.8946`, `selected_peak=0.0000` (the output picker was on the Windows default at that moment). **STT:** the Voice-page microphone button recorded about 1.4 s and sent `POST /v1/audio/transcriptions` with valid auth and a multipart body containing `model=whisper-1`, the `Sollstice` prompt and a `speech.webm` file part (20,468 bytes); the editable transcript then showed the mock text `Jarvis, say hello from the endpoint.` **Wake word:** with the wake phrase `jarvis`, Start enabled, the 4-second `MediaRecorder` wake pass sent a 53,772-byte clip to the mock endpoint, heard `Jarvis, say hello from the endpoint.`, auto-sent the remainder `say hello from the endpoint`, and the chat replied (`Hello! I'm Sollstice, your AI assistant on the desktop…`). Stop ended wake listening (`Wake listening is off`, `Last heard: “say hello from the endpoint”`), and no more mock requests arrived. The test key was removed (`No key saved`), the base URL was restored to `https://api.openai.com/v1`, STT was set back to Local Whisper and TTS back to Gemini; the Gemini key was untouched. |
| Release build and smoke | `npm run tauri:build` produced `src-tauri/target/release/sollstice.exe` (16,032,256 bytes, SHA-256 `6f22693c5170e386aa1a857a95a593a0968b29bcdaac0c6f9fe34db8c8b3794a`), NSIS `Sollstice_0.1.0_x64-setup.exe` (5,113,143 bytes, SHA-256 `c5803c916f62e246d68b83d515a64e4844b4ebc4f21229784fb6258ca50550aa`) and MSI `Sollstice_0.1.0_x64_en-US.msi` (6,733,824 bytes, SHA-256 `65d32c4cd09b8127eb603a265dcd37d57a350297833504e16cc160353aef1b3a`); all are `NotSigned`. The release executable was launched and smoke-tested: migrated settings loaded, the Voice page rendered Local Whisper, Gemini TTS, microphone/output pickers with current/default names, the OpenAI-compatible key card and `No key saved`; the fresh-conversation coding question above was answered directly in 1 step. |

### Not verified at runtime in this pass

- **A real OpenAI-compatible speech endpoint.** No vendor endpoint key was available. The OpenAI-compatible code paths were verified end to end only against a local mock endpoint (TTS and STT round-trips, bearer auth, multipart fields, and the 4-second wake-word clip described above), together with missing-key setup prompts, key save/mask/remove, an unreachable-endpoint TTS error and its Diagnostics entry. No real vendor endpoint (for example OpenAI, Groq or a local Kokoro/Whisper server) was contacted, so provider-specific audio formats and error response shapes were not tested live.
- **Human speech through a physical microphone.** STT and wake tests used synthesized speech through the browser fake-audio device; the real microphone was only opened by Test microphone (`not testing`/silent room) and the WinMM probe. Accuracy for a person speaking into the physical microphone was not measured in this pass.
- **Global-keyboard interrupt (`Ctrl + Alt + X`) and island Interrupt button.** Stop speaking on the Voice page was verified live; the global shortcut and island Interrupt button were not injected in this pass and rely on the shared interrupt path.
- **Permission-denied and no-microphone browser errors.** The saved-device-vanished fallback was verified live; browser permission-denied/no-device error messages were not re-triggered in this pass.
- **Installing the rebuilt NSIS/MSI packages.** The installers were rebuilt, hashed and checked for signature (`NotSigned`), but were not installed; the release executable was launched directly for the smoke test.
- **Conversation history from older tests.** The first coding question ran in an existing conversation whose history already contained a `remember` tool call and the model imitated it; a fresh conversation with the rebuilt release executable answered directly with no tool call. Old saved conversations are not rewritten.

## Runtime verification in `npm run tauri:dev`

Each item below was observed in the running Tauri window (WebView2) or its process output.

| Area | Verified | How |
| --- | --- | --- |
| Launch | App window opens, loads the interface, registers backend commands, connects the Ollama status pill. | Fresh `npm run tauri:dev` after the final Rust formatting; process log ends at `Running target\debug\sollstice.exe` with no console errors. |
| Onboarding | All four steps render; Ollama auto-detected (v0.40.25, 8 models); selected a model; completing onboarding opens Home and persists `onboarding_complete`. | Viewed step screenshots; UI Automation (UIA) interactions; settings file inspected. |
| Home — welcome | Hero, suggestion cards, composer, trust row and sidebar render; final layout screenshot reviewed at the default 1320×860 window and at the maximized 1920×1028 window. The welcome no longer auto-scrolls on mount, so the brand row at the top is fully visible. | UIA tree and screenshots. The scroll fix was re-checked visually after the change; the screenshot captured immediately on switching to a new conversation shows the hero mid-fade because of the staged BlurFade animation, and the settled screen is complete. |
| Home — chat streaming | Prompt "Reply with one short sentence: hello from local Sollstice." streamed and completed: "Hello from local Sollstice. I'm ready to help you with your tasks." | UIA tree and screenshot; conversation persisted in the sidebar. |
| Approval gate | "Open Notepad for me." produced the blocking dialog showing tool `open_application` and `{"name":"notepad"}`. Deny path not exercised in this pass (covered by unit tests for approval policy and summaries). | UIA tree and screenshot; approved once; tool card reported success; `computer_list_windows` showed a `Notepad.exe` window; after the Store-app launch fix the flow was repeated (Notepad window present, minimized). |
| Memory | Added "Sollstice test memory: my favourite colour is ember." ("Memory saved."), searched "ember" and got 1 result. Deleted through the confirmation dialog. | UIA tree and screenshots; after deletion the fresh Home screen reported "0 memories saved". |
| Computer page | Page renders vision preview (1920×1080, monitor model name), active window (another app), pointer coordinates, quick questions, direct-control sections, transparency panel and activity log entry "Captured <monitor model> (1920×1080) · You · screen capture · just now". | The capture was triggered by the user during the live session, not by this verification pass; reviewed in a window screenshot. This confirms the capture preview and activity log work. |
| Voice page | Page renders local STT/TTS provider badges ("Local TTS", "Local STT", "2 voices"), microphone panel, wake-word panel and provider controls. Clicking "Speak test phrase" switched the control to "Speaking…" and enabled "Stop speaking". | Window screenshot and UIA diff. Audible output and completion were **not** confirmed: the test session was handed back to the user mid-playback. |
| Settings → General | Tabs (AI engine, General, Privacy, Shortcuts, Data & about), profile/appearance section and theme selector render; setup walkthrough section renders. | Screenshot of the live window. |

The test memory was removed. Test conversations ("Open Notepad for me.", "Reply with one short sentence: hello from local Sollstice.") remain in the local development database; a "Hello" conversation was created by the user during the session. Notepad windows opened during the approval test remain open or minimized on the test machine.

## Not verified at runtime (first pass)

These parts exist in the code and are covered only where noted; they were not exercised in the running app in the first pass. Items that were exercised later are marked as verified in the follow-up section below.

- **Screen understanding (vision analysis).** "Analyse screen" and Home's "Use screen" were not run, to avoid sending the user's live game desktop to a model. The capture path itself was exercised by the user (see above).
- **Direct desktop controls.** `move_mouse`, `click`, `type_text`, `press_key` were not sent to the live desktop (they would move the user's pointer and type into whatever is focused). Argument validation and approval policy have unit tests. `open_application` was verified for Notepad as described above.
- **Other applications and links.** `open_url`, Store/desktop app launches beyond Notepad (for example Calculator, Paint) were not exercised at runtime.
- **File tools.** `list_directory`, `read_file`, `write_file` were not run in the app. The home-folder restriction, blocklist and path rules have unit tests in `system.rs`; their end-to-end behaviour in the agent loop was not observed.
- **Memory tools from chat.** `remember` and `search_memory` were tested at the Rust function level, not triggered by the model in a conversation. Context retrieval selection (pinned → relevant → recent) has unit tests.
- **Local speech recognition.** Microphone capture, the 7-second recognition pass, transcript editing, "Send to chat", the push-to-talk global shortcut (`Ctrl+Alt+Space`) and wake-word listening were not exercised. The PowerShell helper has Rust-level tests for its output parsing, not a live microphone run.
- **Speech output.** As above, the UI entered the speaking state but audio was not heard or measured. `Stop speaking`, auto-speak of replies, voice choice and rate changes were not exercised.
- **Cloud speech provider.** The OpenAI-compatible STT/TTS paths were not run against a live endpoint; no key was configured.
- **Settings tabs other than General.** AI engine (including model pull with progress and model delete), Privacy controls, Shortcuts selector, and Data & about (export, clear all, storage sizes) were not opened in the UI in this pass. Their backend commands have unit tests where practical; the screens themselves are unviewed.
- **Command palette and in-app shortcuts.** `Ctrl K`, `Ctrl N`, `Ctrl 1–5` and the shortcut recorder were not exercised (they are implemented and listed in Settings).
- **Light theme.** Only the dark theme was viewed.
- **Conversation management UI actions.** Rename and delete conversation buttons, and conversation search, were not exercised.
- **Image attachments.** Attaching images from the composer was not exercised.
- **Release build.** `npm run tauri:build` was not run in the first pass; no MSI/NSIS installer existed then (historical: Windows x64 NSIS and MSI bundles were produced in the Fourteenth pass). Code signing is not configured.
- **Fresh-clone reproducibility.** Development used the existing `node_modules` and Cargo cache. A clean `npm ci` + `cargo build --locked` on a machine without caches was not performed. The `package-lock.json` and `Cargo.lock` files are committed for this purpose.
- **Cross-platform.** Only Windows was built or run. Linux/macOS desktop control and speech are not implemented in v0.1.
- **CI workflow.** Not run on GitHub yet (see above).
- **One intermittent dev-console warning.** During the session React logged `Each child in a list should have a unique "key" prop… It was passed a child from HomePage` four times in the development terminal. It did not recur when conversations were opened again after the final reload, no broken rendering or lost data was seen, and it does not appear in production builds (React strips the warning in production). The cause was not identified before the pass ended; it is recorded here as an open item.

## Known limitations

See "Project status" and the short limitation list in the [README](../README.md#project-status); the full detailed limitation list is in the appendix at the end of this page. Current main limitations: Windows-only desktop control and speech; one agent loop with sequential tools; manual captures (Computer page **Capture**/**Analyse**, chat **Use screen**) use the primary display only, while automatic observation and the agent's `screenshot` tool use the monitor with the active window (unit-tested only, not verified live); transcript-based wake word; opt-in context elements are capped at 25 controls and `ui_control` acts on individual UI Automation controls (no OCR, no full tree navigator); cloud AI is an optional OpenAI-compatible provider tested against a local mock only; Windows x64 NSIS and MSI bundles are produced (Fourteenth pass) but unsigned, and no auto-updater is configured. The first-pass "not exercised" list above is a historical record; later passes closed several items (for example UI Automation, live file tools, screenshot analysis and part of desktop control) — see the later sections, especially the Fourteenth pass.

## Follow-up pass: Dynamic Island, Gemini TTS and global shortcuts (2026-12-23)

This pass added the Dynamic Island overlay, Google Gemini TTS, the configurable low-level keyboard hook, the streaming speech helper and the related Settings pages. It ran on the same Windows 11 machine (Rust 1.100, Node 26.8.1, two 1920×1080 displays at 100% scale) with `npm run tauri:dev` started as `SOLLSTICE_ALLOW_INJECTED_KEYS=1 SOLLSTICE_GEMINI_BASE_URL=http://127.0.0.1:8787 npm run tauri:dev`; a local mock Gemini server (SSE streaming + unary JSON, kept outside the repository during testing) was running on port 8787. Onboarding was already complete from the first pass.

**Environment note.** Partway through this pass the user started a fullscreen game on the primary display and kept other applications on the second display. The game repeatedly took foreground focus, which made foreground clicks, scrolling and typing in the main window unreliable, and it moved the Sollstice window to the second display. Synthetic key presses (especially the Windows key for the `Ctrl+Win` tap) would have been delivered to the user's game, so hook-level input tests were stopped. Read-only UI Automation reads and background `Invoke` calls on the always-on-top island stayed reliable and were used where possible.

### Verified in this pass

| Area | Verified | How |
| --- | --- | --- |
| Automated checks | `cargo fmt --all -- --check` pass; `cargo clippy --all-targets -- -D warnings` pass (6 lints fixed); `cargo test --lib` 72 passed, 0 failed; `npm run typecheck` pass; `npm run build` pass (single-bundle chunk-size warning only); `docs/settings.example.json` parses and matches the new settings shape. | Commands run after the final edits (see "Post-audit fixes" below for what changed after the first green run). |
| Overlay window and collapsed pill | The `overlay` window exists as a separate always-on-top window titled "Sollstice Island", 70×46 px at (925, 8) — top centre of the 1920×1080 primary display. The Sollstice mark and status dot were visible, drawn above a running fullscreen game. UIA exposed the collapsed button "Open Sollstice island. Ready". | `computer_list_windows`, window screenshot, desktop screenshot. |
| Expand, auto-expand, auto-collapse | UIA Invoke on the pill expanded the window to 470×214 px showing the header (Sollstice, Ready, MIC OFF, history, open main window, collapse), the conversation context ("You: hello / Hello! How can I help you today?"), Talk and Continuous buttons and the hint "Ctrl + Alt hold · Ctrl + Win continuous". After the idle delay the island collapsed by itself to 70×46; this was seen repeatedly. | Window screenshots and UIA trees before/after; `window_bounds` in the island state responses. |
| Island → main window | The island's "Open the full Sollstice window" button showed the main window "Sollstice" (1322×862), which had been hidden at startup. The main window footer showed "Ctrl + Alt hold to talk". | `computer_list_windows` before (island only) and after (island + Sollstice), main-window UIA tree. |
| Error state on the island | After an empty recognition the island showed the error banner "No speech was recognised. Speak while Sollstice is listening, then pause or release." with Open Sollstice and Dismiss, the status changed to "Something went wrong", the collapsed pill showed a red dot, and the island collapsed after the error delay. | UIA tree and screenshot. The UIA click on "Dismiss" was delivered as a posted click and did not clear the banner; dismissing with a real pointer was not tested. |
| Voice page | The rewritten Voice page renders in the main window: Dictation switch, streaming transcript box, wake-word card, speech recognition provider, VAD sliders (0.70 s, 0.25, 15 s), local TTS provider, installed voice (Microsoft Zira Desktop · en-US · female), rate/volume, Google Gemini TTS card ("No key saved yet", key field, Save key securely, Credential Manager note), OpenAI-compatible card, test-phrase card, auto-speak switch and voice-only mode switch. | UIA tree (173 elements) and screenshot. |
| Gemini key storage in the UI | With the key field filled via UIA ValuePattern and a real click on **Save key securely**, the card changed to "Key saved · ••••-key" with the note that the key is stored in Windows Credential Manager (credential "Sitem", user "gemini_api_key", under the earlier name; the target is now `Sollstice:gemini_api_key`), a **Remove key** button and a **Replace key** field. `cmdkey /list` showed `Target: LegacyGeneric:target=Sitem`, `Type: Generic`, `User: gemini_api_key`, `Local machine persistence`. The string `AIza` did not appear in the app data `settings.json` after saving. | Screenshot; `cmdkey /list`; grep of `settings.json`. The key saved for the test was the deliberately invalid value `AIza-invalid-key`. |
| Live Gemini endpoint reachability | `curl` POST to `https://generativelanguage.googleapis.com/v1beta/models/gemini-3.8-flash-lite-tts:generateContent` with the test key returned HTTP 400 in under a second: `"API key not valid. Please pass a valid API key."` with reason `API_KEY_INVALID`. The Rust `gemini_detail` mapper turns exactly this body into the actionable "Gemini rejected the API key… create one at aistudio.google.com/api-keys" message (unit test `error_messages_are_actionable`, and `gemini_unary_maps_invalid_key_error` against the local mock). | `curl`, unit tests. |
| Gemini request/response handling (backend) | `gemini_unary_round_trip_against_mock_server` performs a real HTTP round trip to a loopback listener: checks `POST /v1beta/models/gemini-3.8-flash-tts:generateContent HTTP/1.1`, header `x-goog-api-key`, body `text`, `voice`, absence of `responseFormat` for unary calls, and the decoded base64 WAV. `gemini_tts_body_uses_current_model_schema_and_audio_format` checks the streaming body (`responseModalities: ["AUDIO"]`, `speechConfig.voiceConfig.voice`, `responseFormat.audio {AUDIO_L16, 24000}`, `speech_metadata.style` with pace hint, no deprecated `prebuiltVoiceConfig`). `sse_decoder_handles_split_chunks_and_multiline_events`, `sse_event_extracts_base64_pcm_and_errors` and `pcm_is_wrapped_in_a_valid_wav_header` cover SSE framing, base64 PCM extraction, error events and WAV wrapping. `gemini_models_are_current_not_deprecated` checks the two 3.8 models and 30 voices. | `cargo test --lib voice::tests` (13 passed). |
| Island history/context rendering | The island rendered the active conversation and a "hello 2 messages" history toggle inside the panel; the error panel listed recent messages. | Island screenshots and UIA trees. |
| Shortcut engine logic | Unit tests in `shortcuts.rs` cover: hold arming at 160 ms and release-ends-hold, release before arming cancels, third key cancels hold and runs the chord, extra modifier marks a chord dirty, modifier-only tap detection (`Ctrl+Win`), chord key-down completion, stale-key pruning via the injected `GetAsyncKeyState` function, watchdog finishing a missed Win key-up, injected events ignored by default, suspend mode, parser/key-name round trips, validation (duplicates, missing modifier, reserved chords), default conflict documentation, and accelerator lookup. | `cargo test --lib shortcuts` (part of the 72 passing tests). |
| Overlay geometry logic | Unit tests in `overlay.rs` cover collapsed and expanded rectangles for each size and every position, centring, work-area clamping, monitor selection fallback, history height and DPI scaling. | `cargo test --lib overlay`. |

### Post-audit fixes (after the first green run, not re-run in the live app)

A review of the finished work found several issues that were fixed without needing the UI. These fixes were checked by compile, clippy and unit tests only; the app was not started again afterwards, so none of them has been re-observed in the running app.

- **Re-enabling the island now shows it.** `overlay::apply_config` used to reposition the hidden overlay when `overlay.enabled` was turned back on. It now marks the island visible and calls `window.show()` again (once onboarding is complete).
- **Single-instance guard.** `tauri-plugin-single-instance` is registered first; a second launch (for example from the autostart entry) calls `overlay::focus_existing` to show the existing island/main window instead of starting a second process, hook and database connection. The plugin compiles and is registered; a real second launch was not tried.
- **Gemini speech can no longer stick on "Speaking".** The store now listens for `tts:cancelled`, arms a completion watchdog based on the scheduled audio end time (>2.5 s margin) and finishes the utterance if the Web Audio context is not running when `tts:done` arrives. None of this was exercised against a live or mock stream in the UI.
- **Continuous conversation keeps going** when a reply produces no speakable text or TTS is off: after `speakText` resolves without starting playback, the store schedules the next listen.
- **Benign "no speech" is a calm notice**, not a red error: `IslandState.notice` is shown in a neutral banner (dismissible) and the island header stays "Ready"; the partial-transcript phase now stays `listening` until finalising, and a leftover final transcript is dropped if continuous mode was switched off meanwhile.
- **Hook robustness and cleanup.** The watchdog now prunes consumed chord keys whose key-up was missed (`suppress.retain(...)` with a new unit test `missed_key_up_does_not_leave_a_chord_key_swallowed`), so the next press is not eaten; dead code in `shortcuts.rs`, `stt.rs` and `secrets.rs` was removed; monitor selection also accepts a monitor name.
- **Voice page stale-save fix.** `patchVoice` reads the latest settings from the store at call time instead of the render closure.
- **Documentation corrections.** The hook's key-consumption behaviour, `island:control` action names, island action names, validation rules and monitor options in `docs/ARCHITECTURE.md`, `SECURITY.md`, `docs/CONFIGURATION.md` and `docs/DEPENDENCIES.md` now match the code.

Remaining known gaps from the review that were deliberately not changed: `src/store.ts` and `voice.rs` remain large single files; the removed Windows speech helper had no extra noise suppression beyond Windows defaults (the cloud recorder uses `echoCancellation`, `noiseSuppression` and `autoGainControl`); some CSS rules for the island's animation setting are duplicated.

### Not verified at runtime in this pass (before the post-audit fixes)

- **Global shortcuts with real key presses.** The hook was installed and running in the dev app, but no real or synthetic key sequence was sent through it: the fullscreen game held foreground, so synthetic keys (above all the Windows key) would have gone to the game. Hold-to-talk arming/release, the `Ctrl+Win` continuous tap, chord shortcuts in other applications, interrupt (`Ctrl+Alt+X`), the injected-key test mode and the `island:control` handlers are covered by engine unit tests only. The Settings → Shortcuts screen (status badges, recorder, "Use held modifiers", test buttons, conflict list) was typechecked and built but not viewed in the running app.
- **Settings → Island screen and overlay reconfiguration.** The tab was not opened in this pass. Changing position, display, size, opacity, animations, always-on-top, auto-collapse delay and startup view through `overlay_apply` was not exercised; multi-monitor switching, non-100% DPI scaling and bottom/left/right placements are verified by geometry unit tests only. Only the default top-centre, standard size, 100% scale, primary monitor was seen live.
- **Gemini streaming playback end-to-end.** The mock server and `SOLLSTICE_GEMINI_BASE_URL` were ready, but the speech output provider switch could not be completed in the main window because the game kept taking foreground focus mid-interaction. As a result these were not exercised in the running app: the mock SSE stream consumed by `stream_gemini_speech`, `tts:begin/chunk/done` events, the Web Audio queue and `playbackRate`/gain from speed/volume, the Gemini test phrase (`gemini_speak` unary path), auto-speak and voice-only replies, the speaking indicator, and interrupting mid-speech with the island Stop button or `Ctrl+Alt+X`. No valid Gemini API key was available, so live synthesis was not heard or measured. The backend request bodies, SSE decoding, PCM extraction, WAV wrapping, error text and unary HTTP round trip are covered by unit and mock tests as listed above.
- **Human speech through the microphone.** The live speech engine started from the island, but no person spoke to it during the test. Recognition accuracy for a real microphone, the VAD thresholds, auto-send of a non-empty transcript, continuous conversation (reply → speak → listen again) and hold-to-talk are not verified end-to-end. The browser-side OpenAI-compatible recorder was not exercised either.
- **Island buttons beyond Talk, open-main, expand/collapse and history rendering.** Stop, Interrupt, Send now, Continuous, New conversation, the header history toggle and the collapse chevron were rendered but not clicked in this pass. Auto-expand on thinking/speaking/executing phases was not observed live (only idle → listening → error and idle auto-collapse were).
- **Tray, close-to-hide, quit and autostart.** The tray icon/menu actions (Show Sollstice Island, Open Sollstice, Quit), closing the main window to hide it, `quit_app`, the autostart toggle writing/removing the Windows Run entry, and `startup_view = "full"` were not exercised. `tauri-plugin-autostart` compiles and is registered.
- **Release build.** `npm run tauri:build` was not run in this pass either.
- **First-pass gaps that remain open.** Vision analysis of a screenshot, pointer/keyboard control, file tools, wake word, image attachments, light theme, data export/clear, model pull/delete and the intermittent React "unique key" dev warning were not revisited in this pass.

## Third pass: autonomy, context and intelligence (2026-12-23)

This pass added desktop context, task plans and multi-step autonomy, long-term memory extraction/scoring/dedupe, the expanded 24-tool catalog with always-ask permissions, the optional OpenAI-compatible cloud provider, self-diagnostics and the Settings → Intelligence and Settings → Diagnostics pages. **It was checked with automated tests and builds only; the app was not started again in this pass.** The same Windows 11 machine and Ollama installation were used; the date is 2026-12-23.

### Automated checks

| Command | Result |
| --- | --- |
| `cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check` | Pass. |
| `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | Pass, 0 warnings. |
| `cargo test --manifest-path src-tauri/Cargo.toml --lib` | Pass: 103 passed, 0 failed (31 more tests than the 72 of the previous pass). |
| `npm run typecheck` | Pass. |
| `npm run build` | Pass. Same Vite warnings as before (single bundle over 500 kB; two ineffective dynamic-import notes); no errors. |
| `node -e "JSON.parse(fs.readFileSync('docs/settings.example.json'))"` | Pass; the example contains the `memory` and `tools` sections and 18 `ai` keys. |

### What the new tests cover

- **Settings** (`settings::tests`): new defaults (local provider, context on, apps on, elements off, cloud sharing off, memory on, auto extract on, max_injected 12, terminal and code off), sanitising, redaction, and an old settings file without the new fields still loading.
- **Memory** (`memory::tests`, `db::tests`): normalisation and duplicate detection (Dice ≥ 0.8), secret detection, small-talk skipping, extraction JSON parsing (fenced output, bad candidates filtered, maximum three, category normalisation), relevance scoring (query overlap, pin, category, recency), upsert merge behaviour (reworded memory merges and longer automatic wording replaces shorter; user-written memory is never overwritten), the `instruction` category, the 200-entry error-log cap and app-usage counts (case-insensitive, cleared by Clear all data).
- **Plans** (`plan::tests`): status normalisation and title cleanup, only one step in progress, invalid plans rejected (missing steps, over 12 steps, missing titles), goal kept when omitted, completion requires all steps finished, failed-step status and the summary string. The step reminder injected into the prompt is not covered by a test.
- **Context** (`context::tests`): element JSON parsing (single object and array), prompt block formatting with switches respected, Sollstice's own window not reported as active. The PowerShell UI Automation script itself was **not executed** by these tests. The element cache is keyed by the active window title in code, but it has no unit test.
- **Command runner** (`system::tests`): `run_process` was run with a `cmd.exe /C` loop that prints about 172 KB; it finished with exit code 0 within the timeout and returned output capped at 32,000 bytes, showing that the pipes are drained instead of deadlocking. The timeout/process-tree kill path was not triggered by a test.
- **Tools** (`tools::tests`): 24 catalog entries match the model definitions and permission model; always-ask tools ask even with every privacy confirmation off; `run_command`/`run_code` are withheld and refused while switched off; approval summaries show the exact command, code, path, clipboard text or window query; `update_plan` and `system_info` execute; `remember`/`search_memory` work; `create_folder`, `search_files` and `delete_path` were executed through the tool dispatcher against a uniquely named folder in the user's temp directory (created, found, non-empty folder refused, single file deleted, empty folder deleted, path outside the home folder refused, Sollstice data folder refused by a `create_folder` call inside a temporary data directory); unknown tools and bad arguments fail cleanly.
- **Provider privacy gating** (`tools::tests`): with the cloud provider selected and both sharing switches off, `get_desktop_context`, `list_open_apps`, `get_screen_context`, `remember` and `search_memory` are absent from the model definitions, shown as off in the catalog, and refused by `execute`; turning on each sharing switch re-enables only the matching tools; memory off withholds `remember`/`search_memory`; context off withholds `get_desktop_context`.
- **Cloud provider** (`cloud::tests`): OpenAI message mapping (roles, tool results, paired tool-call ids), SSE payload parsing and error mapping, merged streamed tool-call arguments, a `check_connection` round trip against a local mock server returning 404 on `/models` (reported as `NoModelList`, not as connected), and a mock streaming round trip (`chat_stream` streamed `content`, assembled a `tool_call` with parsed JSON arguments and read `usage`). No request went to a live vendor endpoint.
- **Diagnostics** (`diagnostics::tests`): overall status takes the worst check, tool-failure summaries from the error log, and the context/memory checks reflecting settings, including the cloud-provider memory message that says automatic extraction is paused and states whether memories are shared. The live checks (Ollama models, cloud endpoint, speech status, shortcut hook, overlay window, data folder) were **not run** in this pass.
- **Agent and UI state:** agent history/prompt tests still pass; frontend state for plans, context, diagnostics and the new events was typechecked and built, not exercised in a WebView.

### Not verified at runtime in this pass

- **Every new or changed screen:** the Settings → Intelligence tab (context switches, **Preview context**, memory controls, tool permissions), Settings → Diagnostics page, the AI provider card (cloud URL/model, key save/remove, sharing switches) and background utility model selector, the Home local/internet badge, context chip and task-plan card, the Dynamic Island plan checklist and the automatic-save notice. All compiled and built; none was opened in the running app.
- **`scripts/context.ps1` against a live foreground app.** The script was neither run by a test nor previewed from Settings. Active app and window reading through `get_desktop_context` and the `get_desktop_context` Tauri command were not called in the running app.
- **The other new tools in the live app:** `get_desktop_context`, `list_open_apps`, `manage_window`, `clipboard_read`, `clipboard_set`, `run_command`, `run_code` were not invoked from a chat. `get_desktop_context`, `list_open_apps`, `run_command` and `run_code` have refusal tests; `manage_window`, clipboard and the command/code execution paths have approval-policy tests only (the shared `run_process` helper was exercised directly as noted above); `run_code` was not executed in any language.
- **A live agent plan.** No chat was run, so `update_plan` interception, `task:update` events, the plan reminder between steps, error recovery and the unfinished-steps notice were not observed with a model. Only the Rust plan validation and prompt helpers have tests.
- **Automatic memory extraction with a model.** `memory::extract` was not called against Ollama in this pass; only parsing, filtering and scoring were tested. `memory:auto_saved` was not observed in the UI.
- **Cloud provider end to end.** No cloud API key was configured and no live provider was contacted; key storage in Windows Credential Manager (`cloud_api_key`), Settings key save/remove, provider switching in a chat, the cloud connection diagnostic and cloud privacy gating in a real request were not exercised. The streaming/tool-call client itself passed the local mock test above.
- **Diagnostics in the app.** `run_diagnostics` was not invoked from the UI; the report rendering and the banner/group badges were not viewed.
- **After the audit.** The fixes for the cloud privacy bypass (shared `tool_block_reason` gating in tool definitions, catalog and execution), the Home cloud banner/footer/Use-screen/attachment state, the cloud diagnostics messages, the `/models` 404 handling, the window-keyed context cache and the pipe-draining command runner were checked by fmt, clippy, the 103 unit tests, typecheck and production build only. They were **not** viewed or exercised in the running app.
- **Performance.** No idle CPU, memory or network measurement was taken; the changes that avoid polling, screenshot re-encoding, repeated `/api/show` calls and duplicate context script runs are design choices verified by reading code, not by profiling.
- **Earlier-pass gaps.** Everything listed under the first and second passes above and not marked verified remains unverified.

## Fourth pass: plugins, extensions and MCP ecosystem (2026-12-23)

This pass added the plugin system (protocol 1), the MCP client (stdio and Streamable HTTP), the Plugins page, the extension approval path, the bundled example plugin and example MCP server, the Diagnostics Plugins check and the developer documentation. **It was checked with automated tests and builds only; the app was not started again in this pass.** Same Windows 11 machine, Node 26 and Rust 1.100 as before.

### Automated checks

| Command | Result |
| --- | --- |
| `cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check` | Pass. |
| `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | Pass, 0 warnings. |
| `cargo test --manifest-path src-tauri/Cargo.toml --lib` | Pass: 124 passed, 0 failed (21 more tests than the 103 of the previous pass). |
| `npm run typecheck` | Pass. |
| `npm run build` | Pass. Same Vite warnings as before (bundle over 500 kB; two ineffective dynamic-import notes); no errors. |
| `node -e "JSON.parse(fs.readFileSync('docs/settings.example.json'))"` | Pass; the example contains the `plugins` section. |

### What the new tests cover

- **Manifest and protocol validation** (`plugins::tests`): the bundled manifest validates; wrong `protocol`, a newer `min_sollstice_version`, an unknown permission, an invalid id and an empty entry command are refused. Discovery parsing drops invalid or duplicate tool names, defaults undeclared or `policy` approval to `always`, drops invalid setting keys and empty selects, and keeps select defaults inside their options.
- **Settings schema and values:** `validate_setting_value` rejects wrong types and values outside `select` options; `merged_settings` overlays stored values on defaults, falls back on invalid stored values and drops unknown keys. `plugins::tests::tool_approval_cannot_be_weakened_by_declaration` confirms `none` is kept only for harmless names and forced to `always` for `add_note`, `delete_file`, `set_clipboard` and `run_task`, and for camelCase or upper-case spellings such as `deleteFile`, `addNote`, `setClipboard`, `runCommand`, `sendEmail`, `openURL` and `DELETE_FILE`; harmless names such as `listNotes`, `wordCount` and `getHTTPStatus` stay `none`. `plugins::tests::entry_program_stays_inside_plugin_folder` checks that `./bin/prog.exe` resolves inside a real temp folder, `../outside.exe` and `bin\\..\\..\\outside.exe` are refused, bare `node` stays `node` and a missing file is an error.
- **Install and removal:** installing `examples/plugin-notes` copies it into the plugins folder, refuses a second install, lists a broken plugin folder as `error` with a message, and uninstall deletes only an id inside the plugins folder (`../outside` is refused).
- **Stdio JSON-RPC client** (`rpc::tests`): a Node child answers `echo`, returns a JSON-RPC error for an unknown method, accepts a notification, and reports a closed state after `close()`; SSE events split across `data:` lines are parsed and invalid payloads skipped. `windows_batch_shim_is_found_and_launched_through_cmd` checks PATH/PATHEXT lookup for a `.cmd` shim, launches it through `cmd.exe /D /S /C` with a quoted argument and completes a JSON-RPC request. Lines over 1 MiB are skipped and HTTP answers over 4 MiB are refused (code paths, not separately unit-tested).
- **Example Notes plugin, live through `PluginManager`** (Node child process): with `enabled: true` but no approvals it stays stopped (`needs_approval`) and offers no tools; after approving both permissions it connects and discovers three tools, two commands and three settings; `list_notes` has approval `none`, `add_note` has `always`; the approval spec and tool definition contain the namespaced name and exact arguments; `list_notes` on an empty store succeeds; `add_note` saves notes (with desktop context attached for an approved `context.read` plugin); the stored setting `max_list = 1` limits the result and a live `settings/update` raises the limit; an empty note fails with `is_error` semantics; the `notes-summary` command returns the saved count; disabling a tool removes it from the tool list and marks it in status; `sync(refresh = true)` keeps it connected; revoking one permission stops the process and leaves the plugin `needs_approval` with no tools.
- **Example Words MCP server, live through `PluginManager`** (Node stdio server): connects with protocol `2024-11-05` and server name `sollstice-example-words`; discovers `word_count`, `extract_keywords` and `write_report` as `mcp__example-words__…`; without `trust_read_only` every tool is `always`; `word_count`, `extract_keywords` and `write_report` return expected text and the report file is written inside `<data dir>/mcp/example-words/`; with `trust_read_only` on, only the two read-only tools become `none`; disabling `extract_keywords` removes only that tool; refresh re-reads tools on the same connection; a server with a non-existent command reports `error` containing “not found”, while a disabled server is `disabled`, disconnected and offers no tools.
- **Streamable HTTP MCP client** (`mcp::tests`): a local mock TCP server answers `initialize` (JSON with `Mcp-Session-Id`), `notifications/initialized` (202), `tools/list` (SSE body) and `tools/call` (JSON); the client stores the session header, sends `Authorization: Bearer <token>` and `Mcp-Session-Id` on later requests, reads `readOnlyHint`, sanitises `set.value` to `mcp__mock__set_value`, and extracts text output. Result-text extraction (text arrays, binary markers, `structuredContent`, `isError`) and name limits are unit-tested.
- **Secrets and settings:** MCP token validation (trim, quotes, whitespace/length refusal, invalid id refusal) is unit-tested; settings sanitising drops invalid plugin ids/permissions/tool names/keys, caps strings and server lists, fixes bad transports and header names and de-duplicates server ids. The Credential Manager round trip test still passes, and `credential_manager_secrets_are_isolated` stores two throwaway secrets at the same time, deletes one and confirms the other is untouched; each secret now uses its own target (`Sollstice:<name>`), and a legacy credential under the shared `Sollstice` target is adopted only when its user name matches. The legacy migration path itself was not exercised against a real old credential.
- **Diagnostics:** `plugins_check` is `off` with nothing installed; `DiagTool`/`plugins_check` compile against the new owned tool list.

### Post-audit fixes (same pass)

An independent audit found gaps that were fixed before this report: (1) every Windows Credential Manager secret now has its own target (`Sollstice:<name>`) instead of sharing `Sollstice`, so MCP tokens cannot overwrite or read the AI keys; legacy entries are migrated only on a user-name match. (2) CamelCase tool names (`deleteFile`, `setClipboard`, …) are now split into words, so they can no longer skip approval. (3) A plugin or MCP process that exits is no longer shown as connected or offered to the model; its error is reported and the next sync or **Refresh status** reconnects it. (4) Relative plugin entry programs work on Windows (both sides canonicalized). (5) Bare commands and `.cmd`/`.bat` shims (`npx`) launch correctly on Windows through PATH/PATHEXT and `cmd.exe`. (6) Incoming stdio lines (1 MiB) and HTTP responses (4 MiB) are capped, and HTTP redirects are refused so a custom auth header cannot be forwarded to another host (a 3xx answer gives an actionable message). (7) Quit from the tray and overlay now also stops plugin and MCP child processes. (8) Docs were corrected (command count 71, no `shutdown` notification, credential target wording). All checks above were re-run after these fixes.

### Not verified at runtime in this pass

- **The Plugins page in the running app.** The page (plugin cards, permission switches, tool switches, settings inputs, command output panel, MCP cards, token field, add/edit/install dialogs, remove confirmations), the Sidebar “Plugins” entry with `Ctrl 6`, the command palette entry, the Diagnostics tool list showing extension tools and the `Plugins` check row were **not opened or viewed**. They were typechecked and built only.
- **Extension tool calls in a live agent run.** `extension_approval`, the agent loop's extension branch (desktop context collection, `call_extension`, `plugin_tool`/`mcp_tool` action log kinds) and the cloud-provider withholding of `context.read` plugins were not exercised with an Ollama or cloud model. Only the manager methods they call, the approval-spec helpers and the privacy gating code path are covered by compilation and unit/integration tests.
- **Startup sync and quitting.** The background `state.plugins.sync` at app start, `quit_app`, tray quit and overlay quit calling `close_all`, and the onboarding-exit path were not run in the live app. Stopping child processes is covered indirectly by `close_all` after tests and by `sync` disconnecting in tests.
- **Tauri commands end to end.** `install_plugin`, `install_example_plugin`, `uninstall_plugin`, `set_plugin_*`, `run_plugin_command`, `add_mcp_server`, `add_example_mcp_server`, `remove_mcp_server`, `set_mcp_*`, `update_mcp_server` were not invoked through the WebView. Their logic is split between the tested manager/install functions and thin command wrappers; persistence and status return values were not observed in the app.
- **Remote MCP over a real network.** Only the local mock HTTP server was used; no live vendor or authenticated remote MCP server was contacted, and no real token was saved in Credential Manager for an MCP server. SSE streaming beyond a single-event body, pagination beyond one page, and the 60-second tool timeout were not exercised.
- **Example plugin/MCP in the desktop app.** Both examples were run as real Node processes by the Rust tests (through `PluginManager`), but not through the installed app's data folder or the Plugins page.
- **Earlier-pass gaps.** Everything listed under the first, second and third passes and not marked verified remains unverified.

## Fifth pass: stability and voice quality (2026-12-24)

This pass audited every interactive element, added structured diagnostics, a local Whisper speech-to-text engine (whisper.cpp warm server, Silero VAD), a quality-first Gemini TTS path and an Active models panel. **It was checked with automated tests and with the app running on the same Windows 11 machine** (RTX 3060, NVIDIA CUDA build active, Ollama `qwen3-vl:2b`, Node 26, Rust 1.100). The debug executable was launched with Vite on `127.0.0.1:1420`.

### Automated checks

| Command | Result |
| --- | --- |
| `cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check` | Pass. |
| `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | Pass, 0 warnings. |
| `cargo test --manifest-path src-tauri/Cargo.toml --lib` | Pass: 134 passed, 0 failed (10 more tests than the 124 of the previous pass). |
| `npm run typecheck` | Pass. |
| `npm run build` | Pass. Same Vite warnings as before; no errors. |
| `node -e "JSON.parse(fs.readFileSync('docs/settings.example.json'))"` | Pass; the example contains `stt_model`, `stt_provider: \"local\"`, `vad_silence_ms: 1200` and `gemini_model: \"gemini-3.8-flash-tts\"`. |

### What the new tests cover

- **Local speech engine helpers** (`stt_engine::tests`): the model registry lists exactly `large-v3-turbo` (default) and `small` with their download sizes; `clean_transcript` removes non-speech markers such as `[BLANK_AUDIO]` and `(silence)` while keeping real words, joins lines from several segments and returns an empty string for punctuation-only input; `status` reports a missing engine without panicking. The installer (download, byte-size check, zip extraction) and the warm-server job handling were exercised only in the running app (see the runtime table).
- **Transcript tidying** (`clean_transcript` in `stt_engine::tests`): whitespace between sentences, stray spaces before punctuation and non-speech markers. Capitalisation of `sollstice` → `SOLLSTICE` and the missing-period behaviour were observed in the running app (see below), not in a dedicated unit test.
- **Gemini TTS request** (`voice::tests`): the request body uses the `AUDIO` response modality, the `speechConfig/voiceConfig/voice` schema (not the old `prebuiltVoiceConfig`), `AUDIO_L16` at 24 kHz, and a style string that contains both the user's style and the pace (`speaking rapidly` at speed 1.5) on top of the baseline style; the fallback model list starts with the two 3.8 models and contains no deprecated ones. `plainTextForSpeech` (TypeScript) has no unit tests and was not exercised with URLs or symbols at runtime.
- **Settings** (`settings::tests`): default STT provider is `local`, default model `large-v3-turbo`, default Gemini TTS model `gemini-3.8-flash-tts`, `vad_silence_ms` defaults to 1200; old settings without the new fields still load; deprecated TTS models are replaced; values are clamped and redacted copies hide keys.
- **Logging** (`logging::tests`): structured entries are written to memory and to the log file, filtered and limited, control characters are stripped and long text capped, the file rotates when full and the ring stays bounded. The panic hook and the frontend `logEvent` bridge were not unit-tested; `log_frontend_event` was called from the UI during the runtime pass.

### Found and fixed while running the app

- **Stop did not stop a running reply.** Stopping a reply on Home only closed the event stream; the agent loop kept running its next model step in the background. The loop now checks a stop flag between steps; the log shows `Reply stopped by the user after 1 step(s)` 34 ms after the click.
- **A natural pause split the utterance.** With the old 700 ms limit, a 1.05 s pause between two sentences sent the first sentence alone. The default `vad_silence_ms` is now 1200 ms and the same recording arrives as one two-sentence draft.
- **Orphaned speech server after an abrupt exit.** A hard kill of `sollstice.exe` left `whisper-server.exe` running with the model in GPU memory. The server now runs inside a Windows Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`; after `taskkill /F` on `sollstice.exe`, `whisper-server.exe` exited on its own within 3 s. Graceful quit (`quit_app`) also stops it and logs `Sollstice exited`.
- **Slider labels.** Sliders put `aria-label` on the wrapper instead of the focusable thumb; the thumb now receives it, so keyboard users and screen readers get the label.
- **Release panics and poisoned locks.** Release builds now unwind instead of aborting, a panic hook writes the panic into the log file, and every mutex lock recovers from poisoning so one panic cannot turn into a second one.

### Runtime verification (synthetic microphone)

The WebView2 host was started with `--use-fake-device-for-media-stream --use-fake-ui-for-media-stream --use-file-for-fake-audio-capture=<16 kHz WAV>` and the app was driven through the Chrome DevTools Protocol with real mouse events and key presses. **No physical microphone and no human voice were used**; see the limits below.

| Check | Observed |
| --- | --- |
| Engine install from the Voice page | Clicking **Download** installed the CPU build (about 9 MB), the CUDA build (735,571,214 bytes), the Silero VAD model (885,098 bytes) and `ggml-large-v3-turbo-q5_0.bin` (574,041,195 bytes), with stage progress and percent. Log: `Speech engine ready: Whisper Large v3 Turbo (large-v3-turbo), CUDA build installed`. The card then showed the model as downloaded and the engine as ready. |
| Backend `transcribe_whisper` (clean 16 kHz clip, two sentences) | First call 4.44 s including 2.67 s server start; warm calls 0.74–0.93 s. Text: `Hello SOLLSTICE. Please open the settings window and check whether the microphone is working correctly` (one clip ended without the final period here, but with it in the next test). The same clip with added background noise gave the same text. A partial request returned `…70%, …Kubernetes and SQLite.` A silence-only clip returned an empty text. Bad base64, non-WAV bytes and an empty WAV each returned a specific error message. |
| Live capture in the app (padded clip, 1.05 s pause inside, `vad_silence_ms = 1200`) | Live partials appeared in the Voice page and in the Dynamic Island microphone chip (`Hello Sightim. Please open the` → longer variants); recording stopped by itself after about 9 s; the final draft was exactly the two sentences (`…working correctly.`) and replaced the last partial. No console errors. |
| Hold-to-talk via `island:control` events | `hold-start` showed live text in the island; `hold-cancel` discarded the capture (no new conversation, draft unchanged); `hold-start` + `hold-end` sent the transcript, showed Thinking in the island, and `interrupt` returned the island to Ready. A conversation was created (`convs 11 → 12`). |
| Stop reply on Home | Long prompt, then **Stop**: the click was accepted in 87 ms and the reply ended after the first step; the island returned to Ready. |
| TTS test voice (Windows provider) | After **Speak test phrase** the button read `Speaking…` and **Stop speaking (Ctrl + Alt + X)** was enabled within 200 ms; clicking stop returned the button to `Speak test phrase` and disabled stop within 800 ms. No error shown. |
| Diagnostics → Activity log | Entries listed newest first (17 during the filter test). Level filter **Errors** → `0 of 17`, **Info** → `17 of 17`, **All levels** → `17 of 17`; category **ui** → `11 of 17` with only `[ui]` rows. **Refresh** reloaded. **Copy** showed `Copied`. `get_log_info` returned the log file under `%APPDATA%\dev.sollstice.app\logs\sollstice.log` with `write_error: null`. **Run diagnostics** ran 18 checks. |
| Settings pages | All eight Settings tabs and the Plugins page opened without errors; Active models cards on the AI tab and the Voice page listed the active STT (Local Whisper, local), TTS (Windows, local) and chat model with a local/cloud tag. The speech-recognition provider was saved as **Local Whisper** (`stt_provider=local stt_model=large-v3-turbo` in the log). |
| Slider by keyboard | Arrow keys moved the silence slider from 700 to 1200 and **Save changes** logged `Settings saved` with `vad_silence_ms=1200`. |
| Keyboard shortcuts in the main window | `Ctrl 5` Settings, `Ctrl 4` Voice, `Ctrl 6` Plugins, `Ctrl 1` Home, `Ctrl K` command palette and `Esc` to close worked; the theme toggle switched twice and returned to dark. |
| Graceful quit | `quit_app` logged `Quit requested from Settings`, `Quit requested` and `Sollstice exited`; `sollstice.exe` and `whisper-server.exe` were both gone afterwards. |
| Crash containment | After a hard `taskkill /F` on `sollstice.exe` (with the server running), `whisper-server.exe` exited within 3 s. |

### Not verified at runtime in this pass

- **A real microphone and a human voice.** Capture was tested only with WebView2's fake audio device and pre-recorded 16 kHz speech clips (clean and noisy). Live microphone permission, room noise, loudspeakers feeding back into the microphone, and several real British accents were not tested in the app. The clips used were two-sentence English test recordings, not a speaker reading a long passage.
- **Whisper Small and the model picker.** Only `large-v3-turbo` was downloaded and used. Switching the recognition model to Whisper Small in the UI (which downloads 190 MB) was not exercised, and switching the speech-recognition provider back to **Local Windows** in the same select was not re-run after the last edits.
- **CPU-only transcription.** This machine has an NVIDIA GPU, so the CUDA server was used. The CPU binary was downloaded and verified by size, and the CPU/fallback code paths were compiled, but no transcription ran on the CPU build.
- **Live Gemini TTS.** No Gemini API key was available. The request body (model, baseline style, user style, pace) is covered by unit tests, and the Windows provider was exercised in the UI; an actual Gemini audio response and its pronunciation of technical terms were not heard.
- **Global hold and interrupt shortcuts.** Flows were driven with `island:control` events rather than by pressing `Ctrl+Alt` or `Ctrl+Alt+X` on the physical keyboard; the OS hook itself is covered only by the existing Rust tests.
- **Other providers and wake word.** Cloud STT (OpenAI/Groq), OpenAI TTS, and wake-word mode were not re-run. Wake-word listening in that pass still used the legacy Windows speech helper; the December 2026 voice pass replaced it with Local Whisper and OpenAI-compatible passes.
- **Open log folder, plugin debug lines, and the release build.** The **Open log folder** button was not clicked in the UI (to avoid opening Explorer windows on this desktop); the path it opens was confirmed through `get_log_info`. Plugin/MCP log lines are covered by the Rust tests, not by a plugin run in the app. All runtime checks used the debug executable; the release build was compiled in the previous pass and only its configuration changed here.
- **A one-off React `key` warning.** The dev build printed `Each child in a list should have a unique "key" prop … passed a child from HomePage` once after several Vite hot reloads. It did not recur after a clean reload while opening every page, every conversation, a tool card and the command palette; all visible `HomePage` lists map with keys. It is treated as a hot-reload artefact of the dev server.
- **Earlier-pass gaps.** Everything listed under the first to fourth passes and not marked verified remains unverified.

## Sixth pass: project-wide audit, filesystem discovery and speech reliability (2026-12-24)

This pass audited the whole Rust and frontend source, the stored conversations in the real database, every page, the search and launch tools, and the TTS pipeline, and changed the search/launch layer (`finder.rs`, new) plus small fixes across the codebase. It was checked with automated tests and with the app running on the same Windows 11 machine (Ollama `qwen3-vl:2b`, Node 26, Rust 1.100, debug executable with Vite on `127.0.0.1:1420`, driven through the Chrome DevTools protocol). The UI was not redesigned.

### Automated checks

| Command | Result |
| --- | --- |
| `cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check` | Pass. |
| `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | Pass, 0 warnings. |
| `cargo test --manifest-path src-tauri/Cargo.toml --lib` | Pass: 142 passed, 0 failed, 1 ignored (the opt-in live drive scan below). |
| `cargo test --manifest-path src-tauri/Cargo.toml --lib live_whole_pc_search -- --ignored --nocapture` | Pass: 37.80 s, real drives and the real Start Menu (run again after the audit fixes). |
| `npm run typecheck` | Pass. |
| `npm run build` | Pass. Same Vite dynamic-import warnings as before; no errors. |
| Low-pass filter response (Node script mirroring `designLowPass`, 48 kHz input) | 0 dB at 0–5 kHz, −0.39 dB at 6 kHz, −6.02 dB at 7.2 kHz, −17.5 dB at 8 kHz, −51.6 dB at 9 kHz, below −79 dB from 10 to 18 kHz. |

### What the new tests cover

- **`finder::tests`** (existing six plus the live scan): LNK binary parsing on a real shortcut layout, scoring (exact, prefix, partial words, wrong extension, no match), blocked and dangerous app names, trusted-location rules for executables, scope aliases (`downloads`, `documents`, `desktop`, `appdata`, a drive letter), and application-index building on a synthetic folder. The live scan (`#[ignore]`, run explicitly) exercised the real machine: 501 indexed applications after shells, terminals, registry tools and installers were filtered out (606 before that filter); 'notepad' returned Notepad++, the Store Notepad app id and the Win32 Notepad executable; a marker file under `%TEMP%\sollstice-live-search-a` was found by the exhaustive walk; the same name in a second folder returned two full paths plus the 'Multiple possible matches' instruction; a nonsense name returned nothing with 'Where searched', 97 inaccessible folders and examples, and 'Next step'; a scoped search returned only hits inside that folder; `launch_plan` resolved Everything and Google Chrome to their verified `.exe` files, listed three real options for 'Visual Studio' (Code, 2022, Installer), returned `NotFound` with the searched drives for a missing name, and returned `Blocked` for 'Command Prompt', 'Registry Editor' and the full path `C:\Windows\System32\cmd.exe` even though those shortcuts exist on this machine.
- **`finder::tests::shells_shortcuts_and_traversal_are_never_trusted`**: query titles ('Command Prompt', 'Windows PowerShell (x86)', 'Registry Editor', 'Windows Terminal', 'Git CMD', 'mshta'), executable stems (`cmd.exe`, `pwsh.exe`), a Windows Terminal app id and a full `cmd.exe` path are refused; `Everything.exe` is not blocked; a path of the form `C:\Program Files\..\…\%TEMP%\sollstice-sneaky-approval.exe` (which passes `is_file()`) is reported as **not** trusted, so the approval gate would require consent.
- **`tools::tests::untrusted_executables_always_need_approval`**: with `confirm_launch = false`, `notepad` needs no approval, while a copy of an executable in `%TEMP%` requires it and the risk note mentions that it is not a registered application; with `confirm_launch = true`, `notepad` asks. The existing catalog and permission tests still pass.
- **Frontend**: there are no unit tests for the store or the audio element. The TTS states and the event guards were checked only in the running app (below); the filter magnitude response was checked numerically, not by ear.

### Root causes found and fixed

- **False 'Sollstice could not play the speech audio'.** The natural `ended` event called `completeSpeech`, which called `stopAudioOnly()`. That cleared `audio.src` while `onended`/`onerror` were still attached and the speech request id was unchanged; the media element fired `error` and the old handler reported a playback failure for speech that had already played. Now the handlers are detached before the source is cleared, each utterance settles once, a user stop or `AbortError` is `interrupted`, and an error is shown only for a real failure of the current request.
- **Repeated assistant replies after a tool call.** The real database held two examples: a conversation where a follow-up message made the model call `list_directory` on the home folder again and repeat its previous reply word for word, and a second conversation where the assistant sent 'Notepad has been opened successfully.' twice. Causes: the home-only tool set invited the model to list the home folder instead of searching, there was no guard against repeating an identical call, and `chat:tool_result` lacked `message_id`, so tool messages were created with an undefined id (the earlier React key warning). Fixes: whole-PC `search_files` and verified `open_application`; identical calls are executed once per run; `chat:tool_result` carries `message_id` and the store falls back to `tool_call_id`; history carries `tool_call_id`; event handlers ignore events from runs that are not current; a run finishing before `send_chat` resolves is recorded.
- **Microphone resampling (audit fix).** Linear resampling of a 44.1/48 kHz microphone without a filter folds high-frequency content into the speech band. A 63-tap Blackman-windowed sinc low-pass filter now runs before resampling; checked numerically (table above).
- **Smaller audit fixes.** Job Object assigned immediately after the Whisper server spawns; UTF-8-safe stderr drain; no error toast when a capture is cancelled while the permission prompt is open; `\\?\` stripped from tool paths; Gemini style hint saves on blur/Enter; credential name shown as `Sollstice:gemini_api_key`; no-speech finalize cleans up; shortcuts whose target is a script, installer or `.url` are never launch candidates; `DirEntryInfo` no longer queries metadata for every file during a drive walk (only for matches).

### Runtime verification

| Check | Observed |
| --- | --- |
| Agent `search_files` from a natural request | Prompt: 'Look through my whole computer for a file whose name contains <launcher name>. Tell me honestly what you find.' The model called `search_files` (not `list_directory`); the result read 'Where searched: Windows Search index, files in C:, D:, E:, F: — Matches (1): `C:\\Users\\<user>\\AppData\\Local\\<launcher folder>\\<launcher>.exe` (18.8 MB)'; the reply gave the path and said it is an executable file. Four messages stored: user, tool call, tool result, final answer. No console errors or exceptions. |
| Follow-up 'look deeper.' | The model called `search_files` again with the exhaustive option; the result read 'Where searched: files in C:, D:, E:, F:' and again returned that one file; the final answer was a reworded explanation, not a copy of the first. Eight messages in total, no duplicate assistant message, no console errors. |
| Launch installed applications | `ui_action open_application` 'Everything' → `Opened Everything` (1.7 s); 'Calculator' → `Opened calculator` and `CalculatorApp.exe` was running (it was closed afterwards). 'Visual Studio' → refused with 'More than one application matches' and three full paths (VS Code, Visual Studio 2022, Visual Studio Installer). `cmd` → refused ('does not launch command shells'). A missing name → `NotFound` with drives searched. |
| Launch success and failure checks | A copy of `where.exe` in `%TEMP%` → '`sollstice-exit-test.exe` started but exited at once (exit code: 2)'. A copy of `notepad.exe` in `%TEMP%` given as a full path → `Opened sollstice-spawn-check … from C:\\Users\\<user>\\AppData\\Local\\Temp\\sollstice-spawn-check.exe` (the Windows 11 Notepad launcher stub started and redirected). The approval rule for such untrusted executables is covered by the unit test, not by a dialog run. |
| TTS repeated playback | On the Voice page, two consecutive **Speak test phrase** runs: 'Speaking' within 100 ms, back to idle after about 6.4 s, 'Playback finished.' shown, no error text or toast after waiting a further 1.3 s. A further run after the page sweep also ended with 'Playback finished.'. |
| TTS interrupt | While 'Speaking', **Stop speaking (Ctrl + Alt + X)** → button returned to 'Speak test phrase', status 'Playback stopped.', no error, log `Speech stopped by the user`. |
| Dynamic Island during speech | Island text changed from `Sollstice Speaking …` while the test phrase played to `Sollstice Ready …` after it ended, with the same reply preview and no error. |
| Navigation sweep | Home, Computer, Memory, Plugins, Voice and Settings all rendered without crash or alert; all eight Settings tabs (AI engine, Intelligence, General, Privacy, Island, Shortcuts, Diagnostics, Data & about) switched content; no exceptions or console errors. |
| Post-audit re-run (rebuilt debug executable) | `open_application` 'Command Prompt' → refused ('does not launch command shells'); 'Registry Editor' → refused ('does not launch Registry tools'); `C:\Windows\System32\cmd.exe` → refused; a missing name → `NotFound`. TTS test phrase → 'Playback finished.' with no error. Chat prompt 'List up to five file or folder names on my Desktop.' → one `list_directory` tool message, four stored messages (user, tool call, tool result, final answer), no duplicate reply, no console errors. |

### Post-audit fixes

An independent review after the first green run found gaps that are fixed in the code above:

- **Shells and registry tools reachable through Start Menu shortcuts.** `Command Prompt.lnk`, `Windows PowerShell (x86).lnk`, `Registry Editor.lnk` and similar shortcuts were indexed as ordinary `.exe` targets, so asking for their titles could launch them without approval. `blocked_target_reason` / `blocked_app_id` now refuse shells, terminals, script hosts, registry tools and installer engines in shortcut scanning, candidate selection, query titles, the path branch and again in `launch_how`. The live scan and the rebuilt app confirm the refusals.
- **Trusted-location check could be fooled by path traversal.** `is_trusted_location` compared the un-normalised string, so `C:\Program Files\..\…\evil.exe` looked trusted. It now canonicalises the path (resolving `..` and junctions, stripping `\\?\`) before comparing; covered by a unit test.
- **Repeated-call guard was too broad.** It remembered every call in the run, which would have blocked a legitimate second `list_directory` or `get_screen_context` after a state change. It now skips only a consecutive repeat of the same call.
- **Early run events could be dropped.** Events arriving after the Rust run started but before `send_chat` returned (while `sending` was true and `stream` was null) failed the new run guard. Handlers now adopt the starting run, `handleDone` handles a run that finishes in that window and remembers it, and `sendMessage` reloads the stored messages when that happens. This path is reasoned from code and covered by typecheck; it was not reproduced on demand (the race is milliseconds wide).
- **Interrupted speech state.** Global hotkey, island interrupt, stop task and microphone toggles stopped audio without moving `speechState`; they now share one `interruptSpeech()` helper that marks the state `interrupted` when something was speaking.

### Not verified at runtime in this pass

- **Live Gemini and OpenAI speech, cloud chat.** No cloud key was used. Their request shapes are covered by existing Rust tests only.
- **Real microphone capture with the new filter.** Capture was not re-recorded with the fake-audio device in this pass; the resampling change is covered by the numerical filter check and typecheck only.
- **Audio device switching and device-unavailable errors.** The classification exists in the store (`device`, `initialisation`), but no device was unplugged or switched during this pass.
- **Physical removable and network drives.** The machine exposed four local roots (C:, D:, E:, F:), all walked; no mapped network drive was added and no removable medium was inserted. The network-drive path exists behind `all_drives` and was not exercised.
- **Launching the found third-party launcher.** It was only searched for; it was deliberately not launched. Launching a real third-party app that was not opened during this pass (for example a browser window) was skipped; the launches that were run (Everything, Calculator, a copied Notepad stub) are listed above.
- **Approval dialogs for untrusted executables in the UI.** Covered by a Rust unit test only. Agent `search_files` was run through the chat; direct `ui_action` calls bypass the approval dialog by design.
- **Release build.** All runtime checks used the debug executable.
- **Earlier-pass gaps.** Everything listed under the earlier passes and not marked verified remains unverified.

## Seventh pass: Sollstice rebrand and speech correction (2026-12-24)

The application was renamed from Sitem to Sollstice across code, metadata, assets and docs. Existing data is migrated on first start, and speech engine output always spells the assistant's name "Sollstice".

### Automated checks

| Command | Result |
| --- | --- |
| `cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check` | Pass. |
| `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | Pass, 0 warnings. |
| `cargo test --manifest-path src-tauri/Cargo.toml --lib` | Pass: 150 passed, 0 failed, 1 ignored (opt-in live drive scan); 148 before the post-audit fixes below added two migration tests. |
| `npm run typecheck` | Pass. |
| `npm run build` | Pass (same two Vite dynamic-import warnings as before, no error). |
| `docs/settings.example.json` | Valid JSON; `wake_word` is `hey sollstice`. |

Repository searches after the change: `sitem` (any case) returns only the migration literals (`dev.sitem.app`, `sitem.db`, `Sitem` credential targets, `min_sitem_version` alias, `hey sitem` wake word), their tests and the docs that describe the migration; a single-l `Solstice` returns only the correction rule, its comments, its tests and the docs that explain it. `package.json`, `package-lock.json`, `src-tauri/Cargo.toml` and `src-tauri/Cargo.lock` carry the new names with no old-brand entries; well over a thousand occurrences of `sollstice` (any case) appear in the repository outside `node_modules`, `dist` and build output.

### What the new tests cover

- `stt_engine::correct_brand_words` and `clean_transcript`: `Solstice` and `solstice` become `Sollstice`; `SOLSTICE`, `sOlStIcE!` and `Hey SOLSTICE, what's the time?` keep their case pattern and punctuation; quotes and full stops (`"Solstice."`), possessives (`Solstice's`), several occurrences and newlines with a question mark are handled; `solstices` and `solstice-like` are left untouched; applying the rule twice gives the same text; `[Music] solstice!` is cleaned to `Sollstice!`. The TypeScript mirror `src/lib/brand.ts` was run with Node on 10 cases (lower, upper, mixed case with `!`, comma, quotes, possessive, already-correct, plural, two names in one sentence, plus 3 more in an earlier 13-case run) with 0 failures, including idempotency.
- Migration: data-folder move plus `sitem.db`, `-wal` and `-shm` rename with old logs kept (`system.rs`), an interrupted upgrade that recovers the database and settings into a new folder that has files but no database, an old `sitem.db` that is never overwritten by an existing `sollstice.db` (a warning is recorded instead), legacy settings file load with old wake words `Hey Sitem` / `hey solstice` (`settings.rs`), `min_sitem_version` manifest alias (`plugins.rs`), legacy credential target names, and a Windows Credential Manager round trip (`legacy_brand_credentials_are_adopted_and_removed`) that writes `Sitem:<name>`, reads it through the new API, checks `Sollstice:<name>` exists and the legacy entry is gone, then repeats the same for the shared `Sitem` target.

### Runtime verification

The debug build (`src-tauri/target/debug/sollstice.exe`) was started against the existing data folder of the earlier name (existing conversations, messages and memories; the database, WAL and settings were copied to `%TEMP%` first). WebView2 ran with the DevTools protocol and a synthetic microphone (`--use-fake-device-for-media-stream`, `--use-fake-ui-for-media-stream`, `--use-file-for-fake-audio-capture`) fed a 16 kHz mono SAPI WAV saying "Hey Solstice, what time is it?".

| Area | Observed |
| --- | --- |
| Data migration | Log: `Moved data from the older folder ...\dev.sitem.app to ...\dev.sollstice.app. Renamed the local database file ...`. `dev.sitem.app` no longer exists; `dev.sollstice.app` holds `sollstice.db`, `settings.json`, `stt/`, plugins and both logs (`sitem.log` kept, new `sollstice.log`). |
| User data | The backup held the existing conversations, messages and memories; after migration the app listed the same conversations and messages, and `get_app_info` returned `data_dir` `...\dev.sollstice.app` and `db_path` `...\dev.sollstice.app\sollstice.db`. |
| Settings | Loaded with `onboarding_complete=true`, local STT and Windows TTS. The old wake word `hey sitem` was read as `hey sollstice` in memory and, after one settings save, written as `hey sollstice` on disk. |
| Branding in the UI | Window title `Sollstice`; Home, Settings → Data & About and Voice showed the Sollstice name and the new lockup with no `Sitem` or single-l `Solstice` text; the island button title read "Open Sollstice island"; no console exceptions or errors while navigating. |
| Text-to-speech | Voice page "Speak test phrase" played to `Playback finished.` with no error; this also exercised the renamed PowerShell/C# helper classes. |
| Hold-to-talk | `island:control` `hold-start` / `hold-end` with the synthetic microphone: log `Whisper transcript ready (1.7 s of speech, 307 ms) | Hey Sollstice`; the user message sent to the model was `Hey Sollstice`. |
| Continuous listening | `island:control` `continuous-toggle`: two listen → send → reply cycles. Each final transcript was `Hey Sollstice! What time is it?`, each user message was `Hey Sollstice! What time is it?`, and the assistant answered with the current time each time. `stop-task` ended listening, the conversation count stayed stable and no further transcripts followed. Live island hands-free use during the session produced the same corrected transcript and reply. |
| Screenshots | `docs/media/home.png` and `docs/media/approval-gate.png` were recaptured from this build (the approval dialog read "Let Sollstice read your clipboard" and was denied). The unused old onboarding screenshot, which showed the old name, was removed. |

### Post-audit fixes (same pass)

An independent read-only review found upgrade-path and documentation gaps. They were fixed in the same pass:

- **Credential migration order (`secrets.rs`).** The legacy `Sitem` entry is now deleted only after writing the value under `Sollstice:<name>` succeeded; a failed write returns an error and keeps the old entry.
- **Hardened data-folder migration (`system.rs`, `lib.rs`).** `migrate_data_dir` now returns a `MigrationReport` (note plus warnings), copies through a temporary sibling folder and renames it into place only when complete, moves `sitem.db`, `-wal` and `-shm` individually without deleting a file that could not be moved, recovers the database and `settings.json` from the old folder when the new folder has files but no database, warns when an old `sitem.db` is left beside an existing `sollstice.db`, and logs every failure as a warning (visible under Settings → Diagnostics) so it is retried on the next start. Three new unit tests cover recovery, no-overwrite and `-wal`/`-shm` renaming.
- **Legacy plugin and MCP variables.** Plugins also receive `SITEM_PLUGIN_DATA` and `SITEM_PLUGIN_DIR`, and local MCP servers receive `SITEM_MCP_DATA`, so extensions written before the rename still find their data folder. Documented in `docs/PLUGINS.md`.
- **Stale startup entry.** `overlay::init` deletes the old `Sitem` value from `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` before writing the current `Sollstice` entry when launch at startup is on.
- **Favicon.** `index.html` pointed at `/brand/mark.svg`, which did not exist; it now points at `/brand/sollstice-mark.svg` (present in `dist/brand/` after `npm run build`).
- **Documentation corrections.** The migration notes in CHANGELOG, README, CONFIGURATION and ARCHITECTURE now describe the real rules (no merge into a non-empty new folder; the settings file is read as it is and saved on the next change, not deleted); the lockup geometry note in `docs/BRAND.md` and `scripts/brand-export.mjs` and the historical credential target in the first-pass record were corrected.

After these fixes `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` (0 warnings) and `cargo test --lib` (150 passed, 0 failed, 1 ignored) pass, `npm run build` passes and `dist/index.html` references the new favicon. The debug app was rebuilt and started normally: the log shows `Sollstice 0.1.0 starting`, settings loaded and `Startup complete` with no warnings (the already-migrated data folder needs no further migration). Not re-exercised after these fixes: the synthetic-microphone voice runs (the speech code did not change), a cross-drive folder copy, a failing credential write, deletion of an old `Sitem` startup value (no such value exists on this machine; the registry call compiled but was not seen deleting one), and an old plugin or MCP server reading the legacy environment variables.

### Notes and limits

- **Cloud speech and TTS.** Live Gemini TTS and cloud speech were not exercised (no keys). The OpenAI-compatible transcription `prompt: "Sollstice"` field was added from the documented API shape but not sent to a live or mock endpoint in this pass; the same transcript correction runs in `finalizeTranscript` for every provider anyway.
- **legacy Windows speech helper and wake listener (historical).** The legacy Windows System.Speech speech-recognition path was removed in the December 2026 voice pass; it was not re-run afterwards.
- **Real Gemini key migration.** No Gemini key was stored on this machine, so migration was verified with test credentials in the new unit test, not with a real stored key.
- **Local Whisper prompt hint.** Deliberately omitted: an earlier evaluation showed that a prompt containing the product name made the model mishear words and drop punctuation (`docs/RESEARCH.md`); the deterministic correction rule supplies the spelling instead.
- **Release build.** All runtime checks used the debug executable; installers were not rebuilt.

## Eighth pass: island surfaces and fullscreen auto-hide (2026-12-24)

Two Dynamic Island problems were fixed: a translucent black box around the collapsed pill and the expanded panel, and the collapsed opener staying on screen over fullscreen apps. Details of the behaviour are in `docs/ARCHITECTURE.md` (Dynamic Island overlay).

### Automated checks

| Command | Result |
| --- | --- |
| `cargo fmt --manifest-path src-tauri/Cargo.toml --all` | Pass. |
| `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | Pass, 0 warnings. |
| `cargo test --manifest-path src-tauri/Cargo.toml --lib` | Pass: 152 passed, 0 failed, 1 ignored (after the post-audit fixes below added `maximised_framed_windows_are_not_fullscreen`; 151 before that). |
| `npm run typecheck` | Pass. |
| `npm run build` | Pass (same two Vite dynamic-import warnings as before, no error). |

### Root causes found

- **Erased pill background and secondary buttons (CSS specificity).** `.island-root button { background: none; border: 0; … }` (0,1,1) beat single-class rules such as `.island-collapsed` and `.island-btn`. The computed style of the collapsed pill had `background-image: none`; it showed only its inset ring and the logo. The reset is now `.island-root :where(button)` (zero specificity) and the same for `:disabled`.
- **Clipped outer shadows (overlay window size).** The overlay window is only a few pixels larger than the collapsed pill (70×46 for a 62×39 rendered pill) or the panel. The outer `0 8px 22px` pill shadow, the `0 14px 34px` panel shadow and the outer listening/speaking glows were cut off at the window edge, which painted a square-cornered translucent dark haze around the rounded shapes (alpha 7–20 measured in the corners of a transparent-background capture; visible as a dark rectangle in desktop captures). Both surfaces now use inset rings and inset glows only, the ring keyframes scale 0.92→1 inside the pill, and the root opacity transform is the only window-level motion.

### What the new test covers

- `overlay::tests::fullscreen_detection_needs_the_whole_monitor`: exact monitor rectangle, a borderless window with a 1 px overshoot, a maximised window stopping above the taskbar (1040 < 1080), a normal window, a window on another (negative-origin) monitor, and a secondary monitor matched against itself.
- `overlay::tests::maximised_framed_windows_are_not_fullscreen`: a framed maximised window whose rectangle covers the monitor does not count, while borderless fullscreen, a maximised popup and a non-maximised framed window covering the monitor do; a rectangle that stops above the taskbar never counts.

### Runtime verification (debug build, live desktop)

The rebuilt debug app (`src-tauri/target/debug/sollstice.exe`) ran with WebView2 remote debugging, and real desktop captures from the primary 1920×1080 display were compared with computed styles in the overlay page.

| Area | Observed |
| --- | --- |
| Collapsed pill surface | Computed style after the fix: `background-image: linear-gradient(rgba(22, 24, 30, 0.97), rgba(10, 11, 14, 0.984))`, `box-shadow` with two inset shadows only. A top-centre desktop capture showed a solid dark rounded pill with the Sollstice mark inside, no outline-only box and no rectangular haze around it. |
| Expanded panel surface | Computed style: radial + linear gradient background, `box-shadow` with two inset shadows only. A desktop capture showed the rounded panel with clean corners; the secondary Continuous button now has its background and border again and the primary Talk button its orange gradient. |
| Fullscreen auto-hide (watcher → fade → native hide) | A near-invisible topmost test window (borderless, 0,0 1920×1080) took the foreground while a fullscreen browser was already in front. When it shrank to a small 400×260 window (760,420–1160,680) the log recorded `Foreground fullscreen: false` within one poll (~70 ms after the sampled resize) and the overlay window (`Tauri Window` titled `Sollstice Island`) appeared at 70×46; the DOM animated opacity 0.02 → 0.96 over ~0.2 s. When a fullscreen window came back to the front the log recorded `Foreground fullscreen: true` and the root style switched to `opacity: 0; transform: translateY(-10px) scale(0.94)`; sampled computed opacity fell 0.84 → 0.55 → 0.26 → 0.0 over ~0.2 s, and the native window became hidden (`HID 70×46`) about 60 ms after the fade finished. This full cycle (hidden → reveal → hide) was repeated across two fullscreen/not-fullscreen transitions by the watcher alone. |
| Open island while fullscreen, panel collapse | While a fullscreen test window was in front and the opener was hidden, `island:control open-island` opened the panel: the viewport went 470×264 → 470×132, the native window was visible and the DOM animated opacity 0 → 0.96 with the lift/scale transform settling to `none`. Clicking the collapse chevron then faded the panel itself (opacity 0.84 → 0.63 → 0.31 → 0.16 → 0.05 → 0.01 → 0.0 in ~0.2 s, transform back to scale 0.94 / −10 px); the DOM swapped to the pill while the window was still at 470×132 and the native window hid ~40 ms after the fade ended. |
| Reveal on purpose while fullscreen (Settings "Show island now" / tray path) | With a fullscreen test window in front and the opener hidden, `overlay_set_view { view: "collapsed", show: true, reveal: true }` (the call the Settings button makes) returned `visible: true`, the native window appeared at 70×46, and the pill animated from opacity 0 to 0.96 over ~0.25 s. After 8 s the peek timer removed the peek and the opener faded out and hid again (the next sampler saw the overlay hidden with the fs-out style and the native window at `HID 70×46`). |
| Console | No exceptions or console errors were reported by the overlay or main pages during these runs. |

### Post-audit fixes (same pass)

An independent read-only review of this pass found edge cases in fullscreen detection and the visibility state machine. They were fixed in the same pass:

- **Maximised framed windows (`overlay.rs`).** On some Windows 10 builds `DWMWA_EXTENDED_FRAME_BOUNDS` reports screen-sized bounds for a maximised window (for example with an auto-hidden taskbar), which would have hidden the island for any maximised browser. `fullscreen_window` now excludes a window that is both `IsZoomed` and carries `WS_CAPTION`/`WS_THICKFRAME`; borderless fullscreen windows and maximised popups (no caption, no resize frame) still count. The rule is a pure helper with the new unit test above. The live fullscreen checks of this pass were not repeated after this change, and the new edge-case branches (shortcut pressed during the closing animation, reveal before the first fullscreen reading) were checked by typecheck and build only, not exercised live; the reviewer's scenario itself (Windows 10 quirk, hidden taskbar) was not reproduced on this Windows 11 machine and is covered by the unit test and the style check only. After the rebuild the log showed `Foreground fullscreen: true` within 3 s of start-up (the foreground window was a fullscreen browser video) and the overlay stayed hidden.
- **Peek duration.** The "shown on purpose" peek in fullscreen (tray, Settings) now lasts the configured auto-collapse delay (clamped to 3–60 s, 8 s by default) instead of a hard-coded 8 s.
- **Opening again during the closing animation.** Pressing the island shortcut again while the panel is fading out in fullscreen cancels the close and keeps the panel open; opening the island while the collapsed opener is still fading out cancels that close and shows the panel. Previously both cases let the pending close finish and ended hidden.
- **Reveal before the first fullscreen reading.** An `island:reveal` that arrives at start-up before `overlay_foreground_fullscreen` resolves now marks the window as hidden so the reveal effect shows it. A tray reveal while the island is already visible expanded leaves the window untouched.
- **One event helper.** The two emit helpers in `overlay.rs` were merged into `overlay_emit`. `cargo fmt`, `cargo clippy --all-targets -- -D warnings` (0 warnings), `cargo test --lib` (152 passed, 0 failed, 1 ignored), `npm run typecheck` and `npm run build` pass after these changes; the debug executable was rebuilt and started normally.

### Notes and limits

- **Tray menu and keyboard shortcut.** The tray menu item "Show Sollstice Island" itself was not clicked in this pass; the Settings button path calls the same command with `reveal: true`, and the tray path emits the same `island:reveal` event after `set_view` (compile-checked, not clicked). Voice activity and the island shortcut use the same `island:control` event that was exercised for `open-island`.
- **Watcher semantics.** Fullscreen is judged from the foreground window's visible frame against its monitor. Exclusive-mode games that bypass DWM may report a different frame; they were not tested. Multi-monitor setups were covered only by the geometry unit test, not on live hardware.
- **Animation preferences.** The live runs used `animations: full`. The `subtle`, `off` and `prefers-reduced-motion` branches shorten or disable the transitions in CSS and timers; they were not timed separately.
- **Tray icon and release build.** All runtime checks used the debug executable with the Vite dev server; installers were not rebuilt.

## Ninth pass: expanded island header and footer sizing (2026-12-24)

The attached bug screenshot came from the older Sitem-era panel. On the current build at the standard 470 px size in the idle state the footer already fitted: Talk, Continuous and the hint shared one row, the hint right-aligned at the content inset with 50 px of free space after the buttons. The sizing defects that did reproduce on the current build were: in the compact 420 px size, with wider button sets (Interrupt + Stop task) or longer custom shortcuts, the shortcut hint kept its full width while the button group was squeezed until Talk and Continuous stacked into two rows; and in the header, status chips squeezed the brand until "Sollstice" overflowed into the microphone pill (24 px at compact with both chips), while the status label was hard-clipped without an ellipsis whenever it did not fit.

### Automated checks

| Command | Result |
| --- | --- |
| `npm run typecheck` | Pass. |
| `npm run build` | Pass (same two Vite dynamic-import warnings as before, no error). |

No Rust or TypeScript code changed in this pass (CSS and docs only), so the Rust checks of the eighth pass were not repeated and the debug binary was not rebuilt; `npm run build` regenerated the frontend bundle, and the app was restarted normally at the end of the pass (log: startup complete, Island overlay loaded).

### What changed (`src/island/island.css`)

- **Footer (`.island-controls`, `.island-controls-main`, `.island-shortcuts`).** The footer wraps as a whole; the button group keeps one row (`flex: 1 1 auto`, wrapping only if a single button set is wider than the panel), and the shortcut hint is now flexible (`flex: 0 1 auto; min-width: 0; max-width: 100%`, `margin-left: auto`, ellipsis). When hint and buttons do not fit on one line (400 px needed vs 392 px available at compact), the hint moves to its own right-aligned line instead of squeezing the buttons.
- **Header (`.island-head`, `.island-brand`, `.island-brand-text strong`, `.island-status > span`).** The header wraps its action group (chips and window buttons) onto a second right-aligned row only when it does not fit beside even a shortened brand. `.island-brand` uses `flex: 1 1 160px; max-width: max-content`: the 160 px flex basis is what the line-breaking check uses, so a single chip at the standard width stays on the row by shortening the status line, while a roomy row lets the brand grow back to its content (the idle hit area and layout are unchanged). The brand name gets an ellipsis, and the status label (a flex item) gets its own ellipsis instead of being hard-clipped or overlapping the microphone pill.
- **Compact status cap.** `.island-panel` is a query container (`container-type: inline-size`); below 430 px panel width (between the 414 px compact and 464 px standard panels) `.island-status` is capped at 180 px, which keeps the header on one row at 420 px for the longest status labels ("Listening — continuous conversation", "Continuous conversation — waiting") with the status ellipsized instead of wrapping the window buttons.

### Runtime verification (debug build, overlay page via DevTools protocol)

The debug app ran with WebView2 remote debugging on the 1920×1080 display. Live measurements in the overlay page (standard 470 px window) and screenshots of the overlay and of a real desktop capture were compared. Compact (420 px), large (540 px) and a narrow 360 px case were measured by setting the island root width in the live overlay page to the window width and reading the same computed rectangles; the user's Island size setting was not changed.

| Area | Before | After |
| --- | --- | --- |
| Standard 470 px, idle (real state) | Panel 464×132; Talk + Continuous and the hint on one row; the hint sits at the content inset by design, with 50 px of free space after the buttons, so this state already fitted. | Panel 464×132, same row and same look, hint right-aligned at the 11 px content inset. Window 470×140; panel bottom 5 px above the window edge. Real desktop capture shows the complete panel with rounded corners and the full hint. |
| Compact 420 px, idle | Buttons stacked: Talk above Continuous (main 166×62) beside the 218 px hint; panel 166 px tall. | Buttons on one row (28 px), hint on its own right-aligned line (218 px wide, no ellipsis), panel 151 px; right edge at the content inset. |
| Compact 420 px, Interrupt + Stop task | Same stacking of the two buttons. | Buttons on one row (188 px), hint wrapped to its own line, no clipping, panel 151 px. |
| Compact 420 px, Send now / Fix in Sollstice / hold hint | Already fitted. | Still fit on one row beside the hint (panel 132 / 132 / 120 px). |
| Compact 420 px, End conversation + long status | Header wrapped to two rows (brand grew to 232 px because of the 200 px status, pushing the window buttons down); panel 164 px. | Header stays on one row; status ellipsized at 180 px; footer hint on its own line; panel 132 px. |
| Standard 470 px, Continuous chip + long status ("Listening — continuous conversation") | One row, brand squeezed to 182 px, status hard-clipped at 148 px with no ellipsis. With the first version of the header wrap it moved to a two-row header (79 px, panel 164 px). | One row kept: header 47 px, panel 132 px; brand 182.3 px, status 148.3 px with a 50 px ellipsis. |
| Standard 470 px, Continuous chip + "Continuous conversation — waiting" | One row, status hard-clipped. | One row; status ellipsized by 43 px. |
| Standard 470 px, Voice only chip + "Listening — press again to send" | One row, status hard-clipped (5 px short). | One row; status 168.2 px, ellipsized by 5 px. |
| Standard 470 px, Voice only chip + long status | One row, status hard-clipped. | One row; status ellipsized by 30 px. |
| Standard 470 px, both chips + long status | Header single row, brand squeezed to 113 px, status cut to 79 px. | Header wraps the chips and window buttons to a second right-aligned row (79 px); brand 232 px with the full status on row 1; panel 164 px. |
| Compact 420 px, one chip + long status | Brand squeezed; with both chips "Sollstice" spilled 24 px into the microphone pill. | Header two rows: brand 214 px with the status capped at 180 px (ellipsized by 18 px for the longest label, 11 px for waiting) and the microphone pill on row 1, chip and window buttons on row 2; panel 183 px. |
| Compact 420 px, both chips + long status | Brand squeezed to 63 px, "Sollstice" overflowing its 63 px box into the microphone pill by 24 px. | Same two-row header as one chip; no overflow; panel 183 px. |
| Standard 470 px, long custom shortcuts ("Ctrl + Shift + Alt hold · Ctrl + Win + Space continuous", 307 px) | Hint kept 307 px, pushing Talk and Continuous into two stacked rows; main squeezed to 127 px. | Hint on its own right-aligned line (307 px, fully visible), buttons on one row, panel 151 px. |
| Large 540 px | Fitted on one row (brand squeezed, status hard-clipped, with both chips). | One row for idle, a single chip + long status (full status, no ellipsis, brand 232 px) and the long custom shortcuts; both chips + long status stays on one row with brand 183 px and the status ellipsized by 49 px. |
| Narrow 360 px (not a preset; simulated) | Not measured. | No overflow: no-chip long status on one row (brand 161 px, status ellipsized by 71 px); with a chip the actions move to row 2; footer hint on its own line. |
| Ellipsis fallback | Hint could not shrink. | With a hint wider than a whole line (392 px), it stays within the content width and ellipsizes (54 px shortened) instead of overflowing. |
| Header base, all widths | Brand name and status spilled when squeezed. | Brand name and status report 0 px of overflow at 360/420/470/540; header children never pass the panel padding; the brand hit area equals its content width in every state (86.7 px at idle); no console exceptions were reported. |

An audit follow-up after the first measurements found that the first version of the header rule moved the standard single-chip states (Continuous or Voice only with a long status) to a two-row header. The `.island-brand` flex basis above was added for that, and all widths were measured again on the running overlay page (the rows in the table).

After the measurements the overlay page was reloaded and the island returned to its collapsed pill; the standard expand/collapse cycle in the real window resized 70×46 → 470×140 → 70×46 as before.

### Notes and limits

- **Simulated widths and states.** The compact, large and narrow widths and the active button/chip/status combinations were produced by setting the panel width and replacing the header/footer markup with the same classes and text the real states render (no voice session was running); only the idle state was seen in its real state. The preset widths come from the unit-tested Rust geometry; the user's Island size setting was not changed.
- **Wrapped heights in the native window.** Height synchronisation through the `ResizeObserver` was exercised live at the standard size (470×140); the taller wrapped layouts (151, 164 and 183 px panels) were measured in the overlay page with the same measurement code, not watched resizing the native window.
- **Content unaffected.** The conversation list, response text, task/plan cards, error and notice sections were not changed; they already use `min-width: 0`, wrapping text and clamped lines.

## Tenth pass: screen capture and analysis without closing the window (2026-12-24)

Every screen capture in the Computer tab ("Capture my screen", "Capture again", "Analyse screen", the quick-question chips) and "Use screen" in chat went through `capture_with_privacy` in `commands.rs`, which hid the main window, slept 340 ms, captured, encoded the PNGs and only then showed the window again. With the default `hide_window_on_capture` setting the window vanished and came back on every click ("it closes then reopens"), and the page lost focus for the whole time: in the debug build the page blurred at the click and got focus back 2.9 s later.

### Automated checks

| Command | Result |
| --- | --- |
| `cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check` | Pass. |
| `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | Pass, 0 warnings. |
| `cargo test --manifest-path src-tauri/Cargo.toml --lib` | Pass: 152 passed, 0 failed, 1 ignored (unchanged). |
| `npm run typecheck` | Pass. |
| `npm run build` | Pass (same two Vite dynamic-import warnings, no error). |

### What changed

- **`src-tauri/src/system.rs`.** `capture_screen` is split into the pixel grab (`capture_primary_raw`) and `encode_capture(raw, active_window)` (PNG, preview, context), so encoding runs after the window is back in normal captures. `exclude_from_capture(&[&WebviewWindow])` returns a `CaptureExclusion` drop guard that sets `WDA_EXCLUDEFROMCAPTURE` (`SetWindowDisplayAffinity`) on the main window and the island and resets both to `WDA_NONE` on drop; it returns `None` when Windows refuses the main window (Windows 10 before version 2004), leaving nothing set. The diagnostic environment variable `SOLLSTICE_CAPTURE_HIDE_WINDOW=1` forces the fallback path so it can be tested on a system that supports display affinity. `flush_compositor` waits for `DwmFlush`, and `window_behind` reuses the `visible_windows` Z-order walk (visible, unowned, titled windows of other processes, top first) and skips minimised, tool and DWM-cloaked windows and ones smaller than 64×48, to name the app behind Sollstice while Sollstice keeps the focus.
- **`src-tauri/src/commands.rs`.** `capture_with_privacy(app, window, settings)` takes a process-wide async lock (`CAPTURE_LOCK`), so overlapping captures cannot clear each other's exclusion. When the main window is focused and visible it builds one `CaptureGuard` (an exclusion guard or a hidden window whose `Drop` shows and focuses it again, so no error or cancellation leaves it hidden) and then runs one flow: settle, grab pixels and the matching active window in a blocking task, drop the guard (resets the affinity or shows the window), log one `[capture]` line ("Sollstice left out; the window stayed on screen" or "Sollstice hidden for a moment; capture exclusion is not available"), then run `encode_capture`. When the setting is off or the main window is not in front, the plain `capture_screen` path runs unchanged.
- **Frontend.** Settings → Privacy and onboarding label the switch "Leave Sollstice out of the screenshot" and say it is left out so the app behind is in the picture (stays on screen on current Windows versions); the Computer tab's capturing notice says Sollstice leaves itself out of the screenshot. The quick-question chips are disabled while a capture is running, and `analyzeScreen` returns early if a capture is still loading. The stored key `hide_window_on_capture` is unchanged. README, `docs/CONFIGURATION.md`, `docs/ARCHITECTURE.md` and `CHANGELOG.md` were updated to match.

### Runtime verification (debug build, 1920×1080, single monitor, 100 %, WebView2 remote debugging)

The rebuilt debug app ran with the user's real settings (`hide_window_on_capture: true`, local Ollama with `qwen3-vl:2b-instruct-q4_K_M`). The Computer tab was opened, the main window was brought to the front, and the real buttons were clicked through their DOM handlers; the page recorded `focus`, `blur`, `visibilitychange`, `pagehide` and `pageshow` events.

| Step | Result |
| --- | --- |
| Before (old build, 05:31 UTC) | "Capture my screen": page blurred at the click, `document.hasFocus()` false at +200, +550 and +1350 ms, capture buttons disabled; focus returned 2.9 s after the click. |
| "Capture my screen" (new build, 05:38 UTC) | No blur, visibility or page events; `visibilityState` "visible" and `hasFocus()` true at +80, +200 and +500 ms and at completion. Log: click 05:38:13.646 → `[capture] Screenshot taken with Sollstice left out; the window stayed on screen` at 05:38:13.811 (+165 ms). Buttons re-enabled 2.7 s after the click (debug-build PNG encoding; the window was already back in normal captures after the grab). |
| "Analyse screen" (new build, 05:38 UTC) | No events; focus true at +120, +420, +1020 and +2520 ms while the vision model worked. Log: click 05:38:16.378 → capture line at 05:38:16.564 (+186 ms). The local vision model returned a description of the code editor and chat app behind Sollstice, with no error shown. |
| Screenshot content | The preview PNG (1440×810, saved from the preview `<img>`) shows the maximised code editor, the terminal window, the chat app and the taskbar, without the Sollstice main window (which covered the screen centre) and without the island pill (top centre). The preview caption names the code editor behind, not Sollstice. |
| Exclusion is temporary | A GDI desktop capture (`CopyFromScreen`, the same BitBlt path `xcap` uses) taken after the analyse click shows the main window on the Computer tab and the island pill back on screen in front of the same apps, so `WDA_NONE` was restored. |
| After the audit fixes (new build, 05:48 UTC) | "Capture my screen" again: no events, focus true, the quick-question chips were disabled while capturing, capture line +181 ms. Two overlapping captures (a raw `capture_screen` call plus a quick-question click 120 ms later, which bypassed the button state on purpose): the log shows two "left out" capture lines 2.6 s apart, so the second capture waited for the first, and no blur or visibility events occurred. |
| Fallback path (new build, `SOLLSTICE_CAPTURE_HIDE_WINDOW=1`, 05:48 UTC) | "Capture my screen": blur 33 ms after the click, focus again at 479 ms; capture line at +561 ms; buttons still disabled at +600 and +900 ms and re-enabled at +3080 ms, so the window was shown again before the PNG encoding. Log: `[capture] Screenshot taken with Sollstice hidden for a moment; capture exclusion is not available`. The preview shows the apps behind without the main window (the island pill stays visible, as in the old fallback); the desktop capture taken afterwards shows the main window back on the Computer tab. No console exceptions. |

### Notes and limits

- **Scope of the test.** One monitor at 1920×1080 with 100 % scaling; the setting was left on. With the switch off, or when the main window is not focused, the unchanged plain `capture_screen` path runs and Sollstice stays in the picture as before. Sollstice popup windows other than the main window and the island (for example an open context menu) are not excluded.
- **How `window_behind` was judged.** Only layouts seen in this session were observed (editor, terminal and chat app behind a maximised Sollstice window). The fallback path uses Windows' own next-window activation (`active_window`) while the window is hidden.
- **Visible side effects of the test session.** The test clicks and probes added real rows to Recent desktop activity ("Captured …", "Analysed the screen …"); `save_screenshots` is off, so no screenshot was stored in chat history. The main page was reloaded by the Vite dev server when scratch files were written into the project folder during testing; that belongs to the dev server, not to the capture (no page events fired during any capture).

## Eleventh pass: Auto-Allow Permissions in Settings → Privacy (2026-12-24)

The request was a new Privacy setting that lets Sollstice approve routine, non-destructive permission requests without a dialog, while destructive, sensitive and unknown actions keep asking. The existing approval gate lived in the agent loop (`tools::approval_spec` for built-in tools, `plugins::extension_approval` for extension tools) and was enforced in Rust, not in the prompt or the UI.

### Automated checks

| Command | Result |
| --- | --- |
| `cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check` | Pass. |
| `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | Pass, 0 warnings. |
| `cargo test --manifest-path src-tauri/Cargo.toml --lib` | Pass: 155 passed, 0 failed, 1 ignored (152 before; 3 new tests, plus new assertions in two existing ones). |
| `npm run typecheck` | Pass. |
| `npm run build` | Pass (same two Vite dynamic-import warnings, no error). |

New tests: `tools::tests::auto_allow_only_covers_routine_actions` (off by default; `read_file`, `create_folder`, `open_url` and registered-app `open_application` are auto-approved when on; `write_file` with and without `append`, `delete_path`, `click`, `type_text`, `press_key`, `clipboard_read`, `clipboard_set`, `manage_window`, `run_command`, `run_code` and an executable found on disk still ask; refused names (`cmd`, empty name) never ask and are never auto-approved; never-ask tools stay quiet; turning it off makes a read ask again), `tools::tests::auto_allow_never_covers_extension_or_unknown_tools` (MCP and plugin tools with effective approval `always` still ask; a `none` extension tool runs without a dialog; unknown names have no Auto-Allow entry), `settings::tests::auto_allow_survives_a_restart_and_old_files_default_to_off`, and the prompt test in `agent.rs` (the extra prompt bullet appears only when the setting is on).

### What changed

- **Settings.** `privacy.auto_allow_permissions` (boolean, default `false`) is stored in `settings.json` like the other Privacy switches; older settings files load with it off. `PrivacySettings` and the TypeScript `PrivacySettings` type gained the field, and `docs/settings.example.json` shows it.
- **One gate for every tool (`src-tauri/src/tools.rs`).** `tools::gate(ext, name, args, settings)` returns `GateDecision::Allow` (never asks), `GateDecision::Ask(ApprovalSpec)` (dialog) or `GateDecision::AutoApproved { reason }`. It builds the dialog content with `approval_spec` for built-in tools and `plugins::extension_approval` for extension tools, so built-in tools, plugin tools, MCP tools and future integrations all pass through the same function. When `auto_allow_permissions` is on and the tool is built-in (not an extension), the private `auto_allow_reason(name, args)` is checked: `read_file`, `create_folder`, `open_url`, and `open_application` only when `finder::launch_plan` returns `Installed` (registered apps and verified Start Menu shortcuts). Every other tool falls through to the dialog or to its existing confirmation switch. Extension tools are never auto-approved. `auto_allow_label(name)` is the public tool-level view used by Diagnostics.
- **Agent loop (`src-tauri/src/agent.rs`).** The approval block now matches on `tools::gate`. `AutoApproved` writes `[approval] Auto-allowed <name> (<reason>); Auto-Allow Permissions is on | run=<id>` to the log and runs the tool without a dialog, pending approval or focus change. `Ask` keeps the existing `chat:approval` flow unchanged. When the setting is on, the system prompt gets one extra bullet that lists the routine calls approved automatically, says writes, deletion, clipboard, window changes, terminal, code and plugin or MCP tools always open a dialog, and that clicks, typing and key presses follow the user's confirmation switches.
- **Diagnostics (`src-tauri/src/diagnostics.rs`, `src/pages/DiagnosticsTab.tsx`).** While Auto-Allow is on, the tool list marks the policy tools it covers as `auto` (with the limit in the note, for example "registered apps; executables found on disk still ask" for `open_application`); `write_file` and `click` stay `privacy`, always-ask tools stay `always asks`. The `Tools` → `Tool permissions` check states whether Auto-Allow is on or off and that clicks, typing and key presses follow the Privacy switches and are never auto-approved. Older diagnostics data without `auto` still renders.
- **Settings → Privacy (`src/pages/SettingsPage.tsx`, `src/lib/types.ts`).** New card between "Screen & screenshots" and "Agent confirmations": title "Auto-Allow", toggle "Auto-Allow Permissions" with the description "Automatically approve permitted actions without asking for confirmation each time.", a status pill (`Off · every gated action asks first` / `On · routine actions run without a dialog`), and a two-column explanation visible before the switch is enabled. Left column, "Approved automatically when on": reading files in the home folder (credential stores, browser profiles and Sollstice's own data stay blocked); creating folders, opening registered apps and http(s) links; actions that never ask anyway (folder listing, file and app searches, app and window lists, system or desktop information, pointer moves, memory and plan updates). Right column, "Never approved by Auto-Allow": writing, overwriting or deleting files, terminal commands and code execution, clipboard access and window changes always ask; clicks, typing and key presses are never approved automatically and still follow the "Ask before…" switches below; programs found on disk whose identity is not verified, and every plugin or MCP tool, keep their confirmation. The card notes that the choice applies to new chats and after a restart and that other approvals stay one-time decisions, and a footnote says Windows prompts and Sollstice's file and app limits are never bypassed and every action is still logged. The warning under "Agent confirmations" also appears when Auto-Allow is on (with the same accurate wording), and the Intelligence tab's "Tools & permissions" card and the Computer page note mention Auto-Allow. Docs updated: `CHANGELOG.md`, `README.md`, `SECURITY.md`, `docs/CONFIGURATION.md`, `docs/ARCHITECTURE.md`, `docs/PLUGINS.md`, `docs/settings.example.json`.

### Runtime verification (debug build, 1920×1080, single monitor, 100 %, WebView2 remote debugging)

The rebuilt debug app ran against the user's real settings. The user's saved Privacy switches had all four confirmations off, so `Confirm clicks`, `Confirm typing and key presses`, `Confirm app launches and links` and `Confirm file access` were turned on through the UI for the tests (and turned back off afterwards) to make the confirmations active. The card, switch state, status pill, warning text and save result were read from the running page; `settings.json` was read from disk after each save.

| Step | Result |
| --- | --- |
| Card before enabling | Privacy tab shows the "Auto-Allow" card with the "Auto-Allow Permissions" toggle off, the description (including "Other approvals stay one-time decisions."), the status pill `Off · every gated action asks first`, the corrected two-column explanation ("Approved automatically when on" / "Never approved by Auto-Allow"), the footnote and the enabled Save button once changed. Screenshots of the final card (off and on) were viewed and match the existing Privacy card styling. |
| Enable and save (05:58 UTC) | Clicking the switch set it on: the pill changed to the green `On · routine actions run without a dialog`, the "Agent confirmations" card showed the Auto-Allow warning, and **Save changes** wrote `"auto_allow_permissions": true` to `settings.json`. |
| Persistence after restart (05:59 UTC) | The app was closed and started again. Settings → Privacy showed the switch still on, the pill `On · routine actions run without a dialog` and the Auto-Allow warning; `settings.json` still had `auto_allow_permissions: true`. |
| Routine read, Auto-Allow on (06:00:05 UTC) | With the confirmations on, a chat request to read `AutoAllowTest.txt` called `read_file`. No approval dialog appeared; the log wrote `[approval] Auto-allowed read_file (reading a file in the home folder); Auto-Allow Permissions is on | run=1eaade14…` at 06:00:08.227. The tool card read `Read ~/AutoAllowTest.txt (21 bytes)` and the reply named `zebra42`. |
| Protected delete, Auto-Allow on (06:00:18 UTC) | A request to delete `AutoAllowTest.txt` opened the dialog `Delete a file permanently` ("Permanently delete ~\AutoAllowTest.txt … cannot be restored"). **Deny** was clicked; the file was still on disk (21 bytes), the tool card said `Action denied by the user`, and the log had no Auto-allowed line for `delete_path`. |
| Protected overwrite, Auto-Allow on (06:00:34 UTC) | A request to overwrite the file with `write_file` opened the dialog `Change a file on disk` ("Write ~\AutoAllowTest.txt (7 characters, 7 bytes) … existing content may be overwritten"). **Deny** was clicked; the file still contained "The word is zebra42." and no Auto-allowed line was logged. |
| Disable and save (06:00:49 UTC) | Switching Auto-Allow off changed the pill back to `Off · every gated action asks first` and removed the Auto-Allow warning; **Save changes** wrote `auto_allow_permissions: false` while the four confirmations stayed on. |
| Read with Auto-Allow off (06:00:56 UTC) | The same read request now opened the dialog `Let Sollstice read a file` ("Read ~\AutoAllowTest.txt …"). **Deny** gave `Action denied by the user`; no Auto-allowed line was logged. |
| Normal approval (06:01:10 UTC) | The read request again showed the dialog; **Approve once** ran the tool (`Read ~/AutoAllowTest.txt (21 bytes)`) and the reply named `zebra42`; no Auto-allowed line was logged. |
| First restore (06:01:27 UTC) | The four Confirm switches were turned back off and saved; `settings.json` matched the original privacy block plus `auto_allow_permissions: false`. The test conversation, the two auto-extracted memories from it and `AutoAllowTest.txt` were removed. |
| After review fixes (06:10 UTC) | Auto-Allow and the four confirmations were turned on again through the UI and saved. `run_diagnostics` returned `read_file`, `create_folder`, `open_url` and `open_application` as `auto` (with the notes "approves reads of home-folder files", "approves creating folders", "approves http(s) links" and "approves registered apps; executables found on disk still ask"), `write_file` and `click` as `policy`, `delete_path` and `manage_window` as `always`; the `tools-policy` check explained the on state and that clicks, typing and key presses follow the Privacy switches and are never auto-approved. |
| `create_folder`, Auto-Allow on (06:10:37 UTC) | A chat request to create the folder `SollsticeAutoAllowTmp` called `create_folder`. No dialog appeared; the log wrote `[approval] Auto-allowed create_folder (creating a folder in the home folder); Auto-Allow Permissions is on | run=a4599866…` at 06:10:41.322; the tool card read `Created folder ~/SollsticeAutoAllowTmp` and the folder existed on disk. |
| Registered app, Auto-Allow on (06:10:49 UTC) | A chat request to open Notepad called `open_application`. No dialog appeared; the log wrote `[approval] Auto-allowed open_application (opening a registered application); Auto-Allow Permissions is on | run=fb77e3c9…` at 06:10:53.662; the tool card read `Opened notepad` and a Notepad process appeared (none was running before). |
| Final restore | Auto-Allow and the four Confirm switches were turned back off and saved; `settings.json` holds the original privacy values plus `auto_allow_permissions: false`. The extra test conversation, the one auto-extracted memory from it, the test folder and the Notepad process were removed. |

### Notes and limits

- **What was exercised live.** Enabling, persistence across a restart, disabling, auto-approved `read_file`, `create_folder` and registered-app `open_application`, the dialog for a protected delete, the dialog for a protected overwrite, denial, a normal "Approve once" approval and the Diagnostics labels were all run in the app with the local model.
- **What is covered by unit tests only.** `open_url` auto-approval was not run in chat (it would open a browser window); `click`, `type_text`, `press_key`, clipboard, window, terminal and code tools staying un-auto-approved and an executable found on disk still asking are unit-tested. A `FoundFile` inside a program folder could not be created without administrator rights; the code path (`auto_allow_reason` matches only `Installed`) keeps it out of Auto-Allow.
- **Extension tools.** No plugin or MCP server was connected in the running app during this pass. `tools::gate` keeps them on the dialog path; the new unit test covers an `always` MCP tool, an `always` plugin tool and a `none` read-only extension tool.
- **Remembered permissions.** The only remembered permission is Auto-Allow itself (the fixed routine list, persisted in `settings.json`). Approving any other action stays a one-time decision for that call; the dialog has no "always allow".
- **Timing.** Each run reads the settings when it starts, so flipping Auto-Allow applies to the next message, not a run already in progress.
- **Test artefacts.** The agent's test actions remain as real rows in Recent desktop activity (reads, folder creation, app launch, denied delete and write). The user's Privacy switches were restored to their original values (four confirmations off, Auto-Allow off).

## Twelfth pass: desktop agent and screen observation (2026-12-24)

This pass added full mouse and keyboard control (`scroll`, `drag`, `ui_control`,
`manage_window` close/move/resize, verified input), the agent's `screenshot`
tool with post-action checks, the Settings → Privacy → Screen Observation
section, the background observation engine and the island/Home/Voice
indicators. **It was checked with automated tests, a temporary live integration
test against Notepad and the app running on the same Windows 11 machine**
(single 1920×1080 monitor at 100 %, Ollama `qwen3-vl:2b-instruct-q4_K_M`,
`num_ctx` 8192). The debug executable was launched with Vite on
`127.0.0.1:1420`.

### Automated checks

| Command | Result |
| --- | --- |
| `cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check` | Pass. |
| `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | Pass, 0 warnings. |
| `cargo test --manifest-path src-tauri/Cargo.toml --lib` | Pass: 176 passed, 0 failed, 1 ignored (the opt-in live whole-PC search test). |
| `npm run typecheck` | Pass. |
| `npm run build` | Pass (same two Vite notes as before). |
| `node -e "JSON.parse(fs.readFileSync('docs/settings.example.json'))"` | Pass; the example contains the two `privacy.observe_*` keys. |

### What the new unit tests cover

- **Observation** (`observation::tests`): a 32×18 luma signature changes when a
  region gets darker and stays equal for identical frames; the security-screen
  matcher skips `consent.exe`, `logonui.exe`, `lockapp.exe`,
  `credentialuibroker.exe`, the UAC secure desktop and a “Windows Security”
  sign-in title while keeping ordinary windows; prompt/summary composition;
  the observation memory stores and clears and never reuses a summary from an
  earlier watching session; `attachment_png` keeps small pictures and limits a
  large one to 1280 px, or to 768 px when the model context is 8192 tokens or
  less (PNG signature and dimensions read back); `attachment_max_side`
  thresholds.
- **UI Automation** (`ui::tests`): the inspect JSON parser reads roles, names,
  bounds and text, marks password fields and drops password values; the action
  JSON parser reports success, candidates, errors and refusals; the control
  request validator refuses unknown actions, missing target names and
  `set_text` without a value; the bundled scripts are checked for the
  password-field guards, safe real clicks (`ClickOn`: target in front, window
  under the pointer belongs to the target app), the off-screen refusal in the
  invoke fallback and exact argument passing.
- **System** (`system::tests`): `choose_monitor_index` picks the monitor with
  the largest overlap, breaks ties through the window centre, falls back to the
  primary monitor and handles displays placed at negative x/y coordinates.
- **Tools and approvals** (`tools::tests`): the catalogue offers 28 tools
  including `scroll`, `drag`, `ui_control` and `screenshot`; `scroll`, `drag`
  and `ui_control` follow `confirm_clicks`, `ui_control` `set_text` follows
  `confirm_typing`; `manage_window` close/move/resize always ask; `screenshot`
  is `none` for local Ollama and withheld/refused for the cloud provider and
  when screen access is off; Auto-Allow never approves `scroll`, `drag`,
  `ui_control`, `screenshot` or `manage_window`; invalid arguments
  (`scroll` without amount, unknown `ui_control` action, missing name,
  `set_text` without value) fail cleanly; a padded or mixed-case `ui_control`
  action (`" SET_TEXT "`, `Set_Text`) still asks for typing approval when
  `confirm_clicks` is off.
- **Agent** (`agent::tests`): context-overflow error messages are recognised
  and the screenshot picture in history is found for the text fallback; the
  repeated-input guard (`repeated_input_call`) skips the same desktop input
  after only look tools (for example `screenshot`) and allows it again after a
  different input, and lists which tools are guarded.
- **Settings** (`settings::tests`): the two new defaults (off, 5 s), interval
  snapping and persistence.

### Live checks in the running app

- **Desktop-control integration test** (temporary `src-tauri/tests/live_desktop.rs`,
  run twice, then deleted): a real Notepad window was focused through
  `manage_window` (foreground verified); `move_mouse` to (140, 120) read the
  cursor back; resize to 900×560 read the rectangle back; `manage_window close`
  closed the window; `ui::inspect_ui` read 31 controls; `ui::control set_text`
  filled the “Text editor” document with the text verified through UI
  Automation; a real mouse click on the File menu opened the menu (the New tab
  was read); `press_key` Ctrl+End and `type_text` put two full sentences into
  Notepad (verified through the UIA value after the pacing fix); pointer moves
  were verified within ±1 px; left click, double-click, right click, scroll and
  a drag ending at (420, 360) all succeeded; closing a WinForms test window
  with a refused-close guard returned an error saying the window was still
  open.
- **Screen Observation UI** (via the WebView debug port): the Screen
  Observation card renders; the Observe switch, frequency **Every 3 s** and
  **Save changes** wrote `observe_screen_continuous: true` and
  `observe_interval_secs: 3`; starting continuous mode showed the **Observing**
  chip and the **Pause watch** button on the island; pausing logged the pause
  and showed **Watch paused** / **Resume watch**; an unchanged screen produced
  no repeated vision calls at the 3 s interval; resuming and focusing Notepad
  produced one update (“Screen observation updated: Notepad.exe — …”) and the
  Settings card showed **LATEST OBSERVATION** with the real local vision
text (the island was not in it); ending continuous mode cleared the
  observation, returned the island to Ready and stopped all updates; turning
  the Observe switch off and saving while continuous mode ran removed the
  **Observing** chip and produced zero observations; with the cloud provider
  selected as an unsaved draft the card showed “OFF · NOT SHARED WITH THE
  CLOUD PROVIDER” and a warning.
- **Agent `screenshot` tool in chat**: asked “Use the screenshot tool to look
  at my screen now” twice with the local model. The tool ran (log
  `Agent screenshot: sollstice.exe — Sollstice Island`) and returned the
  active window, controls and description. With the 2B vision model the
  attached picture first overflowed the 8192-token context (HTTP 400
  `request … exceeds the available context size`); after limiting the picture
  to 1280 px it still needed 8267 tokens. The new fallback then removed the
  picture, described it with the local vision model, logged a WARN, showed a
  notice and finished the reply in 6 steps. A second prompt showed the same
  fallback working repeatedly, but the 2B model looped between `screenshot`
  and `get_desktop_context`; the run was stopped with **Stop** and the log
  recorded “Reply stopped by the user after 8 step(s)”.
- **Restored state.** The four test conversations were deleted through the
  sidebar dialog; Settings → Privacy → Screen Observation was set back to
  Observe off and **Every 5 seconds**; saved settings match the original
  values; no new memories were extracted; no test Notepad remains.

### Post-audit fixes (same pass)

An independent audit found gaps that were fixed before this report: (1)
`ui_control` now normalises its `action` (trim + lower case) through one helper
used by both the approval gate and execution, so `" SET_TEXT "` can no longer
skip the typing confirmation; a test covers it. (2) Automatic observation is a
session owned by both sides: `observe_screen` takes a session id (refused when
`observe_screen_continuous` is off), `ObservationMemory` only reuses an
unchanged-screen summary inside the same session, and the new
`forget_observation` command clears the frame when watching stops or pauses,
so a summary captured before a pause or in an earlier session can no longer be
shown or sent as fresh. (3) `ui_action.ps1` real clicks now use `ClickOn`: the
target (or another window of the same app, such as its pop-up menu) must be in
front and must own the window under the click point, the invoke fallback
refuses off-screen controls, and the pointer is still read back. (4) The same
desktop input repeated after only read-only tools (a screenshot → click →
screenshot → click loop) is skipped, while a different action or a changed
screen still runs. (5) The `screenshot` picture attached for a vision chat
model is 768 px on the long side when `num_ctx` is 8192 or less (1280 px for
larger contexts). This item was wrong to say it fits the default context without
the fallback: live re-testing in the Thirteenth pass showed 8194 tokens against
the 8192-token window on the first picture request, which triggered the
fallback. The Thirteenth pass fixed the size (see below). (6) Docs were corrected
(command count 81, test claims, wording on what `click` verifies).

These post-audit changes were checked with `cargo fmt --check`, clippy, the
unit tests (now 176 passed, 1 ignored), typecheck, production build and a
standalone `focus` run of `ui_action.ps1` (PowerShell compiled the updated
`ClickOn` helper and focused a visible control whose accessible name contained
the search text, returning the normal JSON result). The `ClickOn` path itself
was **not** run on a real window after the change, and the other post-audit
changes were **not** re-run live in the app: the app was stopped for the
rebuild and only restarted afterwards to confirm it starts.

### Not verified at runtime in this pass

- **Multiple monitors live.** This PC has one 1920×1080 display. Monitor
  choice by overlap/centre/primary, negative-origin monitor layouts and
  coordinate capture are covered by unit tests and reading the code only; no
  second monitor was connected.
- **A full task completed by the AI acting on another app.** The 2B model
  looped and was unreliable at multi-step desktop control; the individual
  tools were verified by the integration test and by the `screenshot` tool
  run, not by a model completing an end-to-end task such as opening an app and
  clicking through it. A larger tool-capable model was not available.
- **Windows security screens live.** Skipping `consent.exe`, `logonui.exe`,
  `lockapp.exe`, credential prompts and the UAC secure desktop is unit-tested
  through the process-name and title rules; no real UAC, lock screen or
  sign-in screen was shown during the pass. Reading a real password field
  through `ui_control` was not attempted (the script check and the JSON
  handling are tested).
- **Elevated windows.** UI Automation cannot reach administrator windows from
  a normal process; the refusal path was not triggered live.
- **High-DPI and mixed-scale displays.** Only 100 % scaling on one monitor was
  used live.
- **Cloud provider with observation.** Only the local provider was live. The
  cloud-off state and warning were checked as a settings draft; no cloud
  request was made.
- **Earlier-pass gaps.** Everything listed under earlier passes and not
  marked verified remains unverified.

## Thirteenth pass: live re-tests and 768 px screenshot fix (2026-12-24)

This pass re-tested the Twelfth-pass post-audit items that had only been unit
tested. All live checks below ran on the same Windows 11 PC (single 1920×1080
display at 100 %, Ollama `qwen3-vl:2b-instruct-q4_K_M`, `num_ctx` 8192, debug
exe with Vite on `127.0.0.1:1420`). App data was backed up first and restored
afterwards; test artefacts were removed.

### Automated checks

| Command | Result |
| --- | --- |
| `cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check` | Pass. |
| `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | Pass, 0 warnings. |
| `cargo test --manifest-path src-tauri/Cargo.toml --lib` | Pass: 178 passed, 0 failed, 1 ignored (the opt-in live whole-PC search test). |
| `npm run typecheck` | Pass. |
| `npm run build` | Pass (same two Vite notes as before). |
| `docs/settings.example.json` JSON parse | Pass. |

### Bugs found and fixed in this pass

- **768 px screenshot overflowed the default context.** With a fresh
  conversation, default tools (26) and Notepad focused, asking the model to
  call `screenshot` produced 8194 tokens on the first request that carried the
  768×432 picture, HTTP 400 from Ollama and the WARN `Screenshot picture did
  not fit the model context; retrying with a text description`, followed by the
  fallback notice. Fix: shorter coordinate schema text, tool descriptions,
  plan guidance and desktop-context text; a compact screenshot control list
  (up to 24 controls, `@x,y WxH`, focused `*`, `[disabled]`, values capped at
  120 characters) and shorter caption in `observation.rs`; and
  `compact_for_image_context` in `agent.rs`, which runs before every model
  call once a picture is attached and keeps the current request, the newest
  screenshot caption with its picture and only the latest assistant tool-call
  step, shortening earlier tool results and captions and capping retained tool
  output at 1600 characters. New tests:
  `default_prompt_and_tools_stay_compact_enough_for_768px_screenshot` and
  `image_context_compaction_keeps_newest_picture_and_latest_step_only`.
- **Stale stream when a reply finishes before `send_chat` responds.**
  `handleDone` in `src/store.ts` now records the finished run id in
  `finishedRuns` (the call was later removed from the first branch because the
  common path already records it), so the `send_chat` response is treated as
  already ended and returns to idle. This has no unit test (no frontend test
  runner) and was verified live only.

### Live checks in the running app

- **768 px screenshot fits the default 8192-token context.** After the fix,
  fresh conversation, backup-restored default state, Notepad
  `Pass3 Shot.txt - Notepad` focused, prompt `Call the screenshot tool now.`.
  A temporary loopback proxy recorded 20 `/api/chat` requests: the first (no
  picture) was 5571 prompt tokens and called `screenshot`; the remaining 19
  each carried a 768×432 PNG and returned HTTP 200 at 6788–7454 prompt tokens
  (first picture request 7448, maximum 7454). No HTTP 400, no overflow WARN
  and no fallback notice appeared. The 2B model looped `screenshot` ↔
  `get_desktop_context` until the 20-step limit (`Sollstice stopped after 20
  model steps (the step limit).`). Earlier partial fixes showed 8270, 8316 and
  8436 tokens and still overflowed; those runs are superseded.
- **`ui_control` ClickOn click and guards** (temporary
  `src-tauri/tests/live_pass3_ui.rs`, run once, then deleted): a real
  `ClickOn` click opened Notepad's File menu; covering the target with a
  topmost window was refused with `Another window is in front at (230, 240)`;
  a foreground mismatch was refused with `The target window is not in front`.
- **Approval gate for `scroll`, `drag`, `ui_control set_text` and
  `screenshot`** (local mock Ollama on a temporary port, all `confirm_*` on):
  `scroll` showed the dialog `Scroll on your desktop` — Deny denied it;
  Approve with Notepad focused returned `Scrolled up by 1 notches at (400, 300)`
  and active `Gate Notes.txt - Notepad`. `drag` showed a dialog — Deny denied
  it; Approve returned `Dragged with the left button from (300, 260) to
  (520, 260)`. `ui_control set_text` showed `Write into a desktop control` —
  Deny denied it; Approve returned `Set the text of Document "Text editor" to
  'pass3 approved text'. via ValuePattern in “Gate Notes.txt - Notepad”.`,
  ok=true. `screenshot` showed no dialog and ran ok=true.
- **Auto-Allow boundaries** (Auto-Allow on, `confirm_*` on, example plugin and
  example MCP server): `read_file`, `create_folder` and registered
  `open_application` (Notepad) ran without a dialog with log
  `[approval] Auto-allowed <tool>`; `screenshot` showed no dialog and no
  auto log. `click`, `type_text`, `write_file`, `delete_path`,
  `clipboard_read`, `clipboard_set`, `manage_window`, `run_command`,
  `run_code`, plugin tool `add_note`, MCP tool `word_count`, `scroll`, `drag`
  and `ui_control set_text` each showed a dialog, Deny denied them and no auto
  log appeared. An untrusted executable (`pass3-untrusted.exe`) showed the
  `Open a program found on disk` dialog and was denied. Unknown tool
  `future_integration` showed no dialog and returned `Unknown tool
  future_integration.` (ok=false, denied=false). `open_url` was covered by
  unit tests only in this pass.
- **Continuous observation pause/end/new session** (real local vision model,
  Every 3 s): pausing logged the pause, the island showed Watch paused /
  Resume watch, the latest observation was cleared and no observation ran
  while paused. Resuming produced one fresh update after 16.3 s on an
  unchanged screen (`LATEST OBSERVATION · SCREEN CHANGED`). Ending continuous
  observation cleared the island to Ready / MIC OFF and no log lines followed
  for 7 s. A new continuous session produced a fresh update after 16.3 s on
  the unchanged screen with `SCREEN CHANGED`; the old frame was not reused.
  Continuous observation was ended again afterwards.
- **Island fullscreen step-aside and deliberate open** (a temporary topmost,
  borderless 1920×1080 WinForms window): with that window focused the log
  showed `Foreground fullscreen: true`, `overlay_foreground_fullscreen` was
  true, `.island-root` had opacity 0 / `scale(0.94) translateY(-10px)` and the
  native `Sollstice Island` window had `IsWindowVisible` false. Deliberate
  open with `overlay_set_view {view:"collapsed", height:null, show:true,
  reveal:true}` showed the island (opacity 0.96, native visible) at 0.8 s and
  4.3 s and hid it again by 9.5 s. Reveal plus an opener click showed the
  expanded 470×140 panel at 1.1 s and 4.3 s, then auto-collapsed at about
  8 s. Closing the helper logged `Foreground fullscreen: false`, the flag
  returned false and the collapsed island returned (opacity 0.96, native
  visible, opener `Open Sollstice island. Ready`).
- **Settings persistence for observation and Auto-Allow.** Settings → Privacy
  set Auto-Allow ON, Observe ON, Every 3 s and Save; backend and `settings.json`
  stored true/true/3. After a rebuild and restart the backend, disk file and
  UI still showed true/true/3 and no observation started until continuous was
  started by hand.
- **Restored state.** The backup copy of the app data folder was restored
  (settings: Auto-Allow off, Observe off, Every 5 s, `confirm_*` off, Ollama URL
  `http://127.0.0.1:11434`, `num_ctx` 8192, no plugins or MCP servers; database
  counts back to the pre-test values). Test files in the home folder, the
  temporary UI folder, the temporary integration test and the temporary
  backup/test folders were deleted; no test Notepad, proxy or mock process was
  left running. The app was then started normally (without the debug port) in
  its default state and left open.

### Not verified at runtime in this pass

- **`open_url` under Auto-Allow.** Covered by unit tests only; no browser was
  opened during the boundary check.
- **A full task completed by the 2B vision model.** The model still looped
  tools until the step limit. The 768 px fit was measured by a loopback proxy
  that forwarded requests to the real local Ollama; token counts are Ollama's
  `prompt_eval_count`.
- **The 768 px fit was measured in a fresh conversation with default settings
  only.** A long conversation history, a large system-prompt addition (for
  example saved memories, a custom prompt, a long automatic observation or
  context elements) or a non-default `num_ctx` was not re-measured live after
  the fix; the overflow fallback remains as the safety net. While a picture is
  attached, compaction keeps only the latest tool-call step in full and
  replaces earlier steps of the run with a short placeholder, so a multi-step
  task that takes a screenshot keeps earlier tool results only as text
  placeholders. That tradeoff was not changed in this pass.
- **Real fullscreen games and exclusive fullscreen.** The step-aside was tested
  with a topmost borderless WinForms window, not a real game or video player.
- **Multiple monitors, high DPI, Windows security screens and elevated
  windows.** Same limits as the Twelfth pass; only one 1920×1080 display at
  100 % was used live.
- **Frontend store race fix.** Verified live only; there is no frontend test
  runner in this project.
- **Earlier-pass gaps.** Everything listed under earlier passes and not
  marked verified remains unverified.

## Fourteenth pass: release bundles and final ship checks (2026-12-24)

This pass built the release bundles, verified the built artefact and ran the
full verification suite and a secrets/personal-data sweep. Environment:
Windows 11 x64, one 1920×1080 display at 100 %, Rust 1.100.0, Node.js 26.8.1,
npm 11.19.0, Ollama 0.40.25 with `qwen3-vl:2b-instruct-q4_K_M`, `num_ctx`
8192. `tauri.conf.json` bundles `targets: "all"`; no updater plugin or endpoint
is configured. The NSIS toolchain was already cached and `npm run tauri:build`
downloaded WiX 3.14.1 from its official GitHub release, validated its hash and
extracted it.

### Automated checks

| Command | Result |
| --- | --- |
| `cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check` | Pass. |
| `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | Pass, 0 warnings. |
| `cargo test --manifest-path src-tauri/Cargo.toml --lib` | Pass: 178 passed, 0 failed, 1 ignored (the opt-in live whole-PC search test); includes the Node-backed example plugin and example MCP integration tests. |
| `npm run typecheck` | Pass. |
| `npm run build` | Pass (same two Vite notes as before). |
| `docs/settings.example.json` JSON parse | Pass. |

### Release build and bundle checks

- **Build:** `npm run tauri:build` exited with code 0 in 4 min 35 s and
  reported two bundles:
  - `src-tauri/target/release/bundle/msi/Sollstice_0.1.0_x64_en-US.msi` —
    6,148,096 bytes (5.86 MiB), SHA-256
    `ef3b71b9c0ca7621d05e49624b89c946ef79ccebd6818eb917a081d59f44d8d0`.
  - `src-tauri/target/release/bundle/nsis/Sollstice_0.1.0_x64-setup.exe` —
    4,683,868 bytes (4.47 MiB), SHA-256
    `c09e372f624f3fc32ab0b470b2018e8ac9b42e00ccf803ca0766f356d2d18449`.
  - App executable: `src-tauri/target/release/sollstice.exe` —
    14,601,728 bytes, SHA-256
    `0ec755dac447964d2c87db780cf5bc80ad907910760a85c88db6f1dcfa77c346`.
- **Product metadata and signatures:** executable and NSIS setup report product
  name `Sollstice`, version `0.1.0`; all three files have Authenticode status
  `NotSigned` (no code signing configured).
- **MSI:** administrative extraction
  (`msiexec /a … /qn TARGETDIR=<temp>`) produced
  `PFiles/Sollstice/sollstice.exe` at 14,601,728 bytes, so the MSI contains the
  app payload. The MSI was not installed (the default MSI install is
  per-machine and needs administrator rights).
- **NSIS install and uninstall:** `Sollstice_0.1.0_x64-setup.exe /S` exited with
  code 0 and installed `sollstice.exe` (14,601,728 bytes) and `uninstall.exe` in
  `%LOCALAPPDATA%\Sollstice`, with an uninstall entry `Sollstice`, version
  `0.1.0`, publisher `Sollstice contributors`. After the live checks below,
  `uninstall.exe /S` removed the install folder and the uninstall entry; the app
  data folder was kept.

### Live checks from the installed NSIS app

The installed `%LOCALAPPDATA%\Sollstice\sollstice.exe` was launched with the
WebView2 debug port for inspection and the backed-up default app data (16
conversations, 108 messages, 12 memories; confirmations off; Ollama at
`http://127.0.0.1:11434`):

- **Chat:** typed `Reply with exactly one short sentence: hello from the release
  build.` in Home and pressed Send. The real local model replied in 1 step:
  `hello from the release build.`; the conversation was saved with roles
  `user`, `assistant`, no error banner, and the composer returned to Send. In
  the background, automatic memory extraction added one memory (`hello from the
  release build.`, source `auto`), which shows extraction working.
- **Dynamic Island:** the overlay target showed the collapsed opener
  `Open Sollstice island. Ready` at opacity 0.96. Opening it showed the panel
  (464×218) with Ready / MIC OFF, the latest conversation text and the header
  controls (history, open main window, collapse). The manual `Collapse the
  island` control returned it to the collapsed opener; auto-collapse was also
  seen after the idle delay. `overlay_foreground_fullscreen` was false.
- **Settings persistence:** in Settings → Privacy the UI switch `Confirm app
  launches and links` changed from unchecked to checked; **Save changes**
  cleared the unsaved flag and stored `privacy.confirm_launch: true` in both
  the backend and `settings.json`. After stopping and restarting the installed
  app, the backend, `settings.json` and the UI switch still showed true, and the
  new conversation and auto-extracted memory were still present (17
  conversations, 13 memories). The switch was turned off again and saved
  (backend and disk false).
- **Memory:** on the Memory page a test memory was saved through the form
  (present in the list and backend), found through the search box
  (`cobalt`), and deleted through the Delete memory dialog; the list returned
  to its previous count and the text was gone. (At that point the list held
  13 memories: the 12 original ones plus the auto-extracted chat memory from
  above.)
- **Voice page:** rendered `Speak to Sollstice`, `Wake word`, the Active models
  section, local-engine text and the voice controls; `get_voice_status`
  returned platform, local TTS/STT availability, voices and detail. No
  microphone, playback or key was used.
- **Plugins and MCP pages:** **Add example plugin** installed Example Notes in
  the disabled state with `files` and `context.read` unapproved; **Remove**
  opened `Remove Example Notes?` and **Remove plugin** removed it. **Add example
  MCP server** added Example Words. One status read taken immediately after
  adding showed `connected: false` with `status: "error"` while the server was
  still starting; the next read showed it connected with three tools
  (`word_count`, `extract_keywords`, `write_report`; the first two marked
  read-only), and **Remove server** removed it. Backend and `settings.json`
  returned to `{ plugins: {}, mcp_servers: [] }`.
- **Diagnostics:** Settings → Diagnostics ran automatically and **Run
  diagnostics** ran again: 18 checks across App, AI, Memory, Voice, Desktop,
  Tools and Plugins — 15 ok, 2 off (no Gemini key saved; no plugins or MCP
  servers installed), 1 warn (14 failed tool runs in the older local history;
  the latest was an ambiguous `open_application` match for “Discord”). The
  Activity log loaded and showed INFO entries.
- **Health:** the application log written during the whole installed-app run
  contained 0 WARN and 0 ERROR lines; the WebView reported 0 runtime
  exceptions or error log entries.
- **Restored state:** the test installation was removed with
  `uninstall.exe /S`; the app data folder was restored from backup
  (`settings.json` defaults, database 16 conversations / 108 messages / 12
  memories / 63 actions / 18 error-log rows / 9 app-usage rows, integrity
  `ok`, empty `plugins` and `mcp-servers`, baseline `mcp/example-words` and
  `plugin-data/example-notes` folders). The release executable was then started
  normally without the debug port and left running; it logged startup and
  island load and the restored counts stayed unchanged.

### Whole-repo secrets and personal-data sweep

A script scanned the repository text files (excluding `node_modules`,
`src-tauri/target`, `dist`, `brand` image sources and the ignored
`.cloud-attachments` folder) and listed secret-like file types. Results are
reported by file/type only; no values are reproduced here.

- **Files:** no `.env`, `.pem`, `.key`, `.p12`, `.pfx`, `.db`, `.sqlite` or
  `.sqlite3` files in the scanned tree (`.gitignore` already excludes them).
- **Keys and tokens:** 0 Google API key prefixes, 0 GitHub, Slack or AWS tokens,
  0 private-key blocks and 0 JWT-like tokens. One `sk-…`-shaped string appears
  in `src-tauri/src/memory.rs`; it is a short fake value used by the unit test
  that secret filtering rejects, not a credential.
- **Personal data:** 0 absolute Windows user paths, 0 `/home/...` paths, 0
  private IP addresses and 0 occurrences of the local machine user name in the
  scanned sources. The email-like regex matched only icon filenames
  (`128x128@2x.png`) in `docs/BRAND.md`, `scripts/brand-export.mjs` and
  `src-tauri/tauri.conf.json`.
- **Long strings (40+ characters):** matches were lockfile integrity hashes and
  source/test identifiers, not credentials.

### Not verified at runtime in this pass

- **MSI installation.** The MSI payload was checked by administrative
  extraction only; it was not installed through `msiexec`.
- **Interactive installer wizard and SmartScreen prompt.** The NSIS setup was
  run with `/S` only; Authenticode status was checked with PowerShell
  (`NotSigned`) but no SmartScreen warning was clicked through.
- **Code signing and auto-updates.** Neither exists; the unsigned/no-updater
  wording in README and docs describes that state.
- **Other runtime gaps from earlier passes.** Multiple monitors, high DPI,
  real security screens, elevated windows, live Gemini/cloud speech and the
  other unverified items listed under the earlier passes remain unverified.
- **Brief MCP status right after adding.** The first status read after **Add
  example MCP server** returned `connected: false` with `status: "error"`
  before the process finished connecting (next read: connected, 3 tools). The
  card may briefly show that status while connecting. This was not changed in
  this pass and is recorded as a minor open item; adding, connecting, tool
  discovery and removal all worked.
- **Non-Windows bundles.** Only Windows x64 was built, matching v0.1 scope.

## Eleventh pass: Sollstice Mobile (desktop side) (2026-12-24)

Added the desktop Mobile Access backend (`src-tauri/src/mobile/`) and Settings → Mobile Access (`src/components/MobileAccessPanel.tsx`). The native iPhone app, Xcode project, build script and iOS workflow were written in the local working copy (`mobile/` and `.github/workflows/ios-ipa.yml`), which was **ignored by git and not published in this repository yet** at that time (published later — see the iPhone publication section above); the desktop side is included. Only the desktop side could be run on this Windows 11 machine. The iOS app was not compiled at that time, and no `.ipa` existed then. Details are in [MOBILE.md](MOBILE.md).

### Automated checks

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Pass. |
| `cargo clippy --all-targets -- -D warnings` | Pass, 0 warnings. |
| `cargo test --lib` | 190 passed at that time, 0 failed, 1 ignored (historical count; current count 197 passed). Includes 12 new mobile unit tests (token hashing, pairing code shape/TTL/single use/lockout, device expiry and revocation, bind mode and private-address checks, QR SVG, run ownership, activity bounds). |
| `npm run typecheck` | Pass. |
| `npm run build` | Pass. |
| `npm run tauri:build` | Exit 0. MSI 6.42 MiB (`569ede242fec6ae56d092144113a13159f7728b2ec67ffbb625e3199f227f177`), NSIS setup 4.87 MiB (`6ad980cb0dd0b34a28fb801da2813b738ec4502671df3248903b262097e01d5b`), `sollstice.exe` (`08d9331514485d3ea344d5156172d9b3cc4d06e931de3aa3f1942f1961d29705`). Unsigned, as before. |
| `bash -n mobile/scripts/build_ipa.sh` | Local working copy only at that time (`mobile/` was not in this repository yet): pass (script not run: needs macOS/Xcode). |
| Static iOS checks | Local working copy only at that time (`mobile/` was not in this repository yet): all 17 Swift files pass a delimiter-balance scan; `Info.plist`, `Contents.json` and the shared scheme parse as XML/JSON. No Swift compiler was available, so this is not a compile check. |

### Live API and WebSocket pass (debug build + Vite, real Ollama on `127.0.0.1:48399`)

**119/119 checks passed.** Real model `qwen3-vl:2b-instruct-q4_K_M`; real mouse, keyboard, clipboard and a 1920×1080 monitor. Covered: ping; 401 without a token; pairing with a wrong code, single use, attempt lockout, SVG QR, hash-only `mobile.json` and no token in logs; events WebSocket hello and ping/pong; model list and switch (and refusal of unknown/empty models); streaming chat deltas, saved reply, shared SQLite history and desktop conversation list; regenerate; edit; cancel; activity; multi-device run ownership (403/404); real agent `open_application` approval flow (Calculator opened, tool result, final reply); manual override cancelling an active run; screen WebSocket JPEG frames (960×540 from the 1920×1080 monitor) with metadata and sequence; config changes; stop; screen capture disabled and Use-screen refusals; pointer move/click/double-click/right-click/scroll/drag; typed text and clipboard proof (`123+456`, Enter, Ctrl+C → `579`); keys and shortcuts; refusals for shell actions, `/api/tools`, bad launches, invalid windows/keys and unauthenticated calls; Disconnect all closing sockets while keeping tokens valid; revoke closing sockets and returning 401; disabling stopping the server and closing the port, then re-enabling; Tailscale-missing message; public-IP bind refusal.

### Desktop UI pass (WebView2 via DevTools protocol)

**14/14 checks passed** against the debug build with Vite: Settings → Mobile Access tab, live server status and Tailscale guidance, QR generated as SVG with one-time code and countdown, backend pairing active with no token fields, Cancel code clearing both, draft toggle showing and hiding Save & apply without stopping the server, no uncaught JavaScript exceptions. Screenshot reviewed.

### Release executable smoke pass

Rebuilt release bundles and started `src-tauri/target/release/sollstice.exe` (bundled frontend, same `%APPDATA%` settings with Mobile Access on localhost).

- **API/WebSocket: 22/22 checks passed.** Server running on `127.0.0.1:48399`; ping public with protocol 1; no-token 401; 8-digit pairing code with SVG QR; pairing succeeds and the code is single-use (400 on reuse); authenticated status and 8 Ollama models; events hello and ping/pong; a real streamed Ollama reply (`RELEASE_SMOKE_OK`, 5 deltas) saved in SQLite and visible to the desktop through `get_messages`; monitor list (primary monitor 1920×1080); real 960×540 JPEG screen frames (45,442 bytes) with metadata and active-stream status; remote mouse move and Esc key reaching Windows; `mobile.json` holding only hashes; revoke returning token 401.
- **UI: 10/10 checks passed** in a dedicated pass (the first combined smoke script scored 22/25 because its plain DOM `.click()` did not open Radix tabs or the confirmation dialog). With pointer events: Mobile Access tab, server status, cards, Tailscale guidance, QR SVG/code/countdown, no token fields in status, Cancel code, new device listed after pairing, inline Revoke confirmation, device row removed and token 401 after **Revoke device**, 0 JavaScript exceptions. Screenshot reviewed.
- Test artefacts: the test iPhone device, pairing session and test conversation were removed; `ui-mobile-access.png` and `release-mobile-access.png` were reviewed before the temp folder was deleted.

### Post-audit fixes (same pass)

One review pass found items that were fixed before closing the pass. All are static-only changes on Windows (no Swift compiler or Xcode available to rebuild); Rust and frontend code did not change, so the checks above were not repeated except where noted.

- **ATS for Tailscale and LAN.** `NSAllowsLocalNetworking` alone does not permit cleartext `URLSession` connections to IP literals from iOS 17. `Info.plist` now adds `NSExceptionDomains` CIDR entries for `100.64.0.0/10`, `127.0.0.0/8`, `10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16` and Tailscale's IPv6 `fd7a:115c:a1e0::/48`; ATS stays on for public hosts. Docs corrected.
- **Xcode project resource clash.** `project.pbxproj` now excludes `Info.plist` from the folder-synchronised group with a `PBXFileSystemSynchronizedBuildFileExceptionSet`, matching `project.yml`, so `INFOPLIST_FILE` does not collide with Copy Bundle Resources.
- **Missing member.** Added `RemoteDesktopController.showKeys`, which the full-screen key/type panel references; it is reset in `shutdown()`.
- **Rename route.** The iPhone client now calls `PATCH /api/conversations/{id}` (was a non-existent `/rename` route); the API table in `MOBILE.md` matches the server.
- **Re-pair and stream cleanup.** `shutdown()` no longer clears `isForeground`, so starting the live view after pairing another desktop works without backgrounding. `handleDone` clears streaming bubble fields synchronously, so a fast next-send cannot be wiped by the previous run's refresh task.
- **Signing variables.** `build_ipa.sh` now accepts both the workflow's `ASC_API_KEY_ID` / `ASC_API_KEY_ISSUER_ID` and local `ASC_KEY_ID` / `ASC_ISSUER_ID` names.
- **Docs.** Added the WebRTC-versus-JPEG rationale, fixed the fps order, the keyboard wording and the Apple Speech microphone description, and re-validated: both YAML files parse with PyYAML, `Info.plist` parses with `plistlib` (21 keys, 6 ATS CIDRs), `bash -n build_ipa.sh` passes and the Swift delimiter scan still reports 0 bad files.
- **Not re-audited or compiled.** Per the one-audit rule no second audit was run; the Swift sources still need a first real compile on macOS/CI.

### Publication note: iPhone app excluded from the first public push

_Historical note (later on 2026-12-24): this exclusion was temporary. The iPhone app source and workflow were published on branch `publish-ios-ipa` and compiled in GitHub Actions; see the iPhone publication section above._

- `.gitignore` excludes the root `/mobile/` and `/mobile/build/`, `.github/workflows/ios-ipa.yml`, `*.ipa`, `DerivedData/`, `xcuserdata/`, `*.xcuserdata/`, `*.xcuserstate`, `*.mobileprovision`, `*.p8`, `AuthKey_*.p8` and `mobile.json`. The desktop backend in `src-tauri/src/mobile/` stays tracked. At that time the iPhone app was in development and not published; the local files remained on this PC. `docs/settings.example.json` stays tracked.
- The initial commit contains the desktop app and the Mobile Access desktop side (167 tracked files). README, CHANGELOG, MOBILE, ARCHITECTURE, CONFIGURATION and DEPENDENCIES stated at that time that the iPhone app was not in this repository yet. The table rows marked "local working copy only" refer to files outside this commit.
- Checks after the documentation and ignore-rule edits: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --lib` (190 passed at that time, 0 failed, 1 ignored; historical), `npm run typecheck`, `npm run build` pass. A secrets/personal-data sweep of all 167 tracked files (143 text, 24 binary) found no real hits.

### Not verified at runtime in this pass

- **iOS app.** No macOS, Xcode, Swift compiler, iOS Simulator or Apple signing identity exists on this PC. The Swift sources, Xcode project, icon, build script and workflow were not compiled or archived, so compile errors may remain, and **no `.ipa` (signed or unsigned) was built**.
- **Physical iPhone flows.** Pairing by camera, gestures, on-screen keyboard, voice input/output, local notifications, haptics, Keychain storage, background/foreground reconnection and rotation were not exercised on a device.
- **Tailscale and cross-network access.** Tailscale is not installed here. Only loopback was live-tested; the `tailscale` bind path and real phone-on-mobile-data connectivity were not run. Missing-Tailscale messaging and public-IP refusal were verified.
- **Multiple monitors.** Only one display was attached; monitor 0 streaming and the metadata needed for multi-monitor mapping were verified, but switching between monitors was not run live.
- **Reliability cases.** PC shutdown/restart, network interruption mid-stream and app crash during a run were not run; unit tests cover token expiry and revocation, and live tests cover Disconnect all, revoke, cancel, manual override and server disable/re-enable.
- **Windows security screens.** UAC, lock and sign-in screens were not triggered; the skip path in screen capture is shared with the existing observation code and was not exercised here.
- **Other desktop features.** The remaining runtime gaps listed in earlier passes are unchanged.

## Fifteenth pass: Microphone picker and input test (2026-12-24)

_Historical record: the test count was 194 at that time; the current count is 197 passed, 0 failed, 1 ignored. The Windows `System.Speech` speech engine named below was removed in the sixteenth-pass voice overhaul._

Added a microphone picker, current-microphone display and live input test to Settings → Voice, with a Windows Core Audio endpoint enumerator and selected-device capture in `src-tauri/scripts/voice.ps1`. At that time the choice was wired through Local Whisper capture, cloud STT, the then-present Windows `System.Speech` speech engine, continuous/wake-word passes and Diagnostics. Details are in [CONFIGURATION.md](CONFIGURATION.md) and [ARCHITECTURE.md](ARCHITECTURE.md).

### Automated checks

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Pass. |
| `cargo clippy --all-targets -- -D warnings` | Pass, 0 warnings. |
| `cargo test --lib` | 194 passed, 0 failed, 1 ignored. New unit tests cover `input_device_id` sanitising and old settings without the key, optional microphone in the STT `START` command, `transcription_args` device passing, audio-inputs JSON mapping/default handling, and the hermetic missing-Gemini-key path. |
| `npm run typecheck` | Pass. |
| `npm run build` | Pass. |
| `npm run tauri:build` | Exit 0. MSI 6.45 MiB (6,758,400 bytes, `6890046ae1491c0a66a6ca7d77edcbad2d6fa186b631bfe20ec76cd606385d19`), NSIS setup 4.89 MiB (5,126,239 bytes, `bf3ff7c61552f6036921c3d1cc523baff1c653cc4bf9668f922a316ef87c9e7b`), `sollstice.exe` 16,123,392 bytes (`1a5967e7b0c2bcdec902eb5a92b9b016ca787218a1c67b89dcd7ccba118874b1`). Unsigned, as before. |

### Live helper pass (PowerShell 5.1, real Windows audio endpoints)

- `voice.ps1 -Mode mics` listed three active endpoints with stable IDs: `Microphone (USB microphone)` (default, `{0.0.1.00000000}.{example-mic-1}`), `Microphone (Secondary USB microphone)` (`{0.0.1.00000000}.{example-mic-2}`) and `Microphone (Wireless microphone)` (`{0.0.1.00000000}.{example-mic-3}`).
- `-Mode miccheck -DeviceId <id> -Seconds 2`: the first two endpoints each delivered 19 callbacks / 60,800 bytes of 16 kHz mono PCM. The third endpoint opened, but delivered 0 callbacks / 0 bytes (device/driver quirk on this machine). One re-arm fix was needed and verified: completed `WAVEHDR` buffers must be unprepared, prepared and re-added; re-adding directly stopped callbacks after four buffers.
- A historical helper test with valid and invalid endpoint IDs completed with no-speech results; those helper recognition modes were removed in the December 2026 voice overhaul.

### Live desktop pass (debug build, WebView2 via DevTools protocol, real audio devices)

- The Voice page showed `Current microphone: Microphone (USB microphone) (Windows default)` and the Input device list: `Windows default · Microphone (USB microphone)`, `Microphone (USB microphone) · Windows default`, `Microphone (Secondary USB microphone)`, `Microphone (Wireless microphone)`. The live `list_audio_inputs` command returned the three endpoints, the default ID/name and `detail: null`.
- Selecting `Microphone (Wireless microphone)` with real pointer input updated Current microphone to `Microphone (Wireless microphone) · chosen for every voice input`, set `voice.input_device_id` to `{0.0.1.00000000}.{example-mic-3}`, and wrote it to `%APPDATA%\dev.sollstice.app\settings.json`; the selection persisted after restarting the debug app.
- The first Test microphone run found a label-match bug: WebView2 reports labels with Chromium decoration — `Default - Microphone (USB microphone) (vvvv:pppp)`, `Communications - Microphone (USB microphone) (vvvv:pppp)`, `Microphone (USB microphone) (vvvv:pppp)` and `Microphone (Wireless microphone) (vvvv:pppp)`. Exact matching missed the Wireless label and fell back to the default. Fixed in `normalizedBrowserLabel`/`findBrowserInputId`: strip the `Default - ` / `Communications - ` prefixes and `(vvvv:pppp)` VID:PID suffix, and prefer the real endpoint over the virtual copies. After rebuilding, Test microphone opened `Microphone (Wireless microphone) (vvvv:pppp)` with no fallback warning; the level meter rendered (`role="meter"`, dBFS label `silent` on silent microphones) and Stop test ended the test.
- Missing-device fallback: with a saved but absent endpoint ID, Voice showed `Current microphone: Microphone (USB microphone) (Windows default fallback)`, the warning `The saved microphone is not connected. Sollstice uses the Windows default microphone (Microphone (USB microphone)) and returns to the saved one when it reconnects.`, and the disabled select item `Saved microphone not connected — using Windows default`. Test microphone fell back to the browser default stream and showed the fallback sentence. The speech capture path with that saved ID completed without a device error. Diagnostics returned the `warn` check `Microphone and dictation` with the same fallback explanation and an actionable fix.
- Final debug run log: 0 WARN and 0 ERROR lines. The user's settings were backed up before the pass and restored afterwards (original 2,766-byte file, without `input_device_id`, so the default is empty).

### Release smoke pass

The final release bundles were rebuilt after the post-audit fixes and `src-tauri/target/release/sollstice.exe` (16,123,392 bytes, 2026-12-24 18:29, `1a5967e7b0c2bcdec902eb5a92b9b016ca787218a1c67b89dcd7ccba118874b1`) was started with the restored settings. The bundled Voice page showed the picker and `Current microphone: Microphone (USB microphone) (Windows default)`. Test microphone opened `Default - Microphone (USB microphone) (vvvv:pppp)`, displayed the meter in the testing state (`silent`, 0) and stopped cleanly. One `devicechange` listener was registered on `navigator.mediaDevices` in the running release app (checked with DevTools `getEventListeners`). Release log: 0 WARN / 0 ERROR lines (10 lines); the settings file hash did not change.

### Post-audit fixes (same pass)

One review pass found items fixed before closing. Code changed after the first release build, so the automated checks above were re-run (`cargo fmt`, clippy with 0 warnings, 194 tests, typecheck, build), the release bundles were rebuilt, and the final release smoke pass above ran on the new build. Per the one-audit rule no second audit was run.

- **Live device list and stale-list captures.** Added a `navigator.mediaDevices` `devicechange` listener in the store that refreshes `audioInputs`; Local Whisper and cloud capture now refresh the list once before opening when the saved endpoint has no friendly name in the current list, so a reconnected saved mic is picked up; cloud capture shows its fallback notice only if the capture was not cancelled. Live: one `devicechange` listener was confirmed on `navigator.mediaDevices` in the release app (`getEventListeners`). A physical unplug/replug was not exercised, so the refresh callback and pre-capture refresh are code-only.
- **WinMM endpoint matching.** `ResolveWaveInIndex` now accepts only an exact name or a truncated prefix of at least 24 characters, and returns unavailable on tied matches instead of silently choosing the first input. Re-ran the helper live after the change: `-Mode mics` still listed the three endpoints; `-Mode miccheck -Seconds 1` resolved the first two endpoints (wave indexes 0 and 1) with 9 callbacks / 28,800 bytes each, the third endpoint (wave index 2) opened with 0 callbacks as before, and a bogus ID returned `The selected microphone is not connected.`
- **Historical selected-microphone helper fallback.** This described the removed Windows speech-recognition helper modes; the helper now only lists devices, probes microphone levels and synthesises Windows voices.
- **Frontend cleanup.** `VoicePage.tsx` uses one `releaseMicTest` teardown helper for effects, Stop test and error cleanup, and shows `No microphone found` instead of `Windows default (Windows default)` when no input exists. README, CONFIGURATION, ARCHITECTURE and CHANGELOG were updated for the refresh and matching behavior.

### Not verified at runtime in this pass

- **Historical selected-microphone helper tests.** The removed helper recognition modes were exercised with valid and invalid endpoint IDs in a silent room; the December 2026 voice pass verifies Local Whisper and the device pickers instead.
- **Moving level meter.** The meter rendered and reported `silent` / 0 on idle microphones. A non-zero bar with live speech was not captured in this pass.
- **Full Local Whisper or cloud STT request from a chosen non-default mic.** Local Whisper and cloud STT use the same `openMicrophone` helper that Test microphone exercised live, but a complete speech transcription or cloud request recorded from the chosen non-default device was not run in this pass.
- **Permission-denied and no-microphone UI errors.** These were not triggered live (microphone permission was already granted and devices were present). Error translation is in `microphoneErrorMessage`; the helper and UI fallback paths were exercised live.
- **Physical microphone unplug/replug.** The `devicechange` listener registration was confirmed live, but no real device was unplugged or reconnected during the pass. The refresh callback and the pre-capture list refresh when a saved device's friendly name is unknown are code-only.
- **Fallback when `SetInputToAudioStream` throws after opening.** The new one-shot fallback branch was not triggered live.
- **Third microphone capture for the legacy Windows speech helper.** The helper opens and arms this endpoint, but it delivered no audio callbacks on this machine, so speech engine capture from that device could not be tested with audio.
- **Other runtime gaps from earlier passes.** Multiple monitors, high DPI, code signing, auto-updates and the rest of the earlier unverified items remain unverified.

## How to repeat these checks

```powershell
npm ci
npm run typecheck
npm run build
cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --lib
npm run tauri:dev
```

To check the release artefacts, run `npm run tauri:build` (writes `src-tauri/target/release/bundle/nsis/Sollstice_0.1.0_x64-setup.exe`, `src-tauri/target/release/bundle/msi/Sollstice_0.1.0_x64_en-US.msi` and `src-tauri/target/release/sollstice.exe`; unsigned and without an updater). For a silent install/uninstall test, run `Sollstice_0.1.0_x64-setup.exe /S` (installs to `%LOCALAPPDATA%\Sollstice`), launch `%LOCALAPPDATA%\Sollstice\sollstice.exe`, then run `%LOCALAPPDATA%\Sollstice\uninstall.exe /S`. Back up `%APPDATA%\dev.sollstice.app` first.

For the fourth-pass features, open Plugins (`Ctrl 6`), press **Add example plugin**, confirm it appears disabled, approve its permissions and enable it, try its tools from Home (approve `add_note`, check that `list_notes` runs without a dialog), run a command and change a setting, then revoke a permission and confirm the card returns to “Needs permission approval”. Add the example MCP server (Node on `PATH`), check its three tools, try **Trust read-only tools**, then remove it. Open Settings → Diagnostics to see the Plugins check and the extension tools in the list.

For a safe runtime pass of desktop controls, run Sollstice on a spare desktop or virtual machine, or test with a disposable document open in Notepad. Avoid running "Capture screen" or "Analyse screen" while confidential windows are visible. For shortcut-hook tests, close fullscreen games and set `SOLLSTICE_ALLOW_INJECTED_KEYS=1` in a development shell; for Gemini tests without a real key, set `SOLLSTICE_GEMINI_BASE_URL` to a local mock server and save any syntactically valid key in Settings → Voice (the value `AIza-invalid-key` makes the test mock return a realistic 400 error).

For the third-pass features, open Settings → Intelligence and press **Preview context** with a harmless window in front (for example a text editor with no private document) to see exactly what is read; open Settings → Diagnostics and check each row; and try a small multi-step request such as "create a folder called sollstice-plan-test in my home folder and confirm it exists" while watching the Dynamic Island checklist and approving the folder creation. For the cloud provider, use a test key and a mock OpenAI-compatible server first, and keep both sharing switches off while checking that the prompt sent to the mock contains no memories or window titles.

---

## Appendix: detailed project status and known limitations (moved from README, 2026-12-24)

This appendix preserves the long pass-by-pass status narrative and the full known-limitations list that used to live in `README.md`. The evidence for each pass is in the sections above; the text below is kept so no fact is lost. Test counts in the pass-by-pass notes are the counts at the time of each pass; the current count is **197 passed, 0 failed, 1 ignored** (198 tests total, 2026-12-24).

### Project status and known limitations

Sollstice v0.1 implements the features above as a real desktop application, not a mockup. The following were verified during development on Windows 11 with Rust 1.100, Node 26, Ollama 0.40.25 and `qwen3-vl:2b-instruct-q4_K_M`:

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, **197 Rust unit tests passed** (0 failed, 1 opt-in live whole-PC search test ignored; 198 tests total), frontend typecheck and production build all pass.
- The desktop app launches and completes all four onboarding steps, detects Ollama and its models, and persists the selected model.
- Chat streams a reply from the local model; asking Sollstice to open Notepad raised the approval dialog with the exact tool and arguments, and after approval the tool ran and a Notepad window was present.
- Memory add and search worked in the app; the test memory was deleted afterwards (home shows "0 memories saved").
- Screen capture and its activity log worked when triggered from the Computer page. A local voice test entered the speaking state.
- Every main page was viewed in the running app (Home, onboarding, approval dialog, Computer, Memory, Voice, Settings → General).

In the follow-up pass for the Dynamic Island, global shortcuts and Gemini TTS:

- The Dynamic Island pill rendered on screen at the top centre (70×46 px at 925,8 on a 1920×1080 display), stayed above a fullscreen game, expanded on click into the full panel with live state, conversation context and controls, auto-collapsed after idle, and its "Open the full Sollstice window" button showed the main window.
- The Voice page rendered the dictation and text-to-speech switches, VAD sliders, local voice controls and the Gemini key card. Saving a Gemini key in the UI wrote it to Windows Credential Manager (`LegacyGeneric:target=Sitem`, user `gemini_api_key`, under the earlier name; the target is now `Sollstice:gemini_api_key`), kept it out of `settings.json`, and the UI then showed only a masked hint.
- The streaming speech helper was run with a SAPI-synthesised WAV and emitted `ready`, partial transcripts, `final` and `idle`. The island's Talk button started the real microphone speech engine and showed MIC LIVE / LISTENING; with no speech it ended in the "No speech was recognised" state.
- Rust unit tests cover the shortcut engine (hold arming and release, third-key cancel, `Ctrl+Win` tap, chords, stale keys, injected keys, validation and conflict warnings), Gemini request shape, SSE decoding, PCM→WAV wrapping, error mapping, overlay geometry for each position/size/DPI, settings sanitising and credential key cleaning. A mock-server test performs a real HTTP round trip of the Gemini unary path. The live Google endpoint was reached with an invalid key and returned HTTP 400 "API key not valid".

In the fourth pass for plugins, extensions and MCP:

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --lib` (120 passed, 0 failed), `npm run typecheck` and `npm run build` all pass.
- Rust tests cover manifest validation, permission and approval clamping (sensitive tool names cannot declare `none`), settings schema parsing, validation and merging, install/uninstall copy guards, SSE parsing, the stdio JSON-RPC client, the Streamable HTTP MCP client (session id, auth header, SSE answer) against a local mock server, and live Node integration tests that start the bundled Example Notes plugin and Example Words MCP server through `PluginManager`: connect, discovery, tool calls, commands, live settings updates, tool toggles, approval levels, trust read-only, permission revocation, disabled/unapproved states and error reporting for a missing MCP command.
- The Plugins page, the extension approval dialogs, the new Diagnostics `Plugins` check and the updated Sidebar / command palette were typechecked, built and are covered by the Rust tests only on the backend side; they were **not opened in the running app** during this pass. The MCP client was tested against the bundled stdio server and a local mock HTTP server, not against a remote vendor server. These points are listed in the verification record above.

In the sixth pass for audit, filesystem discovery and speech reliability:

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --lib` (142 passed, 0 failed, 1 opt-in live-drive test ignored by default and run separately), `npm run typecheck` and `npm run build` all pass.
- The running app was checked through the DevTools protocol: the agent's own `search_files` tool found a file under `AppData\Local` from a natural request and an exhaustive fallback ('look deeper') walked every fixed drive; `open_application` launched Everything and Calculator, asked which app was meant for 'Visual Studio' (three real matches), refused `cmd`, reported a test executable that exited at once, and opened a copied executable only from its full path. Repeated Windows TTS test phrases finished with 'Playback finished.' and no error, and interrupting showed 'Playback stopped.' Every page, all eight Settings tabs and the Dynamic Island were opened without console errors. After an independent review, shells, terminals and registry tools are refused under every name (including Start Menu titles such as 'Command Prompt' and 'Registry Editor') and the trusted-folder check canonicalises paths first; the rebuilt app confirmed the refusals.
- Not verified at runtime in this pass: live Gemini TTS and cloud speech (no key), real microphone capture (capture code changed only in the resampling filter, which was checked numerically: flat to 5 kHz, −6 dB at 7.2 kHz, below −50 dB from 9 kHz), a second physical drive's removable media, mapped network drives, and live launches of a downloaded file found under `AppData\Local`. See the verification record above.

In the fifth pass for stability and voice quality:

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --lib` (134 passed, 0 failed), `npm run typecheck` and `npm run build` all pass.
- The local Whisper engine was installed from the Voice page in the running app (CPU build, NVIDIA CUDA build, Silero VAD helper and Large v3 Turbo model, about 1.3 GB, with live progress) and transcribed British test sentences through the app's own microphone pipeline with the complete sentence and punctuation. Rust tests cover the transcript cleaner, the logger (ring buffer, sanitising, rotation) and the updated settings and Gemini TTS request shape.
- The Activity log in Settings → Diagnostics showed startup, button clicks, settings changes and speech engine events; Copy worked. The Active models card appeared on the Voice page and in Settings → AI engine and updated when the speech provider changed. Stop interrupted streaming replies immediately.

In the third pass for autonomy, context and intelligence:

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --lib` (103 passed, 0 failed), `npm run typecheck` and `npm run build` all pass.
- Rust unit tests cover memory extraction parsing, secret filtering and duplicate detection, relevance scoring, memory upsert and merge, plan validation and progress, context prompt formatting, the tool catalog and permission levels, provider privacy gating (cloud sharing switches and memory/context off states withhold and refuse the matching tools), `update_plan`, `system_info`, `create_folder`, `search_files`, `delete_path` and memory tools executed through the tool dispatcher, diagnostics checks, settings defaults and sanitising, the error-log cap, app-usage counts, the command runner's large-output handling, and the cloud provider's SSE streaming, tool-call and `/models` 404 paths against a local mock HTTP server.
- The new Settings → Intelligence tab, Settings → Diagnostics page, AI provider card, Home task-plan card and Dynamic Island checklist compiled and built, but were **not opened in the running app** during this pass. The new PowerShell UIA context script was not run against a live foreground app, and the cloud provider was not tested against a live vendor endpoint. These points are listed in the verification record above.

In the rebrand pass for Sollstice (2026-12-24):

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --lib` (148 passed, 0 failed, 1 ignored), `npm run typecheck` and `npm run build` all pass. A repository search finds the old names only in migration code, the speech correction rule, their tests and the docs that describe them.
- The running app migrated the existing Sitem data folder, database, settings and wake word on first start (existing conversations, messages and memories intact before and after). Home, Settings → Data & About and Voice showed the new branding with no old name, the speech test phrase finished with `Playback finished.`, and the README screenshots were recaptured from the new build.
- Speech correction was checked end to end with a synthetic microphone saying "Hey Solstice, what time is it?": hold-to-talk sent "Hey Sollstice" and continuous listening sent "Hey Sollstice! What time is it?" in two listen → reply cycles, with the assistant answering each time. Not verified in this pass: live Gemini or cloud speech, a real stored Gemini key migration, the legacy Windows speech helper, the wake listener and release bundles. See the verification record above.

In the desktop-agent and screen-observation pass (Twelfth pass, 2026-12-24):

- The individual desktop tools were live-tested on Windows 11 against Notepad and the running app (real pointer move, clicks, scroll, drag, typing, shortcuts, window focus, resize and close, UI Automation `set_text` and a real File-menu click), together with the `screenshot` tool and Screen Observation on/off, pause, unchanged-screen skip and updates.
- Not exercised live: a full task completed by the model (the 2B test model looped), multiple monitors, real Windows security or UAC screens, elevated windows, high-DPI or mixed scaling, the `manage_window` move action, and the cloud provider with observation. The post-audit changes (session-owned observation state, foreground and pointer checks in `ClickOn`, the repeated-input guard and 768 px attachment scaling) are covered by unit tests only.

In the final pass for release bundles and verification (2026-12-24):

- `npm run tauri:build` produced the Windows x64 release bundles used for the checks in this pass: `src-tauri/target/release/bundle/nsis/Sollstice_0.1.0_x64-setup.exe` (4,683,868 bytes), `src-tauri/target/release/bundle/msi/Sollstice_0.1.0_x64_en-US.msi` (6,148,096 bytes) and `src-tauri/target/release/sollstice.exe` (14,601,728 bytes). All three report `NotSigned` and no updater is configured. The eleventh-pass rebuild below produced larger bundles; those rebuilt installers were not installed again.
- The NSIS setup was installed silently and the installed app was launched and exercised: chat with the real local Ollama model, Dynamic Island expand and collapse, a Settings change saved and verified again after a restart, memory add/search/delete, the Voice page, the Plugins and MCP pages (the example Notes plugin was added and removed; the example Words MCP server connected with three tools and was removed) and Diagnostics (18 checks: 15 ok, 2 off, 1 warning from older local tool history). The app log had no WARN or ERROR line and the WebView no runtime error. The installer was uninstalled silently afterwards and the original app data restored.
- The MSI was checked by administrative extraction (the payload `PFiles/Sollstice/sollstice.exe` is present), not installed. The whole-repo secrets and personal-data sweep found no real credentials, secrets or personal paths; see the verification record above for the scope and results.

In the eleventh pass for Mobile Access (2026-12-24):

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --lib` (190 passed at that time, 0 failed, 1 ignored; historical — current count 197 passed), `npm run typecheck`, `npm run build` and `npm run tauri:build` pass. The rebuilt unsigned installers are NSIS `Sollstice_0.1.0_x64-setup.exe` (5,110,594 bytes) and MSI `Sollstice_0.1.0_x64_en-US.msi` (6,733,824 bytes).
- The desktop Mobile Access backend and **Settings → Mobile Access** page were tested live on Windows 11: 119/119 API/WebSocket checks with real Ollama, remote input and screen capture, 14/14 desktop UI checks, and a release-binary smoke test (22/22 API checks and 10/10 UI checks).
- The native SwiftUI iPhone app, Xcode project, build script and iOS CI workflow were in development in the local working copy and **not published in this repository yet** at that time; they were not compiled here and no `.ipa` existed then. They were published later and compiled unsigned in GitHub Actions — see the iPhone publication section above and [docs/MOBILE.md](MOBILE.md).

What was **not exercised at runtime** — real key presses through the global hook (hold-to-talk, `Ctrl+Win` tap, chords in another app), human speech through the live microphone, audible Gemini TTS playback and interruption in the app, live cloud speech or AI providers (tested against local mocks only), the wake word, autostart and tray-menu actions, island placement on a second monitor, light theme, data export/clear, model pull/delete, image attachments, and installing the MSI package — is listed in the verification record above.

**Known limitations**

- **Windows only in v0.1.** Screen capture (`xcap`) is cross-platform in principle, but pointer/keyboard control, active-window detection and local speech are implemented with Windows APIs and PowerShell.
- **Wake word is transcript-based.** Sollstice listens in short local recognition passes and checks for the phrase after each pass. It is not a low-power always-on keyword model, pauses while Sollstice is replying or speaking, and uses Local Whisper (default) or the OpenAI-compatible endpoint with the chosen microphone.
- **Local speech recognition runs Whisper on this PC.** The default engine (whisper.cpp with Whisper Large v3 Turbo) needs a one-time download of about 1.3 GB with the NVIDIA build (about 0.6 GB without a GPU) and is accurate on full sentences, British and other English accents and moderate noise; a GPU makes it much faster (about half a second per sentence on an RTX 3060, several seconds on CPU). Recognition is English-only (`-l en`) in this version, and the Whisper VAD adaptive threshold can miss extremely quiet speech in a very loud room. The legacy Windows System.Speech speech-recognition path was removed in December 2026 and is not selectable. Local speech output uses the installed SAPI voices.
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
- **21st.dev registry requires authentication.** Its registry and CLI returned `403 Authentication required` during research. Sollstice uses no 21st.dev component; the chat composer is original Sollstice code built on shadcn/ui primitives. See [CREDITS.md](CREDITS.md).

For the full list of runtime-verified behaviour versus what was not exercised, see the verification record above.
