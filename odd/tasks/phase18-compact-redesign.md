# Phase 18 — Compact redesign (desktop and phone) and a VS Code-like editor

Implements the approved design `design/hydro-compact/` (artboards 03, 06, 07, 08, 05 for tokens) on branch
`feat/compact-redesign`, from master after phases 16–17. Constraint (AGENTS.md rule 6): first-load JS <= 121.00 KiB gzip.

## Specs

- S1. «quiero que me des el rediseño de la app basate en esto [una captura de herdr personalizado] ... tiene controles
  compactos, ademas mejor la distribucion en movile tambien» — the whole app, desktop and phone, in the compact language
  of `design/hydro-compact` (rows ~26 px, 1 px lines, monospace chrome labels, same tokens as `ui/src/app.css`).
- S2. «apruebo el diseño 1. el 06 necesito la ultima propuesta esta bien para pc» — desktop = artboard
  `06-desktop-workspace-vscode.html`: compact left sidebar (Windows/WSL groups, branch at the right, agents block),
  console and file tabs in ONE strip, breadcrumbs, framed centre, editor status bar.
- S3. «tengo un cambio en la vista de pc quiero mantener la parte derecha tal cual donde puedas abrir archivos y se
  abran como pestañas ademas de ver el diff y cosas de git y el arbol de archivos» — the right panel keeps today's
  anatomy (Files / Changes / History / PRs; click opens a centre tab), restyled as artboard 07.
- S4. «tambien quiero ver resiseñado el abrir y mldificsr archvioa debe ser como vscode» — open and edit like VS Code,
  as artboards 06 and 08 (preview/pinned tabs, dirty dot, tab menu, gutter, find Ctrl+F, go to line Ctrl+G, status bar,
  diff tabs without stage/commit, Markdown split, quick open Ctrl+P). The editor stays a `<textarea>` (no new dependency).
- S5. «2. en la parte de abajo» — phone: artboard `03-mobile.html`, the project's bottom navigation
  (Consoles · Agents · Review · Files · History), not the top agent switcher of 04.
- S6. «3. no» — NO machine switcher on desktop.
- S7. «4. dialogo estandae» — deleting from the tree confirms with the standard `ask()` dialog (not an inline row).
- S8. «5. primeros 2mb» — a file over 2 MiB opens showing its first 2 MiB (read-only: saving a truncated text would
  destroy the rest; the view says so); needs a capped read in the daemon.
- S9. «6. si siempre editable y se guarda al guardar el boton de guaedar debe estar en mobile poraue ahi no hay ctrl s perp
  igualmente siempre editable» — the editor is always editable (no Edit toggle) on desktop AND phone; Ctrl+S saves on
  desktop; a visible Save button on the phone (no Ctrl+S there). Drafts and the "changed on disk" conflict stay.
- S10. Quick open (Ctrl+P) is part of the approved design: needs a daemon endpoint listing a project's files.
- S11. First-load JS stays <= 121.00 KiB gzip (about 0.1 KiB left now): refactor to lazy chunks first, all new UI lazy.

## Tasks

- [x] T1 (S11) Free first-load budget: move the desktop drawer/sidebar and the phone home into lazy chunks without visual change. UI only. Measure before/after.
- [x] T2 (S8, S10) Daemon: capped read of a file over 2 MiB (read-only marker) and a project file list for quick open, test-first through the HTTP API, Sandbox rules, ignore rules. Risk item 2 (reads) → independent verify.
- [x] T3 (S1) Compact tokens and CSS restyle (density, 1 px lines, monospace chrome, state chips), no markup change.
- [ ] T4 (S2, S3) Desktop shell per 06/07: sidebar groups, one tab strip with preview/pinned/dirty tabs and tab menu, breadcrumbs, right panel restyle.
- [ ] T5 (S4, S7, S9) Editor: always editable, gutter, find, go to line, status bar, phone Save button, Markdown split, delete via ask(), large-file view (needs T2).
- [ ] T6 (S5) Phone per 03: compact bars, bottom navigation, Needs-you card, key bar.
- [ ] T7 (S10) Quick open Ctrl+P UI (needs T2).
- [ ] T8 Docs/skills, full suite (`--no-fail-fast`), independent verify, beta wsl6 (exe + apk), merge.

## Log

