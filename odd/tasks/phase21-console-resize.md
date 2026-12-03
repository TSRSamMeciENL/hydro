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

- [x] T1 (S2) (c88a477) Daemon: apply the client's first size before the replay, test-first through the console WebSocket
  (crates/hydrod/tests). Risk: item 4 (attach ordering on a live socket).
- [x] T2 (S3, S4) (f61f70d) UI fit sequencing, test-first where the logic is pure (ui/tests), `npm run check`, build, budget.
- [ ] T3 Push and open the PR (parent).

## Log

- L1 (user): see S1; then «si vamos» to: implement the fix as a separate PR, test-first.
- L2 (evidence, read-only diagnosis): replay before reading Resize `crates/hydrod/src/api.rs:728-755`; UI fits at
  `ui/src/lib/Terminal.svelte:217` (pre-renderer), `:146` (sync after WebGL), `:153` (fonts), forced send at `:163`,
  no refit in the WebGL catch `:148-150`; dedupe `ui/src/lib/terminalSize.ts:42-47`; resize path
  `crates/hydrod/src/console.rs:77-117`, `:346-351`. Same family as `odd/tasks/phase17-corrections.md:86-94` (L11).
- L3 (T1, S2; worker) Daemon: `stream_console` now holds the replay until the attaching client's first size arrives —
  and, when the console took a new size, until the console prints its answer to it (a full-screen program repaints for
  its new grid) — then sends the scrollback, whatever arrived meanwhile, and `replayed`; the rest streams as before.
  Two named bounds: `REPLAY_GRACE` (200 ms: a client that never sends a size still gets its replay) and
  `REPAINT_GRACE` (100 ms, re-armed when a size is applied; a console with nothing to say, a shell prompt, costs the
  client only this). `Console::resize` now reports whether the terminal took a new size, so a size it already had waits
  for no repaint; `Client::resize` keeps the `in_use` and first-size rules and returns that answer. RED through the
  console WebSocket: `consoles.rs a_clients_first_size_reaches_the_console_before_its_replay` (a shell that prints
  `stty size` whenever its terminal changes size, attached with 160x45 over a console spawned 80x24) failed with
  `replay was ""` — the answer arrived after `replayed`; GREEN: 3/3 runs, 0.59 s. `a_client_that_sends_no_size_still_gets_its_replay`
  (its replay within 1 s, and the console keeps 80x24) was green before and after (a guard, not RED). `cargo test -p
  hydrod --test consoles`: 18/19, the failure `a_new_attach_restores_the_tui_modes_trimmed_off_the_scrollback` ("the
  filler is kept") failing identically on the pre-change tree on Linux — its 512 KiB trim boundary is written for
  ConPTY's untranslated output, and a Linux pty turns each `\n` into `\r\n` — so it is pre-existing. Also green:
  `--test processes` 6/6, `--test attachments` 14/14, `--lib` 86/86.
- L4 (T2, S3, S4; worker) UI: every fit a terminal asks for (mount, resize observer, socket opening, WebGL addon,
  WebGL failure and context loss, `fonts.ready`, visibility) now goes through a pure scheduler in
  `ui/src/lib/terminalSize.ts` (`mergeFit` keeps the strongest ask made for one animation frame; `fits` runs one fit
  per frame) instead of running synchronously where it was asked, so the first fit measures a laid out host and the
  attach's forced send is measured in the frame after the socket opens. The WebGL failure path refits now (before, the
  catch did nothing), a WebGL context loss schedules a refit, and the `sizeToSend` dedupe is untouched. RED:
  `ui/tests/terminalSize.test.ts` failed on the missing `fits`/`mergeFit` exports; GREEN: 16/16. `npm test -w ui`
  420/420, `npm run check -w ui` 0 errors 0 warnings, `npm run build -w ui` ok, first-load **118.927** of 121.00 KiB.
  Not seen in a browser (no ego lite run): console switching and restore per space with the new sequencing, a real Pi
  repaint after attach, WSL/ConPTY attach timing.
- L7 (S3 flake, `odd/tasks/prs-and-notifications.md` L8 advisory; worker) The Windows ordering test was flaky (3/17 for the verifier) because its only margin was the production `REPAINT_GRACE` (100 ms) over PowerShell+ConPTY answering a resize under load. Local attempts to reproduce it were all green (17/17 single runs, 80/80 single runs from four parallel loops and 15/15 whole-file runs, both with a parallel `cargo build`; the verifier's observation stands as the RED). The test no longer depends on machine speed: the daemon gained a test-only grace (`Daemon::set_repaint_grace`, the same pattern as `delay_hook_checks`; `Inner::repaint_grace`, initialized to `api::REPAINT_GRACE`, so production is unchanged) and `a_clients_first_size_reaches_the_console_before_its_replay` raises it to 15 s. What it proves is untouched: with a grace of 0 the daemon would send `replayed` before the size answer, so the assertion still fails without the hold. GREEN: `cargo test -p hydrod --test consoles` 22/22 on 18 consecutive runs, each with a parallel `cargo build --release -p hydrod` into a fresh temp target dir loading the machine (`C:\Users\Francisco Lopez\AppData\Local\Temp\hydro-load-release-*`); Unix branch green in the same runs.
- L5 (independent verify, Risk item 4): S2, S3 met; S4 met for budget/deps, browser behaviours unverified. Ordering test 10/10, probes for no loss/dup across the hold, input during hold, disconnect and revoke during hold all green. Advisory fixed here: a size the PTY did not take (failed resize or no PTY) is no longer remembered, so the same size is retried (consoles 18/19, the one failure pre-existing on 671cd19).
- L6 (S3, `odd/tasks/prs-and-notifications.md` T1; worker) The ordering test now also runs on Windows: `a_clients_first_size_reaches_the_console_before_its_replay` lost its `#[cfg(unix)]`, and `size_on_resize_shell()` is per platform (both announce `ready` once they are watching). On Windows (ConPTY) PowerShell listens for the console's own resize events (`ReadConsoleInputW`, a `WINDOW_BUFFER_SIZE_EVENT` carries the new grid) instead of polling `[Console]`. Measured why polling cannot be used: ConPTY sends its cursor-position query `ESC[6n` when it repaints for a new size and the child's `[Console]::WindowWidth` keeps the old value until a terminal answers it (~500 ms ConPTY timeout), so the console's own answer landed 500-650 ms after the resize, always after `replayed`; with the event listener that answer is the console's first output after the size and the replay carries `size 160x45` 3/3 runs. Measured across 5 runs, the answer arrives **10-16 ms** after the resize against the daemon's 100 ms `REPAINT_GRACE`, so the test is not timing-sensitive (~6× margin; the window is `crates/hydrod/src/api.rs:47`). RED on a `git archive 400c1a6` copy with this test file (`C:\hybase1`): `the console answered the client's size before its replay; replay was "…ready\r\n"` 3/3. GREEN here 3/3 alone (0.5 s each); `cargo test -p hydrod --test consoles` 22/22, three runs (5.61 s, 5.67 s, 5.39 s). Limit found and recorded: on Windows the *program's repaint inside the replay* cannot be pinned, because ConPTY asks the terminal before any client can repaint, so the daemon's hold ends at that query; the ordering that does hold there — the client's size reaches the PTY before the scrollback and `replayed` go out — is what the test asserts.
