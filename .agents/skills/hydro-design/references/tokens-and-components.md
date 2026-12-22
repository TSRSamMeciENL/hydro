# Hydro design reference — tokens, components, icons, breakpoints, brand

Every value below is copied from the code at the cited `path:line`. If the code changes, the code wins; update this file.

The look is "Material ligero" drawn **compact** (phase 18 T3, `design/hydro-compact/05-system.html`): the same palette,
plus density tokens, 1 px hairlines (`--hair`) instead of tonal blocks and pill rows, and the `--mono` stack for chrome
labels, counters, branches and paths. Desktop sizes are the default; phones (≤ 760 px) and coarse pointers get the
touch sizes from one media block (`ui/src/app.css`, the `@media` at the end).

## 1. Tokens (`ui/src/app.css`, `:root`)

### Color roles

| Token | Value | Line | Use |
|---|---|---|---|
| `--primary` | `#9ecaff` | 5 | Accent text, links, `code`, focus ring, active tab accent, selected-row accent, filled button |
| `--on-primary` | `#003258` | 6 | Text/icons on `--primary`; logo tile gradient end |
| `--primary-container` | `#00497d` | 7 | FAB, key-bar ⌨ key, logo tile start |
| `--on-primary-container` | `#d1e4ff` | 8 | Text/icons on `--primary-container` |
| `--secondary-container` | `#3b4858` | 9 | Phone nav pill, `.segmented .on` (never dim text on it: `--outline` is 2.95:1) |
| `--on-secondary-container` | `#d7e3f8` | 10 | Text on `--secondary-container` |
| `--surface` | `#111418` | 11 | Page, active tab, inputs, `.list-card` |
| `--surface-lowest` | `#0b0e12` | 12 | Console frame (`.viewport.card`) |
| `--surface-low` | `#191c20` | 13 | Sidebar, tab strip, title bar, review panel, phone nav, sheets |
| `--surface-container` | `#1d2024` | 14 | Key bar; 1 px dividers between phone rows |
| `--surface-high` | `#272a2f` | 15 | Selected row (+ 2 px accent), default `button`, Ask dialog |
| `--surface-highest` | `#32353a` | 16 | Idle/starting chips, WSL badge, keys, active phone console chip, tooltips |
| `--on-surface` | `#e1e2e8` | 17 | Body text |
| `--on-surface-variant` | `#c3c7cf` | 18 | Secondary text, icon buttons, dim text on a fill (hover, selected) |
| `--outline` | `#8d9199` | 19 | Dim text (meta, labels), borders of controls (input, select, segmented, outlined) |
| `--outline-variant` | `#43474e` | 20 | Hairlines only (decorative, 1.83:1) |

### Agent state, diff and interaction

| Token | Value | Line | Use |
|---|---|---|---|
| `--working` | `var(--primary)` | 21 | Working dot/ring/text (pulses); follows the accent (accent-color S6) |
| `--waiting` | `#c9b6ff` | 22 | "Needs you": dot, ring, badge, banner buttons, `.st.mod`, `.note`; the secondary accent's base (S7) |
| `--on-waiting` | `#2a1659` | 23 | Text on `--waiting` (Reply/Open, waiting badge) |
| `--waiting-container` | `#352a5a` | 24 | Waiting chip and banner background |
| `--on-waiting-container` | `#e9ddff` | 25 | Text on the waiting container and on `--waiting-tint` |
| `--waiting-tint` | `color-mix(in srgb, var(--waiting) 7%, transparent)` | 26 | Rows whose agent waits (`.nav-item:has(.chip.status.waiting)`), phone "Needs you" card |
| `--waiting-line` | `color-mix(in srgb, var(--waiting) 32%, transparent)` | 27 | Waiting chip edge, `.btn.warn` and the banner's bottom line |
| `--done` | `#7ddb9a` | 27 | Done dot/ring/chip, online machine, `.st.new` |
| `--done-container` | `#00391c` | 28 | Done chip background |
| `--error` | `#ffb4ab` | 29 | Errors, `.st.del/.conflict`, danger, Ask danger button |
| `--on-error` | `#690005` | 30 | Text on `--error` (Ask danger button) |
| `--merged` / `--merged-bg` | `#c792ea` / `rgba(199, 146, 234, 0.16)` | 31-32 | Merged PR state (artboard 07) and the editor's `.fn` colour |
| `--closed-bg` | `#3a1d26` | 33 | Error surface: `.alert`, `div.error`, closed PR |
| `--add-bg` / `--add-fg` / `--add-word` | `rgba(46, 160, 67, 0.16)` / `#7ddb9a` / `rgba(46, 160, 67, 0.1)` | 34-36 | Diff added line / `+` count / changed word (stacked on `--add-bg`) |
| `--del-bg` / `--del-fg` / `--del-word` | `rgba(248, 81, 73, 0.16)` / `#ffb4ab` / `rgba(248, 81, 73, 0.1)` | 37-39 | Diff removed line / `−` count / changed word |
| `--diff-fill` | `rgba(225, 226, 232, 0.035)` | 40 | Hatched side of a split diff row with no line (artboard 08) |
| `--hover` | `rgba(225, 226, 232, 0.08)` | 41 | Hover state layer (`button:hover` inset shadow, `:84`) |
| `--pressed` | `rgba(225, 226, 232, 0.12)` | 42 | Pressed state layer (`:85`) |
| `--row-on` | `color-mix(in srgb, var(--primary) 14%, transparent)` | 43 | Selected row in menus, quick open, tree (artboards 06-08); a tint of the accent |

