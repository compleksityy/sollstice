# Sollstice brand guide

Sollstice is a local AI desktop assistant. Its identity should feel like a precise
instrument on a desk: quiet, warm, deliberate, and easy to read at a glance.

## 1. The idea: the waypoint switchback

The Sollstice symbol is an **S built from a switchback trail**.

- Three traverses (top, middle, bottom) and two turns draw the letter **S**.
- Read another way, the same strokes are a trail climbing a slope in
  switchbacks.
- The detached **ember dot** is the waypoint at the end of the trail: the place
  you are going, or the answer you are looking for.
- The dot is deliberately separated from the top bar. It is the only colour in
  the mark, so it stays legible at small sizes and gives the symbol its own
  silhouette.

The geometry is intentionally reduced. There are no gradients, brains, robots,
circuits, or orbiting particles in the symbol. The silhouette should be
recognisable when it is only 16 pixels wide.

The wordmark uses the same construction language: a 16-unit stroke, square
terminals, round turns, and a wide geometric rhythm, and it spells
**SOLLSTICE** (500 × 100 units). The two **S** letters repeat the switchback
from the symbol. **O**, **C** and **E** are angular loops and brackets, **L**
is an upright with a foot, **T** and **I** are single and paired strokes, and the
double **L** gives the name its own rhythm. The horizontal lockup places the
symbol at the left (inset 146 px) and scales the wordmark uniformly to 1.32× so
the group is centred on the 1200 × 320 canvas. Every letter is drawn as vector
paths; no font file is used or required.

## 2. Colour

| Token | Hex | Use |
| --- | --- | --- |
| Obsidian | `#0B0C0E` | Primary dark background, application chrome |
| Surface | `#131519` | Raised panels and grouped content |
| Ink | `#121417` | Wordmark and symbol on light backgrounds |
| Paper | `#F2EFE9` | Warm off-white artwork on dark backgrounds |
| Ember | `#E8925A` | Waypoint dot on dark backgrounds; primary accent |
| Ember (on light) | `#CF6B33` | Darker ember for light backgrounds and small text |
| Muted | `#8D929C` | Secondary labels and metadata |

Rules:

- Ember is an **accent**, not a fill colour. Use it for the waypoint dot,
  active states, focus rings, and primary actions.
- Do not put the ember dot directly on a saturated colour. It needs contrast.
- The mono light lockup uses `#F2EFE9` for both mark and dot. The mono dark
  lockup uses `#121417` for both.
- The tile background is a restrained vertical gradient from `#171A20` to
  `#08090B`, with a 1.5-unit inner keyline at 8% white.

## 3. Typography

The wordmark is custom artwork and is never retyped in a font. For interface
copy and documents, use:

- **Display / headings:** Space Grotesk (geometric, technical, slightly warm).
- **Interface and body:** Inter.
- **Code, labels, status metadata:** JetBrains Mono.

The interface bundles these through `@fontsource-variable/*` packages. They
are not loaded from a remote service, so the app works offline.

## 4. Asset list

### Vector masters (`brand/`)

| File | Description |
| --- | --- |
| `sollstice-logo-primary.svg` | Horizontal lockup for dark backgrounds, 1200 × 320, transparent, off-white artwork with ember dot |
| `sollstice-logo-on-light.svg` | Horizontal lockup for light backgrounds, ink artwork with darker ember dot |
| `sollstice-logo-mono-light.svg` | One-colour off-white lockup for dark backgrounds |
| `sollstice-logo-mono-dark.svg` | One-colour ink lockup for light backgrounds |
| `sollstice-mark.svg` | Standalone symbol, off-white + ember, transparent |
| `sollstice-mark-on-light.svg` | Standalone symbol, ink + darker ember, transparent |
| `sollstice-mark-mono.svg` | Standalone one-colour off-white symbol |
| `sollstice-mark-tile.svg` | App icon: rounded obsidian tile with symbol |
| `sollstice-wordmark.svg` | Wordmark only, off-white |
| `sollstice-wordmark-on-light.svg` | Wordmark only, ink |

### Raster exports (`brand/exports/`)

- `sollstice-logo-primary-2400.png` (2400 × 640), `sollstice-logo-primary-1200.png`
- `sollstice-logo-on-light-2400.png`, `sollstice-logo-mono-light-2400.png`,
  `sollstice-logo-mono-dark-2400.png` (all 2400 × 640, transparent)
- `sollstice-mark-1024.png`, `-512`, `-256`, `-64`, `-32` (square, transparent)
- `sollstice-mark-tile-1024.png`, `-512`, `-256`, `-180`, `-64`, `-32` (rounded)

### Application icons

- `src-tauri/icons/icon.png` — 1024 × 1024 tile
- `src-tauri/icons/32x32.png` — 32 × 32 tile
- `src-tauri/icons/128x128.png` — 128 × 128 tile
- `src-tauri/icons/128x128@2x.png` — 256 × 256 tile
- `src-tauri/icons/icon.ico` — multi-size Windows icon (16, 24, 32, 48, 64,
  128, 256)
- `src-tauri/icons/icon.icns` — Apple icon bundle with PNG payloads for
  `icp4`–`icp6` and `ic07`–`ic14`

### Interface copies (`public/brand/`)

`public/brand/` contains copies of the primary lockup, on-light lockup,
standalone mark, and tile so the frontend can reference them by URL without a
build step.

## 5. Usage rules

**Clear space.** Keep at least the height of the ember dot (11.5 units in the
128-unit symbol, about 0.18× the symbol width) clear on every side. For the
lockup, use at least the cap height of the wordmark on all sides. The master
files already include generous margins.

**Minimum sizes.**

- Symbol alone: 16 px wide. At 16 px, use the tile version.
- Horizontal lockup: 160 px wide for digital use; below that, use the symbol.
- The wordmark is never used below 80 px wide.

**Backgrounds.**

- Use `primary` on obsidian and other dark neutrals.
- Use `on-light` on paper, warm white, or light grey. Do not place the primary
  off-white lockup on white.
- Use mono versions on photography or busy surfaces only when the background
  is flat enough to keep contrast above 4.5:1.

**Do not.**

- Rotate, skew, outline, add drop shadows to, or re-colour the symbol.
- Move the ember dot, resize it independently, or attach it to the top bar.
- Put the mark in a circle, add a glow, or place it over a gradient mesh.
- Retype "SOLLSTICE" in a system font as a substitute for the wordmark.
- Use the ember accent as a text colour on white without checking contrast.

## 6. Reproducing the exports

All assets are generated from the constants and paths at the top of
`scripts/brand-export.mjs`. The generated SVG files are the editable masters.

```bash
# From the repository root. The exporter has one build-time dependency.
npm install --no-save @resvg/resvg-js
node scripts/brand-export.mjs

# If the dependency is installed elsewhere:
BRAND_TOOLS_DIR=/path/to/tools node scripts/brand-export.mjs
```

On Windows Git Bash, `BRAND_TOOLS_DIR=C:/path/to/tools` also works. The script
writes SVG masters, PNG exports, the Tauri icon set, and the interface copies
in one run. It does not modify `package.json`.

The ICO and ICNS files are written directly by the script, so no platform icon
tool is required. The PNG frames are embedded in the ICO (valid on Windows
Vista and later).