- L1 (user, verbatim): «empecemos con la nueva tarea quiero que me des el rediseño de la app basate en esto
  "C:\Users\Francisco Lopez\AppData\Roaming\hydro\attachments\ec776b83-a171-4bbb-bf91-f1b56d00b962\c91b1eae-1000627722.jpg"
  es una version de herdr personalizada si te fijas tiene controlws compactos, ademas mejor la distribucion en movile tambien»
- L2 (user, verbatim, after seeing the design through a Cloudflare tunnel): «tengo un cambio en la vista de pc quiero
  mantener la parte derecha tal cual donde puedas abrir archivos y se abran como pestañas ademas de ver el diff y cosas de
  git y el arbol de archivos, tambien quiero ver resiseñado el abrir y mldificsr archvioa debe ser como vscode»
- L3 (user, verbatim, answering six questions): «apruebo el diseño 1. el 06 necesito la ultima propuesta esta bien para pc
  2. en la parte de abajo 3. no 4. dialogo estandae 5. primeros 2mb 6. si siempre editable y se guarda al guardar el boton
  de guaedar debe estar en mobile poraue ahi no hay ctrl s perp igualmente siempre editable»
- L4 Design: `design/hydro-compact/` 01–08 (01/02 desktop alternatives and 04 phone alternative are NOT chosen; 06, 07, 08, 03
  and 05 are the spec). Artboards were shown through a temporary Cloudflare quick tunnel serving a static gallery
  (the live canvas does not work through it: its event stream is buffered); tunnel and server closed after approval.
  Choices from the artboards' notes: new tokens `--merged`, `--merged-bg`, `--closed-bg`, `--row-on`, `--diff-fill`,
  `--add-word`/`--del-word`, `--waiting-tint`, density tokens (`--row` 26, `--strip` 32, `--status` 24, `--p-top` 48,
  `--p-nav` 56, `--p-row` 52, `--p-keys` 44); new lazy icons i-pin, i-dock, i-edit, i-trash, i-reload, i-download, i-copy,
  i-reveal, i-lock, i-warn, i-binary, i-goto. Not in scope: Monaco/CodeMirror, minimap, IntelliSense, stage/commit buttons,
  model/cost/subagent counts (Hydro has no such data), desktop machine switcher.
- L5 (T2, worker mwvkzoe0-6-a0ub) `GET /api/spaces/{id}/file/view?head=1` returns the first 2 MiB (cut on a UTF-8 boundary) of a text
  file over 2 MiB with `truncated: true`, real `size`, `modified`, `editable: false`; without `head=1` the response is pinned
  unchanged; binary/non-UTF-8 big files stay `too_large`; PUT of the head text stays 413. `GET /api/spaces/{id}/files[?all=1]`
  → `{"files":[…],"truncated"?}` (relative paths, same ignore rules as the tree, `.git` never, links never followed, cap
  20000 files / 5 s; the route ignores the `show_ignored` preference like the tree: the client sends `?all=1`). RED seen
  for both; `files` 19/19, `files_write` 23/23, `files_list` 6/6, `hydro-proto` 3/3. Not run: WSL/9P space, symlink to a
  file, the 5 s limit. Independent verify (Risk item 2) pending.
- L6 (independent verify of `d5b94a7`, read-only, `gentle-ai-verify`) S8 and S10 met, no blockers. head=1: ≤2 MiB, never splits a
  2/3/4-byte character, 3 GiB sparse file answered in ~135 ms, PUT of the head text still 413 and the file byte-identical,
  24 refused-path forms answer identically with and without `head`. files: `.git` never listed (any depth/case), junction
  loops, folder links and file links never followed, list set == recursive tree set with and without `?all=1`, cap exact
  (20 000 whole, 20 001 truncated), 401/200/404 as specified. Advisories (pre-existing, not fixed): `file/view` can read `.git`
  and Hydro's state dir when it lies inside a space (only writes are protected); a NUL after the 8000-byte sniff of a >2 MiB
  file renders as text (read-only); duplicate `head` → 400. Not verified: the 5 s walk limit, WSL/9P, memory with 1 M files.
  The verifier's four regression tests were added (files 21/21, files_list 8/8).
