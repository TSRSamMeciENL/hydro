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

- [ ] T1 (S1) Reproduce (desktop app and Android app), find the root cause, fix, regression test — gentle-ai-worker — pending
- [ ] T2 Verify, rebuild installers, merge into master — parent — pending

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
