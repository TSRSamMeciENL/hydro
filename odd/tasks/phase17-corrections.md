# Phase 17 — Corrections after the beta test

Six corrections from the user's beta test of phase 16, in the current design system (Material ligero). The Material 3
redesign is parked (`design/hydro-m3/`, untracked). Branch `feat/phase17-corrections`, from master after the phase 16 merge.

## Specs

- S1. «Files ignored by `.gitignore` are not shown; must be configurable in Settings (mobile or PC).» Decision: a global
  daemon preference, shown in Settings on PC and phone.
- S2. «Must allow modifying (editing) files.» Decision: a text editor in the viewer plus create, rename and delete from
  the tree.
- S3. «Mobile: inside an agent, the bottom navbar must show Agents as quick access.»
- S4. «Inside an agent the project must be visible (entering from a notification you can't tell).»
- S5. «Agents view must be grouped by machine and project.»
- S6. «PC: switching between agents tends to break the console layout.»

## Tasks

- [x] T1 (S1) Daemon preference `show_ignored` + `GET/PUT` endpoint, Settings toggle, Files uses it.
- [x] T2 (S2) File write/create/rename/delete endpoints (Sandbox path safety, audit) + editor UI. Risk item 2: independent verify.
- [x] T3 (S3) Agents tab in the phone project navbar.
- [x] T4 (S4) Project name visible in the agent/console header on the phone.
- [x] T5 (S5) Agents list grouped machine → project (phone and desktop).
- [x] T6 (S6) Desktop console layout on agent switch.
- [ ] T7 Docs, verify, beta, merge.

## Log

- L1 (user, verbatim, beta test of phase 16): «Vamos con correcciones. Observaciones Hydro» — items 1–6 above are the
  non-WSL ones; 7–9 were fixed in phase 16 T7.
- L2 (user, verbatim, parking the redesign): «El rediseño para otro dia mejor dejalo asi solo sigmaos con lo que tenemos de correcciones»
- L3 (user): «Todo perfecto integra y arranca la fase 17». Phase 16 merged to master as `27e547c` (local, not pushed).
- L4 (T3-T5) Phone: `agents` is a fifth `ProjectTab` (between Consoles and Review; `valid()` restores it; the tab renders the lazy
  `AgentsList` and reveals through `reveal`, not `go(home(...))`, so Android back stays in sync). The console header
  subtitle is always `machine › project` (`projectLine`), the activity follows it. `byProject` groups a machine's agents
  by project in order of first appearance (project with a waiting agent leads); used by `AgentsList` (under each machine)
  and the desktop sidebar. Test-first: RED were missing exports `projectLine`/`byProject`; after: ui 261/261, svelte-check
  0/0, first-load 120.584 of 121.00 KiB. Not checked in a browser or on a phone yet.
- L5 (T1, worker mwv2bbtn-2-iivq) Daemon preference `show_ignored` (default false; `StateFile` `serde(default)`), `GET/PUT
  /api/preferences` in `require_token` (device keys allowed), audit `preferences.updated` with the value only; object-only
  body (serde would take `[true]`). UI: one setter shared by Settings (PC and phone) and Files; older daemons (404) read
  as false. RED seen (404 in 6/6, `[true]` answered 200). `tests/preferences.rs` 7/7, files 16/16, ui 265/265, check 0/0,
  first-load 120.786 of 121.00 KiB (0.21 left: next UI code must be lazy). Worker's one `cargo test --workspace` stopped on
  the known load-sensitive `hooks.rs dropped_hooks_are_logged…` (passes alone and in its binary, 38/38); a clean full run
  is pending at the end of the phase. Not checked in a browser/phone.
- L6 (T2, worker mwv339rf-3-89s1) File write surface: `PUT /api/spaces/{id}/file` (atomic UTF-8 text write, 2 MiB, optional
  `modified` mtime guard → 409), `POST /api/spaces/{id}/fs` (create | mkdir | rename | delete, recursive only when asked);
  paths through `Sandbox::entry` (parent canonicalized, last component never followed for rename/delete; `.git` at any
  depth, the space root and Hydro's state dir refused; upload name rules); every success and rejection audited
  (who/op/relative path); `view` gained `modified`. UI all lazy (`FileEditor.svelte`, `fileOps.ts`, `fileEdit.ts`, Viewer
  Edit button, tree New file/folder, Rename, Delete with entry count). RED seen (13/14 failed). `files_write.rs` 15/15,
  `files.rs` 16/16, ui 277/277, check 0/0, first-load 120.800 of 121.00 KiB. Known: hard links are not detected; WSL
  spaces untested; not checked in a browser. Risk item 2 → independent verify next.
- L7 (independent verify of `3d297c9`, `gentle-ai-verify`; S2 unmet) Blockers reproduced: B1 `GIT~1/config` and a junction
  to `.git` wrote/deleted inside `.git`; B2 renaming/deleting a folder that CONTAINS Hydro's state dir (space = home folder)
  removed token/state/audit; B3 saving a non-UTF-8 (Latin-1) file replaced its bytes with U+FFFD; B4 (by reading) the editor
  dropped unsaved text on a tab switch/rename. Worker mwv3v8v3-5-gkxu fixed them test-first (RED seen for each; B1 ran
  the 8.3 case) plus advisories A1 (existing file over 2 MiB → 413), A2 (rename into itself 400, locked target 409),
  A3 (malformed bodies audited), A4 (CRLF restored only when the file was mostly CRLF). Added `FileView.editable`
  (omitted unless false). `files_write.rs` 21/21, `files.rs` 16/16, ui 279/279, check 0/0, first-load 120.801 KiB.
  Known: desktop center-tab close in `App.svelte` can still unmount a dirty editor without asking; hard links; WSL
  spaces; a 1.5 MiB control-character body drops the connection. Re-verify of the fix pending.
- L8 (re-verify of `206981f`; S2 still unmet) Backend attacks all refused (B1 short names/junction chains/`.git` files, B2 state dir
  by casing/short names/junctions, B3 non-UTF-8 and size limits, malformed bodies audited). Unmet only for B4 (unsaved
  text: pressed Edit toggle disarmed the guard; phone tab switch, console tab click, center tab close, space switch unmounted
  a dirty editor) and A1 (locked file write gave 500). Fix (worker mwv4mlbp-7-0ztf), without touching `App.svelte`/`api.ts`
  (first-load budget): the editor keeps its draft in `sessionStorage` (key space + path + base mtime), restores it on
  reopen with "Restored your unsaved changes" + Discard, a draft based on an older mtime is restored but Save shows the
  "changed on disk" conflict; the pressed Edit toggle is inert; A1 → 409 `the file is in use by another program`.
  `files_write.rs` 23/23, `files.rs` 16/16, ui 285/285, check 0/0, first-load 120.808 of 121.00 KiB. Known: a draft of a
  deleted file stays in `sessionStorage` until the path is opened again; not seen in a browser yet.
- L9 (third verify of `ee18aff`, with a real browser check against a scratch daemon) Everything in L8 held (pressed Edit inert; restore after
  Processes, tab close, reload, phone tab switch; Discard/Save/Cancel leave nothing; stale draft ends in "changed on
  disk"; A1 409). Blocker B1: drafts were found by key prefix, so `notes@old.md`'s draft was restored into `notes` and
  then lost. Fix by the parent: one exact key per file, `hydro.draft:["<space>","<path>"]`, the base mtime only in the
  value; saving overwrites in place (also keeps the older draft when the storage is full, advisory A-1). Tests added
  (the verifier's two), ui 287/287, check 0/0. Advisories left: a discard answered while the viewer is re-mounted by a
  resize returns the draft (A-2); a draft of a deleted file stays stored (A-3); permission-denied on open reads as
  "in use by another program" (A-4). Not seen: desktop console-tab click, rename of a dirty open file in a browser.
- L10 (verify of `0baa1d9`, `gentle-ai-verify`) S2 met for every point checked: 80 space/path pairs (`:`, `@`, `/`, case,
  unicode, 5000 chars, quotes) each have their own draft; a full storage keeps the older draft; old-format keys are
  ignored and never restored or cleared; no other reader of the old key; call sites compile (ui 287/287, check 0/0).
  Advisory fixed by the parent: a draft without a stored mtime now saves with an mtime that never matches (conflict
  instead of overwrite). Not run by anyone: the browser repeat of L9 B1, rename of a dirty open file, desktop console-tab
  click. T2 closed on those terms.
- L11 (T6, worker mwv5dhqc-a-yl3c; reproduced in ego lite against a scratch daemon) Cause (H1): a console terminal's first fit ran
  with xterm's pre-renderer cell size; after the WebGL addon loaded nothing refitted, so the grid did not fill the host
  (137x56 sent, canvas 959 px in a 1058 px host, 99 px blank strip) and the PTY kept the wrong size. Fix: `sizeToSend`
  (pure, `terminalSize.ts`: ignore unusable and unchanged grids, send a re-measured one, `force` on attach/visibility)
  and a refit after the addon, after `document.fonts.ready` and after a WebGL context loss; `disposed` guard for a
  terminal a quick switch already unmounted. After: 150x56 at +400 ms, canvas fills the host, one resize frame per
  switch at 1440 and 900 px. H2/H3/H4 not observed. Could NOT reproduce a break by switching alone in ego lite (it only
  broke on the first mount of a document); WebView2 (the installed app) not checked. RED seen (missing export); ui
  293/293, check 0/0, first-load 120.896 of 121.00 KiB (0.104 KiB left). Daemon untouched.
- L12 (T7, beta wsl5 and suite) Beta built from `29d6843`: `beta/Hydro_0.1.0_x64-setup-beta-wsl5.exe` (sha256 6b02f489…) and
  `beta/hydro-beta-wsl5-release.apk` (4108ab5e…); the four stable outputs hashed before and after: identical. Neither was
  installed or run. `cargo test --workspace --no-fail-fast` (no `HYDRO_HOOKS_HOME`): 409 passed, 2 failed, both in
  `wsl_hooks.rs` (`a_daemon_leaves_no_wsl_exe_behind_when_it_stops_during_a_hung_install`,
  `a_daemon_stops_in_seconds_when_the_distro_list_hangs_…`: the accepted shutdown residual of phase 16 L23, "did not stop"
  after ~20 s); ui 293/293. `processes.rs closing_a_console_kills_children_whose_parent_already_exited` failed 3 times
  alone with target dir `hydro-target-bs` but passed in the full suite, at master (7.8 s) and on this branch with a
  fresh target dir `hydro-target-m` (8.1 s): environmental to the old target dir/its processes, not a regression. The
  temporary worktree used for the comparison was removed. (A plain `cargo test --workspace` stops at the first failing
  binary: use `--no-fail-fast`.) Pending: the user's beta test, then the merge.
