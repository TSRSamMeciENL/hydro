---
name: hydro-design
description: "Trigger: UI design, styling, CSS, tokens, colors, icons, components, layout, breakpoints, brand, logo, Markdown preview, sheets/dialogs, agent state chips, bundle size — Hydro's \"Material ligero\" dark design standard for ui/ and the app icons."
---

# Hydro design standard ("Material ligero")

## Activation

Load before you touch `ui/src/**` styles or markup, icons, `apps/desktop/icons-src/**`, or `design/**`. Full token table,
component props and symbol lists: `references/tokens-and-components.md`; incidents: `references/pitfalls.md`.
New screens start as a gentle-design canvas in `design/<slug>/` (workflow: reference §10).
Svelte 5 runes and UI test rules: `../hydro-architecture/references/ui-code.md`.

## Hard rules

1. **Material as a system, not a library.** Tokens and components are CSS custom properties and classes in
   `ui/src/app.css` plus small Svelte components (`ui/src/app.css:1-2`). No UI library, no new npm dependency, no web
   font (phase 8 S1). Only `color-scheme: dark` exists (`ui/src/app.css:49`); keep the approved palette ("el color y
   temas dejalos tal cual", phase 8 L2/L6).
2. **Use tokens, never raw hex.** Colors come from `var(--…)` roles (`ui/src/app.css:4-32`), radii from `--r-*`
   (`:33-38`), fonts from `--font`/`--mono` (`:39-40`). Raw hex is allowed only for brand assets (app tile, agent and
   file-type icons) and the few on-amber/error fills that already exist (see reference). Never invent a token
   in a component; add it to `:root` in `app.css` if it is truly new.
3. **System fonts only.** Base `14px/20px var(--font)` (`ui/src/app.css:50`); type scale `.label-s/.label-m/.label-l/
   .title-m/.title-l` (`:76-80`). Code and terminals use `--mono`.
4. **Agent state = color + text, never color alone** (`design/hydro-material/04-system-icons.html:158`). Labels come
   from `agentLook()` (`ui/src/lib/agentState.ts:3-13`): Working, Needs you, Starting, Idle. Classes `chip status
   <state>`, `dot <state>`, `agent-ring <state>` (`ui/src/app.css:93-110`). Only `working` pulses; starting/idle never
   animate (phase 9 L9). "Needs you" (amber `--waiting`) only when the daemon reports `waiting`; counters, badges and the
   banner count waiting agents only (phase 9 L9, phase 12 S1).
5. **Reuse components** (catalogue in reference): `Sheet` (`ui/src/lib/Sheet.svelte`, `dialog`, `large`), `ask()` from
   `ui/src/lib/dialog.ts` for every confirmation — never `confirm/alert/prompt` (phase 10 S9), `Icon`/`AgentIcon`,
   `.btn` variants, `.icon-btn`, `.chip`, `.segmented`, `.nav-item`, `.list-card`, `.switch`, `Toasts`.
6. **Icons from sprites.** `<Icon name="i-…">` only. First-load symbols live in `ui/src/lib/Sprite.svelte`; symbols
   used only by lazy views go in `ui/public/sprite-lazy.svg` (fetched on mount, `ui/src/App.svelte:678`); file-type
   icons in lazy `ui/src/lib/fileIcons.ts`. Without `label` an icon is decorative (`ui/src/lib/Icon.svelte:6`).
7. **First-load JS ≤ 120.40 KiB gzip** (phase 13 L35); 120.397 used after phase 16 slice A, no headroom (phase 16
   L8). New UI goes in a lazy chunk: `const loadX = () =>
   import("./lib/X.svelte")` + `{#await}` (`ui/src/App.svelte:33-61`).
8. **Markdown is untrusted.** Render only through `renderMarkdown` (`ui/src/lib/markdown.ts:84`): all text escaped,
   links http/https/mailto only, images http/https with `referrerpolicy="no-referrer"`, heading ids prefixed `md-`
   (`:15-19`, `:474`). Never feed other HTML to `{@html}`; keep parsing linear (phase 13 L14).
9. **Brand mark is "Chorro de salida"** (`design/hydro-brand/14-chorro-de-salida.html`, chosen in
   `design/hydro-brand/handoffs.json`). Edit sources in `apps/desktop/icons-src/`, then run `npm run icons` in
   `apps/desktop` and `apps/mobile` (`apps/desktop/scripts/icons.mjs:1-6`). Never hand-edit generated icons.

## Where things are

| What | Path |
|---|---|
| Tokens, base and shared components | `ui/src/app.css:3-143` |
| Shell layout (drawer, rail, tabs, banner, phone) | `ui/src/App.svelte:1158-1311` |
| Breakpoint queries | `ui/src/App.svelte:107-122`, `:1254`; `ui/src/lib/Sheet.svelte:46` |
| Panel widths / rail | `ui/src/lib/panels.ts:8-15` |
| Sprites | `ui/src/lib/Sprite.svelte`, `ui/public/sprite-lazy.svg`, `ui/src/lib/fileIcons.ts`, `ui/src/lib/icons.ts` |
| Dialogs | `ui/src/lib/Sheet.svelte`, `ui/src/lib/Ask.svelte`, `ui/src/lib/ask.ts`, `ui/src/lib/dialog.ts` |
| Markdown | `ui/src/lib/markdown.ts`, `ui/src/lib/MarkdownView.svelte` |
| Approved artboards | `design/hydro-material/01-07*.html` (manifest `design.json`) |
| Brand | `design/hydro-brand/14-chorro-de-salida.html`, `apps/desktop/icons-src/` |

## Decision table

| Need | Use |
|---|---|
| Confirm an action (destructive → `danger: true`) | `await ask({title, message, confirm, danger})` from `dialog.ts` |
| Pick from a short list on phone | `<Sheet title onclose>` (bottom sheet) |
| A whole view over the app (Open project) | `<Sheet dialog>`; Settings uses `<Sheet dialog large>` (phase 10 S7) |
| Switch 2–5 modes | `.segmented` with `button.on` |
| Status label | `.chip.status.<state>` + `.dot.<state>` + `agentLook().label` |
| Agent avatar | `<AgentIcon kind label state>` |
| Notification while page visible (browser/phone only) | `Toasts` via `showsToast` (desktop app: native only, phase 11 S2) |
| New glyph for a first-load view | add `<symbol>` to `Sprite.svelte`; for lazy views add to `sprite-lazy.svg` |
| Mark a WSL space or console | the CSS "WSL" badge (`ui/src/app.css:123-127`, keyed on `.tab.wsl` and the cwd in `title`); no JS |
| New file type | extend `SYMBOLS`/`EXTENSIONS` in `fileIcons.ts` + `ui/tests/icons.test.ts` |

## Breakpoints

Phone ≤ 760 px or the Android app (`phone = narrowScreen || app`, `ui/src/App.svelte:108,122`); narrow desktop
761–999 px (drawer 240 px `:1254-1257`, no review panel, `.segmented` row swaps the center `:951-959`); wide ≥ 1000 px
(`wideQuery`, `:107`, drawer + console + review panel). Container queries and details: reference §6.

## Accessibility

Meet WCAG 2.1 AA: text 4.5:1 (3:1 large text and UI parts) — use the `on-*` token on its own container.
Keep the global `:focus-visible` ring (`ui/src/app.css:59`) and the reduced-motion kill switch (`:73`). Give every
icon-only button `aria-label` + `title`. Dialogs: `role="dialog"`/`alertdialog`, `aria-modal`, focus in on open, Escape
closes, focus back after (`Sheet.svelte:17-22`, `Ask.svelte:19-32`). Never open the phone keyboard on tap (phase 13 L13).

## How to test / verify

- `cd ui && npm test` and `npm run check` (`ui/package.json`) — 0 errors, 0 warnings.
- Budget: `npm run build`, then the canonical node one-liner in
  `../hydro-architecture/references/build-and-test.md` (gzip level 6 over the JS `ui/dist/index.html` references).
  Compare deltas measured the same way; budget 120.40 KiB.
- Browser checks with **ego lite**, not headless Edge (phase 9 L3): 1440×900, ~900 px, 390×844, the 760/761 boundary;
  no page-level scroll at 360/412 px. Use a throwaway hydrod, never the user's at 127.0.0.1:7420.

## Pitfalls (real incidents)

All incidents with phase/Log ids: `references/pitfalls.md`.

- Budget overflow forced late lazy-chunk moves (phase 11 L6, phase 12 L9, phase 13 L32): design lazy from the start.
  With 2 bytes left, the WSL badge became CSS on the path and the WSL console choice rides the `dialog.ts` chunk
  (phase 16 L8).
- Narrow desktop modes squeezed at 761–999 px (phase 8 L12): test it.
- Phone page scrolled sideways (phase 13 L11/L13): keep `html, body { overflow: hidden }` (`app.css:55`).
- Idle agents shown as "Needs you" (phase 11 S3, phase 12 S1): never derive waiting in the UI.
