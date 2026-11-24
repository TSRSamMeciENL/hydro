# Hydro design reference — tokens, components, icons, breakpoints, brand

Every value below is copied from the code at the cited `path:line`. If the code changes, the code wins; update this file.

## 1. Tokens (`ui/src/app.css:3-51`)

### Color roles

| Token | Value | Line | Use |
|---|---|---|---|
| `--primary` | `#9ecaff` | 4 | Accent text, links, `code`, focus ring, active tab underline, filled button |
| `--on-primary` | `#003258` | 5 | Text/icons on `--primary` |
| `--primary-container` | `#00497d` | 6 | FAB, key-bar ⌨ key, logo tile start |
| `--on-primary-container` | `#d1e4ff` | 7 | Text/icons on `--primary-container` |
| `--secondary-container` | `#3b4858` | 8 | Selected nav item, `.segmented .on`, tonal button, active rail/nav pill |
| `--on-secondary-container` | `#d7e3f8` | 9 | Text on `--secondary-container` |
| `--surface` | `#111418` | 10 | Page background, inputs |
| `--surface-lowest` | `#0b0e12` | 11 | Console card (`.viewport.card`, `App.svelte:1227`) |
| `--surface-low` | `#191c20` | 12 | Drawer, review panel, sheets, title bar, login card |
| `--surface-container` | `#1d2024` | 13 | `.list-card`, `select`, key bar, phone bottom nav, Markdown code |
| `--surface-high` | `#272a2f` | 14 | Default `button`, machine cards, Ask dialog |
| `--surface-highest` | `#32353a` | 15 | Toasts, idle/starting chips, key-bar keys, tooltips |
| `--on-surface` | `#e1e2e8` | 16 | Body text |
| `--on-surface-variant` | `#c3c7cf` | 17 | Secondary text, icon buttons |
| `--outline` | `#8d9199` | 18 | Ghost buttons, outlined/segmented borders, grip, starting dot |
| `--outline-variant` | `#43474e` | 19 | Dividers, input/chip borders, idle dot |

### Agent state, diff and interaction

| Token | Value | Line | Use |
|---|---|---|---|
| `--working` | `#9ecaff` | 20 | Working dot/ring/chip text (pulses) |
| `--waiting` | `#ffb951` | 21 | "Needs you": dot, ring, badge, banner buttons, `.st.mod`, `.note` |
| `--waiting-container` | `#4a3400` | 22 | Waiting chip and banner background |
| `--on-waiting-container` | `#ffddb3` | 23 | Text on waiting container |
| `--done` | `#7ddb9a` | 24 | Done dot/ring/chip, online machine, `.st.new` |
| `--done-container` | `#00391c` | 25 | Done chip background |
| `--error` | `#ffb4ab` | 26 | Errors, `.st.del/.conflict`, danger hover, Ask danger button |
| `--add-bg` / `--add-fg` | `rgba(46, 160, 67, 0.16)` / `#7ddb9a` | 27-28 | Diff added line / `+` count |
| `--del-bg` / `--del-fg` | `rgba(248, 81, 73, 0.16)` / `#ffb4ab` | 29-30 | Diff removed line / `−` count |
| `--hover` | `rgba(225, 226, 232, 0.08)` | 31 | Hover state layer (`button:hover` inset shadow, `:61`) |
| `--pressed` | `rgba(225, 226, 232, 0.12)` | 32 | Pressed state layer (`:62`) |

### Shape and type

| Token | Value | Line |
|---|---|---|
| `--r-xs` | `4px` | 33 |
| `--r-sm` | `8px` | 34 |
| `--r-md` | `12px` | 35 |
| `--r-lg` | `16px` | 36 |
| `--r-xl` | `28px` | 37 |
| `--r-full` | `999px` | 38 |
| `--font` | `"Segoe UI Variable Text", "Segoe UI", Roboto, system-ui, -apple-system, sans-serif` | 39 |
| `--mono` | `"Cascadia Code", "Cascadia Mono", "JetBrains Mono", Consolas, ui-monospace, Menlo, monospace` | 40 |
| `.chrome { --bar }` | `36px` (desktop title bar height) | 57 |

Legacy aliases for the review views, do not use in new code (`:41-48`): `--bg`→`--surface`, `--panel`→`--surface-low`,
`--line`→`--surface-high`, `--text`→`--on-surface`, `--muted`→`--outline`, `--accent`→`--primary`,
`--danger`→`--error`.

Base: `color-scheme: dark; font: 14px/20px var(--font)` (`:49-50`).

Type classes (`:76-81`): `.label-s` 11/16 500 +0.04em; `.label-m` 12/16 500; `.label-l` 14/20 500; `.title-m` 16/24
600; `.title-l` 22/28 500; `.on-variant` = `--on-surface-variant`.

