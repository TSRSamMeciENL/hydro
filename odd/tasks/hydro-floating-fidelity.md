# hydro-floating — fidelity audit (T11, L6)

Audit of HEAD b13ccb1 against design/hydro-floating artboards (screenshots app vs mockup at 1440x900, 960x800,
390x844). Verdict: S1 unmet (icons and component look), S8 partly met (fixed rows/filter in 409a339; headers still
40 vs 44), S5 met except the desktop banner shape, S13 met. Mockup icon set = the `<symbol id="i-…">` blocks embedded
in every artboard HTML (24 viewBox, fill none, stroke currentColor, stroke-width 1.6, round caps/joins).

Decisions already taken (do not reopen): the Tauri window keeps S14 (left panel to the top edge; outer gutter only in
the browser/layout margins as in 409a339); the phone project keeps its 5 tabs (Historial stays, 409a339 makes them
fit); Files keeps every existing action — the ones the mockup does not show in the header move into its ⋯ menu.

## Symbols: app id → mockup path data

| App id (where) | Becomes | Path data |
|---|---|---|
| `i-files` (right rail, phone tab, Ajustes) | stacked squares | `<rect x="8" y="8" width="13" height="13" rx="2"/><path d="M4 16V5a2 2 0 0 1 2-2h11"/>` |
| `i-diff` | compare | `<circle cx="18" cy="18" r="3"/><circle cx="6" cy="6" r="3"/><path d="M13 6h3a2 2 0 0 1 2 2v7M11 18H8a2 2 0 0 1-2-2V9"/>` |
| `i-pr` | pr | `<circle cx="18" cy="18" r="3"/><circle cx="6" cy="6" r="3"/><path d="M13 6h3a2 2 0 0 1 2 2v7M6 9v12"/>` |
| `i-merge` (new) | merge | `<circle cx="18" cy="18" r="3"/><circle cx="6" cy="6" r="3"/><path d="M6 21V9a9 9 0 0 0 9 9"/>` |
| `i-history` | history | `<path d="M3 12a9 9 0 1 0 3-6.7L3 8"/><path d="M3 3v5h5M12 7v5l4 2"/>` |
| `i-tune` | vertical sliders | `M4 21v-7M4 10V3M12 21v-9M12 8V3M20 21v-5M20 12V3M1 14h6M9 8h6M17 16h6` |
| `i-agent` (phone nav/tabs, NewMenu, Ajustes) | bot | `<rect x="4" y="8" width="16" height="12" rx="2"/><path d="M12 8V4H8M2 14h2M20 14h2M9 13v2M15 13v2"/>` |
| `i-home` (phone "Equipos") | monitor | `<rect x="2" y="3" width="20" height="14" rx="2"/><path d="M8 21h8M12 17v4"/>` |
| `i-phone` (new) | phone | `<rect x="6" y="2" width="12" height="20" rx="2"/><path d="M11 18h2"/>` |
| `i-bell` | bell | `M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9` + `M10.3 21a1.9 1.9 0 0 0 3.4 0` |
| `i-terminal` | prompt, no box | `m4 17 6-5-6-5M12 19h8` |
| `i-cpu` | cpu | `<rect x="5" y="5" width="14" height="14" rx="2"/><rect x="9" y="9" width="6" height="6"/><path d="M9 2v3M15 2v3M9 19v3M15 19v3M2 9h3M2 15h3M19 9h3M19 15h3"/>` |
| `i-branch` | branch | `<path d="M6 3v12"/><circle cx="18" cy="6" r="3"/><circle cx="6" cy="18" r="3"/><path d="M18 9a9 9 0 0 1-9 9"/>` |
| `i-more` | horizontal dots desktop; `i-more-v` vertical on the phone top bar | `M5 12h.01M12 12h.01M19 12h.01` / `M12 5h.01M12 12h.01M12 19h.01`, both `stroke-width="3"` |
| `i-attach` | clip | `m21 11-8.6 8.6a5.7 5.7 0 0 1-8-8L13 3a3.8 3.8 0 0 1 5.4 5.4l-8.6 8.6a1.9 1.9 0 0 1-2.7-2.7L15 6.5` |
| `i-comment` | comment | `M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z` |
| `i-upload` | upload | `M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4M17 8l-5-5-5 5M12 3v12` |
| `i-split` | split | `<rect x="3" y="3" width="18" height="18" rx="2"/><path d="M12 3v18"/>` |
| `i-keyboard` | keyboard | `<rect x="2" y="5" width="20" height="14" rx="2"/><path d="M6 9h.01M10 9h.01M14 9h.01M18 9h.01M7 15h10"/>` |
| `i-file-add` | file-plus | `<path d="M14 3H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9z"/><path d="M14 3v6h6M12 12v6M9 15h6"/>` |
| `i-folder-add`; Drawer "Abrir proyecto" (`i-add`) | folder-plus | folder path + `<path d="M12 10v6M9 13h6"/>` |
| `i-trash` | trash | `M3 6h18M8 6V4h8v2M19 6l-1 14H6L5 6` (`i-edit`: keep shape, stroke 1.6) |
| tree `f-folder`/`f-folder-src` (filled colours) | `i-folder`, `i-folder-open` when expanded | `M4 20h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.7-.9l-.8-1.2A2 2 0 0 0 7.9 3H4a2 2 0 0 0-2 2v13c0 1.1.9 2 2 2Z` |
| tree/tab/breadcrumb `f-*` badges, `f-file` | `i-file-code` (.rs .ts .svelte .js …), `i-file-text` (.md), `i-file-cog` (.toml .json .yml), `i-file` | base `M14 3H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9z` + `M14 3v6h6`; code adds `M10 13l-2 2 2 2M14 13l2 2-2 2`; text adds `M8 13h8M8 17h5`; cog adds `<circle cx="12" cy="15" r="2"/>` |
| tree chevron text `▸`/`▾` | `i-chev-r`/`i-chev-d` 12 px, `--outline` | `m9 6 6 6-6 6` / `m6 9 6 6 6-6` |
| collapse button (inline arrow icon) | `i-panel-l`; right rail foot gets `i-panel-r` toggle | `<rect x="3" y="3" width="18" height="18" rx="2"/><path d="M9 3v18"/>` (right `M15 3v18`) |
| Changes reload text `↻` | `i-refresh` | `M21 12a9 9 0 1 1-3-6.7L21 8` + `M21 3v5h-5` |
| (new) | `i-save`, `i-eye`, `i-link`, `i-qr`, `i-power`, `i-key`, `i-wifi`, `i-dl` | copy from any artboard's `<symbol>` |

