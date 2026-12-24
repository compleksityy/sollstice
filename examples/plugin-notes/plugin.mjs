#!/usr/bin/env node
// Example Sollstice plugin (protocol 1).
//
// Sollstice starts this file as a separate process and talks to it with JSON-RPC
// messages: one JSON object per line on stdin and stdout. Logs go to stderr.
// The host never sends API keys, chat history or memories to a plugin.

import readline from "node:readline";
import fs from "node:fs";
import path from "node:path";

const PROTOCOL = 1;
const NAME = "Example Notes";
const VERSION = "1.0.0";
const dataDir = process.env.SOLLSTICE_PLUGIN_DATA || process.cwd();
const notesFile = path.join(dataDir, "notes.json");

const DEFAULTS = { default_tag: "general", max_list: 10, show_dates: true };
let settings = { ...DEFAULTS };

const SCHEMA = [
  {
    key: "default_tag",
    label: "Default tag",
    type: "string",
    description: "Tag added to new notes when no tag is given.",
    default: "general",
  },
  {
    key: "max_list",
    label: "Notes shown in a list",
    type: "number",
    description: "How many notes list_notes returns (1 to 50).",
    default: 10,
  },
  {
    key: "show_dates",
    label: "Show dates",
    type: "boolean",
    description: "Include the date each note was saved.",
    default: true,
  },
];

const APPLY_SETTINGS = () => {
  settings = {
    default_tag: String(settings.default_tag ?? DEFAULTS.default_tag).slice(0, 40) || "general",
    max_list: Math.max(1, Math.min(50, Number(settings.max_list) || DEFAULTS.max_list)),
    show_dates: settings.show_dates !== false,
  };
};
APPLY_SETTINGS();

function readNotes() {
  try {
    const parsed = JSON.parse(fs.readFileSync(notesFile, "utf8"));
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return [];
  }
}

function writeNotes(notes) {
  fs.mkdirSync(dataDir, { recursive: true });
  fs.writeFileSync(notesFile, JSON.stringify(notes.slice(-200), null, 2), "utf8");
}

function formatNote(note, index) {
  const date = settings.show_dates && note.created ? ` (${String(note.created).slice(0, 10)})` : "";
  return `${index + 1}. [${note.tag || "general"}] ${note.text}${date}`;
}

const TOOLS = [
  {
    name: "list_notes",
    description: "List the notes saved with the Example Notes plugin.",
    approval: "none",
    parameters: {
      type: "object",
      properties: {
        tag: { type: "string", description: "Only show notes with this tag. Leave empty to show all notes." },
      },
      required: [],
    },
  },
  {
    name: "add_note",
    description: "Save a short note in the Example Notes plugin.",
    approval: "always",
    parameters: {
      type: "object",
      properties: {
        text: { type: "string", description: "The note text to save (max 500 characters)." },
        tag: { type: "string", description: "Optional tag. Defaults to the plugin's default tag." },
      },
      required: ["text"],
    },
  },
  {
    name: "clear_notes",
    description: "Delete all notes saved in the Example Notes plugin. This cannot be undone.",
    approval: "always",
    parameters: { type: "object", properties: {}, required: [] },
  },
];

const COMMANDS = [
  {
    id: "notes-summary",
    title: "Count saved notes",
    description: "Counts the notes in the plugin's local notes file and shows the newest one.",
  },
  {
    id: "notes-by-tag",
    title: "List note tags",
    description: "Lists the tags used by saved notes with their counts.",
  },
];