### Spacing and elevation (no tokens)

There are no spacing or elevation tokens. Follow the 4 px grid already used (4/8/12/16/20/24 px paddings and gaps).
Elevation is tonal (surface levels) plus these existing shadows — reuse them, do not invent new ones:

| Shadow | Where |
|---|---|
| `0 8px 24px rgba(0, 0, 0, 0.5)` | Centered dialogs (`Sheet.svelte:47`, `Ask.svelte:45`) |
| `0 4px 12px rgba(0, 0, 0, 0.4)` | Toasts (`Toasts.svelte:22`) |
| `0 4px 10px rgba(0, 0, 0, 0.35)` | Phone FAB (`App.svelte:1294`) |
| `0 2px 6px rgba(0, 0, 0, 0.4)` | Resize tooltip (`App.svelte:1192`) |

Scrims: sheets `rgba(0, 0, 0, 0.45)` (`Sheet.svelte:36`), Ask `rgba(0, 0, 0, 0.5)` (`Ask.svelte:43`).
z-index: sheet 30/31, Ask 40/41, title bar 40, toasts 50.

### Raw colors that already exist (allowed exceptions, do not spread)

| Value | Where | Why |
|---|---|---|
| `#2a1800` | `.app-badge.waiting` (`app.css:122`), banner/mini `.reply` (`App.svelte:1224,1293`) | Text on amber |
| `#3a1d26` | `.alert` (`app.css:142`), `div.error` (`App.svelte:1220`) | Error surface |
| `rgba(158, 202, 255, 0.14)` | `.chip.working` (`app.css:94`) | Tinted working chip |
| `rgba(255, 185, 81, …)` | phone waiting mini card (`App.svelte:1291`) | Amber tint |
| `#003258` | logo tile gradient end (`App.svelte:1161`, `TitleBar.svelte:38`) | Brand tile |
| `#c42b1c` / `#fff` | title bar Close hover (`TitleBar.svelte:44`) | Windows close convention |
| `var(--on-error, #690005)` | Ask danger button text (`Ask.svelte:49`) | `--on-error` is not defined in `:root` |
| Agent/file icon fills | `Sprite.svelte:56-72`, `fileIcons.ts:4-19` | Third-party brand colors |

## 2. Base elements and CSS components (`ui/src/app.css`)

