# Hydro desktop pitfalls (real incidents)

Each entry comes from an incident in `odd/tasks/phase*.md`, cited by phase and Log id.

- Any 127.0.0.1 port in `main` gets the window commands — do not widen it further (phase 12 L10).
- Native toasts work only from the installed build (phase 10 L4, L11).
- In-app and native toasts both showed in the app (phase 11 L1, L6) — keep `showsToast`.
- Browser `confirm()` looked bad (phase 10 L12, L13) — use `ask()`.
- First-load budget margin was 0.02 KiB (phase 12 L8), then 2 bytes after phase 16 slice A (L8-L9); the limit is now
  145.20 KiB (phase 16 L26) with 121.07 used after the SamDev merge, about 24 KiB left. TitleBar, FileTab, Settings, Ask,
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
- Switching console was reported as a terminal that is "blurry or blank" (SamDev, no phase Log id). Two causes:
  `{#key activeConsoleId}` disposes and recreates xterm, and (a) the replay sends the scrollback without the cursor moves
  a TUI draws with, so with an unchanged grid (`sizeToSend` skips it) the PTY never got a resize and the screen stayed
  half-drawn until the agent wrote again; (b) the WebGL addon's glyph atlas is built at the cell it could measure when it
  loads, before the font and the fit settle, and nothing rebuilt it, so glyphs stayed blurry. `Terminal.svelte` now keeps
  the addon, clears the atlas and `term.refresh`es every row when the renderer loads and when `replayed` arrives, and
  follows the replay with a forced resize and `nudge` (`terminalSize.ts`: the grid one column narrower and back, never
  below the usable minimum, so the shell re-lays out and the TUI redraws). The status line's `Redraw` button
  (`ConsoleStatus.svelte` → App → `Terminal` `redraw()`) does the same on demand. Rendering has no automated test: the
  pure part is `nudge` in `tests/terminalSize.test.ts`; check the real screen in the desktop app.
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
- A toast click carried no identity: the plugin's toasts have no `launch` attribute and no `activationType`, so a
  click on screen reported an action and a click in the Action Center re-launched the app with no data — every click
  opened the *last* toast's console (prs-and-notifications T2). The app now writes the toast XML itself
  (`plan::toast_xml`: `launch="hydro://console/<id>"`, `activationType="protocol"`, a "View console" action with the
  same URL) and shows it through `windows`, so each toast opens its own console (L6, `tauri-app.md`).
- `tauri-plugin-notification` (→ `notify-rust` → `tauri-winrt-notification`) exposes no way to set a toast's
  `launch`/`activationType`, so it cannot tell a toast click which console it was about. Do not go back to the plugin
  for toasts; it left `Cargo.toml` when the app started writing the XML (prs-and-notifications L6).
- A development build must never register `hydro://` nor show toasts with the app's own AUMID: it would take both
  from the installed app. `plan::installed` gates the registration and picks PowerShell's AUMID instead: a build runs
  from a Cargo profile directory (`debug`/`release`, whatever the target dir is called, e.g. `C:\hydro-target\debug`),
  while the installed app lives in Tauri's install directory (`%LOCALAPPDATA%\Hydro`). Look only at the exe's own
  folder: checking every folder up to the drive made a user named `target` lose the identity (L9).
- A toast's text drops characters XML 1.0 cannot carry (controls other than `\t\n\r`, U+FFFE/U+FFFF): a terminal's
  colour escapes in an agent's message made `LoadXml` reject the whole toast and Windows dropped it silently
  (prs-and-notifications L8 advisory).
- The NSIS uninstaller must remove `HKCU\Software\Classes\hydro`: the app writes it while running, and a leftover key
  would point at a deleted exe. It does, through `windows/installer-hooks.nsh` +
  `bundle.windows.nsis.installerHooks` (`NSIS_HOOK_PREUNINSTALL`), which no test can prove: check it on a real
  uninstall.
- A `target="_blank"` link did nothing in the desktop app: WebView2 asks the webview host for a new window and drops
  the navigation when nothing answers. The app now builds its one window in `setup` with `create = false` in the
  config and answers `on_new_window` (https only → default browser, everything else denied); still unobserved in a
  real WebView2 (phase updates L11, L13, T6).
