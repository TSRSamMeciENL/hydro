# Testing hydrod

## Layout

- Unit tests sit in `#[cfg(test)]` modules next to the code (25 files in `src/`): `activity.rs`, `agents.rs`,
  `attachments.rs`, `audit.rs`, `auth.rs`, `bind.rs`, `browse.rs`, `console.rs` (the replay: history rows, the
  screen, the alternate screen), `devices.rs`, `files.rs`, `git.rs`, `github.rs`, `hooks.rs`, `hooks/install.rs`,
  `hooks/wsl.rs`, `lib.rs`, `main.rs`, `pairing.rs`, `procs.rs`, `push.rs`, `service.rs`, `tailscale.rs`,
  `updates.rs` (version parsing, `SHA256SUMS.txt` lines, the redirect rule, asset names), `wsl.rs` (path
  translation, `wsl.exe` output parsing). `dpapi.rs` has none: it needs a real Windows user key.
- Integration tests use the public HTTP/WS API. There is one file per area in `crates/hydrod/tests/`: `agents`,
  `audit`, `browse`, `consoles`, `devices`, `files`, `files_list` (quick open), `files_write`, `git`, `github`, `hooks`, `hooks_install`,
  `machine` (CORS and `/api/machine`), `network`, `pairing`, `preferences`, `processes`, `push`, `service`, `spaces`,
  `static_ui`, `updates`, `wsl`, `wsl_hooks`, `wsl_paths`.
- The Pi extension has its own tests: `node --test crates/hydrod/assets/pi-hooks.test.mjs` (pass the file:
  the directory form `node --test crates/hydrod/assets` fails under Node 24).
- Commands:
  - Focused test first: `cargo test -p hydrod --test <file> <test_name>`.
  - Unit tests: `cargo test -p hydrod --lib`.
  - Everything: `cargo test --workspace`.

## common/mod.rs helpers

- `common::start(state_dir)` / `start_with(config)` (`tests/common/mod.rs:66,86`) open a real `Daemon`, listen on
  `127.0.0.1:0` with connect info, and call `set_listen`. They return a `TestServer` with `base`, `addr`, `token`
  and `daemon`, plus the `get`/`post`/`patch`/`delete` builders, which carry the owner bearer token.
  `spaces()` and `create_space()` assert their status codes.
- `common::config` (`:22`) uses default shell `cmd.exe /Q` (Windows) or `/bin/sh`, `gh`, `NoTailscale` (status
  `NotInstalled`; `up` panics) and `NoGoogle` (every push call fails). Tests never reach Tailscale or Google.
  `wsl_command` is the real `wsl.exe`, so `/api/fs/dirs` lists real distros as roots; `tests/wsl.rs` swaps in a fake.
- `common::tempdir()` returns a `TempDir` guard plus its path. Keep the guard alive for the whole test.
- Hostile paths are proved, not assumed: `tests/files_write.rs` writes through `PUT …/file` and `POST …/fs` and, for
  every rejection, asserts the exact status, the exact `{"error"}` and that a `snapshot` of the whole project (paths
  and sizes) did not change. Junctions are made with `mklink /J` (no admin rights) and the test skips with a message
  when the OS refuses; they live inside the test's temp dir, so nothing is left behind.
- `tests/files_list.rs` builds a 20 001-file folder to prove the cap (about 10 s on Windows, mostly file creation;
  the walk itself takes well under a second) and removes its junctions with `remove_dir` before asserting.
  `tests/files.rs` pins the plain `file/view` JSON of a large file key by key, so `head=1` stays opt-in.
- Phase 18 T2 quick open and the head view (`files` 21 tests, `files_list` 8, `files_write` 23): `files_list.rs` covers
  sorted relative `/` paths, ignored files only with `?all=1` (the route ignores the preference), a junction loop and a
  file link never entering the list, exactly 20 000 whole / 20 001 truncated, and 401/404; `files.rs` covers
  `without_head_a_large_file_answers_exactly_what_it_always_did`, the first 2 MiB as read-only, small/binary/non-UTF-8
  unchanged, every refused path answering the same with and without `head`, and every multibyte character split by the
  cut dropped whole (the last four from the independent verifier, phase 18 L6).
- `use_vendored_conpty` puts `vendor/conpty/x64` first on PATH when it exists (`npm run conpty` fetches it, which
  needs network: ask first). With `HYDRO_REQUIRE_CONPTY=1`, the mouse and startup-query tests fail instead of
  passing when the vendor dir is missing (`tests/consoles.rs:220,248`).

## Fakes

- **Injected clock**: `srv.daemon.advance_clock(d)` moves the daemon's `Clock` forward (`clock.rs`). Use it for
  `STARTUP_GRACE`, `INPUT_GRACE`, `SETTLE`, pairing expiry, lockout windows, sign-in idle and push token renewal.
  Never sleep for those. The monitor still ticks every real second (`procs::TICK`), so poll for the effect after
  advancing the clock.
