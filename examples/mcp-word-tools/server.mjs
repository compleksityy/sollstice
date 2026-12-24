#!/usr/bin/env node
// Example MCP server (Model Context Protocol, stdio transport).
//
// Sollstice starts this file as a separate process and talks JSON-RPC 2.0 over
// stdin/stdout. It offers two read-only tools and one write tool:
//   word_count        (read-only)  count words, characters and lines
//   extract_keywords  (read-only)  find the most frequent words
//   write_report      (not read-only) write a Markdown report in the server's folder
// In Sollstice, read-only tools skip approval only when "Trust read-only tools" is
// switched on for this server. Everything else always asks.

import readline from "node:readline";
import fs from "node:fs";
import path from "node:path";

const PROTOCOL_VERSION = "2024-11-05";
const SERVER_NAME = "sollstice-example-words";
const SERVER_VERSION = "1.0.0";
const dataDir = process.env.SOLLSTICE_MCP_DATA || process.cwd();

const STOP_WORDS = new Set(
  "the a an and or but if then so to of in on at by for with from as is are was were be been being it its this that these those i you he she we they them my your our not no do does did have has had will would can could should about into over under again more most some such only own same than too very just".split(
    " ",
  ),
);

function wordStats(text) {
  const words = text.trim() ? text.trim().split(/\s+/) : [];
  const lines = text ? text.split(/\r?\n/).length : 0;
  return { words: words.length, characters: text.length, lines };
}

function keywords(text, limit) {
  const counts = new Map();
  for (const raw of text.toLowerCase().match(/[a-z0-9][a-z0-9'-]*/g) || []) {
    if (raw.length < 3 || STOP_WORDS.has(raw)) continue;
    counts.set(raw, (counts.get(raw) || 0) + 1);
  }
  return [...counts.entries()]
    .sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]))
    .slice(0, limit)
    .map(([word, count]) => `${word}: ${count}`);
}

const TOOLS = [
  {
    name: "word_count",
    description: "Count the words, characters and lines in a piece of text.",
    inputSchema: {
      type: "object",
      properties: { text: { type: "string", description: "The text to count." } },
      required: ["text"],
    },
    annotations: { readOnlyHint: true, openWorldHint: false },
  },
  {
    name: "extract_keywords",
    description: "Find the most frequent meaningful words in a piece of text.",
    inputSchema: {
      type: "object",
      properties: {
        text: { type: "string", description: "The text to analyse." },
        limit: { type: "number", description: "How many keywords to return (1 to 20, default 5)." },
      },
      required: ["text"],
    },
    annotations: { readOnlyHint: true, openWorldHint: false },
  },
  {
    name: "write_report",
    description: "Write a short Markdown report inside the server's data folder.",
    inputSchema: {
      type: "object",
      properties: {
        title: { type: "string", description: "Report title (also used for the file name)." },
        text: { type: "string", description: "Report body in plain text." },
      },
      required: ["title", "text"],
    },
    annotations: { readOnlyHint: false, destructiveHint: false, openWorldHint: false },
  },
];

function callTool(name, args) {
  const input = args && typeof args === "object" ? args : {};
  const text = typeof input.text === "string" ? input.text : "";
  switch (name) {
    case "word_count": {
      if (!text.trim()) return { content: [{ type: "text", text: "word_count needs non-empty `text`." }], isError: true };
      const s = wordStats(text);
      return {
        content: [{ type: "text", text: `${s.words} words, ${s.characters} characters, ${s.lines} lines.` }],
        isError: false,
      };
    }
    case "extract_keywords": {
      if (!text.trim()) return { content: [{ type: "text", text: "extract_keywords needs non-empty `text`." }], isError: true };
      const limit = Math.max(1, Math.min(20, Number(input.limit) || 5));
      const rows = keywords(text, limit);
      return {
        content: [{ type: "text", text: rows.length ? rows.join("\n") : "No keywords found." }],
        isError: false,
      };
    }
    case "write_report": {
      const title = typeof input.title === "string" ? input.title.trim() : "";
      const body = typeof input.text === "string" ? input.text.trim() : "";
      if (!title || !body) {
        return { content: [{ type: "text", text: "write_report needs `title` and `text`." }], isError: true };
      }
      const slug = title.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 50) || "report";
      const file = path.join(dataDir, `${slug}.md`);
      fs.mkdirSync(dataDir, { recursive: true });
      fs.writeFileSync(file, `# ${title}\n\n${body}\n`, "utf8");
      return { content: [{ type: "text", text: `Saved report to ${file}` }], isError: false };
    }
    default:
      return { content: [{ type: "text", text: `Unknown tool “${name}”.` }], isError: true };
  }
}

function send(message) {
  process.stdout.write(`${JSON.stringify(message)}\n`);
}

function handle(msg) {
  const { id, method, params = {} } = msg || {};
  const isNotification = id === undefined || id === null;
  try {
    if (typeof method !== "string") {
      if (!isNotification) send({ jsonrpc: "2.0", id, error: { code: -32600, message: "Invalid request" } });
      return;
    }
    // Notifications (for example notifications/initialized) expect no answer.
    if (isNotification || method.startsWith("notifications/")) return;
    let result;
    switch (method) {
      case "initialize":
        result = {
          protocolVersion: PROTOCOL_VERSION,
          capabilities: { tools: { listChanged: false } },
          serverInfo: { name: SERVER_NAME, version: SERVER_VERSION },
        };
        break;
      case "ping":
        result = {};
        break;
      case "tools/list":
        result = { tools: TOOLS };
        break;
      case "tools/call": {
        const name = String(params.name ?? "");
        if (!TOOLS.some((t) => t.name === name)) {
          result = { content: [{ type: "text", text: `Unknown tool “${name}”.` }], isError: true };
        } else {
          result = callTool(name, params.arguments);
        }
        break;
      }
      default:
        send({ jsonrpc: "2.0", id, error: { code: -32601, message: `Method not found: ${method}` } });
        return;
    }
    send({ jsonrpc: "2.0", id, result });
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
  try {
    handle(JSON.parse(text));
  } catch {
    process.stderr.write("sollstice-example-words: ignored a line that was not JSON\n");
  }
});
rl.on("close", () => process.exit(0));
process.stderr.write(`sollstice-example-words MCP server started (pid ${process.pid})\n`);
