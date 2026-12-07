# Desktop layout: sidebar, status line, tab strip, breadcrumbs, quick open and the editor

Artboards `design/hydro-compact/06-desktop-workspace-vscode.html` (chosen, phase 18 S2), `01-desktop-faithful.html`
(same sidebar, shows the console status line) and `08-editor.html`. Phase 18 T4-T7. Only data Hydro has: no model,
context, cost or subagent counts, and no machine switcher (S6).

## Sidebar (`ui/src/lib/Sidebar.svelte`, lazy: its shell with the brand row and the collapse button, `Drawer.svelte` for
the open panel, `SidebarRail.svelte` for the 52 px rail; the `<nav class="drawer">` frame and its width stay in
`App.svelte`)

Artboard `design/hydro-sidebar/01-rail-and-context-bar.html` (sidebar-redesign S1-S2).

- Width: 296 px by default, resizable 240-420 px on a wide window only (`panels.ts`: `DEFAULTS.left`, `LEFT_RAIL` 52);
  a half window (761-999 px) gets the same 296 px and no handle.
- Brand row (`--strip`): mark, name, connection dot + host, then the collapse button at the right. In the desktop app it
  IS the title bar's left end (`TitleBar.svelte` starts at the panel's right edge, `panels.ts` `titleBarLeft`), so the
  row spans the window's full height and its empty parts drag the window (`data-tauri-drag-region`; the buttons do not).
  Folded, the row holds only the expand button.
- Collapse: the button or Ctrl+Shift+B (`shortcuts.ts` `toggleSidebar`, a Ctrl+Shift key so a focused console keeps its
  plain Ctrl+letter); the state is saved per width class in `hydro.sidebar.wide` / `hydro.sidebar.half`
  (`loadLeftCollapsed`/`saveLeftCollapsed`), so the panel can be open full screen and folded at half.
- Rail: 52 px, project avatars on top (24x22 in 40x36 buttons, the amber count over an avatar whose agents wait), the
  agents with their state ring at the bottom, then Processes and Settings; every button has `aria-label` + `title`.
- Open panel: two sections, each `max-height: 50%` with its own scroll; the agents block is anchored at the bottom at
  40-50 % of the panel even with two agents (S1: nothing passes half, everything scrolls inside).
- `PROJECTS` + count + a 26 px `+` (Open project); an always-drawn "Filtrar proyectos" field (hydro-floating S8)
  (name or path, `matchesProject`).
- Project row (40 px): `projectAvatar` chip 28x26 (2 letters, lowercase; the open project's chip on
  `--primary-container`), name 14 px/500, then the amber waiting badge (`spaceBadge`), `±n` changed files
  (`changedLabel`) and the mono branch (`branchLabel`: "—" for no repository or a detached HEAD, max 84 px). Title = cwd
  + console count, so app.css's cwd-keyed WSL badge still marks a WSL project. The delete ✕ shows on hover/focus.
- Worktrees: when 2+ shown projects share `GitStatus.repo` (same repository: its main checkout and/or its worktrees),
  `worktreeEntries` (`sidebar.ts`) lists them where the first one sits, under a non-clickable repository row (avatar +
  `repoName` + count; its chip on `--primary-container` while one of them is open). Each worktree row (32 px) is
  indented: branch icon + branch name where the project name goes (the project name when there is no branch), badge and
  `±n`, no branch at the right; its title starts with the project name. A repo with one shown project, or an unknown
  `repo` (not git, older daemon, not fetched yet) stays a plain row. It groups the filtered list; the rail is flat.
- Branches and changed counts come from `App.svelte` `branches`/`changed`/`repos` (`GET /spaces/{id}/git/status` per space),
  fetched on desktop and on the phone's projects screen whenever the list of spaces changes (not after a checkout).