### Shape and type

| Token | Value | Line |
|---|---|---|
| `--r-xs` | `4px` — rows, tabs, buttons and icon buttons on desktop, chips, WSL badge, banner | 44 |
| `--r-sm` | `8px` — console frame, cards, dialogs, phone keys and console chips | 45 |
| `--r-md` | `12px` — phone "Needs you" card, sign-in card | 46 |
| `--r-lg` | `16px` — phone FAB | 47 |
| `--r-xl` | `28px` — phone bottom sheets only | 48 |
| `--r-full` | `999px` — state chips, nav pills, phone buttons (a pill = a state or a place, never a plain row) | 49 |
| `--font` | `"Segoe UI Variable Text", "Segoe UI", Roboto, system-ui, -apple-system, sans-serif` | 50 |
| `--mono` | `"Cascadia Code", "Cascadia Mono", "JetBrains Mono", Consolas, ui-monospace, Menlo, monospace` | 51 |

Legacy aliases for the review views, do not use in new code (`:74-82`): `--bg`→`--surface`, `--panel`→`--surface-low`,
`--line`→`--surface-high`, `--text`→`--on-surface`, `--muted`→`--outline`, `--accent`→`--primary`,
`--danger`→`--error`. `ui/tests/tokens.test.ts` pins them, the palette and the compact tokens.

