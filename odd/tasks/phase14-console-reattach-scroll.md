# Phase 14 — Console loses scroll and clicks after reopening the app

After the agent-skills work: reproduce and fix a console that stops scrolling back and stops taking clicks once the
app was closed and the already-open console is entered again. Branch `fix/phase14-console-reattach-scroll`, merged
into `master`.

## Specs

- S1. "al abrir una xonsola luego cerrar la app ingresar a la consola abierta luego intentar subir para ver el
  contenido anterior a lo que tengo es decir hacer scroll hacia arriba deja de funcionar asi como el dar clic al panel
  se pierde la funcion de dar clic y subir" — after reopening the app and entering a console that was already open,
  scrolling up through the previous output and clicking in the console panel must keep working.
- S2. "despues de las skills resuelve esto" — start after odd/tasks/agent-skills.md is done.

## Tasks

- [x] T1 (S1) UI half: phone swipes scroll shell history (touch.ts) — gentle-ai-worker — done (c43bb7a)
- [x] T3 (S1) Daemon half: replay the TUI modes trimmed from the 512 KiB scrollback on attach — gentle-ai-worker (crates/**) — done (commit: see L5)
- [x] T2 Verify, rebuild installers, merge into master — parent — done (merged into master)

## Log

- L1 (user): "luego anota algo encontre un bug, al abrir una xonsola luego cerrar la app ingresar a la consola abierta
  luego intentar subir para ver el contenido anterior a lo que tengo es decir hacer scroll hacia arriba deja de
  funcionar asi como el dar clic al panel se pierde la funcion de dar clic y subir, despues de las skills resuelve
  esto"
- L2 (parent hypotheses, to confirm): on re-entry the Terminal reconnects and the daemon replays the scrollback after
  `term.reset()`; if the replayed bytes leave the TUI's alternate screen or mouse-tracking modes on (e.g. a TUI such
  as gentle-shell enabled `?1049h`/`?1000h`), xterm has no scrollback in the alternate buffer and wheel/touch go to
  the app as mouse events; or the `replaying` flag never clears so input (incl. mouse reports) is dropped; or a
  stale `inert`/overlay layer (center file tab, sheet, title bar) stays over the console after the window is
  hidden/restored. Platform to confirm with the user (desktop app vs phone app).
- L3 (user): "me paso en la app mobile y parece que es cuando intercambio entre consolas en un mismo proyecto" — the
  Android app; trigger appears to be switching between consoles of the same project (the Terminal is remounted per
  console via `{#key activeConsoleId}` and re-attaches; touch scroll/tap handling in touch.ts and the scroll/claim
  state may not be rebound or may be bound to the old xterm).
- L4 (T1 evidence): reproduced in ego lite phone emulation. Two root causes. (1) UI, fixed: touch.ts turned swipes into
  synthetic WheelEvents; xterm 6 reads the legacy `wheelDeltaY`, which Chromium fills with +deltaY on synthetic events
  (real wheels carry −120/notch), so a shell console never scrolled history back. Now swipes call
  `term.scrollLines(dir)` when no app asked for the mouse and the normal buffer is active; TUIs still get wheel events.
  `bindTouch(host, term)` is lazy-loaded on touch devices (first-load 119.997 KiB). touch.test.ts 6 tests RED → GREEN;
  UI 237/237, svelte-check 0/0 (parent run). hydro-mobile skill updated (swipe rule, new pitfall). (2) Daemon, open:
  the scrollback is the last 512 KiB of raw bytes trimmed blindly (crates/hydrod/src/console.rs:17, 278-280);
  gentle-shell sends `?1049h ?1000h ?1002h ?1003h ?1006h ?2004h` once at start, so after >512 KiB of repaints a
  console switch (remount, App.svelte:1073) or app reopen replays without those modes → the new xterm stays in the
  normal buffer without mouse tracking: taps become selection clicks and swipes no longer reach the TUI (reproduced
  with a fake TUI: 14 events live, 0 after a switch). Ruled out: stale listeners, overlays, mode leaks between
  consoles. Fix (T3): a streaming DECSET/DECRST tracker over trimmed bytes, prefixed on attach.
- L5 (T3 evidence): new pure tracker `crates/hydrod/src/modes.rs` (DECSET/DECRST 47/1047/1049, 9/1000/1002/1003,
  1005/1006/1015/1016, 1004, 2004, 1, 25; RIS and DECSTR; state carries across chunks) fed with the bytes trimmed off
  the 512 KiB scrollback; `Scrollback` in console.rs trims whole escape sequences (≤64 bytes) and `attach()` sends
  `restore()` (alternate screen first, `?25l` last) before the kept bytes, so later mode changes still win. No
  protocol change. Test `a_new_attach_restores_the_tui_modes_trimmed_off_the_scrollback` RED → GREEN + 8 unit tests.
  e2e in ego lite phone emulation with a fake TUI (same modes as gentle-shell, 800 KiB repaints): tap 2 / swipe 5
  mouse reports live, after a console switch and after a reload (L4: 0 after a switch). hydro-daemon skill updated;
  the parent bumped hydro-architecture's hydrod lib.rs refs by +1 (new `mod modes;` at line 20). Parent run: Rust
  287/287, UI 237/237. Open: OSC/DCS payloads are not tracked as strings (a mode sequence inside one would count).
- L6 (user): "perfexto ya esta rodo mergea todo a main y elimina worktrees" — confirmed working on the S23 FE;
  merged into master (the main branch) and the branch deleted; no extra worktrees remain.