| Class / element | Line | Notes |
|---|---|---|
| `:focus-visible` | 59 | 2 px `--primary` outline, offset 2 px — keep |
| `button` | 60-66 | `--surface-high`, `--r-sm`, 6×10 px; `.ghost`, `.danger` (hover red) |
| `input`, `select` | 67-68, 129-130 | Border `--outline-variant`, focus `--primary`; `select` 32 px high |
| `a.button` | 71 | Link styled as a button |
| `@keyframes pulse` / reduced motion | 72-73 | Reduced motion disables all animation/transition |
| `.btn` + `.filled/.tonal/.text/.outlined/.sm` | 84-89 | 40 px pill (`.sm` 32 px) |
| `.icon-btn` / `.sm` | 90-91 | 40 / 32 px round, `--on-surface-variant` |
| `.chip` / `.chip.status` + state | 92-97 | 28 px (status 24 px, full radius) |
| `.dot` + state + `.error` | 98-104 | 8 px; only `working` pulses |
| `.agent-ring` + state | 105-110 | 2 px ring around an icon; `working` pulses, no idle ring |
| `.nav-item` / `.compact` / `.active` | 111-116 | 56 px (48 compact) pill row with `.text b` + `span` |
| `.segmented` | 117-120 | 32 px, outlined, `button.on` = secondary container |
| `.app-badge` / `.waiting` | 121-122 | Count badge on icons |
| WSL badge (`::after`) | 123-130 | "WSL" chip, CSS only: `.tab.wsl` (a console with `Console.wsl`) and `.nav-item`/`.proj` whose `title` (the cwd) starts with `\\wsl.localhost\` or `\\wsl$\` (either slash, any case; `::after` on every badge selector; phase 16 L26) |
| `.placeholder` | 128 | Centered empty state |
| `.switch[aria-checked]` | 131-134 | 36×20 toggle; use `role="switch"` |
| `.list-card` | 135 | `--r-md` on `--surface-container` |
| `.st` + `.mod/.new/.del/.conflict` | 136-139 | Git status letter (mono 11 px) |
| `.plus` / `.minus` | 140-141 | Diff counts |
| `.alert`, `.note` | 142-143 | Error box / amber note |
| `.login` | 146-149 | Sign-in card, `--r-xl` |

## 3. Svelte components

| Component | Props | Behaviour |
|---|---|---|
| `ui/src/lib/Sheet.svelte` | `title: string`, `onclose()`, `dialog?=false`, `large?=false`, `children` (`:9-15`) | Bottom sheet over scrim, max 80dvh, top radius 28 (`:38`). `dialog`: 85dvh sheet on phone; ≥761 px centered `min(640px, 100vw-48px)` × `min(640px, 100dvh-96px)` with ✕ (`:46-51`); `large`: `min(960px, 92vw)` × `min(720px, 88dvh)` (`:48`). Escape/scrim close; focuses itself on mount. Used for machine/project menus, Open files, Open project (`dialog`), Settings (`dialog large`) (`App.svelte:771,1036,1048`). |
| `ui/src/lib/dialog.ts` `ask(q)` | `{title, message, confirm?="OK", danger?=false}` → `Promise<boolean>` (`ask.ts:15-23`) | Mounts lazy `Ask.svelte` on first use (`dialog.ts:8-16`); one dialog at a time (newer cancels older); Escape cancels, Enter confirms (`ask.ts:34`); shared question texts `forgetMachine`, `deleteSpace`, `disconnect` (`dialog.ts:24-43`). |
| `ui/src/lib/ConsoleKind.svelte` | — (`open(name, cwd, distro)` from `consoleKind.ts`) | Windows or WSL for a new console; lazy (in the `dialog.ts` chunk). Scrim + `min(420px, 100vw-48px)` dialog, `--surface-high`, `--r-xl`; two 64 px options ("Windows console", "WSL console" + badge), Cancel `.btn.text`; Escape caught in the capture phase; restores focus. |
| `ui/src/lib/Ask.svelte` | — (listens via `onAsk`) | `role="alertdialog"`, 420 px, `--surface-high`, `--r-xl`; Cancel `.btn.text` + confirm `.btn.filled` (`.danger` → `--error`); restores focus (`:19-25`). |
| `ui/src/lib/Icon.svelte` | `name`, `size?: 16\|18\|20\|24 = 20`, `label?` (`:3`) | `<svg><use href="#name">`; with `label` → `role="img"` + `aria-label`, else `aria-hidden`. |
| `ui/src/lib/AgentIcon.svelte` | `kind`, `label`, `state?: AgentState \| "done"`, `size? = 18` (`:8-13`) | Icon from `agentIcon(kind)` inside `.agent-ring <state>`; accessible label "`<label>`, `<words>`" (`:16`). |
| `ui/src/lib/Toasts.svelte` | `toasts`, `phone`, `onopen(t)`, `ondismiss(id)` (`:5`) | Lazy (`App.svelte:59,1042`); bottom-center 560 px, 96 px from bottom on phone; `aria-live="polite"`. Shown only when `showsToast` allows (`App.svelte:501`); never inside the desktop app (phase 11 S2). |
| `ui/src/lib/TitleBar.svelte` | `error: string \| null`, `children?` (`:10`) | Lazy, desktop app only; 36 px frameless bar: 16 px mark + "Hydro" + connection dot, tabs, min/max/close (close hides to tray); `data-tauri-drag-region="deep"`. |
| `ui/src/lib/MarkdownView.svelte` | `source`, `path`, `onopen(path)` (`:5`) | Lazy from `Viewer.svelte:55`; `{@html renderMarkdown(...)}`; `data-path` links open project files, `data-anchor` scrolls. Code/Preview toggle saved in `hydro.markdown`; default Preview on touch or ≤760 px (`Viewer.svelte:43`). |
| `ui/src/lib/Sprite.svelte` | — | Mounted once (`App.svelte:697`). |
| `ui/src/lib/Settings.svelte` | `token, owner, phone, machine, spaces, panels, app, push, onreset, ondisconnect…` (`:6-30`) | Large modal on desktop, a page on phones. |

Helpers: `agentLook(state)` / `waitingText(agent)` (`agentState.ts:11-18`); `agentIcon(kind)` (`icons.ts:7-10`);
`fileIcon(path, dir)` (`fileIcons.ts:55-61`); `machineIcon(m)` → `i-cpu` for Linux, else `i-terminal`
(`machines.ts:77-79`).

## 4. Agent states

| State | Label / words (`agentState.ts:3-8`) | Chip | Dot | Ring |
|---|---|---|---|---|
| `working` | Working / working | tinted blue, `--working` (`app.css:94`) | `--working`, pulse 1.4 s | `--working`, pulse |
| `waiting` | **Needs you** / waiting for you | `--waiting-container` / `--on-waiting-container` | `--waiting` | `--waiting` |
| `starting` | Starting / starting | `--surface-highest` / variant | `--outline` | `--outline-variant`, static |
| `idle` | Idle / idle | `--surface-highest` / variant | `--outline-variant` | none |
| `done` (UI only, `AgentIcon`) | "done" | `--done-container` / `--done` | `--done` | `--done` |

Waiting banner: `--waiting-container` row with the agent's question (`waitingText`), Reply on `--waiting`
(`App.svelte:1221-1225`). Phone header shows a `chip status waiting` "Needs you" button (`App.svelte:723`).

## 5. Icon symbols

All are 24×24 viewBox; UI glyphs are 2 px round strokes in `currentColor`.

- **First load — `ui/src/lib/Sprite.svelte`** (`:13-72`): `i-hydro` (filled brand mark), `i-terminal`, `i-diff`, `i-pr`,
  `i-history`, `i-files`, `i-cpu`, `i-agent`, `i-tune`, `i-add`, `i-close`, `i-more`, `i-keyboard`, `i-bell`,
  `i-back`, `i-chev`, `i-home`; agents `a-pi`, `a-claude`, `a-codex`, `a-opencode`, `a-gemini` (uses gradient
  `#hy-gem`, `:10`), `a-aider`; files `f-folder`, `f-git`, `f-file`.