**The accent override (odd/tasks/accent-color.md S1-S8).** Two roles are per device: the primary
(`--primary`, `--on-primary`, `--primary-container`, `--on-primary-container`) and the secondary (`--waiting`,
`--on-waiting`, `--waiting-container`, `--on-waiting-container`). The values above are their defaults (blue and
violet); `ui/src/lib/accent.ts` exports the eight swatches (`ACCENTS`: Verde `#86d993`, Azul `#9ecaff`, Naranja
`#ffb870`, Violeta `#c9b6ff`, Rosa `#ff9ec4`, Rojo `#ff8f84`, Celeste `#7fd4ec`, Amarillo `#f0d264`) and derives any
other color from its hue: on-color at L17 or L95 (whichever passes 4.5:1, white or black as the last resort), container
at L25 and an on-container at L91 or L12. `accentTokens()` returns the role's four tokens, `applyAccent()` sets them on
`document.documentElement` (the default removes them, leaving app.css's own values), `main.ts` applies both roles
before mounting, and `AccentPicker.svelte` (in Ajustes, desktop General and the phone page) saves the choice in
localStorage (`hydro.accent`, `hydro.accent2`) and fires `hydro:accent` so open terminals repaint their cursor. Every
tint that followed the default blue or violet is now mixed from the role: `--row-on`, `--sel`, `.chip.working` and its
background, `--waiting-tint`, `--waiting-line` and the `WaitingBanner` gradient (12 % to 3 % `--waiting`). Nothing else
in the palette changes: the surfaces, `--error` (fixed red, plus a `--error` glow on `.dot.error`,
`.agent-ring.error::after` and `.chip.error` so a red accent still reads apart, S8) and the brand assets stay put.

Base: `color-scheme: dark; font: var(--t-body)` (14/20) (`:84-85`; 14/20 before phase 18 T3). Thin scrollbars in
`--outline-variant` for every element (`:86`).

Type classes (`:113-117`): `.label-s` = chrome label, **mono** 600 11/16 +0.06em (section titles, counters,
"EXPLORER"); `.label-m` 12/16 500; `.label-l` 14/20 500; `.title-m` 16/24 600; `.title-l` 22/28 500; `.on-variant` =
`--on-surface-variant`. Section labels in the shell use the label-caps look: mono 600 11/14, +0.08em, `--outline`.

### Density scale (`:53-62`, design 05 §3)

| Token | Value | Where |
|---|---|---|
| `--row` | `32px` | Desktop list row (`.nav-item`), "Open project" button; the left panel's own rows are 40 px and 56 px (see the shell below) |
| `--row-tight` | `22px` | The old compact drawer row, kept only until its tests move |
| `--strip` | `36px` | Desktop title bar (`.chrome { --bar: var(--strip) }`), the centre tab strip, the review tabs, the left panel's brand row |
| `--status` | `24px` | Status lines (console/editor), breadcrumb row (`--crumb` is the editor's own) |
| `--p-top` | `48px` | Phone top bar (+ `env(safe-area-inset-top)`), 40 px back/menu buttons |
| `--p-nav` | `56px` | Phone bottom nav (+ `env(safe-area-inset-bottom)`), cells fill it, pill 48×26 |
| `--p-row` | `52px` | Phone rows (projects, agents, alerts), full-width targets |
| `--p-row-dense` | `36px` | Phone Files tree only (phase 18 L18) |
| `--p-keys` | `44px` | Phone key bar: keys 40×36, 4 px gaps, mono 13 px |
| `--hair` | `1px solid var(--outline-variant)` | Every structural edge: sidebar, strips, frame, cards, dialogs, rows' top bars |

Editor tokens (`:65-73`, artboard 08; `ui/tests/tokens.test.ts` pins them): `--ed-font` 13px and `--ed-lh` 20px (the
textarea and its gutter share one row height), `--crumb` 26px (the breadcrumb row), `--ln-fg` `--outline` (line
numbers, 6.1:1 on `--surface-lowest`) / `--ln-fg-on` `--on-surface` (current line), `--cur-line`
`rgba(225, 226, 232, 0.045)`, `--guide` `rgba(225, 226, 232, 0.09)` (indent guides), `--sel`
`color-mix(in srgb, var(--primary) 24%, transparent)` (selection, a tint of the accent), `--hit`/`--hit-on` `rgba(255, 185, 81, 0.18)`/`…0.32)` (find hits; the
current one also gets a `--waiting` ring), `--pop-shadow` `0 4px 12px rgba(0, 0, 0, 0.4)` (find and go-to-line popovers).

Other compact sizes (no token): banner 30 px (phone 52 with 40 px buttons); console chips 30 px in a 44 px strip with
a full-height hit area; sheet options 48 px; switch 36×20 on desktop, 44×24 in a 56×44 hit area on touch (`::before`).

### Spacing and elevation (no tokens)

Follow the 4 px grid (desktop paddings and gaps 4–10 px, phone 8–16 px). Elevation is surface level + hairline; shadows
only on dialogs, toasts, tooltips/flyouts and the phone FAB — reuse these:

| Shadow | Where |
|---|---|
| `0 8px 24px rgba(0, 0, 0, 0.5)` | Centered dialogs (`Sheet.svelte`, `Ask.svelte`) |
| `0 4px 12px rgba(0, 0, 0, 0.4)` | Toasts (`Toasts.svelte`), quick open (`--pop-shadow`), find/go-to popovers |
| `0 4px 10px rgba(0, 0, 0, 0.35)` | Phone FAB (`PhoneProjects.svelte`) |
| `0 2px 6px rgba(0, 0, 0, 0.4)` | Resize tooltip (`App.svelte`) |

Scrims: sheets `rgba(0, 0, 0, 0.45)` (`Sheet.svelte`), Ask `rgba(0, 0, 0, 0.5)` (`Ask.svelte`).
z-index: sheet 30/31, Ask 40/41, title bar 40, toasts 50.

### Raw colors that already exist (allowed exceptions, do not spread)

`app.css` has no raw hex outside `:root`, and the `<style>` of the review views and dialogs (`Files`, `Changes`,
`History`, `Pulls`, `PrView`, `DiffView`, `Viewer`, `FileEditor`, `Devices`, `LinkMachine`, `NewSpace`, `Processes`,
`MarkdownView`) has no raw colour except black scrims/shadows `rgba(0, 0, 0, …)` and the QR's `#fff` in `Devices` (both
pinned by `ui/tests/tokens.test.ts`). A tint with no token of its own is mixed from one: `color-mix(in srgb, var(--primary) 6%,
transparent)` (a file open in a tab), `color-mix(in srgb, var(--primary) 8%, transparent)` (Devices note),
`color-mix(in srgb, var(--waiting) 65%, var(--on-surface))` (changed file names, artboard 07's soft amber; 10.92:1 on
`--surface-low`, 8.00:1 on `--row-on`).

| Value | Where | Why |
|---|---|---|
| `color-mix(in srgb, var(--working) 14%, transparent)` | `.chip.working` (`app.css`) | Tinted working chip, mixed from the accent (same as `--row-on`) |
| `color-mix(in srgb, var(--waiting) 35%, transparent)` | phone "Needs you" card border (`NeedsYouCard.svelte`) | Amber edge, mixed from the token (was `rgba(255, 185, 81, 0.35)`, phase 18 T6) |
| `#c42b1c` / `#fff` | title bar Close hover (`TitleBar.svelte`) | Windows close convention |
| `rgba(0, 0, 0, 0.55)`, `#fff`/`#000` | Devices / LinkMachine scrims and camera hint; the QR code | Scrim; a QR needs black on white |
| Agent/file icon fills | `Sprite.svelte`, `fileIcons.ts` | Third-party brand colors |

## 2. Base elements and CSS components (`ui/src/app.css`)

Class names are stable; line numbers are not, so they are only cited where a range is long-lived.

| Class / element | Notes |
|---|---|
| `:focus-visible` | 2 px `--primary` outline, **inset** (offset −2 px) so dense rows and clipped strips never cut it — keep |
| `button` | `--surface-high`, `--r-xs`, 4×10 px; `.ghost`, `.danger` (hover red) |
| `input`, `select` | Border `--outline` (a control, 5.84:1), focus `--primary`, `--r-xs`; `select` min 26 px (touch: inputs `--r-sm`, select min 36) |
| `a.button` | Link styled as a button |
| `@keyframes pulse` / reduced motion | Reduced motion disables all animation/transition |
| `.btn` + `.filled/.tonal/.text/.outlined/.sm` | Desktop 28 px (`.sm` 24), `--r-xs`, 12.5 px; touch: 40 px pill (`.sm` 32) |
| `.icon-btn` / `.sm` | Desktop 28 / 24 px square `--r-xs`; touch 40 / 32 px round |
| `.chip` / `.chip.status` + state | 22 px; `.chip` `--r-xs` with a border, `.status` a full-radius pill, 11 px |
| `.dot` + state + `.error` | 7 px; only `working` pulses; **idle = hollow ring** in `--outline` (shape cue, 5.41:1); `error` carries a `0 0 6px var(--error)` glow (S8) |
| `.agent-ring` + state | 1.5 px ring at −2 px (touch: 2 px at −3 px); `working` pulses, no idle ring; `error` glows in `--error` |
| `.nav-item` / `.active` | `--row` row, `--r-xs`, `.text b` + dim `span` (`--outline`, `--on-surface-variant` on hover/selected); `.active` = `--surface-high` + 2 px `--primary` bar (`::before`); a row holding a waiting chip gets `--waiting-tint` and its text `--on-waiting-container`. `.compact` has no style of its own. |
| `.segmented` | 24 px (touch 32), `--r-xs`, `--outline` borders, `button.on` = secondary container |
| `.app-badge` / `.waiting` | 16 px count badge on icons |
| WSL badge (`::after`) | "WSL" chip (600 10/14, `--r-xs`), CSS only: `.tab.wsl` and `.nav-item`/`.proj` whose `title` (the cwd) starts with `\\wsl.localhost\` or `\\wsl$\` (either slash, any case; `::after` on every badge selector; phase 16 L26) |
| `.placeholder` | Centered empty state |
| `.switch[aria-checked]` | 36×20 toggle; touch 44×24 with a 56×44 `::before` hit area; use `role="switch"` |
| `.list-card` | Hairline card: `--hair`, `--r-sm`, `--surface` |
| `.st` + `.mod/.new/.del/.conflict` | Git status letter (mono 11 px). The name is global: a component class reusing `.st` inherited its 12 px width and clipped "Working" to "Wor" (phase 18 T4a) — check this file before naming a class. |
| Review panel views (scoped, phase 18 T4) | Artboard 07: rows at `--row` (artboard draws 22 px; no `--tree-row` token yet), 12 px indent + 1 px guides, selected = `--row-on` + 2 px `--primary` bar, name in the tone colour + `M/A/U/D/R/!` letter, folder dot 6 px, `+/−` right-aligned 30 px, label-caps section with mono count, branch summary `dl` (hairline box, mono 11.5), PR state chip 18 px `--r-xs` mono (open `--done-container`, draft dashed `--outline`, merged `--merged-bg`, closed `--closed-bg`), diff hunk = 24 px `--surface-low` strip, split blank side hatched `--diff-fill`; touch (`(max-width:760px),(pointer:coarse)`) restores 40-44 px rows and 40 px icon buttons |
| Tree actions (`Files.svelte`, phase 18 T5b) | 26 px rows, 12 px indent + 1 px `--outline-variant` guides, hover icon buttons; inline New file / New folder / Rename (touch `name-in` 32 px), F2 and Delete keys; a tracked-but-deleted row is struck through with a `D` letter in `--error` (no ⋮ on touch); delete always through `ask()` with the entry count of a folder; deleted rows come from `withDeleted` |
| `.cmenu` (context menu) | `position: fixed`, z 45, `--surface-high`, `--hair`, `--r-xs`, 24 px `[role="menuitem"]`, hover/`focus-visible` `--row-on`, `.danger` `--error`, mono `kbd`/`.r` hint at the right, `[role="separator"]` 1 px `--outline-variant` |
| Quick open (`.qo`, `QuickOpen.svelte`) | Drops from the top of the centre: `min(560px, 100% - 24px)`, `--surface-high`, `--hair`, `--r-sm`, `--pop-shadow`, z 20; a 28 px field with a `--primary` border over `--surface-lowest`; 24 px rows (`--row-on` + a `color-mix(in srgb, var(--primary) 40%, transparent)` ring when selected), file name 12.5/600 + dim path 11.5, `mark` hits in `--primary` 700, mono label-caps section headers, hairline footer with the key hints |
| Phone rows (`PhoneProjects`, `PhoneMachines`, `AgentsList`, `Alerts`) | `.prow`: `--p-row` 52 px, 16 px left / 12 px right, 1 px `--surface-container` dividers; `.av` 28×24 `--r-xs` `--surface-highest` mono 11 two-letter avatar; a waiting row gets `--waiting-tint` and `--on-waiting-container` text |
| Phone "Needs you" card (`NeedsYouCard.svelte`) | `--r-md` on `--waiting-tint`, border `1px solid color-mix(in srgb, var(--waiting) 35%, transparent)`, 13/18 600 title, mono 11.5 line, 40 px `--waiting` Reply; "N more need you · Agents" below it |
| Phone tree (dense, `Files.svelte`, phase 18 L18) | `--p-row-dense` 36 px whole-row target (the documented exception to the 40 px touch rule), ⋮ 40×36, 36 px filter, 40 px new/upload/show-ignored buttons, 30 px crumbs, open-files badge in the Files head (03 draws it in the top bar) |
| `minmax(0, 1fr)` | Every grid/flex split (tree vs editor, panels) gives the text column `minmax(0, 1fr)` or `min-width: 0`; otherwise a long name widens it past the panel and the phone scrolls sideways (phase 18 L14) |
| `.plus` / `.minus` | Diff counts, mono 11 px |
| `.alert`, `.note` | Error box on `--closed-bg` (`--r-xs`, 12 px) / amber note |
| Touch sizes | One block, `@media (max-width: 760px), (pointer: coarse)`: 40 px buttons and icon buttons, 32 px segmented, `--r-sm` inputs (7×9 px), 36 px select, 2 px agent ring, 44×24 switch in a 56×44 hit area |
| `.login` | Sign-in card, hairline, `--r-md` |

Shell (scoped styles): one 36 px (`--strip`) tab strip: hairlines between tabs, the open tab on `--surface` with a
2 px `--primary` accent on top; a console tab is 14 px with an 18 px agent icon and the project's name under the
console's in `--t-meta` ("consola 1 proyect-hydro", sidebar-redesign S10); in the desktop app it is the title bar's
middle and starts at the left panel's right edge.
Left panel (`Sidebar.svelte` lazy: `Drawer.svelte` open, `SidebarRail.svelte` the 52 px rail; artboard
`design/hydro-sidebar/01`): `--strip` brand row with the collapse button, label-caps sections, 40 px project rows
(28×26 avatar, name 14/500, amber waiting badge, mono `±n` and branch), always-56 px two-line agent rows (state as dot
+ text, no chip), a hairline foot; both sections cap at 50 % of the panel and scroll inside it (agents anchored at
40-50 %). Folded: a 52 px rail of project avatars and agent rings in 40×36 buttons. Review panel tabs: icon + label, 2 px accent below.
Console status line (`ConsoleStatus.svelte`): `--status` 24 px, hairline-split segments, branch and names pinned
(`flex: none`, capped in `ch`), only the activity shrinks (`flex: 0 1000 auto`, min 40 px); as a size container it drops
the hooks segment at ≤ 860 px and the breadcrumb at ≤ 560 px (phase 18 T4).

### Editor colours while editing (`FileEditor.svelte`, `highlight.ts`, phase 18 T5c)

A coloured layer behind the textarea (its text transparent; caret, selection, IME and touch handles stay the
textarea's), drawn for the lines in view at the gutter's row positions. Shiki's github-dark-default classes on design
tokens, all ≥ 6.1:1 on `--surface-lowest`: `.kw` `--error` 11.39:1, `.str` `--primary` 11.37:1, `.num`
`color-mix(in srgb, var(--primary) 70%, var(--primary-container))` 7.28:1, `.fn` `--merged` 8.04:1, `.cm` `--outline`
6.12:1, `.ty` `--waiting` 11.34:1, `.tag` `--done` 11.49:1. No new token (the keyword is `--error`, lighter than the
artboard's #ff7b72). Above `COLOUR_LIMIT` 400 KiB: "Plain text: file too large for colours"; on a line-layout drift:
"Plain text: colours off, the line layout differs"; on touch, colours hide while the field has focus (Gboard composes
each word).

## 3. Svelte components

| Component | Props | Behaviour |
|---|---|---|
| `ui/src/lib/Sheet.svelte` | `title: string`, `onclose()`, `dialog?=false`, `large?=false`, `children` (`:9-15`) | Bottom sheet over scrim, max 80dvh, `--r-xl` top, hairline top edge, 15 px title (`:39-42`). `dialog`: 85dvh sheet on phone; ≥761 px a centered hairline box, `--r-sm`, 40 px title row (14 px 600) over a hairline, `min(640px, 100vw-48px)` × `min(640px, 100dvh-96px)` with ✕ (`:48-54`); `large`: `min(960px, 92vw)` × `min(720px, 88dvh)`. Escape/scrim close; focuses itself on mount. Used for machine/project menus, Open files, Open project (`dialog`), Settings (`dialog large`) (`App.svelte:771,1036,1048`). |
| `ui/src/lib/dialog.ts` `ask(q)` | `{title, message, confirm?="OK", danger?=false}` → `Promise<boolean>` (`ask.ts:15-23`) | Mounts lazy `Ask.svelte` on first use (`dialog.ts:8-16`); one dialog at a time (newer cancels older); Escape cancels, Enter confirms (`ask.ts:34`); shared question texts `forgetMachine`, `deleteSpace`, `disconnect` (`dialog.ts:24-43`). |
| `ui/src/lib/ConsoleKind.svelte` | — (`open(name, cwd, distro)` from `consoleKind.ts`) | Windows or WSL for a new console; lazy (in the `dialog.ts` chunk). Scrim + `min(420px, 100vw-48px)` dialog, `--surface-high`, `--r-xl`; two 64 px options ("Windows console", "WSL console" + badge), Cancel `.btn.text`; Escape caught in the capture phase; restores focus. |
| `ui/src/lib/Ask.svelte` | — (listens via `onAsk`) | `role="alertdialog"`, 400 px, `--surface-high`, hairline, `--r-sm`, 16 px title, 13 px message; Cancel `.btn.text` + confirm `.btn.filled` (`.danger` → `--error` / `--on-error`, 7.72:1); restores focus (`:19-25`). |
| `ui/src/lib/Icon.svelte` | `name`, `size?: 16\|18\|20\|24 = 20`, `label?` (`:3`) | `<svg><use href="#name">`; with `label` → `role="img"` + `aria-label`, else `aria-hidden`. |
| `ui/src/lib/AgentIcon.svelte` | `kind`, `label`, `state?: AgentState \| "done"`, `size? = 18` (`:8-13`) | Icon from `agentIcon(kind)` inside `.agent-ring <state>`; accessible label "`<label>`, `<words>`" (`:16`). |
| `ui/src/lib/Toasts.svelte` | `toasts`, `phone`, `onopen(t)`, `ondismiss(id)` (`:5`) | Lazy (`App.svelte`); bottom-center 560 px, 96 px from bottom on phone; `aria-live="polite"`. Shown only when `showsToast` allows; never inside the desktop app (phase 11 S2). |
| `ui/src/lib/TitleBar.svelte` | `left?`, `children?` (`:10`) | Lazy, desktop app only; a 36 px (`--bar` = `--strip`) frameless bar that starts at the left panel's right edge (`left` = `titleBarLeft(...)`: the panel's width, 52 on the rail, 0 on a phone) and holds the tab strip, the search, `+` and min/max/close 46 px wide (close hides to tray); the mark, the name and the connection dot are the panel's brand row (`Sidebar.svelte`, also a drag region); `data-tauri-drag-region="deep"`. |
| `ui/src/lib/MarkdownView.svelte` | `source`, `path`, `onopen(path)` (`:5`) | Lazy from `Viewer.svelte`; `{@html renderMarkdown(...)}`; `data-path` links open project files, `data-anchor` scrolls. Code/Preview toggle saved in `hydro.markdown`; default Preview on touch or ≤760 px. |
| `ui/src/lib/Sprite.svelte` | — | Mounted once (`App.svelte`). |
| `ui/src/lib/QuickOpen.svelte` | `token`, `space`, `strip`, `onopen(path, how?)`, `onclose()` | Lazy, desktop only; the combo box over the project's files (see §2), Enter = preview tab, Alt/Ctrl+Enter = kept, Escape returns the focus to where it was; error + Retry; per-space 30 s cache. |
| `ui/src/lib/FileEditor.svelte` | `token`, `space`, `path`, … | Always editable (no toggle); Ctrl/Cmd+S, find, go to line, status bar, Markdown modes, phone Save/Revert, `COLOUR_LIMIT` for the colour layer. |
| `ui/src/lib/Helpers.svelte` | `token`, `consoleId`, `dialog?=false`, `onclose()` | Lazy, from the status line's "Tareas del agente" button (`ConsoleStatus.svelte`, desktop bar and phone line, Pi consoles only); a `Sheet` (dialog on desktop, bottom sheet on the phone) listing the console's subagents and jobs: one 44 px row per helper with the state dot (`working|waiting|done|error|idle`, only a running one pulses), its label, `kind · state` in `.label` mono type, and a `Detener` `.btn.text.sm` for a running or queued one (confirmed with `ask()`). Re-read every 2 s while open; Spanish copy from `helpers.ts`. |
| `ui/src/lib/Settings.svelte` | `token, owner, phone, machine, spaces, panels, app, push, onreset, ondisconnect…` (`:6-30`) | Large modal on desktop, a page on phones. |
| `ui/src/lib/AccentPicker.svelte` | `role: AccentRole` (`"primary"` \| `"secondary"`) | The accent color of `role`: title ("Color de acento" / "Color secundario"), the current name at the right, the eight swatches of `ACCENTS` (`aria-pressed` on the chosen one) and a "+" ring wrapping a hidden `<input type="color">`. Choosing saves to localStorage, applies the role's four tokens on `document.documentElement` and fires `hydro:accent` (open terminals repaint their cursor). Rendered twice per place in `Settings.svelte` (phone "Este teléfono"/"Este navegador" group and desktop General); the "+" ring's conic-gradient is its one raw gradient. |

Helpers: `agentLook(state)` / `waitingText(agent)` (`agentState.ts:11-18`); `agentIcon(kind)` (`icons.ts:7-10`);
`fileIcon(path, dir)` (`fileIcons.ts:55-61`); `machineIcon(m)` → `i-cpu` for Linux, else `i-terminal`
(`machines.ts:77-79`).

## 4. Agent states

| State | Label / words (`agentState.ts:3-8`) | Chip | Dot | Ring |
|---|---|---|---|---|
| `working` | Working / working | tinted blue, `--working` | `--working`, pulse 1.4 s | `--working`, pulse |
| `waiting` | **Needs you** / waiting for you | `--waiting-container` / `--on-waiting-container` | `--waiting` | `--waiting` |
| `starting` | Starting / starting | `--surface-highest` / variant | `--outline` | `--outline-variant`, static |
| `idle` | Idle / idle | `--surface-highest` / variant | hollow 1.5 px ring in `--outline` (5.41:1; was a 1.83:1 fill) | none |
| `done` (UI only, `AgentIcon`) | "done" | `--done-container` / `--done` | `--done` | `--done` |
| `error` | Error / se detuvo con error | `--error-container` / `--on-error-container` + `0 0 6px var(--error)` glow | `--error` + glow | `--error` + glow |

Working follows the primary accent and `waiting` ("Te necesita") the secondary one (odd/tasks/accent-color.md S6, S7);
`error` keeps its fixed red and adds the glow so it still reads as an error when either accent is red (S8). Only
`working` pulses.

Chips (22 px) on the phone and in tabs; on desktop rows (the drawer's agents) the state is dot + coloured text, no chip.
Waiting banner (`WaitingBanner.svelte`): a 30 px `--waiting-container` row (phone: full width, 52 px, 40 px buttons)
with the agent's question (`waitingText`), Reply/Open on `--waiting` with `--on-waiting` (10.02:1). Phone header shows
a `chip status waiting` "Needs you" button (`PhoneProject.svelte`).

## 5. Icon symbols

All are 24×24 viewBox; UI glyphs are 2 px round strokes in `currentColor`.

- **First load — `ui/src/lib/Sprite.svelte`** (`:13-72`): `i-hydro` (filled brand mark), `i-terminal`, `i-diff`, `i-pr`,
  `i-history`, `i-files`, `i-cpu`, `i-agent`, `i-tune`, `i-add`, `i-close`, `i-more`, `i-keyboard`, `i-bell`,
  `i-back`, `i-chev`, `i-home`; agents `a-pi`, `a-claude`, `a-codex`, `a-opencode`, `a-gemini` (uses gradient
  `#hy-gem`, `:10`), `a-aider`; files `f-folder`, `f-git`, `f-file`.
- **Lazy sprite — `ui/public/sprite-lazy.svg`** (fetched in `App.svelte`, silent on failure): `i-branch`, `i-check`,
  `i-link`, `i-comment`, `i-attach`, `i-upload`, `i-split`, `i-search`. A view that renders before this fetch completes
  must not depend on these.
- **File types and tree actions — `ui/src/lib/fileIcons.ts`** (inserted on import; App imports it with the first file tab):
  `f-ts`, `f-js`, `f-rs`, `f-py`, `f-go`, `f-md`, `f-json`, `f-css`, `f-html`, `f-toml`, `f-yaml`,
  `f-sh`, `f-vue`, `f-svelte`, `f-lock`, `f-folder-src`. Names win over extensions (`NAMES`, `:26-34`); unknown →
  `f-file`. Tests: `ui/tests/icons.test.ts`.

## 6. Breakpoint behaviours

| Width | Mode | Behaviour (evidence) |
|---|---|---|
| ≤ 760 px, or Android app | Phone | `phone = narrowScreen \|\| app` (`App.svelte`). Machines → Projects → Project; top bar `--p-top` 48 px + safe area; bottom nav `--p-nav` 56 px, equal cells, pills 48×26; console chips 30 px in a 44 px strip with state dot and no ✕ (close from the project menu or a long press); a 32 px question bar over the terminal while the agent waits; a 26 px status line over the key bar, hidden while typing (its frame keeps its height while the chunk loads); key bar `--p-keys`; rows `--p-row` 52 px with 1 px `--surface-container` dividers (`PhoneMachines`, `PhoneProjects`, `AgentsList`, `Alerts`); the `NeedsYouCard` on the Machines home; dense 36 px Files tree; editor bar 48 px with the Save button; FAB 48 px; shell height `--vh` from `keyboard.ts`; bottom sheets with 48 px options. |
| 761–999 px | Narrow desktop | Left panel 296 px (no resize handle) or its 52 px rail, same rows; no review panel; `.segmented.modes` row (Terminal + views) replaces the console; `Sheet dialog` centered. |
| ≥ 1000 px | Wide | `wideQuery`. Left panel 296 px (240–420) or its 52 px rail, review default 540 px (≥ 360), console ≥ 320 px, 6 px handles, drag or arrow keys, widths saved (`panels.ts`; keys `hydro.leftWidth`, `hydro.panelWidth`), the rail per width class (`hydro.sidebar.wide`/`.half`). Clicking the active review tab collapses it to a 52 px rail with 18 px icons and 10 px labels on one line (Archivos, Cambios, Historial, PRs are never clipped); collapsed by default when unset (phase 10 L13). Files open as centre tabs (phase 11 S1), one strip with consoles (phase 18 T4b). |
| Panel containers | — | Views get `compact={rightWidth < 760}`; `MarkdownView` `@container (max-width: 760px)`; `Files` switches tree ↔ editor by container query, while touch sizes use the media query (phase 18 T4c). |

## 7. Brand mark — "Chorro de salida" (brand 14)

Chosen artboard `design/hydro-brand/14-chorro-de-salida.html` (`design/hydro-brand/handoffs.json`: `chosen`,
`implemented`): type into a water-blue hydrant whose nozzle outputs terminal lines (phase 13 L31). Colors: tile
gradient `#00497d` → `#003258`, glyph gradient `#d1e4ff` → `#9ecaff` (`apps/desktop/icons-src/hydro-24.svg`).

| Source (`apps/desktop/icons-src/`) | Size / role |
|---|---|
| `hydro.svg` | 512 master on the tile (1024 px canvas); used from 48 px up |
| `hydro-24.svg` | 24 master: 24, 30, 32 px (taskbar) |
| `hydro-16.svg` | Hand-tuned 16 master: 16 px, tray, title bar, favicon |
| `android-foreground.svg` / `android-background.svg` | Adaptive icon, 108 dp canvas, glyph 60 dp inside the 66 dp safe zone |
| `android-legacy-square.svg` / `android-legacy-round.svg` | Pre-API 26 `ic_launcher` / `ic_launcher_round` |
| `icons.json` | `tauri icon` config (`bg_color` `#00497d`) |

`npm run icons` (`apps/desktop/package.json:7`; `apps/mobile` runs `../desktop/scripts/icons.mjs`) runs `tauri icon`,
then rebuilds `icon.ico` as 16 (16 master), 24/32 (24 master), 48/64/256 (512 master)
(`apps/desktop/scripts/icons.mjs:44-64`), and in `apps/mobile` the legacy mipmaps at 48/72/96/144/192 px
(`:66-75`). Android notification small icon: `apps/mobile/src-tauri/gen/android/app/src/main/res/drawable/ic_stat_hydro.xml`
(24 px silhouette, phase 13 L32).

In the UI: `i-hydro` symbol (24 master) in a 32 px `.logo` tile on drawer/phone header/sign-in
(`App.svelte`); a 22 px tile in the left panel's brand row (`Sidebar.svelte`, the desktop title bar's left end);
`ui/public/favicon.svg` (copy of the 16 master).

