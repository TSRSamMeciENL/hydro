# Console repaint on attach

A console whose scrollback was trimmed replays only differential redraws onto a blank xterm, so switching to a busy
TUI agent (Pi with live subagent widgets) shows a mosaic of line fragments. Fix A: force the program to repaint on attach.

## Specs

S1. User: "Este es un bug comun de la consola pero no se por que se da, basicamente consiste en que tengo varios agentes trabajando dejo el que esta trabajando el avanza aumenta lineas en consola etc no se que mas hace y yo solo cambio a ese agente y de repente se produce el bug como la imagen pero no es siempre y no se de que depende"
S2. User chose fix A: "La opcion A pero no haces release hasta que yo te diga". Fix A as proposed: when the console's scrollback has already been trimmed (its last full frame may be gone), hydrod makes the running program repaint on attach — a size nudge (rows-1, then back to the console's size) — and waits up to REPAINT_GRACE for the answer before sending the replay, so the replay ends with a full frame.
S3. No release until the user says so.

## Tasks

T1 (S1, S2) daemon: `Scrollback` knows it was trimmed; attach nudges a running console's size when trimmed, the final PTY size is unchanged, a console never trimmed attaches exactly as before (no nudge), an exited console is never nudged. RED test in `crates/hydrod/tests/consoles.rs` through the WS API, then fix. Route: inline (worker failed with a provider invalid_request before editing). Commit: see L5.

## Log

L1. User (desktop, Pi console with 5 subagents): S1 verbatim, with a screenshot of the mosaic.
L2. Explore (read-only, mwz5r5au-1-2ipg), not reproduced live: `{#key activeConsoleId}` (`ui/src/App.svelte:1150`) recreates xterm on every switch and `term.reset()` on open, so the replay is the only content; the replay is the last 512 KiB (`console.rs:17`, `Scrollback::push` drains oldest bytes, frame-unaware); modes are restored correctly (phase 14) but not screen contents; `Console::resize` returns `Ok(false)` for the same size (`console.rs:322-337`) and `collect_before_replay` (`api.rs:795-850`) then replays at once, so nothing repaints. Intermittent because it needs both: the last full frame trimmed off (busy widgets fill 512 KiB in minutes) and an attach at the same PTY size (a size change makes Pi repaint).
L3. Options offered: A size nudge on attach when trimmed; B frame-aware buffer (needs a terminal emulator, new dependency); C keep xterms alive per console (UI only, memory and a socket each). User chose A, no release yet (S2, S3).
L4. T1 inline (the worker mwz5wtl2-2-xaxc ended with a provider `invalid_request` before any edit). `Scrollback.cut` set when `push` trims (`crates/hydrod/src/console.rs:447`); `Console::repaint` (`console.rs:387`) resizes a running, trimmed console to rows-1 and back under the size and master locks, final size unchanged; `Client::repaint_trimmed` (`console.rs:110`) only for the client in use; `collect_before_replay` calls it when the client's size changed nothing and waits up to `REPAINT_GRACE` for the answer (`crates/hydrod/src/api.rs:839`). Later same-size resizes after the replay never nudge. Tests (`crates/hydrod/tests/consoles.rs`): `attaching_at_the_same_size_repaints_a_console_whose_scrollback_was_trimmed` (RED without the fix: replay ends `ready\r\n`, no size answer; GREEN: replay ends `size 80x23`, the program's last size is 80x24) and `attaching_at_the_same_size_leaves_an_untrimmed_console_alone` (no size reaches the program). First fill attempt with plain lines never trimmed the scrollback: ConPTY coalesces them; VT repaints pass through. GREEN 2/2 x3. Not verified: real Pi in the desktop app (whether Pi repaints fully on a ConPTY resize), and a passive client (a phone watching while the PC is in use) still gets no nudge by design.
L5. Checks on the branch: consoles 24/24 x3, `cargo test --workspace` 0 failures (35 test binaries ok), clippy 24 warnings before and after with the same per-file counts (none new). Commit and merge in L6.
L6. Commit `29064fd`, merged to master `d142c6c` and pushed. No release (S3).
