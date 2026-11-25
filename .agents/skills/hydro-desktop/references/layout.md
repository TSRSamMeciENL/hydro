# Desktop layout: the sidebar and the console status line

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

## Not done here (other tasks)

The waiting banner still sits above the frame (01 draws it inside, under the status line); the tab strip, breadcrumbs
and Go to file (T4b, T7); the right panel (T4c); the editor status bar (T5); the WSL group's "Open a project in
<distro>" button (needs the Open project picker to start at a root).