- **Fake terminal agents** (`tests/agents.rs:18` `fake_agent`): node scripts whose path makes them a kind (for
  example `bin/claude.js`). A busy agent prints a dot every 300 ms; a quiet one prints `ready> ` and answers each
  line.
- **Fake TUI** (`tests/consoles.rs` `FAKE_TUI_JS`): a node script driven by typed lines (`on` sets
  `?1049h ?1000h ?1006h ?2004h`, `off`, `ris`, `fill` writes 768 KiB of repaints). ConPTY passes its bytes through as
  written; `replay()` reads what a new attach gets before `replayed`, and `screen_after()` feeds it to a fresh
  `vt100::Parser`, which is how a test checks the screen a client would show. `IN_PLACE_REDRAW_JS` (a frame redrawn
  in place past 512 KiB) and `MANY_LINES_JS` (more lines than the history) pin the replay's two halves.
- **Fake hook agent with a control file** (`tests/hooks.rs:23` `AGENT_JS`, `Control` at `:44`). The agent prints
  `@@HYDRO_URL|HYDRO_CONSOLE_ID|HYDRO_HOOK_SECRET|…@@` once. It then runs one JSON command per complete line
  appended to its control file and writes a result line to `<ctl>.out`:
  - `{"spawn":[…]}` → `spawned <pid>` (child agents and subagents);
  - `{"kill":true}` → `killed`;
  - `{"run":[prog,…],"input":…}` → `ran <status> …`.
- `Control::hook(agent, event)` runs the real `hydrod hook` (`env!("CARGO_BIN_EXE_hydrod")`) as the agent's
  child, so `x-hydro-pids` is real. `hook_from(..., pids, ...)` forges the header.
- Write each command line with a single `write_all`. A half-written line once crashed the agent and looked like a
  slow `hydrod hook` (phase 12 L12; pinned by `the_fake_agent_runs_a_command_once_its_whole_line_is_written`).
- To get the real gentle-shell shape (launcher → Pi), spawn a same-kind child from the fake agent. Fakes without a
  launcher missed the phase 12 L3 bug.
- `srv.daemon.delay_hook_checks(d)` simulates a slow sender check (a refresh under load). It is used by the
  hook-ordering and lost-"finished" tests (`tests/hooks.rs:928,947`; the delay calls are at `:936,955`).
- `srv.daemon.send_event(DaemonEvent::Notify{…})` drives the push worker directly (`tests/push.rs`).
- **Push**: `tests/push.rs` `Fake` implements `push::Transport` and records each call. Its RSA key is generated
  (dev-only `rsa`), and the service account is written into the scratch state dir.
- **Tailscale**: `tests/network.rs:18` `Fake` implements `tailscale::Cli`, with mutable `status`, a scripted `up`
  and an `ups()` counter. `127.0.0.2` stands in for the tailnet IP (`TS_IP`), so the runtime listener binds
  locally.
- **WSL**: `tests/fixtures/fake-wsl.mjs` (via `with_wsl` in `tests/wsl.rs:48`, `fake_wsl` in `tests/wsl_hooks.rs`)
  logs every call to `calls.jsonl`; `-l -v` prints the scenario's `list.txt` in UTF-16 with a BOM, or fails like a PC
  without WSL when there is none; `probe.txt` answers the `/proc` probe; `hang-list.txt`, `hang.txt` (`-d …`,
  anything but a list) and `hang-all.txt` make calls that never answer, each writing its pid so a test can check it
  was killed. Anything else is a console that echoes its arguments. `hydrod start --wsl <program…>` starts a real
  daemon over a fake. Real-WSL tests (`real_*`, `a_real_wsl_space…`) call `real_default`/`distro`, which skip
  (return early with a `skipped:` line) when `wsl.exe -l -q` lists no distro; they work in a scratch
  `/tmp/hydro-test-<uuid>` in the default distro, removed on drop.
- **gh**: `tests/fixtures/fake-gh.mjs` reads `responses.json` and appends every call to `calls.jsonl`. Tests never
  post to real GitHub (phase 4 L3).