- **Lazy sprite — `ui/public/sprite-lazy.svg`** (fetched in `App.svelte:678`, silent on failure): `i-branch`, `i-check`,
  `i-link`, `i-comment`, `i-upload`, `i-split`, `i-search`. A view that renders before this fetch completes must
  not depend on these.
- **File types — `ui/src/lib/fileIcons.ts`** (inserted on import, `:21-23`; App imports it with the first file tab,
  `App.svelte:399`): `f-ts`, `f-js`, `f-rs`, `f-py`, `f-go`, `f-md`, `f-json`, `f-css`, `f-html`, `f-toml`, `f-yaml`,
  `f-sh`, `f-vue`, `f-svelte`, `f-lock`, `f-folder-src`. Names win over extensions (`NAMES`, `:26-34`); unknown →
  `f-file`. Tests: `ui/tests/icons.test.ts`.

## 6. Breakpoint behaviours

| Width | Mode | Behaviour (evidence) |
|---|---|---|
| ≤ 760 px, or Android app | Phone | `phone = narrowScreen \|\| app` (`App.svelte:108,122`). Machines → Projects → Project; top bar 56 px (`:1263`); bottom nav 4 items with pills 64×32 (`:1295-1301`); key bar 36 px chips (`:1232-1234`, also on `pointer: coarse` `:1258`); FAB (`:1294`); shell height `--vh` from `keyboard.ts` (`:1262`); bottom sheets. |
| 761–999 px | Narrow desktop | Drawer 240 px, padding 8, nav items 48 px (`:1254-1257`); no review panel; `.segmented.modes` row (Terminal + views) replaces the console (`:951-959`); `Sheet dialog` centered (`Sheet.svelte:46`). |
| ≥ 1000 px | Wide | `wideQuery` (`App.svelte:107`). Drawer default 272 px (220–400), review default 540 px (≥ 360), console ≥ 320 px, 6 px handles, drag or arrow keys, widths saved (`panels.ts:8-15`; keys `hydro.leftWidth`, `hydro.panelWidth`). Clicking the active review tab collapses it to a 46 px rail with 18 px icons and 10 px labels (`panels.ts:13-14`, `App.svelte:1241-1243`); collapsed by default when unset (phase 10 L13). Files open as center tabs (phase 11 S1). |
| Panel containers | — | Views get `compact={rightWidth < 760}` (`App.svelte:1022`); `MarkdownView` `@container (max-width: 760px)` (`:58`). |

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

In the UI: `i-hydro` symbol (24 master, `Sprite.svelte:12-13`) in a 32 px `.logo` tile on drawer/phone header/sign-in
(`App.svelte:833,889,1161`); 16 px path inlined in `TitleBar.svelte:25` on a 22 px tile (`:38`);
`ui/public/favicon.svg` (copy of the 16 master).

## 8. Budget measurement

Budget: first-load JS ≤ **121.00 KiB gzip** (phase 16 L26 raised it; 120.40 was the phase 13 L35 limit); 120.401 KiB
used after phase 16 slice C (L26), about 0.6 KiB of headroom. The rule stands: new UI goes in a lazy chunk. First
load = the entry
script plus its `modulepreload` chunks listed in `ui/dist/index.html` (today `index-*.js`, `disclose-version-*.js`,
`xterm-*.js`). After `npm run build -w ui` (writes the gitignored `ui/dist`), measure with the
single canonical method: the node one-liner in `../../hydro-architecture/references/build-and-test.md` (each JS file
`ui/dist/index.html` references, gzipped at the default level 6, summed; it reproduces the logged 120.372 KiB,
phase 13 L35). Compare deltas measured the same way (the base commit's build against yours); budget 121.00 KiB. The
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
