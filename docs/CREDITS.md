# Credits and third-party notices

Sollstice's own code, logo, wordmark, icons and documentation are original work released under Apache-2.0. The project builds on open-source software and UI resources. This page records what is used, where, and under which terms. It is not a substitute for the full licence texts shipped with each package.

## Interface libraries

| Resource | Licence | What Sollstice uses | Notes |
| --- | --- | --- | --- |
| [shadcn/ui](https://ui.shadcn.com/) | MIT | Base primitives in `src/components/ui`: button, input, textarea, dialog, alert-dialog, switch, select, slider, tabs, tooltip, scroll-area, separator, badge, dropdown-menu, plus the `cn` helper pattern. Restyled with Sollstice tokens. | Generated with the shadcn CLI and owned in this repository as copy-in source. |
| [Magic UI](https://magicui.design/) | MIT | `BlurFade` (welcome and hero transitions) and `ShimmerButton` (send button while busy). | Restrained motion; CSS respects reduced-motion preferences. |
| [Aceternity UI](https://ui.aceternity.com/) | Free component licence (not OSI-approved) | `Spotlight` background on the onboarding welcome step only (`src/components/ui/spotlight.tsx`). | Free components may be used in end products but not redistributed as a component library. Keep the attribution comment in the file. |
| [React Bits](https://reactbits.dev/) | MIT + Commons Clause | `SpotlightCard` wrapper used for Home suggestion cards (`src/components/SpotlightCard.tsx`). | The Commons Clause forbids selling the component itself. Do not extract it into a paid component pack. |
| [Lucide](https://lucide.dev/) | ISC | All interface icons through `lucide-react`. | Consistent 1.75–2 px strokes. |
| [Radix UI](https://www.radix-ui.com/) | MIT | Accessibility primitives used by the shadcn/ui components and by the `radix-ui` package. | Same handlers as upstream shadcn. |
| [Three.js](https://threejs.org/) | MIT | **Not used.** | No v0.1 screen benefits from a real 3D interaction; adding it would be decoration. |

### 21st.dev

Sollstice's brief asked us to research and use five registries, including [21st.dev](https://21st.dev/). During development the 21st.dev registry returned `403 Authentication required` for public component requests (`ibelick/prompt-input`, `aadixc0de/prompt-input`, `hirael/prompt-input`), and `@21st-dev/cli search` reported "Not signed in. Run `21st login` or set TWENTYFIRST_TOKEN." No 21st.dev token was available, and the registry requires an authenticated account.

**Outcome:** no 21st.dev component or source is included. The Home and Voice chat composers are original Sollstice code built on shadcn/ui primitives. If you contribute a 21st.dev component later, confirm its individual licence, keep its attribution, and record it here. See `docs/RESEARCH.md` for the investigation.

## Fonts

Bundled locally with `@fontsource-variable` packages (no Google Fonts requests at runtime), SIL Open Font License 1.1:

- **Inter** — Rasmus Andersson
- **Space Grotesk** — Florian Karsten
- **JetBrains Mono** — JetBrains

## Brand

All logo files in `brand/`, `public/brand/`, `brand/exports/` and `src-tauri/icons/` are original Sollstice artwork. The symbol (switchback "S" with an ember waypoint dot), wordmark, tile and icon set were created for this project and are documented in `docs/BRAND.md`. No Metis logo, screenshot or proprietary asset is included. "Metis" is a separate product; Sollstice is not affiliated with it.

## Research references

Product research informed functionality and layout, not copied code or visual identity:

- Metis official site: <https://heymetis.org/> and linked feature/pricing/terms pages.
- Ollama API documentation: <https://github.com/ollama/ollama/blob/main/docs/api.md>
- Gemini API speech-generation and text-to-speech documentation: <https://ai.google.dev/gemini-api/docs/speech-generation>
- Tauri 2 documentation: <https://v2.tauri.app/> (including the tray-icon feature and `tauri-plugin-autostart`)
- Microsoft documentation for `System.Speech` streaming recognition, Windows Credential Manager (`CredWriteW`/`CredReadW`) and low-level keyboard hooks (`WH_KEYBOARD_LL`)
- xcap, rusqlite, reqwest and Windows API documentation.
- UI library pages and licence links: see `docs/RESEARCH.md` §Sources.

## Rust and npm dependencies

See [DEPENDENCIES.md](DEPENDENCIES.md) for the direct dependency list with licences and the full lock files in `src-tauri/Cargo.lock` and `package-lock.json`. Dependencies are used under their respective licences; nothing in those licences changes the Apache-2.0 licence of Sollstice's original code, and nothing in Sollstice's licence overrides theirs.