- **GitHub updates** (`tests/updates.rs`): `Fake` is a local HTTP/1.1 server (`127.0.0.1:0`, one connection per
  request, `connection: close`) that records every call — method, path, query, `authorization`, `accept`, body — and
  answers by `"METHOD /path"` from `routes`, or from a `queue` consumed in order first (a device flow needs
  pending → slow_down → token). `answer`/`queue`/`calls`/`calls_to`/`count` are the API. A **second `Fake`** stands in
  for the host a release asset redirects to, so a test proves the user's token stays on the first host; an
  `oversized_asset` server announces a 400 MiB `Content-Length` and no body, for the size cap. `Recorder` implements
  `updates::Launcher` and keeps
  the paths it was asked to start (nothing is ever executed); `config_with_updates(state, api, web, launcher)`
  (`tests/common/mod.rs:87`) points `Config::github_api`/`github_web` at the fake and installs that launcher, and the
  default `NoLauncher` panics if an install ever reaches it. `sign_in` drives the device flow by advancing the
  daemon's clock past each interval instead of sleeping, then waits for the check that follows it. Covered:
  signed-out status and the 403 on every owner action for a device key; the code shown to the owner and never to a
  device; pending/slow_down/refusal; the token file not holding plain bytes; refresh before use and after a 401;
  access states; the request issue's exact title and body (never the machine name); install with checksum, redirect,
  deleted mismatch, size cap; sign-out; the start and six-hour checks; and one audit event per action with no value
  in it.
- **Logs**: `tests/hooks.rs:584` `logged(f)` captures `hydrod=info` tracing, for example to assert the "dropped"
  reason lines and that no payload or secret is logged.
- **A second client IP**: lockout tests lock `127.0.0.1`. Read the audit log through a client bound to
  `127.0.0.2` (`tests/audit.rs:34`, `tests/hooks.rs:212`).

## Real-WSL tests (`real_*`)

- They use the default distro (the first `wsl.exe -l -q` lists) and a scratch `/tmp/hydro-test-<uuid>`; without a
  distro they print `skipped:` and return. Check that the distro answers before a run (`wsl.exe -d <d> --exec true`):
  a degraded WSL took 16-31 s per `wsl.exe` call (phase 16 L22). Run them with `--test-threads=1`: they share one
  distro and the process-wide stop flag (`wsl::STOP_TEST` serializes only the tests that set it).
- Build with an **absolute** `CARGO_TARGET_DIR` outside the repo, in Windows form
  (`CARGO_TARGET_DIR=C:\hydro-target`): a real-WSL test spawns the built `hydrod.exe`, and `build.rs` copies ConPTY
  beside it.
- A scratch folder must keep the distro up (`tests/wsl_hooks.rs` holds a `cat` open): WSL shuts an idle distro down
  about 60 s after its last process ends and wipes `/tmp` (phase 16 L22, L23).
- Load-sensitive with a real distro: `a_daemon_leaves_no_wsl_exe_behind_when_it_stops_during_a_hung_install`
  (`tests/wsl_hooks.rs:1227`, failed once as "stopped after 11.25 s") and
  `real_a_daemon_stops_with_hung_installs_and_leaves_no_wsl_behind` (`:913`). With a hung `wsl.exe` and a heavily
  loaded machine, `hydrod stop` can still miss its 20 s window: accepted, phase 16 L23-L24. Rerun alone and report;
  never widen a timeout. `tests/hooks.rs:634 dropped_hooks_are_logged…` is the third known load-sensitive test
  (phase 16 L21).

## Hooks home and child processes

- Any test that starts the `hydrod` binary sets `HYDRO_HOOKS_HOME` to a scratch home (`tests/service.rs:14`,
  `tests/hooks_install.rs:65`, `tests/consoles.rs:275,293`). Otherwise `serve` would rewrite your real
  `~/.claude`, `~/.codex` and gentle-shell extension (`main.rs:331-337`). With `HYDRO_HOOKS_HOME` set, the
  `CODEX_HOME`/`PI_CODING_AGENT_DIR`/`GENTLE_SHELL_*` variables are ignored (`hooks/install.rs:64-68`).
- Hydro also installs into a distro (`hooks::wsl`), so a check needs a second override. `HYDRO_WSL_HOOKS_HOME`
  (`hooks/wsl.rs:18`) points it at a scratch Linux home; `hooks::wsl::Target` is `DistroHome` (production),
  `Home(path)` (this override) or `Off`. The test harness sets `wsl_hooks: Target::Off` (`tests/common/mod.rs`), and
  only `HYDRO_HOOKS_HOME` set — without the WSL one — also means `Off` (`Target::chosen`), so a forgotten override
  writes into nobody's home. A daemon or `hydrod hooks` run against the real distro user's home once did
  (phase 16 L19: `~/.hydro/hook.sh`, `hydro-hooks.js` in the gentle-shell and Pi extension directories): always set
  both overrides for a check.
- Background daemons in tests use `--state-dir <tmp>` and a free port. A `StopOnDrop` guard runs
  `hydrod stop --state-dir <tmp>` even when an assertion panics (`tests/service.rs:32`,
  `tests/hooks_install.rs:441`). Copy that pattern.
- No test calls `hydrod autostart`. Keep it that way: it edits the real `HKCU\…\Run`.

## Build directory

