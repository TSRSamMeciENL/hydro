# hydrod pitfalls (real incidents)

Each entry comes from an incident in `odd/tasks/phase*.md`, cited by phase and Log id. Paths are relative to
`crates/hydrod/src/`.

- Silence-based state flipped working/waiting 8 times in 40 s. Only visible text counts as work, and starting
  lasts 30 s (phase 9 L7).
- Claude bridges and subagents inherit `HYDRO_*` and fired the user's hooks as if they were the main agent.
  `idle_prompt` read as waiting (phase 11 L7).
- gentle-shell's launcher was taken for the main agent, so every Pi hook was dropped and the agent showed
  "1 subagent". The fake agent had no launcher, so tests missed it. Test real tree shapes (phase 12 L3, L7).
- `session_start` hid an open first-launch dialog (phase 12 L10 F1).
- "finished" got lost when the client gave up, or overtook an earlier hook. The fix is the queue and
  `HOOK_REPLY`. A half-written control line crashed the fake agent (phase 12 L11-L13).
- A Claude `Stop` is not the end of a turn when another `Stop` hook blocks it: gentle-ai's review stop hook prints
  `{"decision":"block",…}` when a review is due, Claude continues, and Hydro notified "finished" too early and again
  later. Hydro now reads this machine's `~/.claude/settings.json` (`hooks/install.rs` `claude_stop_may_block`,
  excluding `async` hooks, which cannot block) and holds the notice for `STOP_HOLD` 30 s, released by any working
  hook or by the continuation's own `Stop` (`stop_hook_active`). A distro's or a project's Claude settings are not read
  (odd/tasks/agent-state-precision.md L4, T4).
- Last resize wins: a passive desktop refit gave the phone PC columns. An auto-open sent "opened"; a hidden pane
  sent 2x1 (phase 13 L18-L22, L35).
- Lockout was checked before the owner token, so any web page could lock the desktop out. An unbounded
  `/api/pair` name rotated the audit log away (phase 7 L10, L12).
- Repo-defined filters and a partial-clone lazy fetch ran commands (phase 3 L5). "internal error" hid git's
  message (phase 10 L13).
- A stripped environment created a literal `%USERPROFILE%` folder in a project. See `fill_profile_env`
  (phase 10 L14-L15).
- A late reply to ConPTY's `ESC[c` was typed into the shell. See `STARTUP_QUERIES` and the `replayed` marker
  (phase 6 L4).
- `hydrod start` inherited the caller's stdout pipe and hung the caller. Closing a console missed re-parented
  children (phase 5 L4-L5).
- Ctrl+C did nothing in a console of a daemon started with `hydrod start` (the desktop app's launch path):
  CREATE_NEW_PROCESS_GROUP implies `SetConsoleCtrlHandler(NULL, TRUE)`, and children inherit "ignore Ctrl+C", so
  every console's program ignored the `\x03` ConPTY turns into a CTRL_C_EVENT. `serve` now clears that flag before
  it starts any console (`windows_ctrl_c::enable`, `main.rs`); pinned by
  `tests/service.rs ctrl_c_in_a_console_interrupts_the_program_it_runs`, which runs the real binary, sends `\x03`
  over the console WebSocket and waits for the `exit` frame. A test daemon started in-process inherits the same flag
  from whoever runs the tests, so a Ctrl+C test must clear it (or start the binary through `start`) to be meaningful.
- CORS lacked `PUT`, which broke push registration from the app (phase 13 L8).
- gentle-shell sets its modes once; a replay of raw bytes dropped them once the trim passed them, so a console
  switch or app reopen painted into a normal-buffer terminal without mouse tracking: taps selected text and swipes
  never reached the TUI (phase 14 L4). The console's `vt100` screen now owns those modes and every replay carries
  them; ConPTY passes TUI output through as written and sets `?1004h` itself.
- **Open, not fixed** (phase 18 L6, independent verify of T2): the *read* side is not protected like the write side —
  `file/view` and `file` can read `.git` and Hydro's own state dir when either lies inside a space. Only writes,
  creates, renames and deletes refuse them. Do not describe the read routes as sandboxed against those two paths.
- **Fixed** (phase 18 L7; `fix/stale-ui-chunks`): hydrod served `index.html` with `last-modified` and no `cache-control`, so a
  browser (or a WebView) could keep running the previous UI, and after an update its lazy imports asked for chunks the
  new build no longer served (`Failed to fetch dynamically imported module`). Now `cache_ui` (`api.rs`) answers the
  document (directly or as the SPA fallback) `no-cache` and everything under `/assets/` `public, max-age=31536000,
  immutable`, and the entry (`ui/src/lib/preloadReload.ts`) reloads the page once per 10 s on Vite's
  `vite:preloadError`.
- **A replay was raw bytes, so a differential repaint was cut** (console-repaint L4, solved by console-screen): a TUI
  (Pi with live subagent widgets) repaints only what changed, so once its last full frame fell out of the 512 KiB
  byte buffer, switching back to the console (the UI recreates xterm per switch) painted a mosaic of fragments, and
  a size nudge (rows-1 then back) only worked when the program answered in time. Each console now keeps a `vt100`
  virtual terminal and an attach replays its history rows plus the current screen (`Console::attach`), so nothing
  depends on the program repainting. Filling a test console on Windows still needs VT repaints (`ESC[H ESC[2K`):
  ConPTY coalesces plain lines. A program on the alternate screen has no history to replay.
- **Open, not fixed: Ctrl+C does not interrupt a console's running program on Windows** (user report 2026-12-03,
  `php artisan serve`). The UI sends `\x03` (xterm `onData`; nothing binds plain Ctrl+letter) and the ConPTY host
  processes it (a typed line is cancelled), but no `CTRL_C_EVENT` reaches the console's processes on Windows 11
  10.0.26300.9974, with the vendored ConPTY and with the OS one, default shell or explicit argv; portable-pty spawns
  without `CREATE_NEW_PROCESS_GROUP`, and `AttachConsole` + `GenerateConsoleCtrlEvent` from a helper delivers nothing
  either. Reproduce with a throwaway daemon: console + `ping -t 127.0.0.1`, WS `{"type":"input","data":"\u0003"}`, the
  ping keeps running. The user chose to leave it as is for now (stop it by closing the tab or Procesos → Terminar).
  Candidate fix if reopened: on `\x03`, when the console's input mode keeps `ENABLE_PROCESSED_INPUT` and the root is a
  shell with a live child, terminate that child's tree (never the shell, never an agent TUI running as the root).
