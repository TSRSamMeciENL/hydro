# Console virtual screen

A console whose program redraws in place (Pi with live widgets) replays as fragments after its oldest output is
trimmed: hydrod keeps raw bytes (`SCROLLBACK_BYTES` 512 KiB, `crates/hydrod/src/console.rs:17`), so the last full frame
is gone. Fix at the root: hydrod keeps a virtual terminal per console and an attach sends the current screen, not old
bytes. Replaces the repaint workarounds of `odd/tasks/console-repaint.md`.

## Specs

S1. User (with a screenshot of a Pi console missing text): "se sigue cortando informacion y la consola sigue con bugs, dame resolucion definitiva"; on what is cut: "Faltan partes del texto".
S2. User on the plan: "Primero muestrame el plan priorizando rendimiento", then "En temas de consumo de ram y CPU ordena de forma jerarquica".
S3. User: history per console "2.000 líneas (recomendado)" — the option read "~6 MB por consola ancha; más historia al volver".
S4. User approved `npm run conpty` ("Sí, descárgalo") so console tests run on this machine.
S5. User approved the recommendation (L3: crate `vt100`, visible screen plus the history sent apart): "Si de una".

## Tasks

T1 (S1, S3, S5) daemon: each console feeds its PTY output to a `vt100::Parser` (rows/cols = the PTY size, 2000 lines of scrollback) on the reader thread; resizes reach the parser; an attach replays the history rows then the visible screen with its modes (`state_formatted`), so the client gets the whole current screen and can scroll up; the byte scrollback, its trimmed-modes tracking (`modes.rs`) and the attach repaint nudge (`Client::repaint`, `REPAINT_*`) are removed when nothing else needs them. RED first: an integration test in `crates/hydrod/tests/consoles.rs` whose program redraws a status area in place for more than 512 KiB, then an attach whose replay must leave a terminal showing the full last frame. Route: worker in worktree `hydro-wt/screen` (branch `wt/screen`). Risk: item 3 (the replay every client receives changes). Commit: pending.
T2 Independent verify (`gentle-ai-verify`), then release on the user's word.

## Log

L1. Cause (console-repaint L2, L7): replay is the last 512 KiB of raw bytes; pi-tui redraws differentially, so once the last full frame is trimmed the replay draws fragments; the size-nudge repaints depend on Pi answering in time.
L2. Benchmark (scratch crate in %TEMP%, 64 MB Pi-like stream: coloured scrolling lines + in-place redraw of the bottom 6 rows, 200x50, 2000 lines history, 3 runs, release build, counting allocator):
- RAM per console: vt100 0.18.1 2.12 MB; avt 0.21.0 6.63 MB; alacritty_terminal 0.26.0 11.68 MB.
- Throughput: avt 94-124 MB/s; alacritty 65-103; vt100 44-75 (Pi writes well under 1 MB/s).
- Worst 4 KiB chunk: 0.9-9 ms for all three, varying run to run (scheduling noise suspected, not proven).
- Dump: vt100 `state_formatted` 0.08-0.16 ms / 2 KiB, avt `dump` 0.12-0.17 ms / 3 KiB — both the visible screen only, no history; alacritty has none.
L3. Recommended vt100 (lowest RAM by 3x, smallest dump, CPU ample), with the history rows sent apart before the screen so scrolling up still works. User approved (S5). ConPTY 1.25.261109001 fetched to `vendor/conpty/x64` (S4).
L4. T1 (worker mxf5jf6g): `vt100 =0.18.1` parser per console (2000 lines), attach replays history rows then `state_formatted`; removed the 512 KiB byte scrollback, `modes.rs` and the repaint nudge. RED on 4b880aa: fragments after 40000 in-place redraws; 3000 lines replayed. Commit `ce0ae1e`; consoles 25/25 x3. Measured in hydrod's shape: 6.47 MB per 200x50 console with full history, attach render 219 KiB in 5.3 ms.
L5. Verify (gentle-ai-verify mxf6euet): S1/S3/S5 met, seam/locks/resize/UTF-8/2 clients ok; BLOCKER: attach during an alternate-screen TUI left a blank main screen after it exited (byte replay kept it). User: "Pero turro esos limites es decir tenemos regresion, oprque antes habiamos corregido que no se podia scrollear hacia arriba para ver el historial, entoncfes que diferencia hay?"
L6. Fix (worker mxf7b2d9, RED on ce0ae1e): save main screen + history at the `?1049h/?1047h/?47h` switch and replay it before the TUI screen, dropped on exit; holdback ≤7 bytes for a split switch sequence; re-set `?1004`/`?9001`; per-row SGR reset. Commit `f81b037`; consoles 27/27 x2, lib/bins 124, hooks/helpers/approvals/push ok. Re-verify (mxf7zrb6): all fixed, S1/S3/S5 met, holdback never stalls through ConPTY, no new lock cycle. Advisories kept open: a combined `CSI ?1;1049h` switch is not recognised (falls back to no saved main screen); one read that enters, leaves and re-enters keeps the first saved copy. xterm.js rendering of the row resets not checked here.
L7. Merged to master; release waits for the user's word.
L8. Release run 48169126283 (0.2.7) failed in Test: 4 consoles tests timed out on the GitHub runner (no program output; one showed ConPTY's startup `[6n` reaching the client unanswered); they pass locally. Worker mxf91lyd could not reproduce (120 runs under load, 0 failures): held a split unanswered startup query in `held_len` (RED unit test), and raised the consoles output waits 15 s -> 60 s (the runner used up to 10.4 s of 15 s before this branch). Root cause on the runner unproven; the release run is the check (it publishes nothing unless Test passes).
L9. Retry run 48190754141: consoles 27/27 passed on the runner (the split-query hold and 60 s waits worked); Test failed instead on two unchanged lib tests, `git::...a_git_call_in_a_wsl_space_ends_when_the_daemon_stops` and `github::...a_gh_call_ends_when_the_daemon_stops`: "never reached the hung fake" within 5 s (node start on a loaded runner; both passed in run 48142615682). Their reach wait raised to 30 s; the asserted post-stop bound is unchanged.
L10. Release run 48193926711 (all jobs success) published **v0.2.7**: `Hydro_0.2.7_x64-setup.exe`, `hydro-0.2.7.apk`, `SHA256SUMS.txt`. Pending: the user checks real Pi / gentle-shell consoles (switch away while working, come back, scroll up, close a full-screen TUI).