- On Windows a running `target/debug/hydrod.exe` (a dev daemon, a hung test) locks the binary, and `cargo test`
  then fails to relink. Set `CARGO_TARGET_DIR` to an absolute scratch path outside the repo
  (agent-skills L5). Use an absolute path: tests resolve the binary through `CARGO_BIN_EXE_hydrod`, and
  `build.rs` copies the ConPTY next to `<target>/<profile>`.
- Give it in **Windows form** (`CARGO_TARGET_DIR=C:\hydro-target`, not `/c/hydro-target`): `tests/hooks_install.rs`
  (and `tests/hooks.rs`) write the daemon's own path into the agents' hook commands
  (`"<exe>" hook codex`, `hooks/install.rs:318`), and a Git-Bash path in that command is not something Windows can run
  later. Name the directory in your report so it can be removed.

## Load-sensitive tests

- `tests/processes.rs` `closing_a_console_kills_children_whose_parent_already_exited` (Windows only) is a known
  flaky test. It failed on the base too (phase 9 L10).
- `tests/hooks.rs:840` `the_hook_command_posts_stdin_to_the_consoles_daemon` posts a 300 KB stdin hook (`:843`).
  It passes alone and can fail under a loaded full run (phase 12 L7, L11).
- `tests/hooks.rs:854` `the_hook_command_reports_a_large_event_well_within_claudes_hook_timeout` is timing-based
  too: each 300 KB hook must finish in under 3 s (Claude kills a hook after 5 s), so load can fail it (phase 12 L12).
- If either fails:
  1. Rerun it alone.
  2. If it passes alone and fails only under load, report it as known with the output.
  3. Before you call it a regression, run the same test against the base commit in a scratch copy.
- Never widen a timeout or delete an assertion to make a run green without the parent's decision.

## Running a throwaway hydrod

1. Make a scratch dir under the system temp dir with `state/` and `home/`, and pick a free loopback port. Never use
   7420 or omit `--state-dir`: the default `%APPDATA%\hydro` is the user's daemon, and `hydrod stop` without
   `--state-dir` would stop it.
2. With `HYDRO_HOOKS_HOME=<scratch>/home` in its environment, run
   `<target>/debug/hydrod.exe start --port <p> --state-dir <scratch>/state`, adding `--ui-dir ui/dist` if you
   need the UI.
3. `start` prints `open: <url>?token=<scratch token>`. Do not paste that line into reports. When a client needs the
   token, read `<scratch>/state/token` in code.
4. Stop it with `hydrod stop --state-dir <scratch>/state`. Check `hydrod status --state-dir …`: exit code 3 means
   it is not running.
5. Never run `hooks install|uninstall`, `push setup` or `autostart` against the real home or state.

## Live e2e with the real gentle-shell (no prompts)

The goal is to check, against a real Pi, that hooks report and nothing waits or notifies on its own (phase 12 L4f,
L7, L10).

1. Create `<scratch>/home/.gentle-shell/agent`. With `HYDRO_HOOKS_HOME=<scratch>/home`, the installer only writes
   the Pi extension to an agent dir that exists. Under a scratch home without `config.json` it picks
   `<home>/.gentle-shell/agent` (`hooks/install.rs:82-102`).
2. Start the throwaway hydrod as above. Give its environment `PI_CODING_AGENT_DIR=<scratch>/home/.gentle-shell/agent`
   (consoles inherit hydrod's environment), plus the gentle-shell variables the parent prescribes:
   `GENTLE_SHELL_CONFIG=<scratch config>`, `GENTLE_SHELL_NO_AUTO_SETUP=1` and `ENGRAM_STARTUP_POLICY=disabled`.
   This repository does not reference those three, so check them against gentle-shell's docs.
3. Start hydrod with no `GENTLE_PI_AGENTS_*` variable. Consoles do not remove them (`console.rs:202-210`), and the
   extension ignores every event when `GENTLE_PI_AGENTS_CHILD=1` (`assets/pi-hooks.mjs:21`). A hydrod started from
   inside a gentle-agents subagent would look "silent" (phase 12 L7 open note).
4. Create a space on a scratch folder and a console running `gentle-shell`. Never send it a prompt or keys.
5. Poll `/api/spaces` or watch `/api/events` for at least 60 s. Expect Pi `idle`, `source: "hook"`,
   `hooks: "reporting"`, no "N subagent(s) running", no `waiting`, and no `notify` frame. A first-launch dialog may
   legitimately show `waiting`. In that case, report it rather than answering the dialog.
6. Stop the daemon. Report the scratch dirs. Confirm the user's real `~/.claude`, `~/.codex` and
   `~/.gentle-shell` are unchanged.
7. Never dump the console's or your own environment while doing any of this (phase 10 L15, phase 12 L10).
