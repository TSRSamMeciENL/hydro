# Hydro desktop pitfalls (real incidents)

Each entry comes from an incident in `odd/tasks/phase*.md`, cited by phase and Log id.

- Any 127.0.0.1 port in `main` gets the window commands — do not widen it further (phase 12 L10).
- Native toasts work only from the installed build (phase 10 L4, L11).
- In-app and native toasts both showed in the app (phase 11 L1, L6) — keep `showsToast`.
- Browser `confirm()` looked bad (phase 10 L12, L13) — use `ask()`.
- First-load budget margin was 0.02 KiB (phase 12 L8), then 2 bytes after phase 16 slice A (L8-L9); the limit is now
  121.00 KiB (phase 16 L26) with 117.833 used, about 3.2 KiB left. TitleBar, FileTab, Settings, Ask, ConsoleKind stay
  lazy.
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
- Env dumps leaked a token twice (phase 10 L15, phase 12 L10).
- Action Center toast clicks relaunch → single-instance handler only shows the window, not the
  console (`lib.rs:38,46-48`).
