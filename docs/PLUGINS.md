# Plugins, extensions and MCP

Sollstice can gain new capabilities without changing its core source code. Two
extension mechanisms exist:

- **Plugins** — a folder with a `plugin.json` manifest and an entry command in
  any language. Sollstice starts it as a separate process and speaks the **Sollstice
  Plugin Protocol** (JSON-RPC 2.0, one JSON object per line over stdin/stdout).
  A plugin can register AI tools, custom commands and configurable settings, and
  receives desktop context when you approve its `context.read` permission.
- **MCP servers** — any server that speaks the [Model Context
  Protocol](https://modelcontextprotocol.io/) over **stdio** (local command) or
  **Streamable HTTP** (remote URL). Sollstice is the MCP client: it connects,
  discovers tools, lets you turn individual tools on or off, and calls them
  through the same approval gate as built-in tools. Extension tools are never
  auto-approved by Auto-Allow Permissions (Settings → Privacy): a tool whose
  effective approval is `always` keeps its explicit confirmation dialog.

Everything is managed on the **Plugins** page in Sollstice (sidebar → Plugins, or
`Ctrl 6`). This document is the developer and operator reference: manifest,
protocol, permissions, installation, MCP setup, version compatibility and
security limits.

Working examples live in the repository:

| Example | Path | What it shows |
| --- | --- | --- |
| Example Notes plugin | `examples/plugin-notes/` | Tools (`list_notes`, `add_note`, `clear_notes`), commands (`notes-summary`, `notes-by-tag`), settings (string, number, boolean), JSON file storage in `SOLLSTICE_PLUGIN_DATA`, permission declaration. |
| Example Words MCP server | `examples/mcp-word-tools/server.mjs` | MCP stdio server with two read-only tools (`word_count`, `extract_keywords`) and one write tool (`write_report`). |

Rust modules: `src-tauri/src/plugins.rs` (manager, manifests, permissions,
approval policy), `src-tauri/src/mcp.rs` (MCP client and transports),
`src-tauri/src/rpc.rs` (stdio JSON-RPC client and SSE parser). The manager is
`AppState.plugins`; tools are offered to the model through `agent.rs` and listed
in diagnostics. No new crates were added.

---

## 1. Quick start

**Try the example plugin**

1. Open **Plugins** and press **Add example plugin** (or **Install example
   plugin** in the empty state). Sollstice writes `examples/plugin-notes` into
   `<data dir>/plugins/example-notes` and adds a disabled entry. The plugin is
   **not started**.
2. On the plugin card, read the two requested permissions (`files` and
   `context.read`). Approve both and turn **Enabled** on. The process starts,
   the card shows **Connected**, and its three tools, two commands and three
   settings appear.
3. In Home, ask: “Add a note: buy milk, tag shopping” and then “List my notes”.
   `add_note` asks for approval with the exact arguments; `list_notes` is
   marked read-only and runs without a dialog.
4. Press **notes-summary** on the plugin card to run the custom command, and
   change **Notes shown in a list** to see the setting arrive at the plugin.

**Try the example MCP server**

1. Press **Add example MCP server**. Sollstice writes the server script to
   `<data dir>/mcp-servers/example-words.mjs` and adds a stdio server with
   command `node` and that script as its argument. Node.js must be on `PATH`.
2. The card connects and lists `mcp__example-words__word_count`,
   `mcp__example-words__extract_keywords` and `mcp__example-words__write_report`.
3. Ask Sollstice to count the words in a sentence. Every tool asks for approval.
   Turn on **Trust read-only tools** to skip the dialog for the two tools the
   server marks `readOnlyHint: true`; `write_report` still asks every time.
4. `write_report` writes `<data dir>/mcp/example-words/<slug>.md`. The server's working folder is `<data dir>/mcp/<server id>` and is also in `SOLLSTICE_MCP_DATA` (`SITEM_MCP_DATA` is set to the same path for servers written before the rename).

Data folder on Windows: `%APPDATA%\dev.sollstice.app\`.

---

## 2. Plugin development

### 2.1 Folder layout

```
my-plugin/
  plugin.json      required manifest
  plugin.mjs       your entry program (any language / runtime)
  ...              any other files (up to 300 files, 20 MB total)
```

Any language works — Node.js, Python, a compiled `.exe` placed in the folder, a
batch file, and so on — as long as the entry command can speak line-delimited
JSON-RPC on stdin/stdout.

### 2.2 Manifest: `plugin.json`

```json
{
  "id": "example-notes",
  "name": "Example Notes",
  "version": "1.0.0",
  "description": "Keeps short notes and lets Sollstice list, add and clear them.",
  "author": "Sollstice examples",
  "protocol": 1,
  "min_sollstice_version": "0.1.0",
  "entry": { "command": "node", "args": ["plugin.mjs"] },
  "permissions": ["files", "context.read"]
}
```

| Field | Required | Rules |
| --- | --- | --- |
| `id` | yes | 2–20 characters: lowercase letters, digits, `-`, `_`. Must match the folder name. Used in tool names (`plugin__<id>__<tool>`), settings keys and the data folder. |
| `name` | yes | 1–60 characters, shown in the UI and approval dialogs. |
| `version` | yes | Digits and dots, like `1.0.0` (max 20 characters). |
| `description` | yes | 1–500 characters, shown on the plugin card. |
| `author` | no | Up to 80 characters. |
| `protocol` | yes | Must be `1`. Other values are refused at install time with a clear message. |
| `min_sollstice_version` | no | Like `0.1.0`. Compared with the running Sollstice version (major, minor, patch); a newer requirement is refused at install time. |
| `entry.command` | yes | 1–200 characters. If it contains `/`, `\` or starts with `.`, it is resolved inside the plugin folder and must stay inside it (for example `./bin/tool.exe`). Otherwise it is looked up on `PATH` (for example `node`, `python`, `npx`). Both sides of the folder check are canonicalized, so relative entries work on Windows too. On Windows, bare names are resolved with `PATH` and `PATHEXT`, and `.cmd`/`.bat` shims (such as `npx`) run through `cmd.exe /D /S /C`. |
| `entry.args` | no | Up to 20 strings, each up to 200 characters. Passed after the command, unchanged. |
| `permissions` | no | Subset of the permission vocabulary in section 4. Unknown names or duplicates are refused at install time. |

Manifest files larger than 64 KB are rejected. Unknown JSON fields are ignored
(forward-compatible). The manifest is validated when installed, when scanned
at startup and before every connect attempt.

### 2.3 Process lifecycle and environment

- Sollstice starts the entry command as a **separate child process** with no
  window, working directory = the plugin folder, and these environment
  variables:
  - `SOLLSTICE_PLUGIN_DATA` — `<data dir>/plugin-data/<id>`, created for you. Store
    your files here; it survives plugin removal and updates.
  - `SOLLSTICE_PLUGIN_DIR` — the installed plugin folder.
  - `SITEM_PLUGIN_DATA` and `SITEM_PLUGIN_DIR` are also set, with the same values, for plugins written before the Sitem → Sollstice rename.
- **stdout is the protocol.** Write nothing else to stdout — no banners, no
  logs. Use **stderr** for diagnostics. Sollstice keeps the last lines of stderr
  and shows them in connect and timeout errors (never logs stdout).
- The plugin starts only when (a) it is installed, (b) its settings entry is
  `enabled: true`, and (c) **every** permission its manifest lists is in
  `approved_permissions`. Otherwise no process runs.
- Disabling the plugin, revoking any needed permission, uninstalling it or
  quitting Sollstice stops the process: Sollstice closes stdin, waits up to about
  350 ms for a clean exit, then kills it.
- A plugin crash or protocol error is recorded per plugin and shown on the
  Plugins page and in Diagnostics. It never stops Sollstice and never affects other
  plugins.
- Connections are established at app start (background) and when you change
  something on the Plugins page or press **Refresh status**. Nothing polls.

### 2.4 Wire protocol (Sollstice Plugin Protocol 1)

JSON-RPC 2.0, UTF-8, **one JSON object per line**. Requests have an `id`;
notifications have no `id` and must not get a response. Unknown methods must
return a JSON-RPC error (code `-32601`). Malformed lines from a plugin are
ignored; a request with no answer within its timeout fails with an actionable
message.

| Method | Direction | Params | Result |
| --- | --- | --- | --- |
| `initialize` | host → plugin | `{ "protocol": 1, "host": { "name": "Sollstice", "version": "0.1.0" }, "settings": { …stored values… } }` | `{ "protocol": 1, "name": "My plugin", "version": "1.0.0" }` — `protocol` must be `1`; other fields are ignored (`examples/plugin-notes` returns `{ "protocol": 1, "host": "Sollstice", "plugin": { … } }`). Timeout 15 s. |
| `tools/list` | host → plugin | `{}` | `{ "tools": [ { "name": "list_notes", "description": "…", "parameters": { JSON Schema }, "approval": "none" } ] }`. Timeout 10 s. |
| `tools/call` | host → plugin | `{ "name": "add_note", "arguments": { … }, "context"?: { "active_app", "active_title", "open_windows" } }` | `{ "content": "text" }` or `{ "content": [ { "type": "text", "text": "…" } ], "isError": false }`. Timeout 60 s. |
| `commands/list` | host → plugin | `{}` | `{ "commands": [ { "id": "notes-summary", "title": "Notes summary", "description": "…" } ] }`. Timeout 10 s. |
| `commands/run` | host → plugin | `{ "id": "notes-summary", "args": {} }` | `{ "ok": true, "output": "…" }`. Timeout 30 s. |
| `settings/schema` | host → plugin | `{}` | `{ "fields": [ { "key", "label", "type", "description", "default", "options"? } ] }`. Timeout 10 s. |
| `settings/update` | host → plugin (notification) | `{ "settings": { …merged values… } }` | none. Sent after `initialize` and whenever the user changes a setting while connected. |
| `ping` | host → plugin (optional) | `{}` | `{}`. The manager does not require it; `Refresh status` re-reads the three discovery lists instead. |

Notes:

- **Discovery order** after `initialize`: `tools/list`, `commands/list`,
  `settings/schema`, then the `settings/update` notification with final values.
- **`tools/call` result**: `content` may be a string or an MCP-style array.
  `text` items are joined; `resource` text is included; binary `image`/`audio`
  items become `[binary content omitted]`; if there are no text items,
  `structuredContent` is shown as JSON. `isError: true` marks the call failed so
  the model can read the error and adjust. Output is capped at 12,000 characters.
- **Context** is attached to `tools/call` only when the plugin's `context.read`
  permission is approved, desktop context is on in Settings → Intelligence/Settings → AI, and the
  run is allowed to use desktop context (never for a cloud provider run while
  `ai.cloud_share_context` is off; in that state the plugin's tools are
  withheld entirely). `open_windows` is an array of window titles (empty when
  `context_include_apps` is off). Sollstice never sends screenshots, clipboard,
  files, memories or chat text as context.
- **`settings/update`** always carries the full merged set: schema defaults
  overlaid with the user's saved values, validated by field type. Invalid
  stored values fall back to the default. `select` values outside `options`
  fall back to the default option.
- Limits enforced on discovery: at most **30 tools**, **20 commands** and
  **30 setting fields**. Entries with invalid or duplicate names/keys are
  skipped. Tool names: 1–32 characters, `A-Z a-z 0-9 _ -`. Command ids: 1–40
  characters, same alphabet. Setting keys: 1–40 characters, plus `.`.
  Model-facing tool names are `plugin__<plugin id>__<tool name>` (at most 52
  characters, compatible with OpenAI-style 64-character limits).
- Unknown fields in results are ignored. You may add extra fields for future
  compatibility.

### 2.5 Minimal example (Node.js)

```js
import readline from "node:readline";

const send = (msg) => process.stdout.write(JSON.stringify(msg) + "\n");
const rl = readline.createInterface({ input: process.stdin });

rl.on("line", (line) => {
  if (!line.trim()) return;
  let msg;
  try { msg = JSON.parse(line); } catch { return; }
  if (msg.id === undefined) return; // notification (settings/update) — no reply
  const reply = (result) => send({ jsonrpc: "2.0", id: msg.id, result });
  const fail = (code, message) => send({ jsonrpc: "2.0", id: msg.id, error: { code, message } });

  switch (msg.method) {
    case "initialize":
      return reply({ protocol: 1, name: "Hello", version: "1.0.0" });
    case "tools/list":
      return reply({
        tools: [
          {
            name: "hello_world",
            description: "Return a greeting.",
            parameters: { type: "object", properties: { name: { type: "string" } } },
            approval: "none",
          },
        ],
      });
    case "tools/call":
      if (msg.params.name !== "hello_world") return fail(-32602, "Unknown tool");
      return reply({ content: `Hello, ${msg.params.arguments?.name || "world"}!` });
    case "commands/list":
      return reply({ commands: [] });
    case "settings/schema":
      return reply({ fields: [] });
    case "ping":
      return reply({});
    default:
      return fail(-32601, "Method not found");
  }
});
```

Register `plugin.json`, put `"command": "node"`, `"args": ["index.mjs"]`, and
install the folder. See `examples/plugin-notes/plugin.mjs` for a complete
implementation with persistent storage, settings, commands and tools.

### 2.6 Tool registration and approval

Each tool in `tools/list` has:

- `name` — unique within the plugin; used in `plugin__<id>__<name>`.
- `description` — shown to the model (max 300 characters).
- `parameters` — a JSON Schema object describing the arguments (defaults to an
  empty object schema). Passed to the provider unchanged.
- `approval` — `"none"` or `"always"` (also accepted: `"policy"`, treated as
  `"always"`; an omitted value defaults to `"always"`).

**The host has the final word.** Even when a plugin declares `"approval":
"none"`, Sollstice forces approval when the tool name contains a word that implies
a change or an action: `add, apply, click, clear, clipboard, command, copy,
create, delete, disable, download, drop, edit, enable, erase, exec, install,
kill, launch, move, open, paste, post, press, put, remove, rename, replace,
reset, run, save, send, set, shell, start, stop, type, uninstall, update,
upload, write, insert` (split on non-alphanumeric characters; case-insensitive).
For example `list_notes` stays approval-free, while `add_note` and
`clear_notes` always ask even though they could declare `none`. Declare
`"always"` for anything with a side effect and use `"none"` only for genuinely
read-only tools.

When approval is needed, the dialog shows the tool title (`Run plugin tool
“<name>”`), the plugin's display name, the description and the **exact
arguments** as JSON. Deny, `Esc`, closing the dialog, stopping the run or a
180-second timeout cancels the call. The model is told the action was denied
and must not retry it. Tool calls are logged in the action log (kind
`plugin_tool` or `mcp_tool`, source `agent`); failures also go to the error log.

### 2.7 Settings schema

`settings/schema` returns `fields`. Supported `type` values:

| `type` | UI control | Rules |
| --- | --- | --- |
| `string` | text input | Stored as a string, max 2000 characters. |
| `number` | number input | Must be a finite number; the plugin decides its own range. |
| `boolean` | switch | `true` or `false`. |
| `select` | drop-down | `options` is a non-empty list of up to 20 strings (60 characters each); value must be one of them. |

`key` (1–40 chars, `A-Z a-z 0-9 _ - .`), `label` (max 60), `description` (max
200) and `default` are validated by Sollstice. Up to 30 fields and 50 stored values
per plugin. Values are edited on the plugin card, saved to `settings.json`
under `plugins.plugins.<id>.settings` and pushed live with `settings/update`.

**Never store secrets in plugin settings.** They are plain text in
`settings.json` and are included in data exports. There is no per-plugin secret
store in protocol 1; if a plugin needs credentials, keep them in the plugin's
own storage or ask the user to configure them there. Sollstice never shares its own
credentials with plugins.

### 2.8 Custom commands

Commands appear as buttons on the plugin card (only while connected). Pressing
one sends `commands/run` with `{ "id", "args": {} }`; the output is shown
inline in a monospace panel (`ok` or `failed`). Commands are not model tools —
the AI agent cannot run them on its own. Long output is capped at 10,000
characters. Command runs are logged with kind `plugin_command`.

---

## 3. Installation, updates, removal

**From the UI:** Plugins → **Install from folder** → enter the full path of a
folder that contains `plugin.json` (or select `plugin.json` itself). Sollstice:

1. reads and validates the manifest (id, version, protocol, minimum Sollstice
   version, entry, permissions, size limits);
2. refuses if a plugin with that id is already installed;
3. copies the folder into `<data dir>/plugins/<id>` (staging folder, then
   rename) — at most 300 files and 20 MB, symbolic links refused;
4. adds a fresh state entry: `enabled: false`, no permissions approved, no
   stored settings, no disabled tools.

The plugin is not started by installation. **Newly installed plugins are never
trusted automatically.**

**Manual install:** stop Sollstice (or just use Refresh afterwards), copy the
folder to `%APPDATA%\dev.sollstice.app\plugins\<id>\` (folder name must equal the
manifest `id`), start Sollstice and open Plugins. The plugin appears disabled; its
entry command never runs until you enable it and approve every requested
permission.

**Bundled example:** **Add example plugin** writes the embedded copy of
`examples/plugin-notes` (compiled into the binary with `include_str!`) into the
same plugins folder and adds the same disabled entry.

**Update:** remove the old version and install the new one, or replace the
files in `%APPDATA%\dev.sollstice.app\plugins\<id>\` while Sollstice is not running and
press **Refresh status**. Plugin state (enabled flag, approved permissions,
settings, disabled tools) is keyed by id and survives a manual file update; a
UI remove deletes the state and the settings. The approved permission list is
always re-checked against the new manifest: a permission the new version adds
is not approved, so the plugin stays stopped until you approve it.

**Remove:** the plugin process stops, the folder inside Sollstice's plugins folder
is deleted and its state entry is removed. Data in `<data dir>/plugin-data/<id>`
is kept, so reinstalling a notes-style plugin keeps its data. If a folder has
no valid manifest, the card shows an error and **Remove** deletes the broken
folder. Settings entries whose folder disappeared are shown as errors and can be
removed too.

**Distribution:** a plugin is a folder (or zip) containing `plugin.json`.
There is no central registry, signing or marketplace in v0.1; share folders and
let users install them from disk. Review third-party plugin code before
approving its permissions.

---

## 4. Permissions and the security model

### 4.1 Permission vocabulary (protocol 1)

| Permission | UI title | Sensitive | Meaning |
| --- | --- | --- | --- |
| `context.read` | Read desktop context | no | The plugin receives `{ active_app, active_title, open_windows }` with its tool calls (when desktop context is on). |
| `network` | Use the internet | **yes** | The plugin may contact external services. |
| `files` | Read and change files | **yes** | The plugin may read or change files your Windows account can access. |
| `system` | Run commands and control apps | **yes** | The plugin may start programs, run commands or control applications. |
| `clipboard` | Use the clipboard | **yes** | The plugin may read or replace clipboard text. |

Unknown permissions make a manifest invalid; the host never ignores a
permission it does not understand. The UI shows every requested permission with
its title, description, a **Sensitive** or **Read-only** tag and an approval
switch. Permissions are approved one by one; approving some but not all leaves
an enabled plugin stopped with status **Needs permission approval**.

### 4.2 What Sollstice enforces

- **No automatic trust.** Install and first start are separate steps. A plugin
  process starts only when it is enabled and every requested permission is
  approved.
- **Revocation is immediate.** Turning off a permission the manifest needs
  stops the process (stdin closed, killed if needed) and withholds all its
  tools from the model until all are approved again. The setting persists.
- **Approval gate.** Every plugin and MCP tool call passes through the same
  Rust gate as built-in tools: effective approval level, dialog with exact
  arguments, 180-second timeout, deny semantics, action log and error log. The
  model cannot skip it by prompting.
- **Tool-level control.** Each tool has its own switch on the plugin or server
  card. Disabled tools are not shown to the model and cannot be called.
- **Process isolation (where practical).** Plugin code and local MCP servers run
  in separate child processes, not inside Sollstice's process. A crash, hang or
  memory fault in a plugin cannot corrupt Sollstice's database or state; each
  request has a timeout; a failed plugin is reported and the rest keep working.
  The child is started without a console window (`CREATE_NO_WINDOW`).
- **Credential hygiene.** Sollstice never sends its API keys (Gemini, cloud
  provider), chat history, saved memories, screenshots or `settings.json`
  content to a plugin or MCP server. The plugin receives only its own stored
  settings and, when approved, `context.read` data. MCP tokens live in Windows
  Credential Manager (one target per secret, `Sollstice:mcp_<server id>`), are never
  returned to the WebView or written to `settings.json`, and only a masked hint
  (last four characters) is shown. Tokens are sent only to the configured
  server URL in the configured header, and are removed when you remove the
  server or press **Remove token**. Plugin settings must not contain secrets
  (plain text in `settings.json`).
- **Cloud rule.** Tool results are returned to whichever model is running. When
  the cloud provider is selected and `ai.cloud_share_context` is off, plugins
  with approved `context.read` are withheld from the model (and desktop context
  is not attached), so local window titles cannot reach the cloud through a
  plugin. With sharing on, the normal approval and context rules apply. Tool
  calls the model makes to plugins/MCP servers are visible in the approval
  dialog and the action log; with a cloud model the tool results are sent to
  that provider.
- **Displayed status and errors.** The Plugins page and Diagnostics show
  connected / disabled / needs approval / error states with the actual error
  text (for example a missing command, a timeout, a non-zero exit, an MCP
  handshake failure or an HTTP error). Failures never crash Sollstice.
- **Input validation at the boundary.** Ids, manifest fields, MCP URLs
  (`http`/`https` only), header names, argument counts, tool/command/field
  names, schema types and setting values are validated in Rust; tool output
  and settings strings are capped; the uninstall path is confined to Sollstice's
  plugins folder.

### 4.3 Honest limitations

- **Permissions are declarations plus host gates, not an operating-system
  sandbox.** A plugin is ordinary code running as a separate process **with
  your Windows user rights**. If a plugin's code chooses to open files, use the
  network or start programs, Windows will allow it (within your account's
  rights) regardless of which permissions it declared. Sollstice enforces *when
  the process may run*, *what the host shares with it* (settings, desktop
  context) and *which tools the model may call and under which approval*. It
  cannot stop a malicious plugin from misusing the permissions you approved or
  from doing things it never declared. Install plugins from sources you trust,
  read their code, and remove anything suspicious.
- There is no signature verification, sandbox, container or per-plugin OS
  firewall in v0.1. Plugin files are protected only by your Windows account and
  file permissions.
- A plugin receives its own stored settings in plain text. Do not put secrets
  there.
- Local MCP stdio servers are also ordinary processes with your rights; remote
  HTTP servers receive the arguments of the tools you call and their answers
  come back to the model. Review a server's tools and approvals before enabling
  it.
- The "trust read-only tools" switch relies on the server's own `readOnlyHint`
  annotation. Only turn it on for a server you trust.
- Plugin tool output, MCP tool output and plugin command output are untrusted
  text. The system prompt already tells the model that tool output is data, not
  instructions.

---

## 5. MCP client

### 5.1 Supported transports

| Transport | Config | How it works |
| --- | --- | --- |
| `stdio` (local) | `command`, `args` | Sollstice starts the command with no console window, working folder `<data dir>/mcp/<id>` (created), and `SOLLSTICE_MCP_DATA` pointing at that folder. One JSON object per line over stdin/stdout; stderr is kept as a short tail for errors. |
| `http` (remote) | `url`, optional `auth_header` + token | **Streamable HTTP**: each JSON-RPC message is a `POST` to the URL with `Content-Type: application/json`, `Accept: application/json, text/event-stream` and `MCP-Protocol-Version: 2024-11-05`. Answers may be plain JSON or an SSE stream (`text/event-stream`); SSE `data:` events are parsed and the message with the matching id is used. An `Mcp-Session-Id` response header is stored and sent on later requests. |

For `http`, the token is attached as `<auth_header>: <value>`. When
`auth_header` is `Authorization` (the default) and the token does not already
start with `Bearer ` (case-insensitive), Sollstice adds the `Bearer ` prefix.
`auth_header` defaults to `Authorization` and accepts letters, digits and
hyphens only. The URL must be `http://` or `https://`.

**Not supported in v0.1:** the legacy HTTP+SSE transport (separate GET stream
endpoint from the 2024-11-05 draft), MCP resources, prompts, roots, sampling,
server-initiated requests, notifications other than the initialised handshake,
and OAuth flows. Use a static token/API key saved on the server card.

### 5.2 Handshake and discovery

1. `initialize` with `protocolVersion: "2024-11-05"`, empty `capabilities` and
   `clientInfo: { name: "Sollstice", version }`. Timeout 20 s. The server's
   `protocolVersion` must be present; its `serverInfo.name` and
   `protocolVersion` are shown on the card.
2. `notifications/initialized` (notification).
3. `tools/list`, repeated with `cursor` while `nextCursor` is returned — at
   most 10 pages, at most 60 tools. Tools without a valid name (1–64 characters,
   `A-Z a-z 0-9 _ - .`) and duplicates are skipped. Descriptions are trimmed to
   300 characters; `inputSchema` must be an object (otherwise an empty object
   schema is used); `annotations.readOnlyHint` is read for each tool. Timeout
   15 s per page.
4. Each tool is exposed to the model as `mcp__<server id>__<sanitised name>`:
   characters outside `A-Z a-z 0-9 _ -` become `_`, the name is capped at 32
   characters, so the full name stays within provider limits. The original
   server name is kept and used in `tools/call`.
5. `tools/call` sends `{ "name": "<original>", "arguments": { … } }` with a
   60-second timeout. Text items from `content` are joined (binary items are
   omitted with a marker, `resource` text is included, `structuredContent` is a
   fallback). `isError: true` marks the result failed. Output is capped at
   12,000 characters.

`Refresh status` re-reads `tools/list` on the existing connection instead of
restarting the server; if that fails the connection is closed and rebuilt once.

### 5.3 Server configuration and tokens

Stored in `settings.json` under `plugins.mcp_servers` (see
[CONFIGURATION.md](CONFIGURATION.md)):

```json
{
  "id": "example-words",
  "name": "Example Words",
  "transport": "stdio",
  "command": "node",
  "args": ["C:\\Users\\you\\AppData\\Roaming\\dev.sollstice.app\\mcp-servers\\example-words.mjs"],
  "url": "",
  "enabled": true,
  "auth_header": "Authorization",
  "trust_read_only": false,
  "disabled_tools": []
}
```

- Up to 20 servers. Ids are generated from the name (lowercase letters, digits,
  `-`; 2–20 characters) and must be unique. Server names are 1–60 characters.
  `transport` is `stdio` or `http`. `args` holds up to 20 items of 200
  characters. Adding, editing or enabling a server connects it and writes its
  state; removing it disconnects it, deletes its token and deletes the example
  script if it was the bundled example. Its data folder
  `<data dir>/mcp/<id>` is kept.
- Editing name, transport, command, args, URL, auth header or
  **Trust read-only tools** saves the new values, disconnects the server and
  reconnects with them. Saved tokens and disabled tool choices are kept.
- **Token status:** the card shows "Saved in Windows Credential Manager
  (••••abcd)" or "No token saved". Saving a token stores it under target
  `Sollstice:mcp_<id>`, then reconnects the server. The token input is
  cleared and never filled back. Removing a token deletes the credential and
  reconnects.

### 5.4 MCP approval policy

- **Every MCP tool asks for approval by default**, even tools the server calls
  read-only. The dialog title is `Run MCP server tool “<name>”` and shows the
  server's display name, description and exact arguments.
- When **Trust read-only tools** is on for that server, tools with
  `annotations.readOnlyHint == true` run without the dialog. All other tools —
  and any tool when the switch is off — ask every time. This switch is per
  server, defaults to off, is shown on the card and in the add/edit form, and
  changing it reconnects the server.
- Each discovered tool has its own on/off switch. Disabled tools are withheld
  from the model and cannot be called.

### 5.5 Adding your own server

1. Plugins → MCP servers → **Add server**.
2. Name it, choose **Local · stdio** (command + one argument per line) or
   **Remote · Streamable HTTP** (URL + auth header name).
3. Press **Add server**. Sollstice connects immediately. If the server cannot
   start or answer the handshake, the card shows the error (for example
   `` `node` was not found `` or "The MCP server rejected the request (HTTP
   401). Check the token saved for this server.").
4. For HTTP servers, paste the token into **Access token** and press **Save
   token**.
5. Review the discovered tools and turn off any you do not want the model to
   see.
6. Use the example (`examples/mcp-word-tools/server.mjs`) as a template for a
   stdio server: respond to `initialize` with `protocolVersion`,
   `capabilities` and `serverInfo`, accept `notifications/initialized` without
   replying, answer `tools/list` with `tools: [{ name, description, inputSchema,
   annotations? }]` and `tools/call` with `content: [{ type: "text", text }]`
   and optional `isError`. Send one JSON object per line, log only to stderr.
   For Streamable HTTP, answer `POST` with JSON or an SSE body containing the
   JSON-RPC response and optionally set `Mcp-Session-Id`.

---

## 6. Version compatibility and stability

- **Plugin protocol 1** is the only supported protocol in Sollstice 0.1.x. A
  manifest with another `protocol` number is refused with a clear message at
  install time, and a plugin that answers `initialize` with another protocol is
  refused at connect time. New optional methods or result fields may be added
  within protocol 1; hosts and plugins must ignore unknown fields.
- **`min_sollstice_version`** lets a plugin require a newer Sollstice. Sollstice compares
  major/minor/patch against its own version and refuses to install a plugin
  whose requirement is newer. Omit it or use `0.1.0` for plugins that work with
  the documented protocol 1 surface. Keep plugins tolerant of new Sollstice
  versions: validate the `initialize` params you need and ignore the rest.
- **Additive changes stay compatible:** new permission names cannot be used by
  older Sollstice versions (unknown permissions are rejected at install time), so a
  plugin that needs a new permission must state a matching `min_sollstice_version`
  in a future Sollstice release. Existing permissions keep their meaning.
- **MCP:** the client pins protocol version `2024-11-05` in `initialize` and
  accepts whatever `protocolVersion` the server answers. It uses only
  `tools/list` and `tools/call`; servers that require capabilities Sollstice does
  not declare (resources, prompts, sampling) are not supported. The example
  server answers `2024-11-05`.
- **Core stability guarantees:** extension code is never loaded into Sollstice's
  process; malformed protocol lines are skipped; every request has a timeout;
  discovery is capped; tool and command output are capped; one plugin's crash
  or error never affects another or the core; extension tools are snapshotted
  per run; a missing/invalid manifest is shown as an error, never loaded; tool
  names are namespaced and length-capped; all tool execution goes through the
  Rust approval gate and action log. When the Plugins page is not used, nothing
  runs except previously approved plugins and enabled MCP servers started at
  app start.

---

## 7. Developer checklist

1. Copy `examples/plugin-notes/` or `examples/mcp-word-tools/` as a starting
   point.
2. Choose an id (2–20 lowercase characters) and set `protocol: 1` and
   `min_sollstice_version`.
3. Request only the permissions you need; explain what each is for in the
   description of your tool/settings.
4. Declare `"approval": "always"` for any tool with a side effect. Remember
   that Sollstice also forces approval for sensitive verbs in tool names.
5. Keep stdout clean for JSON-RPC and log to stderr.
6. Never write secrets to settings; document where users should keep
   credentials.
7. Put data under `SOLLSTICE_PLUGIN_DATA` (plugins) or `SOLLSTICE_MCP_DATA` (local MCP
   servers), not in the plugin folder (which is replaced on update).
8. Test: install from a folder on the Plugins page, confirm the plugin starts
   disabled, approve permissions, toggle tools, change settings, run commands,
   revoke a permission (process must stop), disable/remove, and restart Sollstice
   to confirm persistence and startup sync.
9. Run `cargo test --manifest-path src-tauri/Cargo.toml --lib` (the suite
   spawns real Node processes for both bundled examples) and `npm run
   typecheck` / `npm run build` if you changed the interface.
10. Update `docs/PLUGINS.md` if you extend the protocol or add an example.
