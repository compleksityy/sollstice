# Sollstice Research: Metis, the Desktop Assistant Market, and Our Design Choices

**Research date:** 23 December 2026
**Author:** Sollstice project
**Status of this document:** Research and architecture input. It describes the intended scope of Sollstice v0.1. It is not a release note. See `README.md` and `CHANGELOG.md` for what is actually implemented in a given build.

---

## 1. Executive summary

### 1.1 Which "Metis" this document studies

Several unrelated products use the name Metis. This research uses **Metis at [heymetis.org](https://heymetis.org/)** as the primary reference. That product describes itself as a Windows helper that "tucks into a small notch along the top edge of your display" and works across whatever app is in front of the user ([heymetis.org](https://heymetis.org/), accessed 23 Dec 2026).

Other products with the same name are listed in Section 2.1 so that readers do not mix up features, brands, or source code.

### 1.2 What makes Metis useful

The public material presents four ideas that matter more than any single feature:

1. **The assistant lives beside the work, not in another tab.** A user holds `Ctrl + Alt` in any app, asks out loud, and the assistant sees the current screen before it answers ([heymetis.org](https://heymetis.org/)).
2. **Answers are shown, not only written.** Metis speaks, circles the control the user is looking for, and draws 2D or 3D diagrams on the desktop ([heymetis.org](https://heymetis.org/)).
3. **Longer jobs are delegated.** Four named "helpers" (Lulu, Blue, Bubbles, Zoe) plan and carry out multi-step work in the background, and ask the user before actions that delete, send, pay, buy, or uninstall ([heymetis.org](https://heymetis.org/), [helpers page](https://www.heymetis.org/helpers)).
4. **The user chooses the AI, and local is a first-class option.** Requests go directly from the PC to the user's provider key, or to a model run with Ollama. The app itself no longer includes AI or bills token usage ([heymetis.org](https://heymetis.org/), [privacy policy](https://www.heymetis.org/legal/privacy)).

Metis is free to download, closed source, Windows-only, and account-based. Optional paid plans sell 3D drawings and larger helper allowances, not the core chat or screen help.

### 1.3 What Sollstice takes from this research

Sollstice is an original, open-source, local-first desktop AI assistant written primarily in Rust, using Tauri 2, React and TypeScript, SQLite, and Ollama. It does not copy Metis source code, branding, names, or copy. It adopts the *use case*: a persistent assistant that can see the screen, remember useful facts, speak and listen, and operate the desktop under clear user control.

Sollstice's v0.1 scope is deliberately narrower than Metis. It focuses on one strong loop: **ask or speak -> assistant sees the screen when allowed -> it reasons and calls tools -> consequential tools wait for approval -> the result is saved locally**. Section 5 states what is in scope and what is not.

---

## 2. Metis product analysis

### 2.1 Products that are not the reference

| Product | What it is | Why it is not the reference |
| --- | --- | --- |
| [metis.wtf](http://metis.wtf/) | Self-hosted assistant accessed in a browser or on a phone; runs jobs in folders the user picks; Windows, Mac, Linux; beta, with source | Different product and brand. Browser/phone model, not a top-edge desktop companion. |
| [Tapex Metis](https://tapex.tech/products/metis) | "In development" desktop assistant that divides a brief between multiple models and MCP-style skills | Different company and design. Not the heymetis.org app. |
| [Arieoth Metis](https://arieoth.com/) | Mac/iPhone personal AI with bots, projects and "Spaces"; private testing by invitation | Different platform and feature set. |
| [f1shyondrugs/metis](https://github.com/f1shyondrugs/metis) | Open-source self-hosted agent workspace with MCP gateway, browser control and many providers | Open-source project with the same name. No relation to heymetis.org. |
| [linyeping/Metis](https://github.com/linyeping/Metis) | Electron + Python desktop coding/cowork agent | Different architecture and audience. |
| [SVerITG/Metis](https://github.com/SVerITG/Metis) | Research "research cortex" companion for Claude | Different domain. |

Sollstice's own name and identity are unrelated to all of these. Search results for "Metis AI" are noisy; always check the domain.

### 2.2 Visual identity and interface as publicly described

Metis' website presents a deliberately plain, "files on a desktop" visual language: monospace labels such as `helpers.exe`, `dictation.exe`, `guidance.exe`, `voice.exe`, `privacy.txt`, and `manifesto.txt`, redacted-looking number blocks, beige page background with dark type, and Notepad-style framing ("manifesto.txt - Notepad"). This is a marketing presentation; the sources do not expose a full product UI kit or design-token set.

The app itself is described as:

- **A slim notch at the top edge of the display** that opens when called and folds away when done. The site says it "tucks into a small notch" and "opens when you call it and folds away again" ([heymetis.org](https://heymetis.org/)).
- **A status pill** at the top of the screen. The site's voice demo says the pill switches from "Thinking" to "Speaking" while Metis answers ([heymetis.org](https://heymetis.org/)).
- **A small companion beside the cursor** that "waits beside the cursor" during the voice demo ([heymetis.org](https://heymetis.org/)).
- **In-place annotations.** Metis circles the right control, draws boxes around content, and "works through" parts of an equation by pointing at them. Notes can appear beside the cursor ([heymetis.org](https://heymetis.org/)).
- **Drawings on the desktop.** 2D diagrams (for example, how DNS works or how a file becomes an app) and rotatable 3D models (for example, a gear, a suspension bridge, a Raspberry Pi) with labelled parts ([heymetis.org](https://heymetis.org/)).
- **Background helpers.** Lulu (planning and checking), Blue (Windows, files, programs), Bubbles (the web), and Zoe (apps and connected accounts) ([helpers page](https://www.heymetis.org/helpers)).

**Limits of this research:** We did not install Metis 7 or inspect its installer, screenshots at native resolution, source code, or design tokens. The interface description above comes from the vendor's own public pages. It should be treated as a functional description, not a pixel-level specification.

### 2.3 Interaction model

From the homepage and download page ([heymetis.org](https://heymetis.org/), [download](https://heymetis.org/download)):

1. Install `Metis-Setup.exe`, sign in, and complete the first-run walkthrough.
2. **Hold `Ctrl + Alt`** in any app. Metis wakes at the top of the screen and starts listening.
3. **Ask out loud.** Metis takes a picture of the screen so it understands the context.
4. **Get the answer.** Metis replies in a spoken voice, circles controls, or draws a diagram.
5. **Double-tap `Ctrl`** in any text box to dictate; speech becomes typed text in that app.
6. **Hand off longer jobs** to helpers. Helpers ask before anything destructive and keep copies of files so changes can be undone.
7. **Metis Drive** (Pro plan) lets Metis use the mouse and keyboard "while you watch"; it "always asks first, and Esc stops it" ([pricing](https://www.heymetis.org/pricing)).

Metis' onboarding is minimal on the public pages: silent install, sign in, a first-screen analytics choice with **Allow** and **Decline**, an optional welcome question ("how did you hear about Metis"), then the app "shows you around" ([download](https://heymetis.org/download), [privacy policy](https://www.heymetis.org/legal/privacy)).

### 2.4 AI providers

Metis ships no included AI as of Metis 6 and later ([privacy policy](https://www.heymetis.org/legal/privacy)). The site lists three routes ([heymetis.org](https://heymetis.org/)):

- **Free Gemini API key**: described as a way to start at no cost; the site warns that Google's free-tier terms may allow submitted content to be used to improve Google products.
- **Bring your own key (BYOK)**: OpenAI, Anthropic, Google Gemini paid key, or OpenRouter. Requests go directly from the PC to the provider.
- **Ollama**: run a model locally so questions, screens and answers stay on the machine. The site notes that sign-in and updates still use the internet.

Other providers appear in the privacy policy for specific features: ElevenLabs, AssemblyAI and Deepgram for voice, and an optional Deepgram key for dictation.

### 2.5 Helpers, automation and routines

| Helper | Public description | Examples on the helpers page |
| --- | --- | --- |
| Lulu | "Keeps the team on track"; splits a job into parts, checks the result, reports completion | Planning and verification across multi-step jobs |
| Blue | Windows, files and programs; sorts, renames, tidies folders; runs programs; changes settings | "Find every invoice in Downloads and file them by month" |
| Bubbles | The web; researches, compares products and prices, fills forms in the browser | "Research three laptops under $900 and list the pros and cons" |
| Zoe | Apps and connected accounts; drafts email, works with calendar and documents | "Draft replies to this morning's unread emails for me to check" |

The privacy policy adds that helpers keep notes and goals locally, keep a copy of a file before changing it so the change can be undone, and send the chosen AI only what a task needs (request, screen/file/page content, notes) ([privacy policy](https://www.heymetis.org/legal/privacy)). The site also mentions a browser extension, a "live mode", custom helpers, skills, and routines on a schedule in plan descriptions ([helpers](https://www.heymetis.org/helpers), [pricing](https://www.heymetis.org/pricing)).

**Pricing inconsistency observed on 23 Dec 2026:** the homepage plan cards say Free includes "2D drawings" and "5 helper tasks a month", while the pricing page comparison table says Free has no 2D drawings and no helper tasks, and Plus adds 2D drawings plus 30 3D drawings and 50 helper tasks. The two official pages disagree. Sollstice does not depend on resolving this; the existence of paid tiers for helpers and drawings is the useful finding.

### 2.6 Apps and integrations

The homepage lists a long set of connectors or supported apps: GitHub, Gmail, Google Calendar, Google Drive, Google Workspace, Outlook, Teams, SharePoint, Google Contacts, Notion, Linear, HubSpot, Asana, Figma, Jira, Canva, monday.com, Confluence, ClickUp, Miro, Airtable, Webflow, Wix, Vercel, Supabase, PostHog, Intercom, Stripe, PayPal, Square, Sentry, Cloudflare, Git, PostgreSQL and MySQL ([heymetis.org](https://heymetis.org/)). The page does not document the depth of each integration, so Sollstice does not claim parity here.

### 2.7 Plans and pricing

Public plan data on 23 Dec 2026 ([heymetis.org](https://heymetis.org/), [pricing](https://www.heymetis.org/pricing)):

| Plan | Price | Key extras |
| --- | --- | --- |
| Free | $0 | Chat and screen help with own key/local model; voice, dictation and guidance on every plan |
| Plus | $7.99/month or $79.99/year | 3D drawings and larger helper allowances (about 30 3D drawings, 50 helper tasks, 2 concurrent helpers, 5 scheduled routines, 20 kept helpers on the pricing page) |
| Pro | $17.99/month or $179.99/year | All Plus, about 100 3D drawings, 200 helper tasks, 4 concurrent helpers, 25 routines, 100 kept helpers, and Metis Drive |

Billing is through Polar. Metis adds no markup to model usage; the chosen AI provider bills the user directly.

### 2.8 Privacy and security claims

From the privacy policy (updated 7 Nov 2026):

- Settings, chat history, memory, diagnostic logs and keys stay on the PC; the security section says keys are held in Windows Credential Manager.
- A screen picture is sent only to the chosen AI provider, or stays local with an Ollama model. The site says "your screen is captured at the moment you ask a question and at no other time" ([heymetis.org](https://heymetis.org/)).
- Screen exclusions and Windows protected-content detection reduce what is captured, but the policy admits they "cannot catch every secret" and tells users to close sensitive windows.
- Built-in dictation runs on the computer; Deepgram is optional with the user's key. Helper voices are made locally.
- App usage metrics and error reports are opt-in, sent through PostHog US; they exclude chats, questions, answers, screen images, recordings, files and window titles. Turning analytics off deletes the identifier.
- Uninstalling keeps the data folder; users must delete `%LOCALAPPDATA%\Metis` or clear history and memory in Settings.
- Updates are signed. Metis' own source code is not published; only release downloads are on GitHub.

---

## 3. Complete public feature set (grouped)

| Area | What Metis publicly offers | Source |
| --- | --- | --- |
| AI engine | BYOK (OpenAI, Anthropic, Gemini, OpenRouter) or local Ollama; no included AI | [heymetis.org](https://heymetis.org/) |
| Screen understanding | Screenshot taken when a question is asked; visual answers and screen questions | [heymetis.org](https://heymetis.org/) |
| Guidance | Circles the right control; step-by-step guidance; "recheck your screen during a task you start" | [heymetis.org](https://heymetis.org/), [terms](https://heymetis.org/legal/terms) |
| Computer use | Helpers act across apps and browser; Metis Drive uses mouse and keyboard while the user watches; Esc stops it; asks before destructive actions | [helpers](https://www.heymetis.org/helpers), [pricing](https://www.heymetis.org/pricing), [terms](https://heymetis.org/legal/terms) |
| Dictation | Double-tap `Ctrl` in any text box; local dictation or optional Deepgram | [heymetis.org](https://heymetis.org/), [privacy](https://www.heymetis.org/legal/privacy) |
| Voice | Spoken replies; built-in offline voices and speech recognition; wake via holding `Ctrl + Alt` | [heymetis.org](https://heymetis.org/) |
| Drawings | 2D diagrams; rotatable 3D models with labels | [heymetis.org](https://heymetis.org/) |
| Memory | Memory is mentioned as a feature and as local data; relevant earlier messages or memory are sent to the chosen AI | [heymetis.org](https://heymetis.org/), [privacy](https://www.heymetis.org/legal/privacy) |
| Routines | Scheduled routines on Plus and Pro | [pricing](https://www.heymetis.org/pricing) |
| Apps | Large connector catalogue (email, calendar, docs, dev tools, databases, payments) | [heymetis.org](https://heymetis.org/) |
| Privacy | Local data, opt-in analytics, protected-window handling, credentials in Windows storage, signed updates | [privacy](https://www.heymetis.org/legal/privacy) |

Where a feature is only named in marketing (for example, the exact memory UI or settings layout), this document does not invent details.

---

## 4. Feature comparison: Metis vs Sollstice

The Sollstice column states the **v0.1 scope**. The implementation status is tracked in the README and CHANGELOG, not here.

| Capability | Metis (public behaviour) | Sollstice v0.1 scope |
| --- | --- | --- |
| Platform | Windows 10/11 x64 | Windows 10/11 x64 first; Tauri codebase is portable, but input automation is Windows-only in v0.1 |
| Licence / source | Closed source; free download plus paid plans | Open source (repository licence in `LICENSE`); no paid tiers |
| Core language | Not public | Rust for core, tools, storage, AI orchestration and OS integration; TypeScript/React for UI |
| Desktop shell | Top-edge notch that opens on call | Standard resizable Tauri window with custom title bar; always-available sidebar; five functional areas |
| AI backend | BYOK cloud providers or Ollama | Ollama only in v0.1: streaming chat, model list/show/pull, tool calling, configurable system prompt, temperature and context size |
| Cloud LLM providers | Yes | Out of scope for v0.1 (documented limitation) |
| Screen capture and vision | Screenshot at question time; protected-window handling | On-demand screenshot via cross-platform `xcap`; sent to local vision model or to the configured vision model when the chat model is text-only; never uploaded to Sollstice servers (there are none); saving screenshots to disk is off by default |
| Screen annotations / guidance overlay | Circles controls and draws on the desktop | Not in v0.1. Sollstice reports screen dimensions, active window and pointed coordinates; visual overlay is a future feature |
| 2D / 3D drawings | Yes, including custom 3D | Out of scope for v0.1 |
| Desktop input control | Helpers and Metis Drive | Real Windows mouse/keyboard/app control through approval-gated tools: move, click, type text, press keys, open app, open URL, read/list/write files |
| Confirmation model | Asks before deletes, sends, payments, purchases, uninstalls | Per-action approval dialog for clicks, typing, key presses, app/URL launch and file reads/writes; configurable in Settings; deny or timeout cancels the action |
| Multi-step agent loop | Helpers plan, act, check and undo | Single assistant loop with model-driven tool calling (bounded iterations), live tool status, cancel button; snapshot/undo and parallel named helpers are out of scope |
| Long-term memory | Memory mentioned; stored locally | SQLite memory store with categories, pin, search (FTS5 with fallback), add/edit/delete; model tools `remember` and `search_memory`; memories are injected as context |
| Conversation history | Saved locally | SQLite conversations and messages, streaming replies, new/rename/delete chat, search in the command palette |
| Voice input | Built-in offline speech recognition; global shortcut | Local Windows SAPI recognition through `System.Speech`; optional OpenAI-compatible cloud transcription from a recorded clip; push-to-talk global shortcut and a wake-word listening loop |
| Voice output | Built-in offline voices; interruptible in practice by stopping | Local Windows SAPI voices synthesised to WAV and played in the UI; optional OpenAI-compatible speech endpoint; stop control interrupts playback |
| Wake word | Hold `Ctrl + Alt`; exact wake-word support not stated publicly | Configurable phrase (default "hey sollstice") checked on each local recognition result; opens chat with the remaining command |
| Dictation into other apps | Double-tap `Ctrl` | Not a system-wide dictation hook in v0.1; voice input fills the Sollstice composer |
| Routines / schedules | Plus and Pro | Out of scope for v0.1 |
| App connectors | Large catalogue | Out of scope for v0.1; "open URL" and local file tools only |
| Keyboard shortcuts | `Ctrl + Alt`, double `Ctrl` | In-app navigation and actions (new chat, command palette, pages, stop), plus global push-to-talk shortcut |
| Onboarding | Sign in, analytics choice, walkthrough | First-run setup overlay: name, Ollama connection and model choice, privacy and permission choices, voice setup summary; can be re-run from Settings |
| Telemetry | Opt-in PostHog metrics in the official app | None. Sollstice has no analytics, crash upload, or remote service |
| Accounts / payments | Metis account; Polar billing | None |

---

## 5. UI library research and component decisions

Sollstice's design direction is dark-first, typographic, restrained and accessible: warm off-white text, graphite surfaces, a single copper/ember accent, no purple/pink gradients, no glassmorphism walls and no glowing borders. Components are chosen to support that direction, not to show off effects. All five libraries are treated as **source registries**: code is copied into the repository and owned by Sollstice, so each licence and attribution must be checked before a component is added.

| Library | What it is | Licence and install model | Planned deliberate use in Sollstice | Avoid |
| --- | --- | --- | --- | --- |
| [shadcn/ui](https://ui.shadcn.com/) | Copy-in React components built on accessible primitives (Radix UI or Base UI); the de-facto base for the other registries | MIT. CLI (`npx shadcn@latest add ...`); code lands in `src/components/ui` | The base layer: Button, Dialog, AlertDialog, Input, Textarea, Select, Switch, Slider, Tabs, Tooltip, ScrollArea, DropdownMenu, Badge, Separator and Sonner/toasts, restyled with Sollstice tokens | Shipping the default neutral theme unchanged; adding every primitive "just in case" |
| [Magic UI](https://magicui.design/) | Open-source animated React components built on Tailwind and Motion | MIT; CLI `npx shadcn@latest add @magicui/<name>` | `BlurFade` for restrained entrance transitions (onboarding, empty states) and `ShimmerButton` for the main send action while a reply streams. Motion is reduced under `prefers-reduced-motion` | Marquees, globes, particles, retro grids, word-rotators and other landing-page decoration inside a working tool |
| [Aceternity UI](https://ui.aceternity.com/) | Large set of animated React/Tailwind components; free tier plus paid All-Access blocks and templates | Free components are free for personal and commercial end products, but this is **not** an MIT/open-source licence; redistribution of the components as a library or template is prohibited. Paid All-Access has its own licence. Installed with `npx shadcn@latest add @aceternity/<name>` | At most one quiet background or reveal effect in the onboarding welcome step (for example `Spotlight`). Because Sollstice is open source, the component's licence notice and attribution must stay with the file, and the component must not be extracted into a standalone library | Copying Pro blocks without buying them; piling up beams, meteor showers, 3D cards or glowing effects; treating Aceternity code as MIT |
| [React Bits](https://reactbits.dev/) | 220+ animated React components, each in JS/TS and CSS/Tailwind flavours | MIT + Commons Clause: free in any product, but the components themselves may not be sold, sublicensed or redistributed. CLI `npx shadcn@latest add @react-bits/<Name>-TS-TW` | One purposeful interaction: a pointer spotlight on the Home suggestion cards (`SpotlightCard`) and/or a subtle content transition. Usage must comply with the Commons Clause and keep the notice | Using React Bits Pro assets without a licence; turning the whole app into an animation showcase |
| [21st.dev](https://21st.dev/) | Community catalogue of React/Tailwind components and shadcn-compatible registry entries | Per-component licences (often MIT); free tier includes a small number of retrievals per day; many installs need a free API key. Installed with `npx shadcn@latest add "<registry URL>"` or the `21st` CLI | One well-made composer/prompt-input component as the starting point for the Home and Voice composers, adapted to Sollstice's tokens and wired to the Rust backend. If no API key is available, Sollstice uses the component's public source/prompt or implements the same interaction without copying unlicensed code, and records the choice | Making the build depend on a 21st key or runtime; mixing five different visual styles; installing random components without checking each licence |
| [Lucide](https://lucide.dev/) | Open-source icon set | ISC licence; `lucide-react` package | All interface icons, at consistent sizes (16/18/20 px) and stroke width (1.75-2) | Mixing emoji, icon fonts and several icon packs |
| [Three.js](https://threejs.org/) | WebGL 3D library | MIT | Nothing in v0.1. It is justified only for a real 3D interaction; Sollstice has no 3D drawing in v0.1, so adding the dependency would be waste | A decorative 3D blob or spinning logo on the home page |

**Practical notes on the registries (23 Dec 2026):**

- shadcn CLI 4.x understands namespaced registries. `@magicui` works without extra setup; `@aceternity` and `@react-bits` can be declared under `registries` in `components.json`.
- 21st.dev pages from search results show install commands such as `npx shadcn@latest add "https://21st.dev/r/<author>/<component>?api_key=$API_KEY_21ST"`. The free tier allows two component code retrievals or installs per day across web, CLI and MCP ([21st FAQ](https://help.21st.dev/faq), [21st.dev](https://21st.dev/), accessed 23 Dec 2026).
- Every vendored component must keep its upstream name/attribution in a comment or in `docs/CREDITS.md`. Licence texts that differ from the project licence (Aceternity, React Bits' Commons Clause) must be surfaced in the repository's third-party notices.
- **Three.js is intentionally not a dependency in v0.1.** If 3D drawings or a 3D memory graph are added later, the decision should be revisited with a concrete user benefit.

---

## 6. Implementation decisions and rationale

These are the architecture decisions Sollstice is built around. The concrete module layout is in `docs/ARCHITECTURE.md`.

### 6.1 Tauri 2 + Rust core + thin React UI

- **Rust owns the truth.** Settings, SQLite, Ollama calls, screenshots, input automation, tool approval state, file access and voice all live in the Rust process. The front end never talks to Ollama or the filesystem directly. This keeps one security boundary and lets the UI be replaced without losing logic.
- **Tauri instead of Electron.** Tauri uses the system WebView2 on Windows, produces a small binary, and keeps the backend in Rust. It fits the requirement that Rust be the primary language.
- **TypeScript and React only for presentation and local UI state.** A small typed API wrapper mirrors Rust command/event payloads. Zustand holds UI state; no business rule that protects the user lives only in the UI.

### 6.2 Ollama HTTP API

- Use Ollama's native `/api/chat` with `stream: true` (newline-delimited JSON), `/api/tags` for model discovery, `/api/show` for capabilities and context length, `/api/pull` for model downloads with progress, and `/api/version` for health.
- Tool declarations follow Ollama's OpenAI-style `tools` array. Assistant messages carry `tool_calls`; results are returned as `role: "tool"` messages with `tool_name`.
- Vision: send PNG images as base64 in the `images` field. If `/api/show` reports no `vision` capability for the chat model, Sollstice sends the screenshot to the separately configured vision model for a factual description and gives that description to the chat model as context. This lets a text-only chat model work with a small local vision model.
- Streaming events are emitted from Rust to the UI (`chat:delta`, `chat:tool_start`, `chat:approval`, `chat:tool_result`, `chat:done`, `chat:error`). Cancellation uses a per-run atomic flag checked between stream chunks and before each tool step.
- Error handling distinguishes "Ollama is not running", "model not found", "model has no tool support" and model/context errors so the UI can give an actionable message. If a model rejects tools, the run can be retried without tools and the user is told.

### 6.3 SQLite with `rusqlite` (bundled)

- One local database in the app data directory, opened through a mutex-protected connection. Bundled SQLite removes an external runtime dependency.
- Tables: `conversations`, `messages` (role, content, tool calls, optional images according to privacy setting), `memories`, `preferences` and an `actions` log for desktop actions.
- Memory search: FTS5 virtual table with triggers; if FTS5 is unavailable in a build, fall back to `LIKE` search. Search results and pinned memories are ranked and trimmed before being placed in the system prompt.
- Settings are stored as JSON in the app data directory with an atomic write. Provider secrets (if any optional cloud voice key is configured) never go to logs. OS keychain storage is a possible hardening step beyond v0.1.

### 6.4 Screen capture: `xcap`

- `xcap` provides cross-platform monitor enumeration and capture and returns RGBA images. Sollstice encodes PNG, keeps screenshots in memory, and returns a size-limited preview to the UI. `image` handles resizing/encoding.
- Screenshots are taken only on an explicit action (Send with "Use screen", the Computer page's Capture button, or a screen-analysis request), never on a timer.
- Capture size, monitor scale factor, cursor position and active-window metadata are recorded with the image so the model can map coordinates back to physical pixels.
- Windows protected content and DRM windows are not guaranteed to be excluded by `xcap`. Sollstice must say so plainly and must not repeat Metis' stronger claim as its own.

### 6.5 Windows input: direct Win32 instead of `enigo`

- Sollstice needs reliable mouse and keyboard injection on Windows only for v0.1. Direct Win32 calls (`SetCursorPos`, `SendInput` with mouse and `KEYBDINPUT` structures, `GetForegroundWindow`, `GetWindowTextW`, process image name) avoid a cross-platform input abstraction and keep the dependency surface small.
- Unicode text is sent with `KEYEVENTF_UNICODE`; named keys and modifier combos use virtual-key codes. Coordinates are physical screen pixels. The process must be DPI-aware; the Tauri app is.
- `enigo` was evaluated and is a reasonable future choice for macOS/Linux input, but it is not needed for the first Windows release.
- Tools are declared with JSON schemas. The executor runs blocking OS calls on a worker thread. Every dangerous tool (click, type, key, launch, URL, file changes, file reads) goes through the approval gate; mouse movement alone does not.
- Application launch never passes user text through a shell. Sollstice resolves a small allowlist of aliases (`notepad`, `explorer`, `calc`, `code`, etc.) or a validated absolute executable path and spawns it directly. URLs must parse as `http` or `https` and open through the OS URL handler.

### 6.6 Local voice through Windows `System.Speech` (historical research)

> December 2026 update: Windows System.Speech speech recognition was removed. Speech recognition is now only Local Whisper (default, offline) or an OpenAI-compatible endpoint; Windows SAPI voices remain for local text-to-speech. The paragraphs below are kept as historical research notes.

- **Why (historical):** Windows ships SAPI voices and a desktop speech component. SAPI synthesis is still used for local text-to-speech; the Windows speech-recognition half of this design was removed in December 2026 because its accuracy on accents, punctuation and technical words was poor. Speech recognition now uses Local Whisper or an OpenAI-compatible endpoint.
- **TTS:** Rust asks PowerShell to synthesise text to a temporary WAV file using the chosen installed voice and rate. Rust returns the WAV to the UI, which plays it with `Audio`; stopping is an immediate `pause()` and source reset. The PowerShell process is killed on stop/timeout. WAV files live in the temp directory and are deleted afterwards.
- **STT (removed):** the old Windows speech-recognition path was deleted from Rust, PowerShell, the UI, settings and onboarding. A saved Windows provider value is migrated to Local Whisper when settings load.
- **Wake word:** the frontend loop performs bounded listening passes with the chosen microphone (Local Whisper via `WhisperCapture`, or a short `MediaRecorder` clip for the OpenAI-compatible endpoint). When the transcript contains the configured phrase, the phrase is stripped and the remainder is offered to the chat. It is half-duplex and not a low-power always-on keyword spotter.
- **Optional cloud voice:** the OpenAI-compatible speech endpoint uses a user-supplied key stored only in Windows Credential Manager and a configurable base URL. For STT the front end records a short clip and sends it to Rust, which posts multipart audio to `/audio/transcriptions`. For TTS Rust posts to `/audio/speech` and returns the audio bytes. Both are off unless the user configures them, and the UI states that audio leaves the machine.
- **Interruptible replies:** the audio element can be stopped at any time; starting a new reply stops the previous one. No audio is saved permanently.

### 6.7 Privacy and security model

1. **Local by default.** No Sollstice-operated server, no account, no telemetry. Network traffic goes only to the Ollama URL the user sets, or to a cloud voice endpoint the user explicitly configures.
2. **Screenshots are explicit and local.** Capture happens only on request. Saving screenshot data to SQLite is off by default. Cloud voice never receives screenshots. If the user points Ollama at a remote host, the Settings page must warn that prompts and attached images leave the machine.
3. **Approval before consequential action.** Rust creates an approval request with a human-readable summary and exact arguments, emits it to the UI, and waits on a one-shot channel. Only an explicit approval resumes the action. Deny, closing the dialog, stopping the run or a timeout (180 s) cancels it. Confirmation categories can be disabled individually in Settings, with clear warnings; defaults are on.
4. **Least-privilege tools.** File tools operate under the user's home directory, block sensitive locations (`~/.ssh`, browser profiles, Windows credential directories, Sollstice's own settings file) and never follow arbitrary shell commands. `write_file` requires approval and reports the byte count. Deleting files is not a v0.1 tool.
5. **Secrets stay out of logs and model context.** Optional API keys are stored locally, masked in the UI and excluded from chat history and tool output.
6. **Transparency.** The Computer page shows what is accessible and lists recent actions. Settings explain what is stored where and provide "clear all data" and onboarding reset. The README states limitations in plain words.
7. **Prompt-injection reality.** Screen text, file contents and web pages can contain instructions aimed at the model. Because every action beyond mouse movement is approved, a malicious page cannot silently click or type. The system prompt tells the model that tool output and screen content are untrusted data; approval dialogs show the concrete action, not the model's description of it.

### 6.8 Agent loop with approvals

1. Build the system prompt from Sollstice's base instructions, user name, current date/time, OS, enabled/disabled tool policy and the top relevant memories.
2. Load recent conversation messages (respecting the context setting) and append the new user message, with screenshot image(s) when requested.
3. Call Ollama `/api/chat` with tools and streaming. Emit text deltas to the UI.
4. If the reply contains no tool calls, persist the assistant message and finish.
5. For each tool call: emit `tool_start`; if approval is needed, emit an approval card and wait; execute or record denial; persist a tool message; emit `tool_result`.
6. Repeat with the tool results until the model answers without tools or the step budget (8 model turns) is reached. Then emit a final status and use the last content as the answer.
7. Persist the user message, each tool call/result, and the final assistant message as the run proceeds so a crash does not lose the whole exchange. A Stop action sets the run's cancel flag; pending approvals are resolved as denied.

The approval gate is implemented in Rust, not in the prompt. A model cannot talk its way around it.

### 6.9 UI information architecture

- **Home:** conversation list, new chat, streaming transcript, tool cards, approval dialog, composer with screen/image attachment and model selector, suggestion cards on empty state.
- **Computer:** live screen preview and active-window info, capture button, vision question box, manual input controls (move/click/type/key/open app/URL) with an action log, and a plain privacy note.
- **Memory:** search, category filter, add form, memory list with pin/edit/delete, and a short explanation of how memories are used.
- **Voice:** microphone button with live transcript and "send to chat", wake-word controls, provider selection, voice list, rate, test-speak and stop, auto-speak toggle.
- **Settings:** Ollama connection and model management, model/vision model/temperature/context/system prompt, display name and theme, privacy and confirmation toggles, shortcuts, onboarding reset, data export/clear, about.
- **Onboarding:** a focused overlay shown until completed; re-runnable.
- **Command palette (`Ctrl+K`):** navigation, new chat, capture, theme toggle, and conversation search.

### 6.10 Speech recognition and Gemini TTS research (December 2026 revision)

A stability and voice-quality pass re-evaluated speech recognition for complete spoken sentences, British and other English accents, pauses, background noise, punctuation, latency on Windows and offline operation. Text-to-speech was reviewed separately because the two are independent systems.

**Speech-to-text options evaluated**

| Option | Form | Accuracy and punctuation | Latency and requirements | Cost and privacy | Verdict |
| --- | --- | --- | --- | --- | --- |
| whisper.cpp v1.9.6 (b5907), Large v3 Turbo q5_0, warm `whisper-server` | Native C/C++ binary + 574 MB model | Exact sentences and punctuation on British test clips; noisy clip identical; silence returns empty | 0.34–0.54 s per 7 s clip on CUDA (RTX 3060) once warm; about 11.7 s on CPU; 6–9 s first-start model load on CUDA | Free, MIT; fully offline | **Chosen as default** |
| whisper.cpp Small q5_1 | Same server, 190 MB model | Good, less accurate on technical words and noise | 2.8 s per clip on CPU in a fresh process; lighter for PCs without a GPU | Free, offline | Alternative model (`stt_model = "small"`) |
| faster-whisper (CTranslate2) | Python package running Whisper models | Same Whisper family accuracy | Needs a Python runtime and model conversion; no official Windows server binary to bundle in the Tauri app | Free, offline | Strong engine, but impractical to ship and supervise from Rust without a Python dependency |
| NVIDIA Parakeet TDT (sherpa-onnx package) | Native CLI + ONNX model | Top English WER, but the tested CPU build misheard the product name ("Sollstice" → "Citim") | 1.4–1.9 s per clip on CPU; CLI only (one process per utterance), no warm server or VAD server mode in the evaluated package | Free, offline | Not chosen: no persistent server and weaker on the name Sollstice |
| Deepgram (Nova streaming) | Cloud API | Excellent streaming accuracy | Low latency; needs an API key and internet | Paid cloud; audio leaves the PC | Not chosen as a default; the OpenAI-compatible provider already allows an external STT endpoint if a user wants one |
| Google Cloud Speech-to-Text | Cloud API | Excellent accuracy, strong punctuation | Low latency; needs Google Cloud credentials and internet | Paid cloud; audio leaves the PC | Not chosen as a default, for the same reason |
| Windows System.Speech speech recognition | Built into Windows | Weak on accents, punctuation and technical words; a synthetic WAV was recognised only approximately (confidence 0.35) | Instant start, no download | Free, offline | **Removed December 2026**; replaced by Local Whisper and the OpenAI-compatible endpoint |

**Why whisper.cpp with a warm server.** It is the reference C/C++ implementation of Whisper, ships official Windows CPU and CUDA 12 builds, keeps the model in memory between utterances, provides built-in Silero voice-activity filtering (`--vad -vm ggml-silero-v6.2.0.bin -vp 150`), suppresses non-speech tokens (`-sns`) and has no Python dependency. The server is placed in a Windows Job Object with kill-on-close so it stops with Sollstice even after an abrupt termination, and the session ends after 1.2 s of silence by default so a natural pause between sentences does not split the utterance. CUDA is optional: Sollstice installs the GPU build only when `%SystemRoot%\System32\nvcuda.dll` exists and always keeps the CPU build as fallback. During evaluation, passing `--prompt` with the product name made the model mishear words (for example "SiTem Please") and drop punctuation, so the local Whisper engine does not send a prompt. Instead, the brand correction rule (`correct_brand_words` in `stt_engine.rs` and `src/lib/brand.ts`) rewrites the whole word "Solstice" to "Sollstice" in every transcript, in any capitalisation and with punctuation kept. The optional OpenAI-compatible speech provider does accept a `prompt` vocabulary hint, so that request includes "Sollstice".

**Voice pipeline.** (1) Microphone: `getUserMedia` requests echo cancellation, noise suppression and automatic gain control. (2) Capture: Web Audio PCM is resampled to 16 kHz mono. (3) Voice activity detection: an adaptive energy detector on 20 ms frames, with a 500 ms pre-roll buffer so the first consonant is kept, a 240 ms trailing silence pad so the last one is kept, and end-of-speech after `vad_silence_ms` of quiet or `vad_max_seconds`. (4) Speech recognition: previews of the audio so far are sent about once a second for live text in the Dynamic Island and Voice page; the final request always carries the complete utterance. (5) Verification: `clean_transcript` removes bracketed non-speech markers (`[BLANK_AUDIO]`, `(silence)`, music notes) and empty or punctuation-only results become "no speech". (6) AI processing: the transcript is sent once, only after the final result. (7) Speech output: Gemini TTS or Windows voices, independent of recognition. Hold-to-talk does not wait for silence: releasing the key sends everything captured.

**Output routing (December 2026).** The Voice page lists Windows render endpoints, saves the chosen output in `voice.output_device_id`, and routes every TTS provider through that sink (`AudioContext.setSinkId` for Gemini streaming, `HTMLAudioElement.setSinkId` for Windows WAV and OpenAI-compatible audio), with automatic fallback to the Windows default output and visible errors in the page and Diagnostics. **Gemini TTS.** Current supported models are `gemini-3.8-flash-tts` (quality-first, now the default) and `gemini-3.8-flash-lite-tts` (lowest latency); the Gemini 2.5 preview TTS models were shut down on 17 November 2026 and are rejected. Requests keep streaming 24 kHz PCM for instant playback and interruption. Every request now carries a baseline delivery instruction in `speech_metadata.style` (clear natural delivery, accurate pronunciation of technical terms, read every word as written, add no extra words) followed by the user's optional style and a pace hint. Reply text is normalised for speech before synthesis: markdown removed, URLs spoken as words, symbols and units spoken (`percent`, `degrees Celsius`), abbreviations expanded and emoji dropped. Voices (30), speaking speed (playback rate plus pacing hint), volume and interruption (cancel flag checked on every network read plus `tts_stop`) are configurable independently of the recognition provider.

---

## 7. Risks, limitations and open questions

### 7.1 Limitations of this research

- Metis is closed source and was not installed for this review. UI claims come from vendor pages and demos; there may be settings, limits, or behaviours not visible publicly.
- The official pages contradict each other on Free/Plus helper and drawing allowances (Section 2.5). Treat plan comparisons as approximate.
- Some Metis features named in privacy/terms text (live mode, browser extension, custom helpers, skills, undo copies) have no public technical detail.

### 7.2 Product and technical risks for Sollstice

| Risk | Impact | Mitigation / open question |
| --- | --- | --- |
| Small local models call tools unreliably | Agent steps fail or loop | Clear schemas, temperature guidance, step budget, tool-error text the model can recover from, model recommendations in README; test against real installed models |
| Vision coordinate accuracy | Clicking the wrong place | Approval shows coordinates and action; use physical-pixel mapping; future: grid/annotation overlay and a verification screenshot |
| Local Whisper setup and model downloads | First use needs an engine and model download; wake word can miss | Clear setup prompt in Voice settings, optional OpenAI-compatible endpoint, text input always available, model choice (Large v3 Turbo or Small) |
| PowerShell startup latency | Voice turns feel slow | Reuse approach under evaluation; acceptable for v0.1; optional cloud provider for lower latency |
| Tauri/WebView2 differences | MediaRecorder, output-device routing or audio playback quirks | Feature-detect in UI; fall back to the Windows default output; show errors in Voice settings and Diagnostics; test on Windows 11 |
| Prompt injection via screen/file content | Unwanted tool attempts | Rust-side approval gate, untrusted-data framing, no shell tool, path restrictions |
| Large screenshots hurt small-model speed and context | Slow or failed vision calls | Downscale for analysis if needed, configurable vision model, 1.9 GB `qwen3-vl:2b` is usable locally |
| Licence mixing in open-source repo | Redistribution problems | Attribution/credits, keep Aceternity/React Bits usage minimal and compliant, prefer MIT shadcn/Magic UI |
| Cross-platform expectations | macOS/Linux users cannot use input tools | State Windows-first clearly; keep modules cfg-gated; xcap capture may work elsewhere |
| Data growth | Database and memory bloat | Retention controls, clear/export, FTS limit; no automatic deletion without user action |

### 7.3 Open questions for later releases

1. Should Sollstice add an OpenAI-compatible chat provider? It would widen access, but each provider needs its own streaming/tool-call and vision mapping.
2. Should screen guidance return as a transparent always-on-top overlay window (Tauri multi-window)? This is the largest gap versus Metis' "circles the button" experience.
3. Should dictation become system-wide (global hotkey, clipboard/keystroke injection) rather than composer-only?
4. Is a local Whisper (whisper.cpp) backend worth the model download compared with SAPI? **Answered December 2026 (section 6.10): yes.** whisper.cpp is the only local speech-recognition engine; Windows System.Speech speech recognition was removed and SAPI voices remain for text-to-speech only.
5. Should file changes get automatic snapshots and undo, like Metis helpers?
6. Should scheduled routines exist without enabling background autonomous actions? If so, they must reuse the same approval gate.
7. What is the minimum model family that reliably supports tool calling and vision together?

---

## 8. Sources

All URLs accessed 23 December 2026; speech-recognition sources accessed 24 December 2026.

**Speech recognition and Gemini TTS (section 6.10)**
- whisper.cpp releases (b5907, Windows CPU and CUDA 12 builds): https://github.com/ggml-org/whisper.cpp/releases/tag/b5907
- whisper.cpp server and VAD models: https://github.com/ggml-org/whisper.cpp ; https://huggingface.co/ggml-org/whisper-vad
- Whisper models for whisper.cpp (Large v3 Turbo q5_0, Small q5_1): https://huggingface.co/ggerganov/whisper.cpp
- faster-whisper: https://github.com/SYSTRAN/faster-whisper
- NVIDIA Parakeet TDT: https://huggingface.co/nvidia/parakeet-tdt-0.6b-v2
- Deepgram speech-to-text: https://deepgram.com/product/speech-to-text
- Google Cloud Speech-to-Text: https://cloud.google.com/speech-to-text
- Gemini speech generation (TTS) documentation: https://ai.google.dev/gemini-api/docs/speech-generation
- Google Gemini API deprecations (Gemini 2.5 preview TTS shutdown): https://ai.google.dev/gemini-api/docs/deprecations


**Metis (heymetis.org)**
- Homepage: https://heymetis.org/
- Helpers: https://www.heymetis.org/helpers
- Pricing and plan comparison: https://www.heymetis.org/pricing
- Download and first-run steps: https://heymetis.org/download
- Privacy policy (updated 7 Nov 2026): https://www.heymetis.org/legal/privacy
- Terms of use (indexed summary, updated 14 Nov 2026): https://heymetis.org/legal/terms
- Login page (account requirement): https://heymetis.org/login

**Other products named Metis (disambiguation only)**
- https://metis.wtf/
- https://tapex.tech/products/metis
- https://arieoth.com/
- https://github.com/f1shyondrugs/metis
- https://github.com/linyeping/Metis
- https://github.com/SVerITG/Metis

**UI libraries and licences**
- shadcn/ui: https://ui.shadcn.com/ ; repository and MIT licence: https://github.com/shadcn-ui/ui
- shadcn/ui CLI (registries, init): https://ui.shadcn.com/docs/cli ; installation: https://ui.shadcn.com/docs/installation
- Magic UI: https://magicui.design/ ; Blur Fade: https://magicui.design/docs/components/blur-fade ; Shimmer Button: https://magicui.design/docs/components/shimmer-button ; MIT licence: https://github.com/magicuidesign/magicui/blob/main/LICENSE.md
- Aceternity UI: https://ui.aceternity.com/ ; installation and registries: https://ui.aceternity.com/installation ; pricing (free vs All-Access): https://ui.aceternity.com/pricing ; licence: https://ui.aceternity.com/licence
- React Bits: https://reactbits.dev/ ; installation: https://reactbits.dev/get-started/installation ; introduction and licence summary: https://reactbits.dev/get-started/introduction ; repository: https://github.com/DavidHDev/react-bits ; MIT + Commons Clause licence: https://github.com/DavidHDev/react-bits/blob/main/LICENSE.md ; Spotlight Card: https://reactbits.dev/components/spotlight-card
- 21st.dev: https://21st.dev/ ; CLI find/install: https://help.21st.dev/cli/find ; FAQ (free retrievals, accounts): https://help.21st.dev/faq ; example component pages: https://21st.dev/@ibelick/components/prompt-input and https://21st.dev/@aadixc0de/components/prompt-input
- Lucide: https://lucide.dev/
- Three.js: https://threejs.org/
- Comparative licence notes (secondary): https://uiarc.dev/guides/best-react-component-libraries

**Tauri and platform references**
- Tauri project structure: https://v2.tauri.app/start/project-structure
- Tauri Vite frontend guide: https://v2.tauri.app/start/frontend/vite
- Tauri configuration reference: https://v2.tauri.app/reference/config