Already matching: add, close, back, chev, check, search, external, download, folder-open.
Icon.svelte must accept sizes 12, 13, 14, 15, 17 too.

## Icon sizes (mockup)
Brand logo 18 px tile (gradient tile like apps/desktop/icons-src/hydro-24.svg); collapse 16; section action 15 in a
24 px button; tab icon 15, agent tile 16, close 13, "+" 15 in 24x24; title search 14; Files header actions 15; tree
chevron 12, file icon 15; right rail 17 in 32 px buttons; footer buttons 15; agent tile in the drawer 20; phone nav 20;
phone tabs 15; phone top-bar menu `i-more-v` 20; key bar 16.

## Style (mockup → app)
- App.svelte: review `.panel` must be `display:flex; flex-direction:column` (Files footer floats mid-panel today).
  Phone nav: height 64, background `rgba(11,14,18,.85)`, label 11.5/400 `--outline`, active pill 52x28 `--row-on` with
  `--primary` icon; nav icons i-monitor/i-bot/i-bell/i-tune; phone background shows the glow backdrop. Right rail:
  count badges (Cambios N `--primary`, PRs neutral) and the `i-panel-r` toggle at the bottom.
- Sidebar.svelte: brand row 44 px, gap 9, padding `0 8 0 14`.
- Drawer.svelte: section header 28 px, `600 10.5px` UI font uppercase letter-spacing .06, padding `0 10 0 14`, count
  mono `--outline`, "1 te necesita" right aligned, no dot. Filter field: 30 px, r 8, bg `rgba(11,14,18,.35)`,
  `--panel-line` border, "Ctrl K" key hint. Project tile 18x18, one uppercase letter `700 11px`, tone palette
  t-a…t-e; active row `--row-on` with a 2 px bar. Branch text 11 mono. Agent rows padding `6 10 6 12`, r 4, 20 px tile,
  name 13/400, state chip pill (20 px, full radius, 600 11px; idle = inset `--outline-variant` ring), second line UI
  font 12/18. Footer: two bordered `.btn` (32 px, r 8, bg `rgba(39,42,47,.5)`, 13/400) "Procesos" "Ajustes", no count.
