---
name: hydro-design
description: "Trigger: UI design, styling, CSS, tokens, colors, icons, components, layout, breakpoints, brand, logo, Markdown preview, sheets/dialogs, agent state chips, bundle size — Hydro's \"Material ligero\" dark design standard for ui/ and the app icons."
---

# Hydro design standard ("Material ligero")

## Activation

Load before you touch `ui/src/**` styles or markup, icons, `apps/desktop/icons-src/**`, or `design/**`. Full token table,
props and symbols: `references/tokens-and-components.md`; incidents: `references/pitfalls.md`.
New screens start as a gentle-design canvas in `design/<slug>/` (workflow: reference §10).
Svelte 5 runes and UI test rules: `../hydro-architecture/references/ui-code.md`.

## Hard rules

1. **Material as a system, not a library.** Tokens and components are CSS custom properties and classes in
   `ui/src/app.css` plus small Svelte components. No UI library, no new npm dependency, no web
   font (phase 8 S1). Only `color-scheme: dark` exists; keep the approved palette ("el color y
   temas dejalos tal cual", phase 8 L2/L6). The look is "Material ligero" drawn **compact**
   (`design/hydro-compact/05-system.html`, phase 18 T3): 1 px hairlines (`--hair`), monospace chrome labels, rows of
   32 px.
2. **Use tokens, never raw hex.** Colors come from `var(--…)` roles (`ui/src/app.css:5-43`), radii from `--r-*`
   (`:44-49`), fonts from `--font`/`--mono` (`:50-51`), density from `--row`/`--strip`/`--status`/`--p-*` (`:54-62`),
   the editor's own (`:65-73`). Raw hex only for brand assets and the documented exceptions (reference §1). Never
   invent a token in a component; add it to `:root` if truly new.
3. **System fonts only.** Base `13px/19px var(--font)` (`ui/src/app.css:85`; 14/20 before phase 18 T3); type scale
   `.label-s` (600 11/16 `--mono`, chrome labels, counters, paths) `.label-m/.label-l/.title-m/.title-l` (`:113-117`).
   Code and terminals use `--mono`.
4. **Agent state = color + text, never color alone**. Labels come
   from `agentLook()` (`ui/src/lib/agentState.ts:3-14`): Trabajando, Te necesita, Iniciando, Inactivo, Error (a turn
   that stopped with an error: red `--error-container` chip, `--error` dot and ring). Classes `chip status <state>`,
   `dot <state>`, `agent-ring <state>` (`ui/src/app.css:186-206`). Only `working` pulses; starting/idle/error never
   animate (phase 9 L9). "Te necesita" (violet `--waiting`) only when the daemon reports `waiting`; counters, badges and
   the banner count waiting agents only (phase 9 L9, phase 12 S1).
5. **Reuse components** (catalogue in reference): `Sheet` (`ui/src/lib/Sheet.svelte`, `dialog`, `large`), `ask()` from
   `ui/src/lib/dialog.ts` for every confirmation — never `confirm/alert/prompt` (phase 10 S9), `Icon`/`AgentIcon`,
   `.btn` variants, `.icon-btn`, `.chip`, `.segmented`, `.nav-item`, `.list-card`, `.switch`, `Toasts`.
6. **Icons from sprites.** `<Icon name="i-…">` only. First-load symbols live in `ui/src/lib/Sprite.svelte`; symbols
   used only by lazy views go in `ui/public/sprite-lazy.svg` (fetched on mount, `ui/src/App.svelte:678`); file-type
   icons in lazy `ui/src/lib/fileIcons.ts`. Without `label` an icon is decorative (`ui/src/lib/Icon.svelte:6`).
7. **First-load JS ≤ 145.20 KiB gzip** (raised 20 % in the SamDev merge; 121.07 used before upstream v0.2.7: about 24 KiB
   left). New UI goes in a lazy chunk: `const loadX = () => import("./lib/X.svelte")` + `{#await}` **with a `{:catch}`**
   (`ui/tests/lazyChunks.test.ts`, phase 18 L8).
8. **Markdown is untrusted.** Render only through `renderMarkdown` (`ui/src/lib/markdown.ts`): all text escaped,
   links http/https/mailto only, images http/https with `referrerpolicy="no-referrer"`, heading ids `md-`. Never feed
   other HTML to `{@html}`; keep parsing linear (phase 13 L14).
9. **Brand mark is "Chorro de salida"** (`design/hydro-brand/14-chorro-de-salida.html`, chosen in `handoffs.json`).
   Edit `apps/desktop/icons-src/`, then `npm run icons` in `apps/desktop` and `apps/mobile`. Never hand-edit generated
   icons.

## Where things are

| What | Path |
|---|---|
| Tokens, base and shared components | `ui/src/app.css` (`:root`, then the components) |
| Shell layout (drawer, rail, tabs, banner, phone) | the scoped styles at the end of `ui/src/App.svelte` and of each shell component |
| Panel widths / rail | `ui/src/lib/panels.ts` |
| Editor look and colour layer | `ui/src/app.css:65-73`, `ui/src/lib/FileEditor.svelte` |
| Sprites | `ui/src/lib/Sprite.svelte`, `ui/public/sprite-lazy.svg`, `ui/src/lib/fileIcons.ts`, `ui/src/lib/icons.ts` |
| Dialogs | `ui/src/lib/Sheet.svelte`, `ui/src/lib/Ask.svelte`, `ui/src/lib/ask.ts`, `ui/src/lib/dialog.ts` |
| Markdown | `ui/src/lib/markdown.ts`, `ui/src/lib/MarkdownView.svelte` |
| Approved artboards | `design/hydro-material/01-07*.html` (manifest `design.json`), `design/hydro-compact/` (03, 05-08: phone, system, desktop, panel, editor) |
| Brand | `design/hydro-brand/14-chorro-de-salida.html`, `apps/desktop/icons-src/` |

## Decision table

| Need | Use |
|---|---|
| Confirm an action (destructive → `danger: true`) | `await ask({title, message, confirm, danger})` from `dialog.ts` |
| Pick from a short list on phone | `<Sheet title onclose>` (bottom sheet) |
| A whole view over the app (Abrir proyecto) | `<Sheet dialog>`; Ajustes `<Sheet dialog large>` (phase 10 S7) |
| Switch 2–5 modes | `.segmented` with `button.on` |
| Status label | `.chip.status.<state>` + `.dot.<state>` + `agentLook().label` |
| Agent avatar | `<AgentIcon kind label state>` |
| Notification while page visible (browser/phone only) | `Toasts` via `showsToast` (desktop app: native only, phase 11 S2) |
| Mark a WSL space or console | the CSS "WSL" badge (`ui/src/app.css`, keyed on `.tab.wsl` and the cwd in `title`); no JS |
| New file type | extend `SYMBOLS`/`EXTENSIONS` in `fileIcons.ts` + `ui/tests/icons.test.ts` |

## Breakpoints

Phone ≤ 760 px or the Android app, narrow desktop 761–999 px, wide ≥ 1000 px (`ui/src/App.svelte`); queries and
per-range layout: `references/tokens-and-components.md` §6.

## Accessibility

Meet WCAG 2.1 AA: text 4.5:1 (3:1 large text and UI parts) — use the `on-*` token on its own container.
Keep the global `:focus-visible` ring (`ui/src/app.css:95`) and the reduced-motion kill switch (`:109`). Give every
icon-only button `aria-label` + `title`. Dialogs: `role="dialog"`/`alertdialog`, `aria-modal`, focus in on open, Escape
closes, focus back after (`Sheet.svelte`, `Ask.svelte`). Never open the phone keyboard on tap (phase 13 L13).

## How to test / verify

- `cd ui && npm test` and `npm run check` (`ui/package.json`) — 0 errors, 0 warnings.
- Budget: `npm run build`, then the node one-liner in `../hydro-architecture/references/build-and-test.md`; compare
  deltas measured the same way; budget 145.20 KiB.
- Browser checks with **ego lite**, never headless Edge (phase 9 L3): 1440×900, ~900 px, 390×844, the 760/761 boundary;
  no page-level scroll at 360/412 px. Throwaway hydrod, never the user's at 127.0.0.1:7420.

## Pitfalls (real incidents)

All incidents with phase/Log ids: `references/pitfalls.md`. Four to keep in mind: budget overflow forced late
lazy-chunk moves, so design lazy from the start (about 24 KiB of 145.20 KiB left after the SamDev merge); narrow desktop
modes squeezed at 761–999 px; the phone page scrolled sideways; idle agents shown as "Te necesita".