## 8. Budget measurement

Budget: first-load JS ≤ **145.20 KiB gzip** (phase 16 L26 raised it; 120.40 was the phase 13 L35 limit); 121.07 KiB
used after the SamDev merge, about 24 KiB of headroom. The rule stands: new UI goes in a lazy chunk, whose `{#await}`
carries a `{:catch}` (`ui/tests/lazyChunks.test.ts`, phase 18 L8). First
load = the entry
script plus its `modulepreload` chunks listed in `ui/dist/index.html` (today `index-*.js`, `disclose-version-*.js`,
`xterm-*.js`). After `npm run build -w ui` (writes the gitignored `ui/dist`), measure with the
single canonical method: the node one-liner in `../../hydro-architecture/references/build-and-test.md` (each JS file
`ui/dist/index.html` references, gzipped at the default level 6, summed; it reproduces the logged 120.372 KiB,
phase 13 L35). Compare deltas measured the same way (the base commit's build against yours); budget 145.20 KiB. The
phase Logs report the result in KiB.

## 9. Markdown preview safety (`ui/src/lib/markdown.ts`)

- Output is escaped text plus known tags only; raw HTML shows as text (`:1-10`).
- Links: `http:`, `https:`, `mailto:`; images: `http:`, `https:` (`:15-16`); other schemes, protocol-relative URLs and
  control characters refused; relative paths resolve inside the project, never above it (`:21-26`).
- External links `target="_blank" rel="noopener noreferrer"` (`:282`); images `loading="lazy"
  referrerpolicy="no-referrer"` (`:474`); heading ids `md-…` (`:19`).
- Linear-time scanning: no backtracking regexes (phase 13 L14 DoS fix). Tests: `ui/tests/markdown.test.ts`.

## 10. Design workflow

New screens start as a gentle-design canvas in `design/<slug>/` (`design.json`: title, brief, artboards with
tradeoffs; `handoffs.json` records the chosen one). Artboards are specs, not code: rebuild them with `app.css` tokens
and existing components; never paste artboard HTML/CSS. Record the user's pick in the phase Log.