const TOOL_HANDLERS = {
  list_notes(args) {
    const tag = String(args.tag ?? "").trim().toLowerCase();
    let notes = readNotes();
    if (tag) notes = notes.filter((n) => String(n.tag || "").toLowerCase() === tag);
    notes = notes.slice(-settings.max_list);
    if (notes.length === 0) return "No notes saved yet.";
    return `${notes.length} note(s):\n${notes.map(formatNote).join("\n")}`;
  },
  add_note(args) {
    const text = String(args.text ?? "").trim();
    if (!text) return { content: "add_note needs non-empty `text`.", isError: true };
    if (text.length > 500) return { content: "That note is too long (500 character limit).", isError: true };
    const tag = String(args.tag ?? settings.default_tag).trim().toLowerCase().slice(0, 40) || "general";
    const notes = readNotes();
    notes.push({ text, tag, created: new Date().toISOString() });
    writeNotes(notes);
    return `Saved note under tag “${tag}”. ${notes.length} note(s) stored.`;
  },
  clear_notes() {
    const count = readNotes().length;
    writeNotes([]);
    return `Cleared ${count} note(s).`;
  },
};

const COMMAND_HANDLERS = {
  "notes-summary"() {
    const notes = readNotes();
    if (notes.length === 0) return "No notes are saved.";
    const newest = notes[notes.length - 1];
    return `${notes.length} note(s) saved. Newest: [${newest.tag || "general"}] ${newest.text}`;
  },
  "notes-by-tag"() {
    const counts = new Map();
    for (const note of readNotes()) {
      const tag = note.tag || "general";
      counts.set(tag, (counts.get(tag) || 0) + 1);
    }
    if (counts.size === 0) return "No notes are saved.";
    return [...counts.entries()]
      .sort((a, b) => a[0].localeCompare(b[0]))
      .map(([tag, count]) => `${tag}: ${count}`)
      .join("\n");
  },
};

function send(message) {
  process.stdout.write(`${JSON.stringify(message)}\n`);
}

function handleRequest(msg) {
  const { id, method, params = {} } = msg;
  const isNotification = id === undefined || id === null;
  try {
    let result;
    switch (method) {
      case "initialize":
        if (params.settings && typeof params.settings === "object") {
          settings = { ...DEFAULTS, ...params.settings };
          APPLY_SETTINGS();
        }
        result = {
          protocol: PROTOCOL,
          host: "Sollstice",
          plugin: { name: NAME, version: VERSION },
        };
        break;
      case "ping":
        result = { ok: true };
        break;
      case "tools/list":
        result = { tools: TOOLS };
        break;
      case "commands/list":
        result = { commands: COMMANDS };
        break;
      case "settings/schema":
        result = { fields: SCHEMA };
        break;
      case "settings/update":
        if (params.settings && typeof params.settings === "object") {
          settings = { ...DEFAULTS, ...params.settings };
          APPLY_SETTINGS();
        }
        result = { ok: true };
        break;
      case "tools/call": {
        const name = String(params.name ?? "");
        const handler = TOOL_HANDLERS[name];
        if (!handler) {
          result = { content: `Unknown tool “${name}”.`, isError: true };
          break;
        }
        const value = handler(params.arguments && typeof params.arguments === "object" ? params.arguments : {});
        result = typeof value === "string" ? { content: value } : value;
        break;
      }
      case "commands/run": {
        const handler = COMMAND_HANDLERS[String(params.id ?? "")];
        if (!handler) {
          result = { ok: false, output: `Unknown command “${params.id}”.` };
          break;
        }
        result = { ok: true, output: String(handler()) };
        break;
      }
      default:
        if (!isNotification) {
          send({ jsonrpc: "2.0", id, error: { code: -32601, message: `Method not found: ${method}` } });
        }
        return;
    }
    if (!isNotification) send({ jsonrpc: "2.0", id, result });
  } catch (err) {
    if (!isNotification) {
      send({ jsonrpc: "2.0", id, error: { code: -32603, message: String(err && err.message ? err.message : err) } });
    }
  }
}

const rl = readline.createInterface({ input: process.stdin, crlfDelay: Infinity });
rl.on("line", (line) => {
  const text = line.trim();
  if (!text) return;
  let msg;
  try {
    msg = JSON.parse(text);
  } catch {
    process.stderr.write(`Example Notes: ignored a line that was not JSON\n`);
    return;
  }
  handleRequest(msg);
});
rl.on("close", () => process.exit(0));
process.stderr.write(`Example Notes plugin started (pid ${process.pid})\n`);
