# Hydro desktop pitfalls (real incidents)

Each entry comes from an incident in `odd/tasks/phase*.md`, cited by phase and Log id.

- Any 127.0.0.1 port in `main` gets the window commands — do not widen it further (phase 12 L10).
- Native toasts work only from the installed build (phase 10 L4, L11).
- In-app and native toasts both showed in the app (phase 11 L1, L6) — keep `showsToast`.
- Browser `confirm()` looked bad (phase 10 L12, L13) — use `ask()`.
- First-load budget margin was 0.02 KiB (phase 12 L8), then 2 bytes after phase 16 slice A (L8-L9); the limit is now
  121.00 KiB (phase 16 L26) with 118.68 used after phase 18 T4e, about 2.3 KiB left. TitleBar, FileTab, Settings, Ask,
  TabStrip, FileEditor and QuickOpen stay lazy.
- Error page has no title bar — `show_error` re-enables decorations (phase 12 L8).
- First installer shipped a stale hydrod (phase 10 L7): rebuild `hydrod`, `npm run sidecar`, then build.
- Alternating dev hydrod and installed app rewrites hook paths; Codex re-asks trust (phase 10 L9).
- hydrod from a stripped env created a literal `%USERPROFILE%` folder (phase 10 L14, L15).
- A desktop Terminal's resize took over the phone's console (phase 13 L35) — keep `in_use`.
- A console mounted in an already laid out host fitted its grid with the cell size xterm has before its renderer (the
  lazily loaded WebGL addon) and the system font have measured theirs: the grid did not fill the host (a blank strip at
  the right, the shell wrapping early) and the PTY kept it until something else resized the window. Every mount, the
  renderer arriving and `document.fonts.ready` ask for one more fit, and `terminalSize.ts` `sizeToSend` sends it
  (phase 17 L10, S6).
- A component class named like a global one inherits its rules: the status line's state text used `.st`, app.css's git
  status letter (fixed 12 px wide), and "Working" showed as "Wor" (phase 18 T4). Check `app.css` before naming a class.
- Flex items shrink in proportion to their basis: a long agent activity made the branch and project name shrink to
  "ma…" too. Pin the segments that must stay (`flex: none`, names capped in `ch`) and let only the long one shrink
  (phase 18 T4, `ConsoleStatus.svelte`; layout in `layout.md`).
- A confirmed delete unmounts the editor, and the editor writes its draft on unmount: dropping the tabs before the
  drafts left an orphan draft in `sessionStorage` that came back with the next file of that path. Drop the draft
  first (`dropDrafts`), then unmount/close (phase 18 T4e, L18).
- The viewer's "Discard changes?" guard compares paths, so a rename looked like a switch to another file and asked
  (or worse, dropped the text). A moved path must arrive as the *same* document (`onMoved` + `moveDrafts`, base mtime
  kept), never as a new file (phase 18 T4e).
- The title bar is 32 px now (`--bar` = `--strip`, was 36, phase 18 T3): nobody has looked at the real Tauri window
  since, so verify the strip and the drag region in the installed app before trusting it.
- Syntax colouring loads Shiki and compiles its grammar on the first file of a language: a task of 50-300 ms (once
  730 ms) while that file opens, never while typing or scrolling. Accepted deliberately; a Worker tokenizer was the
  rejected alternative (phase 18 L17).
- Env dumps leaked a token twice (phase 10 L15, phase 12 L10).
- Action Center toast clicks relaunch → the single-instance handler only showed the window, not
  the console (`lib.rs:38,46-48`); it now opens the console of the last toast (prs-and-notifications T2).
- A toast click carried no identity, so any click opened the *last* toast's console: the console id now travels in the
  toast's payload (`extra`) and the toast gets a "View console" button (prs-and-notifications T2, `tauri-app.md`).
- Toast clicks (and the button) are reported only while the toast is on screen; from the Action Center Windows
  re-launches the app with no arguments, so only the last toast's console can be opened there (prs-and-notifications
  T2).
- A `target="_blank"` link did nothing in the desktop app: WebView2 asks the webview host for a new window and drops
  the navigation when nothing answers. The app now builds its one window in `setup` with `create = false` in the
  config and answers `on_new_window` (https only → default browser, everything else denied); still unobserved in a
  real WebView2 (phase updates L11, L13, T6).