- `AGENTS` + count + "N need you" (waiting only, `needYou`); one flat list read top to bottom (`agentRows`), never
  reversed: always two-line 56 px rows — agent icon 24 px, project 14/500 with the console label in mono, state as dot +
  text, then the activity `· <elapsedShort(activity.since)>` on one line with an ellipsis ("15s", "2m", "1h", "3d").
  The row's tooltip carries the hook tip and the whole activity.

## Window geometry in the desktop app (frameless, `TitleBar.svelte`; sidebar-redesign S10)

- app.css pads `#app` by `--bar` and the fixed title bar covers that row; the drawer alone takes it back
  (`.chrome .drawer { margin-top: calc(-1 * var(--bar)) }` in App.svelte, `align-items: stretch` gives it the height), so
  the panel runs from y 0 to the window's bottom and no empty row is left under its brand row.
- The bar starts where the panel ends: `titleBarLeft({phone, rail, width})` = 0 on a phone, `LEFT_RAIL` 52 folded, the
  panel's width open; `TitleBar.svelte` applies it as `left` and draws the panel's hairline as the divider. The bar
  holds the tabs, `+`, the search and the three window buttons; the mark, the name and the dot are the panel's.
- The centre is not a framed card: `#center-panel` (`.viewport`) has no margin, border or radius, so the context bar and
  the terminal run edge to edge (artboard 01).
