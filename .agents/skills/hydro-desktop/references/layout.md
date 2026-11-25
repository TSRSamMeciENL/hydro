# Desktop layout: the sidebar, the console status line, the tab strip and breadcrumbs

Artboards `design/hydro-compact/06-desktop-workspace-vscode.html` (chosen, phase 18 S2) and `01-desktop-faithful.html`
(same sidebar, shows the console status line). Phase 18 T4. Only data Hydro has: no model, context, cost or subagent
counts, and no machine switcher (S6).

## Sidebar (`ui/src/lib/Drawer.svelte`, lazy; the `<nav class="drawer">` frame and its width stay in `App.svelte`)

- Brand row (hidden in the desktop app, whose title bar carries it), then one scroll area, then the foot (Processes,
  Settings).
- `PROJECTS` label with a 20 px `+` (Open project; the old full-width button is gone).
- Groups from `groupSpaces(spaces, wslDistro)` (`sidebar.ts`): Windows spaces under "This computer", then one group per
  WSL distro in first-seen order (`Space.wsl.distro`, else the distro read from the cwd for older daemons); empty groups
  are left out. Each heading shows its project count; WSL headings carry the WSL chip, so the rows hide app.css's
  cwd-keyed WSL badge.
- Project row (`--row` 26 px): `projectAvatar` chip (2 letters, lowercase; the open project's chip on
  `--primary-container`), name (regular weight), `spaceBadge` (amber dot + count of agents waiting, else a working dot,
  words from `machineStatus`), branch dimmed at the right (`branchLabel`: "—" for no repository or a detached HEAD,
  max 92 px). Title = cwd + console count. The delete ✕ shows on hover/focus over the branch.
- Branches come from `App.svelte` `branches` (`GET /spaces/{id}/git/status` per space), fetched on desktop and on the
  phone's projects screen whenever the list of spaces changes (not on a checkout made later).
- `AGENTS · THIS COMPUTER` + count; agents grouped by project (`byProject`); each row: icon, name, state as dot + text,
  then the activity text and `· <elapsedShort(activity.since)>` ("15s", "2m", "1h", "3d"; only when the agent reported
  an activity), and a WSL chip for a WSL console.

## Console status line (`ui/src/lib/ConsoleStatus.svelte`, lazy)

- Lives in the console frame: App renders `<div class="cstatus">` (absolute, `--status` 24 px) before the console layer,
  whose `top` is `--status`, so the terminal never resizes when the chunk arrives or a file tab opens (the file layer
  covers both).
- Segments split by hairlines: branch + `±n` changed files (`changedLabel`), the console's agent (icon, label, dot +
  state text) or its title, activity `· elapsed`, a spacer, "✓ hooks reporting" / "hooks not reporting" (from the lazy
  `hooks.ts`, only when known), `machine › project` (title = cwd).
- It fetches `git/status` of the active space itself: on a space change, when the agent's state changes (not on every
  reported tool call, which would run git once per call), and every 30 s while the page is visible.
- Only the activity shrinks (`flex: 0 1000 auto`, min 40 px), then the breadcrumb; names are capped in `ch`. The frame is
  a size container: ≤ 860 px drops the hooks segment and caps the branch at 16 ch, ≤ 560 px drops the breadcrumb.

## Tab strip (`ui/src/lib/TabStrip.svelte`, lazy; logic in `tabs.ts` + `tabStrip.ts`)

Artboard 06 and 08 states 15-17. App's `consoleTabs` snippet renders it in a slot that keeps its height while it loads
(`.strip-wait`: `--strip`, 44 px on the phone, the title bar's middle in the desktop app), so nothing moves.

- One strip: consoles, then files after a 6 px gap (`stripOrder`); each file tab has its `fileIcons.ts` icon, the name
  ellipsized at 200 px, the full path in `title`. `+` New console at the right; the old project name+path button is gone.
- Preview: a single click in Files opens `openCenterFile(c, path, true)`; the next one replaces that tab in place
  (`CenterFiles.preview`, italic). A double click on the tab or the tree row, the menu's Keep open, or the editor's first
  unsaved change (`FileTab` `ondirty` → App `setDirty` → `pinCenterFile`) keeps it. Opening an open file only focuses
  it. `preview` is optional in `hydro.centerFiles`, so older saved tabs load as kept.
- Unsaved: App's `dirty` (`<space id>\n<path>`) shows a dot that becomes the ✕ on hover/focus. Closing one tab keeps
  the viewer's own guard (it asks on a switch; an unmounted editor keeps its draft in `sessionStorage`).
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

## Breadcrumbs (`ui/src/lib/Breadcrumbs.svelte`, lazy)

A 24 px (`--status`) row at the top of the file layer, only for a file tab: `machine › project › folders › file`
(`crumbParts`; no machine part without a name). The project shows the space's console, a folder reveals itself in Files,
the file copies its full path. The machine is plain text.

## Not done here (other tasks)

The waiting banner still sits above the frame (01 draws it inside, under the status line); Go to file (T7); the editor
status bar and the viewer's own path header, which the breadcrumbs now repeat (T5); git letters, diff and PR tabs in
the strip; the WSL group's "Open a project in <distro>" button (needs the Open project picker to start at a root).
