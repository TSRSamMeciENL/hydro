# Phase 21 — The console's bottom is no longer cut off after attaching

Branch `fix/console-resize-on-attach` from upstream master (39618bf). Separate PR to `Fram016/hydro`. English.

## Specs

- S1. User report (verbatim): «mira como se ve en otra sesion la parte de abajo como que no se ve completo por que
  pasa eso» then «pero pasa un rato no mas de ahi ya sale bien» — in the desktop app, a Pi TUI in a WSL console shows
  its bottom rows (input editor, footer) cut off right after the console is shown, until Pi repaints a while later.
- S2. Daemon: when a client attaches to `/api/consoles/{id}/ws` and sends its size, that size reaches the PTY before
  the scrollback replay and `replayed` are sent, so the replay is never painted for a stale grid. A client that sends no
  size within a short grace (≤ ~200 ms) still gets the replay (older clients, phones); the existing `in_use` ownership
  rule for sizes stays as it is.
- S3. UI (`ui/src/lib/Terminal.svelte`): one settled fit per mount instead of several racing ones — measure after
  layout (next animation frame), refit on the next frame after the WebGL addon loads, refit when WebGL fails, and send
  at most the settled grid(s) to the daemon (dedupe kept). Fonts-ready, ResizeObserver and visibility refits stay.
- S4. No regression: console switching, restore per space, reconnect, phone clients and the first-load JS budget
  (≤ 121.00 KiB gzip) keep working.

## Tasks

- [ ] T1 (S2) Daemon: apply the client's first size before the replay, test-first through the console WebSocket
  (crates/hydrod/tests). Risk: item 4 (attach ordering on a live socket).
- [ ] T2 (S3, S4) UI fit sequencing, test-first where the logic is pure (ui/tests), `npm run check`, build, budget.
- [ ] T3 Push and open the PR (parent).

## Log

- L1 (user): see S1; then «si vamos» to: implement the fix as a separate PR, test-first.
- L2 (evidence, read-only diagnosis): replay before reading Resize `crates/hydrod/src/api.rs:728-755`; UI fits at
  `ui/src/lib/Terminal.svelte:217` (pre-renderer), `:146` (sync after WebGL), `:153` (fonts), forced send at `:163`,
  no refit in the WebGL catch `:148-150`; dedupe `ui/src/lib/terminalSize.ts:42-47`; resize path
  `crates/hydrod/src/console.rs:77-117`, `:346-351`. Same family as `odd/tasks/phase17-corrections.md:86-94` (L11).
