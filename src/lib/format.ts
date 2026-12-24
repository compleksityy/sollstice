import type { Conversation } from "./types";

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  const i = Math.min(units.length - 1, Math.floor(Math.log(bytes) / Math.log(1024)));
  const value = bytes / Math.pow(1024, i);
  return `${value >= 10 || i === 0 ? value.toFixed(0) : value.toFixed(1)} ${units[i]}`;
}

export function formatModelSize(bytes: number): string {
  if (!bytes) return "size unknown";
  const gb = bytes / (1024 * 1024 * 1024);
  if (gb >= 1) return `${gb.toFixed(1)} GB`;
  return `${(bytes / (1024 * 1024)).toFixed(0)} MB`;
}

export function relativeTime(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "";
  const diff = Date.now() - date.getTime();
  const sec = Math.round(diff / 1000);
  if (sec < 45) return "just now";
  const min = Math.round(sec / 60);
  if (min < 60) return `${min} min ago`;
  const hr = Math.round(min / 60);
  if (hr < 24) return `${hr} hr ago`;
  const days = Math.round(hr / 24);
  if (days < 7) return `${days} ${days === 1 ? "day" : "days"} ago`;
  return date.toLocaleDateString(undefined, { month: "short", day: "numeric" });
}

export function formatClock(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "";
  return date.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
}

export function formatDuration(ms: number): string {
  if (ms < 1000) return `${Math.round(ms)} ms`;
  return `${(ms / 1000).toFixed(1)} s`;
}

export function dayGroup(iso: string): "Today" | "Yesterday" | "Previous 7 days" | "Older" {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "Older";
  const now = new Date();
  const startOfToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const t = date.getTime();
  if (t >= startOfToday) return "Today";
  if (t >= startOfToday - 86_400_000) return "Yesterday";
  if (t >= startOfToday - 7 * 86_400_000) return "Previous 7 days";
  return "Older";
}

export function groupConversations(conversations: Conversation[]): { label: string; items: Conversation[] }[] {
  const order: Array<"Today" | "Yesterday" | "Previous 7 days" | "Older"> = [
    "Today",
    "Yesterday",
    "Previous 7 days",
    "Older",
  ];
  const groups = new Map<string, Conversation[]>();
  for (const c of conversations) {
    const g = dayGroup(c.updated_at);
    if (!groups.has(g)) groups.set(g, []);
    groups.get(g)!.push(c);
  }
  return order
    .filter((label) => groups.has(label) && groups.get(label)!.length > 0)
    .map((label) => ({ label, items: groups.get(label)! }));
}

/** Convert a Tauri accelerator such as "Control+Alt+Space" to a label like "Ctrl + Alt + Space". */
export function prettyShortcut(accelerator: string): string {
  return accelerator
    .split("+")
    .map((part) => {
      const p = part.trim();
      if (/^control$/i.test(p)) return "Ctrl";
      if (/^commandorcontrol$/i.test(p)) return "Ctrl";
      if (p.length === 1) return p.toUpperCase();
      return p;
    })
    .join(" + ");
}

/** Strip Markdown syntax so a reply can be read aloud cleanly. */
/** Emoji, dingbats, variation selectors and private-use glyphs: speech
 *  engines either skip them or read their code points aloud. */
const UNSPEAKABLE = /[\u{1F000}-\u{1FAFF}\u{2600}-\u{27BF}\u{FE00}-\u{FE0F}\u{200D}\u{E000}-\u{F8FF}]/gu;

/** Turn a URL into words a voice can say: "example dot com slash docs". */
function speakableUrl(raw: string): string {
  const url = raw
    .replace(/^[a-z][a-z0-9+.-]*:\/\//i, "")
    .replace(/^www\./i, "")
    .split(/[?#]/)[0];
  return url
    .replace(/[/\\]/g, " slash ")
    .replace(/[._-]/g, " ")
    .replace(/\s+/g, " ")
    .trim();
}

/**
 * Turn reply markdown into text that a speech engine pronounces well: no
 * markup, no raw URLs, symbols written as words, abbreviations expanded.
 */
export function plainTextForSpeech(markdown: string): string {
  return markdown
    .replace(/```[\s\S]*?```/g, " Code block omitted. ")
    .replace(/`([^`]+)`/g, "$1")
    .replace(/!\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1")
    .replace(/https?:\/\/[^\s<>()]+/gi, (m) => ` ${speakableUrl(m)} `)
    .replace(/^#{1,6}\s+/gm, "")
    .replace(/^\s*[-*+]\s+/gm, "")
    .replace(/^\s*\d+\.\s+/gm, "")
    .replace(/^\s*>\s?/gm, "")
    .replace(/^\s*([-*_]\s*){3,}$/gm, " ")
    .replace(/[*_~|]/g, "")
    .replace(/(^|\s)e\.g\./gi, "$1for example")
    .replace(/(^|\s)i\.e\./gi, "$1that is")
    .replace(/(^|\s)etc\.(?=$|\s|,)/gi, "$1et cetera")
    .replace(/(^|\s)vs\.?(?=\s)/gi, "$1versus")
    .replace(UNSPEAKABLE, " ")
    .replace(/[→⇒➜➔]/g, " to ")
    .replace(/[•·●▪]/g, ", ")
    .replace(/[\u2018\u2019]/g, "'")
    .replace(/[\u201C\u201D]/g, '"')
    .replace(/[\u2013\u2014]/g, ", ")
    .replace(/\u2026/g, "...")
    .replace(/°C\b/g, " degrees Celsius")
    .replace(/°F\b/g, " degrees Fahrenheit")
    .replace(/°/g, " degrees ")
    .replace(/£\s?(\d[\d,.]*)/g, "$1 pounds")
    .replace(/€\s?(\d[\d,.]*)/g, "$1 euros")
    .replace(/£/g, " pounds ")
    .replace(/€/g, " euros ")
    .replace(/≈/g, " about ")
    .replace(/≥/g, " at least ")
    .replace(/≤/g, " at most ")
    .replace(/×/g, " times ")
    .replace(/÷/g, " divided by ")
    .replace(/&/g, " and ")
    .replace(/%/g, " percent")
    .replace(/\n+/g, ". ")
    .replace(/\s+([,.;:!?])/g, "$1")
    .replace(/\.(\s*\.)+/g, ".")
    .replace(/\s+/g, " ")
    .replace(/^[.,;: ]+/, "")
    .trim();
}

export function truncate(text: string, max: number): string {
  const cleaned = text.replace(/\s+/g, " ").trim();
  if (cleaned.length <= max) return cleaned;
  return cleaned.slice(0, Math.max(0, max - 1)).trimEnd() + "…";
}

export function greeting(date = new Date()): string {
  const h = date.getHours();
  if (h < 5) return "Still up";
  if (h < 12) return "Good morning";
  if (h < 18) return "Good afternoon";
  return "Good evening";
}