- L7 (T1, worker mwvkzodm-5-bfnl) First-load JS 120.896 → 117.833 KiB (3.17 KiB of 121.00 left): seven pieces of `App.svelte` moved to
  lazy components, chosen by measuring each block (new `Drawer`, `ReviewPanel`, `PhoneMachines`, `PhoneProjects`,
  `PhoneProject`, `WaitingBanner`); first-screen frames (drawer width, panel width, phone shell) stay in App so nothing
  jumps; phone screens and the banner are fetched on mount. No style/feature change. ui 293/293, check 0/0. Before/after
  pixel diff of 23 screen pairs in ego lite against a scratch hydrod: identical except live terminal text/pulsing dots;
  no page errors. Not verified: Android app (tauri.localhost), a phone over Tailscale, the desktop TitleBar, toasts, touch
  typing, project-menu New console/Delete clicks. Found, not fixed: hydrod serves `index.html` with `last-modified`
  and no `cache-control`, so a browser can show a stale UI after an update (candidate for a small daemon fix).
  Could still move if needed: console tabs ~0.9 KiB, key bar ~0.65, resize handles ~0.59, lazy Sheet ~0.4.
  Skills' budget numbers updated (117.833 used).
- L8 (independent verify of `f386c3d`, `gentle-ai-verify`, Risk item 6) S11 met: first-load measured independently, base 120.896 → 117.833 KiB;
  desktop (drawer, review tabs, console tabs, Processes, Settings) and phone (machines → projects → project, menu "New
  console", `history.back()` chain) identical to the base, no page errors; ui 293/293, check 0/0. Blocker B1 (change-caused):
  `{#await loadX() then …}` of the first-screen lazy components had no `{:catch}`, so a failed chunk request (offline, or the
  stale `index.html` served without `cache-control`) left the drawer or the phone project screen blank until a reload.
  Fixed by the parent test-first (`ui/tests/lazyChunks.test.ts`, depth-aware, RED `loadDrawer needs a {:catch}`): the six
  first-screen blocks now end in `{:catch e}{@render chunkFail(e)}` (an alert with the error and a Reload button); first-load
  117.927 KiB, ui 297/297, check 0/0. Not verified by anyone: phone "Delete project" confirm, touch typing and key bar,
  the Tauri TitleBar, toasts, link-a-machine, base phone screenshots; the transient empty drawer while its chunk loads.
- L9 (T3, worker mwvm1gd7-8-3s41, CSS only, `bb2d6f3`) Compact tokens and density in `app.css` and the shell components' styles:
  `--row` 26, `--strip` 32, `--status` 24, `--p-top` 48, `--p-nav` 56, `--p-row` 52, `--p-row-dense` 36, `--p-keys` 44,
  `--hair`, `--waiting-tint`, `--row-on`, `--merged`/`--merged-bg`/`--closed-bg`, `--diff-fill`, `--add-word`/`--del-word`, plus
  `--on-waiting` and `--on-error`; hairlines, monospace chrome labels, hollow-ring idle dot, selected row = fill + 2 px
  accent, dim text switching on hover/selected; touch sizes restored under `(max-width:760px),(pointer:coarse)`. Contrast
  numbers recorded by the worker (idle dot 1.83 → 5.41, input border 1.98 → 5.84). `tokens.test.ts` 3/3 (written after the
  CSS, checked to fail on the base). 18 before/after screens in a real browser; no overflow at 360/390/412/760/761.
  First-load JS 117.833 → 117.827; first-load CSS gzip 5.09 → 5.74 KiB. Needs markup (for T4-T6): avatar chips, branch at
  the right of project rows, Windows/WSL group headings, "PROJECTS +", per-project waiting count, elapsed time on agent
  rows, tab states (preview/pinned/dirty) and tab menu, status line, breadcrumbs, Files tree at `--tree-row`, PR chips with
  `--merged`, editor tokens (`--ed-font`, `--crumb`, `--tree-row`, `--ln-fg`, `--cur-line`, `--guide`, `--sel`, `--hit`),
  toasts restyle, phone "Needs you" card, console chips with state dot, status line above the key bar, dense Files
  tree, Save button; raw colours remain in Devices, FileEditor, Files, LinkMachine, NewSpace, Processes, Pulls, Viewer.
  Not verified: Android safe areas, the real Tauri title bar (now 32 px, was 36), toasts, touch typing, high-DPI.
  Stale: `hydro-design/SKILL.md` still says base 14/20 px (T8).
- L10 (T4a, worker mwvnqnks-a-y7ax) Desktop sidebar and console status line per 06/01: pure helpers `sidebar.ts` (`projectAvatar`, `groupSpaces`
  Windows/WSL-distro groups, `branchLabel`, `spaceBadge`, `elapsedShort`, `changedLabel`; RED 0/9 then 9/9), `Drawer.svelte`
  (PROJECTS +, avatar chip, branch at the right, waiting badge, agents with elapsed time and WSL chip, no machine switcher)
  and lazy `ConsoleStatus.svelte` (branch ±changed, agent state, activity, hooks reporting, machine › project; 24 px
  slot so the terminal never resizes). First-load 117.927 → 118.103 KiB. Browser-checked on a scratch daemon at
  1440/900 px with 7 projects, fake WSL distros, waiting agent. Differences: WSL group heading shows a count (not 06's
  "+ Open a project in <distro>"), the waiting banner stays above the console frame, elapsed time = since the last
  activity report (Hydro has no "working since"), the old project name+path button at the end of the tab strip stays
  (T4b). Not verified: a real WSL distro, the Tauri title bar, "hooks not reporting" look, detached HEAD, chunk-failure alert in the slot.
- L11 (T4c, worker mwvnqpmf-b-nxo6) Right panel internals restyled to 07 with today's anatomy and behaviour: 34 raw colours replaced with tokens
  in 11 components (`tokens.test.ts` extended: no raw hex/rgba in those `<style>` blocks, only black scrims and the QR `#fff`);
  26 px tree rows with git letters, ignored tag, Files foot; Changes branch summary and flat rows; History commit rows;
  PR state chips (colour + word); touch heights moved from the container query to `(max-width:760px),(pointer:coarse)`
  (the desktop panel's default 540 px matched the container query). RED seen. ui 307/307, check 0/0. First-load unchanged
  by this part (lazy). Not done (needs other files or logic): D rows for deleted files (explorer merge + diff target), tree
  inline rename/delete (T5, standard `ask()`), 07's new icons (sprite), rail counts (ReviewPanel), word-level diff,
  centre-tab diffs, HEAD subject line, "Updated every 5 s". `color-mix` needs Chromium 111+ (Android WebView: check on the beta).
  The worker left a stray file in `C:\Users\Public` (removed by the parent) and ran one `rm`/`git stash` inside its scratch repo.
- L12 (T5a, worker mww32qaw-d-a4s2) Editor per 06/08: always editable on desktop and phone (no Edit toggle); Ctrl/Cmd+S saves; on touch a
  40 px Save button enabled only when dirty, plus Revert; overlay gutter with git marks, current-line band, indent guides,
  soft wrap (Alt+Z), Tab through `execCommand` (undo works), find Ctrl+F (case, whole word, "n of m", Enter/Shift+Enter/F3),
  go to line Ctrl+G (`12`, `12:5`), status bar (Ln/Col, indentation, UTF-8/Not UTF-8, LF/CRLF, language, wrap, size, git
  letter), files over 2 MiB open with `head=1` as «Showing the first 2 MiB of N MB — read only» + Download, binary/non-UTF-8
  states per 08, Markdown Code/Split/Preview, `showCrumbs` optional prop on Viewer. Phase 17 guarantees re-checked in a real
  browser (drafts, stale draft → conflict → Reload / Keep mine via `ask()`, Revert ask, dirty-switch ask, CRLF kept).
  `editorTools.ts` 20 tests, tokens 5; RED seen. Typing latency on a 2 MiB file: editor 48 ms median / p95 62, bare textarea
  40 ms (the editor adds ~8–10 ms). First-load 118.103 → 118.043 KiB isolated. Decision needed: syntax colouring is NOT shipped
  in the editor (a transparent textarea over a highlighted `<pre>` would show stale text, lag on scroll, hide IME text, drift
  on wrap errors); the old read-only viewer coloured files up to 400 KiB, so viewing lost its colours (Shiki is now loaded only by
  DiffView). Not done: Compare, dashed unsaved-line bars, ruler ticks, Ctrl+H, "⋯" overflow, "Reveal in Files" from the editor,
  new lazy icons. Not verified: real IME, phone selection handles/keyboard, Android WebView, Tauri, `beforeunload`.
- L13 (T4b, worker mww32548-c-zo5a) One strip for console and file tabs and a breadcrumbs row: lazy `TabStrip.svelte`/`Breadcrumbs.svelte`
  with fixed-height slots and `{:catch}`; preview tabs (single click = italic preview that the next single click replaces;
  double click, "Keep open" or the first edit pins; `preview` optional in `hydro.centerFiles`, old state loads as kept);
  unsaved dot → × on hover; menu (Close, Close others, Close to the right, Copy path, Copy relative path, Reveal in Files,
  Keep open; file tabs only); keyboard (roving tabindex, arrows, Home/End, Delete/Ctrl+W, Shift+F10); overflow list with filter;
  breadcrumbs `machine › project › folders › file`, reveal switching the right panel to Files; `FileTab` passes
  `showCrumbs={false}`. RED seen (centerTabs 6 fail, tabStrip 0/11). Combined tree: ui 345/345, check 0/0, first-load
  117.925 KiB. Browser-checked at 1440/900 px with 15 files and 4 consoles. Not done: git letters on tabs, diff/PR tabs,
  Go to file box, menu entries Open changes/Download/Close saved. Not verified: Tauri title-bar strip, real agents in the list,
  touch typing, Ctrl+W inside the desktop app, the `{:catch}` alerts, high-DPI, Android WebView. Suggestion: drop Viewer's
  "Discard changes?" guard for centre tabs (the dot and the draft cover it); unsaved dots are not restored after reload until
  the file is opened.
- L14 (T5b, worker mww4tukq-e-dsg3) Tree actions in `Files.svelte` per 07/08 with the user's delete decision: inline New file / New folder /
  Rename fields (Enter confirms, Escape and blur cancel, `validName` and the daemon's 409/400 shown under the field),
  delete ALWAYS through the standard `ask()` (with the entry count of a folder), hover icons and a context menu
  (right click, Shift+F10), F2 rename, Delete key, deleted-file rows (struck through, D, pure `withDeleted`), focus after
  delete, a created file opens; rename keeps unsaved text attached (draft moved with its base mtime) and the phone chip
  follows; a confirmed delete drops the drafts (exact JSON keys, `moveDrafts`/`dropDrafts`). RED seen (3 missing exports).
  Fixed on the way: phone overflow (`minmax(0, 1fr)`), a second "Discard changes?" on a dirty phone tab. Tests +11
  (explorer 20, fileEdit, tabStrip). NOT DONE (needs files of other tasks): desktop centre tabs do not follow a rename or
  delete (stale tab; saving it → 409; the unmounting editor can write an orphan draft back after a delete): wire
  `onMoved(m => …moveCenterFiles / close without guard)` in `TabStrip.svelte`, move `App`'s dirty keys, make Viewer/FileEditor
  treat a moved path as the same document and skip the unmount draft write after a confirmed delete (task T4e). Clicking
  a D row does nothing (no diff target yet). Not verified: Android WebView/keyboard, real long-press, Tauri, clipboard
  over plain http, WSL spaces.
- L15 (T6, worker mww4tvqq-f-jc76) Phone per artboard 03: Projects grouped like the desktop sidebar (This computer + one WSL group per
  distro, counts, 2-letter avatars, question/activity/branch line, state chips, waiting rows tinted); lazy `NeedsYouCard`
  on the Machines home (all machines, "N more need you · Agents"); console chips with state dot and NO ✕ (accessible
  name says the state; closing a console moved to the project menu and a long press); question bar above the terminal
  while an agent waits and a 26 px phone status line over the key bar (hidden while typing); Agents tab by machine with
  offline/revoked/unchecked machines reading "agents unknown", WSL badge; Alerts and Settings per 03 (Ignored files
  "saved on <machine>"); header title per section + Link a machine; ⌨ key shows pressed. Fixed: a linked machine's project
  Agents tab used to list that machine's agents under this machine's name. RED 10/23 then 23/23. Combined tree ui 385/385,
  check 0/0, first-load 118.203 KiB isolated (+0.17). Browser checks with two scratch daemons linked through the real
  pairing flow at 360/390/412 px: no overflow. Not built: dense Files tree on the phone (`Files.svelte`, T5b's file: rows 36 px
  + ⋮ 40×36 — still to do), Machines-home grouping by Windows/WSL (WSL belongs to a project, not a machine). Not
  verified: Android app, a real long-press (dispatched `contextmenu`), IME/visualViewport/safe areas, the status
  slot `{:catch}`, "N more" link, a real WSL distro. Seen, not fixed: reloading inside a linked machine's project lands on its
  Projects screen; an offline machine's Projects shows "No projects yet" under the error. The worker's scratch dir was not
  found when the parent went to remove it (its junctions to the repo `node_modules` are gone with it; `node_modules` intact).
- L16 (T7, worker mww663na-h-bnyj) Quick open: lazy `QuickOpen.svelte` + pure `quickOpen.ts` (fuzzy score: consecutive chars, word/folder/camelCase
  starts, file name over folder, shorter path on ties, smart case; highlights; recent tabs first on an empty query; 60 rows;
  per-space list cache 30 s keyed by space + `show_ignored`; footer with "N files / list truncated at 20000"; error + Retry);
  opens from Ctrl/Cmd+P and a "Go to file" box at the right of the strip (28 px icon under 600 px strip width), desktop
  only. Enter = preview tab, Alt/Ctrl+Enter = kept, Esc returns focus. SHORTCUT DECISION (evidence in the worker report: xterm
  turns Ctrl+P into byte 0x10 and cancels the event; `.direct` touch field bubbles): Ctrl+P opens it unless focus is in
  `.xterm` or `.direct`; Ctrl+Shift+P, Cmd+P and the box work anywhere. RED 0/19 → 19/19 (+ lazyChunks `loadQuick`). Browser:
  295- and 20 001-file projects, console/editor/tree focus, Settings switch on/off, offline Retry, 1440/900/761/390 px.
  Query on 20 000 paths ~8–65 ms. First-load +0.213 KiB (118.203 → 118.416 isolated). Risks: Ctrl+Shift+P is InPrivate in
  Edge/Firefox (untested there; WebView2 has none); "recent" has no timestamps; after opening, focus goes to the tab, not the
  editor. Not verified: row click, Tauri title-bar drag region around the box, macOS Cmd+P, screen reader, `{:catch}`, WSL,
  linked machines (owner token, desktop only).
- L17 (T5c, worker mww4w0rs-g-mlsg; user's choice «Colores también al editar») Syntax colours while editing: a coloured layer behind the textarea
  (its text transparent; caret, selection, IME and touch handles stay the textarea's own), drawn only for the lines in view at
  the gutter's row positions; line-by-line Shiki tokenizing with per-line colours, re-colouring after an edit only until the
  grammar state converges; stale-text guard (every `input` redraws the layer in the same task, a line is coloured only if its
  stored text equals the current one; colours return 150 ms later in idle slices ≤ 10 ms; load counter drops old answers);
  one scroll source; IME shows the textarea's own text; drift check falls back to plain with "Plain text: colours off, the line
  layout differs"; `COLOUR_LIMIT` 400 KiB ("Plain text: file too large for colours"); touch hides colours while the field has focus
  (Gboard composes every word). No new token (colour classes map to existing tokens; keyword is `--error` #ffb4ab, lighter than
  the artboard's #ff7b72). RED seen; highlight 15 tests + editorTools 3; ui 405/405, check 0/0; first-load +0.003 KiB. Typing
  on a ~400 KiB file: +2–4 ms median (colours 9–12 ms vs 7–10 colourless), 0 long tasks while typing. Drift 0 mismatches at
  five widths; XSS test (`<script>`, `<img onerror>` stay text); real Chrome composition via CDP. UNMET (accepted by the parent,
  option A): the first colouring of a file in a newly used language produces tasks of 50–300 ms (once 730 ms) while opening
  (V8 compiling Shiki's regexes inside one tokenize call that cannot be split); none while typing or scrolling; the bottom of
  a 400 KiB file stays plain for seconds after opening. Alternatives not taken: a Worker tokenizer (needs `vite.config.ts`
  `worker.format = "es"` and a new `highlightWorker.ts`, a delivery risk) and an idle regex warm-up (~2× smaller tasks).
  Not verified: a real Windows IME, Android WebView/Tauri, 60 fps fling, a real phone keyboard and selection handles.
  `languageFor` now also maps .h, .hpp, .cc, .htm, .dockerignore (DiffView colours them too).
- L18 (T4e, worker mww798f8-i-zpei) Centre tabs follow Files renames and confirmed deletes: a rename keeps the same editor document (text, caret,
  base mtime; saves go to the new path; no false conflict, no "Discard changes?"), moves the draft and the shell's unsaved
  mark, and the preview/pinned flag, active tab and strip order follow (file and folder renames, no `a`/`ab` false match);
  a confirmed delete closes the tabs under the path without a second question, drops the draft before unmount (no orphan in
  `sessionStorage`) and hands the screen to the next tab or the console. Phone Files tree per 03/07: 36 px whole-row targets,
  ⋮ 40×36, 48 px option sheet, 36 px filter, 40 px buttons, 30 px crumbs, open-files badge; desktop untouched. RED seen
  (missing exports; moveDirty dropping another space's key). ui 408/408, check 0/0, first-load +0.249 KiB (118.43 → 118.679).
  Browser at 1440 and 360/390/412 px: dirty rename keeps text and caret, Ctrl+S writes the new path and the old one is absent;
  folder rename; clean/dirty deletes leave `sessionStorage` drafts `[]`; cancel paths move nothing. Differences from 03: the
  badge sits in the Files head (03 draws it in the PhoneProject top bar) and the four action buttons are on their own row.
  Not verified: Tauri title-bar strip, Android WebView, real long-press/IME/safe areas, WSL/9P, screen readers.
  Not done by decision (parent): diff tabs in the centre (T4d: the user asked to keep the right panel as today; diffs stay in
  the panel) and clicking a D row.
- L19 (T8 docs, worker mww7vs9v-j-q8lt; suite) Skills updated for phase 18 (architecture, design, desktop, mobile + new `hydro-mobile/references/phone.md`, daemon);
  every SKILL.md <= 950 words (948/933/948/940/949), `npm test -w ui` 408/408; the daemon pitfalls list two open items: the
  read-side sandbox advisory (`file/view`/download/`read_head` can read `.git` and a state dir inside a space) and `index.html`
  served without `cache-control`. `cargo test --workspace --no-fail-fast` at `b8745b6` with a fresh target dir (no
  `HYDRO_HOOKS_HOME`): 425 passed, 0 failed.
- L20 (independent verify of `d884ec0`, two `gentle-ai-verify` runs from `git archive`, Risk item 6) DESKTOP (1440/900 px, scratch daemon + the merge base for
  comparison): S2, S3, S4, S7, S8, S9, S10, S11 met; first-load measured 118.679 KiB; ui 408/408, check 0/0; editor
  guarantees held (type then switch/reload/rename/delete, disk conflict and Keep mine, Latin-1/binary untouched,
  3 MiB read-only head with the file's sha256 unchanged, CRLF file byte-exact, colour layer never differs from the
  textarea incl. IME and a 200 000-char line, `<script>`/`<img onerror>` stay text, delete leaves `sessionStorage` empty);
  Ctrl+P inside a console reaches the PTY as `^P`; chunk-failure shows an error + Reload. PHONE (390/360/412 px, two
  daemons linked by the real pairing): S1, S5, S7, S8, S9, S11 met; no blockers. Advisories: A1 (old, also at the merge
  base) Cancel on "Discard changes?" when closing/switching a dirty tab still closes/switches it while the editor keeps the
  dirty file, so Ctrl+S saves a file the screen does not name (text not lost) → being fixed (worker mww980qc-m-abcg:
  switching never asks, closing a dirty tab asks once in the strip, Cancel keeps it); A2 mixed line endings normalise to the
  majority (LF on a tie): the phase 17 rule, test added; A3 `ResizeObserver loop` page errors while typing (worker
  checks); A4 pasting 500 lines into a 282 KB file blocks ~3.8 s (a bare textarea ~3.3 s). Phone advisories: P1 phone.md says
  the chip strip goes away while typing but the code keeps it; P2 small targets (console chips 28 px, header Needs-you chip
  22 px, Changes/PRs and Working tree/Staged/Compare 30 px, editor "Back to files" 32 px, Code/Split/Preview 32 px, file
  chip ✕ 24 px); P3 a Files chunk failure has no Reload button; P4 at 360 px a Markdown file name is cut to "READM" with no
  ellipsis; P5 Files reopens on the tree after a tab switch (one tap restores the draft); P6 one unexplained renderer hang in a
  long-lived automation tab. Not verified on either side: real Android WebView/Tauri/IME/long press/safe areas,
  a real WSL distro, real agents in the sidebar, "N more need you", Markdown Split, Cmd+P, Ctrl+W.
- L21 (verify advisory A1/A2/A3, worker mww980qc-m-abcg) Closing a dirty file tab (✕, middle click, Delete/Ctrl+W, menu Close) now asks ONCE in the strip BEFORE closing
  (`closeQuestion`, standard `ask()` naming the file); Cancel keeps the tab open, active and dirty; Discard closes and clears
  the draft after the editor unmounts. Switching centre tabs never asks (`Viewer` `guardSwitch={false}` from `FileTab`): the
  dot and the `sessionStorage` draft keep the text; the Files panel and the phone viewer keep their guard (after Cancel there the
  chips can still show the newly picked file while the editor shows the dirty one; it asks first so nothing is lost; fixing it
  needs `Files.svelte` to set `active` only after the answer). A2: test added documenting the phase 17 majority-newline rule.
  A3: the editor's `ResizeObserver` work now runs in `requestAnimationFrame`; the error was NOT reproduced before or after, so
  this is a precaution (revert that hunk if unwanted). RED seen (`closeQuestion` missing). ui 411/411, check 0/0, first-load
  118.662 KiB (−0.017). Browser: the exact repro (× then Cancel: tab, breadcrumbs and editor agree; × then Discard), tab switch
  with a dirty file (no dialog, dot kept, draft restored), Close others with a dirty file in range (one ask, Cancel keeps all),
  middle click and Ctrl+W ask, T4e rename/delete re-run, phone Files panel still guarded. Seen on the phone, not diagnosed: opening a
  second file in the Files panel sometimes mounts the editor with a 0-height textarea (a resize restores it). Not verified:
  Close-others-Discard and middle-click-Discard (only Cancel exercised), the multi-file dialog in a browser, Tauri strip.
  Docs: `layout.md` and `phone.md` updated (P1: the phone chip strip stays visible while typing).
- L22 (beta wsl6, built from `608fb32`, tree clean) `beta/Hydro_0.1.0_x64-setup-beta-wsl6.exe` (7,295,484 bytes, sha256 7adc74ff…) and
  `beta/hydro-beta-wsl6-release.apk` (9,788,823 bytes, sha256 7de08190…); first-load 118.662 KiB; the four stable outputs
  hashed before and after: identical. Neither installed nor run. `beta/` was empty before the build (earlier betas gone).
  Left for the user's test: Android WebView (colours via `color-mix`, long press on a console chip, keyboard and IME), the
  real desktop title bar (32 px), WSL spaces, real agents in the sidebar, the editor with colours on large files, quick open
  from a console. The independent verify of the dirty-tab fix (`mww9xk65-n-y52z`) was still running when the beta was built;
  its draft-key reads were blocked by the safety guard (reported unverified, replaced by dot + restored-text evidence).
- L23 (independent verify of `608fb32`, `gentle-ai-verify`) S4 and S9 met, no blockers: with Cancel every close path (✕, middle click, Delete/Ctrl+W, menu Close / Close
  others / Close to the right) leaves the tab open, active and dirty; with Discard it closes and the draft goes; switching
  with three dirty tabs and six rapid clicks never asks and keeps every dot and draft; a dirty tab is pinned by its first edit
  so opening another file never replaces it; quick open onto another file keeps the dirty one; rename/delete of dirty files,
  a disk conflict on an inactive tab, a reload with three dirty tabs and the second project all kept text and wrote only the
  file the editor names (strip tab = breadcrumbs = editor = file written, checked after each step). ui 411/411, check 0/0,
  first-load 118.662 KiB (118.679 before). Not reproduced on either build: the 0-height textarea on the phone (README.md
  measures 0 px on both because it opens in Markdown preview) and ResizeObserver errors. Advisories: A-1 on the phone Files
  panel, after Cancel the chip shows the newly picked file while the editor shows the dirty one (Save writes the editor's file;
  not run on the baseline); A-2 after a reload, tabs holding a draft show no dot until opened, so ✕ closes them without
  asking (draft survives; known L13); A-3 the automation tab hung between scripts (same ego issue as L20 P6); A-4 Ctrl+S only saves
  while focus is inside the editor (`FileEditor.svelte:957`). Draft keys in `sessionStorage` were not read: the safety guard
  blocked `sessionStorage.key`; checked by dots and restored text instead.