- Checking it in a browser (ego lite, never the user's app): open `?client=desktop` with
  `window.__TAURI_INTERNALS__ = { invoke: (cmd) => Promise.resolve(cmd === "plugin:window|is_maximized" ? false : null) }`
  set before the page loads (CDP `Page.addScriptToEvaluateOnNewDocument`, then reload); that is all `desktopChrome`
  reads, so the `chrome` class and `TitleBar.svelte` appear exactly as in the window. Measure `.titlebar`'s `left`
  (296 open / 52 on the rail), the drawer's `top` 0 and height = window height, `#center-panel` border 0, the tab's
  font size 14 and `.goto .grow` unclipped at 1440 and 1920. The rail's labels fit in the 52 px rail: "Historial" is
  38 px of the 47 px a button gets.

## Context bar (`ui/src/lib/ConsoleStatus.svelte`, lazy; model in `contextBar.ts`)

Artboard `design/hydro-sidebar/01-rail-and-context-bar.html` cases 1 and 5-6 (sidebar-redesign S3).

- 32 px (`--row`): on a wide window it is the console's status line inside the frame (App's `.cstatus`, the console
  layer's `top` is `--row`); on a narrow desktop window it is its own `.ctxbar` row above the centre, so the mode switch
  stays reachable while a review view replaces the console. The phone's 26 px line over the key bar is unchanged.
- Case 1: `machine › project` (machine muted, project `--primary` 600; title = cwd) then the branch (`branchLabel`, mono) | a "3 changes" button only while the tree has changed files (count in
  `--waiting`) | a "#42 open" button ("#42 draft" for a draft) only while the branch's own PR is open | the agent icon,
  dot and state (tooltip: agent, state, hook health) | the activity `· elapsed`, the only segment that gives way. The
  artboard has no hooks or `machine › project` segments, so the bar's `title` names the machine and project instead.
- `contextModel` decides both buttons; `openPr` matches `head === branch` with `state === "open"` (drafts included) in
  `GET /spaces/{id}/github/prs?state=open`. One effect fetches `git/status` and that PR list on a space change, on an
  agent state change and every 30 s while visible, so nothing polls twice; a failed PR fetch (no GitHub remote, no
  token) just hides the button.
- The buttons open the centre's review tabs; the bar reports `{changed, pr}` up (`oncontext`) so App can label them.
- `Redibujar terminal` sits at the right end of the wide bar (`icon-btn sm rd`, `i-refresh` from `sprite-lazy.svg`). App
  passes `onredraw` → the active `Terminal.svelte` `redraw()`: measure the host again, rebuild the WebGL glyph atlas and
  repaint every row (`term.clearTextureAtlas()` + `refresh`, xterm's public API), then make the console's program redraw
  (a forced size and `nudge`'s two frames in `terminalRedraw.ts` — loaded on the first redraw, not first load — the grid
  one column narrower and back, so a TUI redraws its screen). The terminal does the same on its own when the replayed
  scrollback ends, and clears the glyph atlas when the renderer loads, so its first cell is not the blurry one. Absent
  on the phone and in the narrow `.ctxbar`.
- Narrow window (`narrow`): the two buttons are hidden and the Terminal · Files · Changes N · History · PRs N switch
  (`modeEntries`, no zero badges) sits at the right end; the agent and the activity are hidden while the left panel is
  open (`tight`), as cases 5-6 draw it. The frame is a size container: ≤ 860 px caps the branch at 16 ch.

## Centre review tabs (artboard 01 cases 3-4; `ui/src/lib/centerTabs.ts`)

- One at a time per space, in state only (not saved): `{view: "changes", file?}`, `{view: "pr", number, file?}` or
  `{view: "commit", sha, short, subject}`; `openReview` returns the same object when that tab is already open, and a
  different `file` reopens the same tab on it.
- `TabStrip.svelte` draws it after the file tabs (`review`, `reviewCount`, `onclosereview`): "Cambios 3" (`reviewTab`;
  count unknown → "Cambios"), "#42", or the commit's short SHA (the subject in its `title`). Its × or Esc closes it and
  shows the console again (App's `shortcutKey`, before the console's own keys); picking a console or file tab closes it
  too (`pick`). The console stays mounted and `inert` under the review layer, which starts below the context bar.
- The body is lazy and chosen by the view (`App.svelte` `loadCenterReview`, one `{#await}` with its `{:catch}`):
  `CenterChanges.svelte` wraps `Changes.svelte` + `DiffView.svelte` (list, diff, unified/split; no commit box, there is
  no commit API), `CenterPr.svelte` wraps `PrView.svelte` (title, state, head → base, author, GitHub link, conversation
  with the Markdown body, files + diff; the picked file is selected, else the first, the body under Conversation),
  `CenterCommit.svelte` is the commit's own view (subject, meta, message, files + diff) beside `History.svelte`'s detail.

### S11: the right panel is a list, the centre holds the diff

On a wide desktop every diff picked in the right panel opens in the centre, with that file or commit selected, and the
panel keeps its list and its highlight. `ReviewPanel.svelte` gives the open view one callback and nothing else:

- Cambios: `Changes.svelte`'s `onselect` (the panel) makes a row hand its path over — `onselect: (p) => onreview(changesTab(p))`
  — and draws `class:only-list`, one column with no `.view`. Its `file` prop then comes from the tab, so the highlight
  follows the centre. Without `onselect` (the centre's own tab, the narrow desktop, the phone) a click selects in place,
  one level at a time under 760 px (`picked`).
- Historial: `onopencommit` makes a commit open `commitTab(c)`; `class:list-only` hides the detail pane and drops the
  `open`/`compact` level switching so the list stays visible. Without it, `open(c)` fetches the detail inline.
- PRs: `onopenpr` opens `prTab(number)`; without it, `opened = number` shows `PrView` inside the panel.
- `PrView.svelte`'s `file` prop preselects a PR file (the tab carries `file`); a file picked inside the centre stays in
  the centre.

## Tab strip (`ui/src/lib/TabStrip.svelte`, lazy; logic in `tabs.ts` + `tabStrip.ts`)

Artboard 06 and 08 states 15-17. App's `consoleTabs` snippet renders it in a slot that keeps its height while it loads
(`.strip-wait`: `--strip`, 44 px on the phone, the title bar's middle in the desktop app), so nothing moves.

- One strip: consoles, then files after a 6 px gap (`stripOrder`), then the centre's review tab; each file tab has its
  `fileIcons.ts` icon, the name ellipsized at 200 px, the full path in `title`. `+` New console at the right; the old
  project name+path button is gone.
- A console tab follows the S4 scale: 14 px label (`consoleLabel(c)`, never the agent's name), an 18 px agent icon and
  the project's name in `--t-meta` under it ("consola 1 · proyect-hydro", artboard 01).
- Preview: a single click in Files opens `openCenterFile(c, path, true)`; the next one replaces that tab in place
  (`CenterFiles.preview`, italic). A double click on the tab or the tree row, the menu's Keep open, or the editor's first
  unsaved change (`FileTab` `ondirty` → App `setDirty` → `pinCenterFile`) keeps it. Opening an open file only focuses
  it. `preview` is optional in `hydro.centerFiles`, so older saved tabs load as kept.
- Unsaved: App's `dirty` (`<space id>\n<path>`) shows a dot that becomes the ✕ on hover/focus. Switching tabs never asks
  (`FileTab` passes `guardSwitch={false}`: the dot and the `sessionStorage` draft keep the text). Closing one dirty tab (✕, middle
  click, Delete/Ctrl+W, menu Close) asks once in the strip BEFORE closing (`closeQuestion`); Cancel keeps it open and active.
- Menu (right click, Shift+F10, menu key): Close, Close others, Close to the right (file tabs only: closing a console
  ends it), Copy path (`absolutePath`, the cwd's separator), Copy relative path, Reveal in Files, Keep open. Closing
  several asks once for the unsaved ones (`discardQuestion`); on Discard the open editor is unmounted first, then the
  drafts are cleared. `role=menu`, arrows, Home/End, Escape returns focus to the tab, a press outside closes it.
- Keys: roving tabindex over the tabs (arrows wrap, Home/End); Enter shows a tab; Delete or Ctrl+W (desktop app only:
  the browser keeps Ctrl+W) closes a file tab; middle click closes a file tab. The viewport is the `tabpanel`.
- Overflow: the strip scrolls sideways (the wheel too), fades at the cut, keeps the open tab in view; then ⌄ (with the
  tab count) lists every tab with a filter, the waiting agent ("Needs you") and unsaved dots (`listRows`).
- Reveal: `askReveal(path, dir)` + App's `openView("files")`; `Files.svelte` subscribes with `onReveal` (a request made
  before it mounted arrives once), opens the folders above, scrolls to the row, focuses it and outlines it for 1.5 s.
- Renames and deletes (T4e): `Files.svelte` announces a move (`onMoved`) and App's `moveDirtyKeys`/`moveCenterFiles`
  keep the same document (text, caret, base mtime) under the new path, move the draft and the unsaved mark, and keep the
  preview/pinned flag, the active tab and the strip order; `pathsUnder` closes the tabs under a confirmed delete and
  hands the screen to the next tab or the console, with no second question, after the draft was dropped *before* the
  editor unmounted. Folder renames work the same and `a` never matches `ab`.

### Console order and names (odd/tasks/console-tabs.md)

- Console tabs drag with pointer events (`grab`/`dragging`/`release` in TabStrip.svelte): the pointer is captured
  only once the 4 px threshold is passed. Capturing at pointerdown sent the click and the double-click to the tab
  wrapper, so a click no longer picked the console (L7 blocker). A drop shows a marker; file tabs stay after the consoles.
- Ctrl/Cmd+Shift+Left/Right on a focused console tab moves it and keeps the focus on it; the tab menu has Rename,
  Move left, Move right (disabled at the ends) and Close console. Menu handlers copy the menu's console id before
  `closeMenu`, which clears it.
- Rename: double-click or the menu turns the label into an input (Enter or blur saves, Escape cancels, empty clears to
  the automatic title, maxlength 64). Every console label is `name || title` (`consoleTabs.ts` `consoleLabel`).
- Order and names go to the daemon (`PUT /api/spaces/{id}/consoles/order`, `PATCH /api/consoles/{id}`), applied at
  once and rolled back with the daemon's error. Other clients see them on their next spaces refresh (no event).

### Restoring a project's consoles (odd/tasks/restore-consoles.md)

Opening a project that has no console — selecting it in the sidebar or the rail, entering it on the phone, or landing
on it at start-up — asks hydrod once for the consoles it saved for it (`POST /api/spaces/{id}/consoles/restore`, the
rules in `restoreConsoles.ts`, its own lazy chunk). The answer is the space's console list, restored or already there,
so App shows it at once (the daemon's `spaces` event confirms it through `refresh`) and the FIRST restored console
becomes the one on screen. With nothing saved, an older paired daemon's 404/405 or a failed call, no error shows and
the project keeps today's empty look (its "Abrir una consola" placeholder). A project opened with a live console is
never asked, so live consoles are never doubled, and the session memo asks each project at most once: reopening it or
any later poll never repeats the call.

## Breadcrumbs (`ui/src/lib/Breadcrumbs.svelte`, lazy)

A 24 px (`--status`) row at the top of the file layer, only for a file tab: `machine › project › folders › file`
(`crumbParts`; no machine part without a name). The project shows the space's console, a folder reveals itself in Files,
the file copies its full path. The machine is plain text.

## Quick open (`ui/src/lib/QuickOpen.svelte`, `quickOpen.ts`, lazy; desktop only, phase 18 T7)

A box that drops from the top of the centre over the project's files, fed by `GET /spaces/{id}/files` (with `?all=1`
while the machine shows ignored files). Rows rank by the fuzzy score in `quickOpen.ts` (consecutive characters,
word/folder/camelCase starts, the file name over its folder, shorter path on ties, smart case), hits are highlighted,
an empty query lists the open tabs first, 60 rows, a 30 s per-space cache keyed by space and `show_ignored`. Enter opens
a preview tab, Alt/Ctrl+Enter (or click) keeps it, Escape closes and returns the focus; arrows/PageUp/PageDown/Home/End;
`Ctrl+P` again steps down. The footer says `N files` (+ `list truncated at 20000`); a failed fetch shows the error with
Retry.

**Shortcut rules and their evidence** (worker report, phase 18 L16): xterm turns `Ctrl+P` into byte `0x10` and cancels
the event, so a key handler never sees it while a console has the focus, and the phone's `.direct` field bubbles. So
`opensQuickOpen` (`quickOpen.ts`) refuses `Ctrl+P` when `focusKind` says the focus is inside `.xterm` or `.direct`, and
allows `Ctrl+Shift+P`, `Cmd+P` and the strip's "Go to file" box anywhere (`?client=desktop` included). The box is
236×22 px at the right of the strip, a 28 px icon under 600 px of strip width, and carries `aria-keyshortcuts`.
Two risks: `Ctrl+Shift+P` is InPrivate in Edge and Firefox (untested there; WebView2 has none), and "recent" has no
timestamps (strip order only).

## Editor (`ui/src/lib/FileEditor.svelte`; `editorTools.ts`, `highlight.ts`, `fileEdit.ts`)

Always live: no Edit toggle on desktop or phone (phase 18 S9); the `<textarea>` is the editor (no CodeMirror/Monaco).

- Gutter: an overlay of line numbers at the same row height (`--ed-lh`), git marks (`add`/`mod`/`del`), the current-line
  band (`--cur-line`) and indent guides (`--guide`).
- Keys: Ctrl/Cmd+S saves (Revert is a button), Ctrl+F finds (case, whole word, `n of m`, Enter/Shift+Enter/F3), Ctrl+G
  goes to a line (`12` or `12:5`), Alt+Z toggles soft wrap, Tab indents through `execCommand` so undo works.
- Status bar (`--status`): Ln/Col, indentation (tabs/spaces + width), UTF-8 or not, LF/CRLF, language, wrap, size, the
  git letter and `+n −m`; unsaved / read-only / conflict on the left; Save and Revert on touch only.
- Files over 2 MiB open through `file/view?head=1` as "Showing the first 2 MiB of N MB -- read only" with a Download;
  binary and non-UTF-8 files keep their own states (artboard 08). Markdown has Code/Split/Preview.
- Drafts stay (`sessionStorage`, keyed by space + path, based on the file's `modified`): a stale draft becomes a
  conflict with Reload / Keep mine; switching a dirty file asks first only in the Files panel and the phone viewer (`guardSwitch` default true; phase 17 guarantees, phase 18 T5a/A1).
- Colours while editing: a coloured layer behind the textarea, line by line, at the gutter's row positions; the
  textarea's text is transparent so the caret, selection, IME and touch handles stay its own; every `input` redraws the
  layer plain in the same task and colours return 150 ms later; a stale line is never coloured. Off above
  `COLOUR_LIMIT` 400 KiB, on a line-layout drift, and on touch while the field has focus (Gboard composes each word).
  The first colouring of a new language costs 50-300 ms while the file opens (V8 compiling Shiki's regexes in one
  tokenize call): accepted by the parent (phase 18 L17), no long task while typing or scrolling.

## Settings, the Updates section and the start notice (`Settings.svelte`, `UpdatesSection.svelte`, `UpdateNotice.svelte`, `updates.ts`)

The desktop app behaves like the browser window it wraps here; nothing in it is Tauri-only (`odd/tasks/updates.md`
S6). The drawer foot opens Settings, whose sheet has the sections General / Updates / Devices as a 30 px subtab strip
— owner token only: a device key's client in a desktop window gets General alone, while the phone layout shows the
paired PC's update state read-only instead.

- Updates is owner-only and its own lazy chunk (`{#await}` in `Settings.svelte`, `{:catch}` shows the error): it is
  imported the first time the tab is opened, so it never counts against the first-load budget.
- One `GET /api/updates` drives it (`updates.ts` `updatesView(status, role)`): signed out → "Get updates"; a running
  device flow shows the code with a Copy button and an "Open GitHub" link (the section polls every 3 s — `POLL_MS` —
  only while `sign_in` or an install is under way); `none` → "Request access"; `requested` → "Waiting for approval"
  with the request link; `invited` → "Accept the invitation" plus "Check again"; `granted` → current and latest
  version, "Check now" (or "Install" while `available`) and "Sign out". `install.state` reads back as
  Downloading/Checking/Launching, or the daemon's failure text.
- The start notice (`App.svelte` fetches it once, then the lazy `UpdateNotice.svelte`) sits bottom-right, 16 px from
  the edges: "Hydro <version> is available", a release-notes link, "Install" (POSTS `/api/updates/install`; the
  progress stays in Settings) and "Not now", which stores the version in `localStorage` key `hydro.updateDismissed`
  (`DISMISSED_KEY`) so only a newer release tells again. It shows in the browser on the PC too, never for a device
  key's client.
- Anything the daemon does not answer (an older hydrod's 404, an unreachable machine) leaves both pieces silent: no
  notice and no error.

## Console clipboard (`terminalClipboard.ts`, odd/tasks/remote-clipboard.md)

Ctrl+V, Ctrl+Shift+V and Shift+Insert paste (xterm 6 would send ^V); Ctrl+C over a selection and Ctrl+Shift+C copy,
Ctrl+C without one still sends ^C. A paste with no text but image files uploads them to the console's machine and types
the path (`consoleClipboard.ts`, lazy). The Archivos right-click menu has Descargar for files.

## Not done here (decisions and open items)

The waiting banner still sits above the frame (01 draws it inside, under the status line). A `D` row opens nothing,
and the right panel's rows keep no diff of their own on a wide desktop (S11). Not built: git letters on tabs, diff/PR
tabs in the strip, the
WSL group's "Open a project in <distro>" button (needs the Open project picker to start at a root), Compare, dashed
unsaved-line bars, ruler ticks, Ctrl+H, the editor's "⋯" overflow and "Reveal in Files" (phase 18 L12-L13).