- TabStrip.svelte: tabs are 30 px pills, r 8, 13 px `--outline`; active `rgba(39,42,47,.75)` + inset 1 px
  `--panel-line`; close hidden until hover/active; no project name after the title; transparent row (no
  `--surface-low` band). Go-to-file 260x28, r 8, bg `rgba(11,14,18,.35)`, 12.5 px, "Ctrl P" hint.
- Files.svelte: header 44 px = `i-folder` 15 + project name 600 13.5 + file-plus, folder-plus, ⋯ (the rest of today's
  header actions go into that ⋯ menu); 30 px search field like the drawer; no indent guides, indent 14 px/level;
  no folder change dots, no file-size column; footer 34 px: `i-branch` 13 + branch + "N cambios" (mono 11.5).
- Changes.svelte: 44 px header `i-diff` + "Cambios" + count badge + `i-refresh` + `i-more`; drop the "Rama/Cambios"
  summary box and the mono section label; outline file icons; footer branch + `+N −N` totals.
- History.svelte: 44 px header `i-history` "Historial" + "Rama actual / Todas" `.seg`; commit rows with an 18 px agent
  tile instead of the line-and-circles graph.
- PRs (Pulls.svelte): 44 px header `i-pr` "Pull requests" + `i-external`; Abiertos/Cerrados/Todos `.seg`; rows with
  state-coloured `i-pr`/`i-merge` and state chips.
- WaitingBanner.svelte: full-width strip, padding `10 14`, gradient `rgba(201,182,255,.12→.03)`, bottom border
  `--waiting-line`, inset 3 px `--waiting` bar; 13 px UI font "**<Agente> necesita una decisión**" in violet + 12 px
  second line; ghost "Descartar" + round `.btn.warn` "Responder".
- NewMenu.svelte: bg `--surface-container`, `--panel-line` border, r 12, `--shadow-dialog`, padding 4-6; items 30-32 px,
  r 8, 13 px, `--hover`.
- Settings.svelte (desktop dialog): left navigation column with icon rows (General i-tune, Consolas y agentes
  i-terminal, Equipos y dispositivos i-monitor, Actualizaciones i-dl), not top tabs; subtitles UI font 12 `--outline`;
  section labels like the drawer's.
- Sheet.svelte: title row padding `14 12 12 18`, `600 15px/22px` with an 18 px icon.
- app.css: `.btn` 30 px, r 8, `--panel-line` border, bg `rgba(39,42,47,.5)`, weight 400; `.btn.outlined` neutral;
  `.chip` 20 px, full radius, weight 600, `.chip.idle` inset `--outline-variant` ring; active `.nav-item` `--row-on`;
  `.segmented` → one pill (padding 2, `--panel-line` border, r 8), 24 px buttons r 6, selected `--surface-high`;
  `.app-badge` 600 10.5 mono full radius; inputs 32 px, r 8, `--panel-line`, bg `rgba(11,14,18,.45)`; `.switch` 34x20
  no border, 14 px knob; base text 13/18.
- PhoneProject.svelte: tab text 12, gap 6; Revisión list as 12 px-radius cards.
