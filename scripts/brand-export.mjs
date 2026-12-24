#!/usr/bin/env node
/**
 * Sollstice brand exporter.
 *
 * Single source of truth for the Sollstice symbol, wordmark, lockups and icon set.
 * It writes the SVG masters, PNG exports, Tauri icons, and public brand copies.
 *
 * Usage:
 *   npm install --no-save @resvg/resvg-js
 *   node scripts/brand-export.mjs
 *
 * If the dependency lives in another folder, set BRAND_TOOLS_DIR to that folder.
 */
import { createRequire } from "node:module";
import { mkdirSync, writeFileSync, copyFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const toolsDir = process.env.BRAND_TOOLS_DIR
  ? resolve(process.env.BRAND_TOOLS_DIR)
  : root;
const require = createRequire(join(toolsDir, "package.json"));

let Resvg;
try {
  ({ Resvg } = require("@resvg/resvg-js"));
} catch {
  // Also accept a unix temp install used during branding work.
  ({ Resvg } = require("/tmp/brand-tools/node_modules/@resvg/resvg-js"));
}

// ---------------------------------------------------------------------------
// Brand constants
// ---------------------------------------------------------------------------
const C = {
  obsidian: "#0B0C0E",
  surface: "#131519",
  ink: "#121417",
  paper: "#F2EFE9",
  ember: "#E8925A",
  emberOnLight: "#CF6B33",
  monoLight: "#F2EFE9",
  monoDark: "#121417",
};

// ---------------------------------------------------------------------------
// Artwork
// ---------------------------------------------------------------------------
// The symbol: an angular S that is also a switchback trail. Three traverses
// joined by two turns. A detached ember dot marks the waypoint.
const MARK_PATH = "M84 30H28V64H80V98H16";
const MARK_DOT = { cx: 101, cy: 30, r: 11.5 };
const MARK_STROKE = 20;

function mark({ stroke = C.paper, dot = C.ember, title = "Sollstice symbol" } = {}) {
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128" width="128" height="128" fill="none" role="img" aria-label="${title}">
  <title>${title}</title>
  <path d="${MARK_PATH}" stroke="${stroke}" stroke-width="${MARK_STROKE}" stroke-linecap="butt" stroke-linejoin="round"/>
  <circle cx="${MARK_DOT.cx}" cy="${MARK_DOT.cy}" r="${MARK_DOT.r}" fill="${dot}"/>
</svg>
`;
}

// Custom geometric wordmark spelling SOLLSTICE. Each letter is drawn on the
// same 16-unit stroke system: cap-height 60 units, baseline y=76. No font is
// used. The angular S is echoed from the symbol; O, L, C and E are rectangular
// switchback shapes and I and T are single strokes.
const WORDMARK_PARTS = [
  "M48 16H16V41H48V76H16", // S: the switchback, echoed from the symbol
  "M76 16H108V76H76Z", // O: closed switchback loop
  "M136 16V76H168", // L
  "M196 16V76H228", // L
  "M288 16H256V41H288V76H256", // S
  "M316 16H350M333 16V76", // T
  "M378 16V76", // I
  "M438 16H406V76H438", // C
  "M482 16H466V76H482M466 46H478", // E
];
const WORDMARK_STROKE = 16;
const WORDMARK_BOX = { w: 500, h: 100 };

function wordmark({ color = C.paper, title = "Sollstice" } = {}) {
  const paths = WORDMARK_PARTS.map((d) => `  <path d="${d}"/>`).join("\n");
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${WORDMARK_BOX.w} ${WORDMARK_BOX.h}" width="${WORDMARK_BOX.w}" height="${WORDMARK_BOX.h}" fill="none" role="img" aria-label="${title}">
  <title>${title}</title>
  <g stroke="${color}" stroke-width="${WORDMARK_STROKE}" stroke-linecap="butt" stroke-linejoin="round">
${paths}
  </g>
</svg>
`;
}

// Lockup geometry on a 1200 x 320 canvas. The mark is inset 146 px from the
// left edge and the wordmark is scaled uniformly, so its proportions stay
// exact for every colour variant. The whole group is centred on the canvas.
const LOCKUP = {
  w: 1200,
  h: 320,
  mark: { x: 146, y: 56, size: 208 },
  word: { x: 394, y: 94, scale: 1.32 },
};

function lockup({
  markStroke = C.paper,
  markDot = C.ember,
  wordColor = C.paper,
  title = "Sollstice",
} = {}) {
  const m = LOCKUP.mark;
  const w = LOCKUP.word;
  const paths = WORDMARK_PARTS.map((d) => `    <path d="${d}"/>`).join("\n");
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${LOCKUP.w} ${LOCKUP.h}" width="${LOCKUP.w}" height="${LOCKUP.h}" fill="none" role="img" aria-label="${title}">
  <title>${title}</title>
  <g transform="translate(${m.x} ${m.y}) scale(${m.size / 128})">
    <path d="${MARK_PATH}" stroke="${markStroke}" stroke-width="${MARK_STROKE}" stroke-linecap="butt" stroke-linejoin="round"/>
    <circle cx="${MARK_DOT.cx}" cy="${MARK_DOT.cy}" r="${MARK_DOT.r}" fill="${markDot}"/>
  </g>
  <g transform="translate(${w.x} ${w.y}) scale(${w.scale})" stroke="${wordColor}" stroke-width="${WORDMARK_STROKE}" stroke-linecap="butt" stroke-linejoin="round">
${paths}
  </g>
</svg>
`;
}

function markTile({ size = 128, title = "Sollstice" } = {}) {
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128" width="${size}" height="${size}" fill="none" role="img" aria-label="${title}">
  <title>${title}</title>
  <defs>
    <linearGradient id="tile-bg" x1="0" y1="0" x2="0" y2="128" gradientUnits="userSpaceOnUse">
      <stop offset="0" stop-color="#171A20"/>
      <stop offset="0.55" stop-color="#0E1013"/>
      <stop offset="1" stop-color="#08090B"/>
    </linearGradient>
  </defs>
  <rect width="128" height="128" rx="29" fill="url(#tile-bg)"/>
  <rect x="0.75" y="0.75" width="126.5" height="126.5" rx="28.25" stroke="#FFFFFF" stroke-opacity="0.08" stroke-width="1.5"/>
  <g transform="translate(23.844 24.625) scale(0.625)">
    <path d="${MARK_PATH}" stroke="${C.paper}" stroke-width="${MARK_STROKE}" stroke-linecap="butt" stroke-linejoin="round"/>
    <circle cx="${MARK_DOT.cx}" cy="${MARK_DOT.cy}" r="${MARK_DOT.r}" fill="${C.ember}"/>
  </g>
</svg>
`;
}

// ---------------------------------------------------------------------------
// Writers
// ---------------------------------------------------------------------------
function write(rel, data) {
  const target = join(root, rel);
  mkdirSync(dirname(target), { recursive: true });
  writeFileSync(target, data);
  return target;
}

function writeSvg(rel, svg) {
  write(rel, svg);
  console.log("svg  ", rel);
}

function png(svg, width) {
  const resvg = new Resvg(svg, {
    fitTo: { mode: "width", value: width },
    font: { loadSystemFonts: false },
  });
  return Buffer.from(resvg.render().asPng());
}

function writePng(rel, svg, width) {
  const buf = png(svg, width);
  write(rel, buf);
  console.log("png  ", rel, `${width}px`, `${(buf.length / 1024).toFixed(1)} KB`);
  return buf;
}

// Minimal ICO writer with PNG-compressed frames (supported since Windows Vista).
function buildIco(frames) {
  const header = Buffer.alloc(6);
  header.writeUInt16LE(0, 0);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(frames.length, 4);
  const entries = Buffer.alloc(16 * frames.length);
  let offset = 6 + entries.length;
  frames.forEach(({ size, data }, i) => {
    const e = i * 16;
    entries.writeUInt8(size >= 256 ? 0 : size, e);
    entries.writeUInt8(size >= 256 ? 0 : size, e + 1);
    entries.writeUInt8(0, e + 2);
    entries.writeUInt8(0, e + 3);
    entries.writeUInt16LE(1, e + 4);
    entries.writeUInt16LE(32, e + 6);
    entries.writeUInt32LE(data.length, e + 8);
    entries.writeUInt32LE(offset, e + 12);
    offset += data.length;
  });
  return Buffer.concat([header, entries, ...frames.map((f) => f.data)]);
}

// Minimal Apple ICNS writer using PNG payloads for the modern icon types.
function buildIcns(pngs) {
  const types = [
    ["icp4", 16],
    ["icp5", 32],
    ["icp6", 64],
    ["ic07", 128],
    ["ic08", 256],
    ["ic09", 512],
    ["ic10", 1024],
    ["ic11", 32],
    ["ic12", 64],
    ["ic13", 256],
    ["ic14", 512],
  ];
  const chunks = types.map(([type, size]) => {
    const data = pngs.get(size);
    const chunk = Buffer.alloc(8 + data.length);
    chunk.write(type, 0, 4, "ascii");
    chunk.writeUInt32BE(8 + data.length, 4);
    data.copy(chunk, 8);
    return chunk;
  });
  const body = Buffer.concat(chunks);
  const head = Buffer.alloc(8);
  head.write("icns", 0, 4, "ascii");
  head.writeUInt32BE(8 + body.length, 4);
  return Buffer.concat([head, body]);
}

// ---------------------------------------------------------------------------
// Build
// ---------------------------------------------------------------------------
mkdirSync(join(root, "brand/exports"), { recursive: true });
mkdirSync(join(root, "public/brand"), { recursive: true });
mkdirSync(join(root, "src-tauri/icons"), { recursive: true });

const svgs = {
  primary: lockup({ title: "Sollstice" }),
  onLight: lockup({
    markStroke: C.ink,
    markDot: C.emberOnLight,
    wordColor: C.ink,
    title: "Sollstice",
  }),
  monoLight: lockup({
    markStroke: C.monoLight,
    markDot: C.monoLight,
    wordColor: C.monoLight,
    title: "Sollstice",
  }),
  monoDark: lockup({
    markStroke: C.monoDark,
    markDot: C.monoDark,
    wordColor: C.monoDark,
    title: "Sollstice",
  }),
  mark: mark(),
  markOnLight: mark({ stroke: C.ink, dot: C.ember }),
  markMono: mark({ stroke: C.monoLight, dot: C.monoLight }),
  tile: markTile(),
  word: wordmark(),
  wordOnLight: wordmark({ color: C.ink }),
};

writeSvg("brand/sollstice-logo-primary.svg", svgs.primary);
writeSvg("brand/sollstice-logo-on-light.svg", svgs.onLight);
writeSvg("brand/sollstice-logo-mono-light.svg", svgs.monoLight);
writeSvg("brand/sollstice-logo-mono-dark.svg", svgs.monoDark);
writeSvg("brand/sollstice-mark.svg", svgs.mark);
writeSvg("brand/sollstice-mark-on-light.svg", svgs.markOnLight);
writeSvg("brand/sollstice-mark-mono.svg", svgs.markMono);
writeSvg("brand/sollstice-mark-tile.svg", svgs.tile);
writeSvg("brand/sollstice-wordmark.svg", svgs.word);
writeSvg("brand/sollstice-wordmark-on-light.svg", svgs.wordOnLight);

// Public copies used by the desktop interface.
for (const [from, to] of [
  ["brand/sollstice-logo-primary.svg", "public/brand/sollstice-logo-primary.svg"],
  ["brand/sollstice-logo-on-light.svg", "public/brand/sollstice-logo-on-light.svg"],
  ["brand/sollstice-mark.svg", "public/brand/sollstice-mark.svg"],
  ["brand/sollstice-mark-tile.svg", "public/brand/sollstice-mark-tile.svg"],
]) {
  copyFileSync(join(root, from), join(root, to));
  console.log("copy ", to);
}

// PNG exports.
writePng("brand/exports/sollstice-logo-primary-2400.png", svgs.primary, 2400);
writePng("brand/exports/sollstice-logo-primary-1200.png", svgs.primary, 1200);
writePng("brand/exports/sollstice-logo-on-light-2400.png", svgs.onLight, 2400);
writePng("brand/exports/sollstice-logo-mono-light-2400.png", svgs.monoLight, 2400);
writePng("brand/exports/sollstice-logo-mono-dark-2400.png", svgs.monoDark, 2400);
for (const size of [1024, 512, 256, 64, 32]) {
  writePng(`brand/exports/sollstice-mark-${size}.png`, svgs.mark, size);
}
for (const size of [1024, 512, 256, 180, 64, 32]) {
  writePng(`brand/exports/sollstice-mark-tile-${size}.png`, svgs.tile, size);
}

// Tauri icon set.
const tilePngs = new Map();
for (const size of [16, 24, 32, 48, 64, 128, 256, 512, 1024]) {
  tilePngs.set(size, png(svgs.tile, size));
}
write("src-tauri/icons/icon.png", tilePngs.get(1024));
write("src-tauri/icons/32x32.png", tilePngs.get(32));
write("src-tauri/icons/128x128.png", tilePngs.get(128));
write("src-tauri/icons/128x128@2x.png", tilePngs.get(256));
write("src-tauri/icons/icon.ico", buildIco([16, 24, 32, 48, 64, 128, 256].map((size) => ({ size, data: tilePngs.get(size) }))));
write("src-tauri/icons/icon.icns", buildIcns(tilePngs));
console.log("icon ", "icon.png, 32x32.png, 128x128.png, 128x128@2x.png, icon.ico, icon.icns");
console.log("done.");
