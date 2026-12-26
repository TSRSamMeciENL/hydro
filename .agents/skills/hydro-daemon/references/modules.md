# hydrod modules

All paths are relative to `crates/hydrod/` unless noted. Line numbers are from the current master at the time of writing; re-grep before
you rely on one.

## Where things are (index)

| Area | Code |
|---|---|
| `Daemon`, monitor tick, hook apply, notify, Tailscale enable | `src/lib.rs:197,629,349,576,1023` |
| Routes and the auth layer (`/pair`, `/hooks`, `/health` are outside it) | `src/api.rs:68-115` |
| PTY, virtual screen (grid + 2000 lines of history), startup queries, sizes | `src/console.rs:17,58,298` |
| Terminal state guess | `src/activity.rs:14-21,73` |
| Agent detection, launcher chain, subagents | `src/agents.rs:62,89,116` |
| Hook signals; installer; hooks in a distro; Pi extension | `src/hooks.rs:101`, `src/hooks/install.rs:264`, `src/hooks/wsl.rs:40`, `assets/pi-hooks.mjs` |
| Subagents and background jobs of a console's Pi, and their cancel channel | `src/helpers.rs`, `api.rs` `list_helpers`/`cancel_helper`/`helpers_poll` |
| Process tree, kill, ancestors | `src/procs.rs:45,145,177` |
| Auth, devices, pairing, lockout | `src/auth.rs:63`, `src/devices.rs:163`, `src/pairing.rs:26`, `src/limit.rs:8-10` |
| Audit, push, Tailscale | `src/audit.rs:45`, `src/push.rs:201`, `src/webpush.rs` (Web Push to browsers), `src/tailscale.rs:22` |
| Updates (GitHub sign-in, access, check, install), DPAPI | `src/updates.rs:33-55,213,255,417`, `src/dpapi.rs:8` |
| WSL paths, distros, console commands | `src/wsl.rs:21,42,82,250` |
| Console kinds (`GET /api/shells`), Git Bash probe | `src/shells.rs:25,43,64` (`override_probe` is a test hook) |
| Hooks in a distro, the probe, the stop flag | `src/hooks/wsl.rs` |
| Wire types | `crates/hydro-proto/src/lib.rs` (`AgentState:56`, `DaemonEvent:120`, `ClientMsg:169`) |
| CLI (`serve`, `start`, `hook`, `hooks`, `push`) | `src/main.rs:264,507,552` |

## lib.rs — `Daemon`

- Purpose: shared state, the 1 s monitor tick, applying hooks, notifications, Tailscale enablement, device and
  push operations. It declares modules at `:3-27`. `pub` modules are `bind`, `service`, `hooks`, `push` and
  `tailscale` (the CLI and tests use them); the rest are private.
- Key items:
  - `Config` (`:94`): `state_dir`, `ui_dir`, `default_shell`, `gh_command`, `wsl_command` (`wsl.exe`; tests pass
    a fake), `wsl_hooks: hooks::wsl::Target` (where a WSL console start installs; tests pass `Off`),
    `tailscale: Arc<dyn tailscale::Cli>`, `push: Arc<dyn push::Transport>`, `github_api` and `github_web`
    (`updates::API`/`updates::WEB` in production, a local fake in tests) and `updates_launcher:
    Arc<dyn updates::Launcher>` (`updates::Process` in production).
  - `Daemon::open` (`:154`).
  - `Found` (`:64`): main agent `kind`, `pid`, `chain`, `since`, `subagents`, `subagents_since`.
  - `agent_of` (`:216`), `publish_agent` (`:242`), `queue_hook` (`:265`), `apply_hook` (`:287`), `notify`
    (`:392`), `tick` (`:424`), `kill_console_tree` (`:526`), `shutdown` (`:544`).
  - `enable_tailscale` (`:772`), `hook_url` (`:819`), `local_client` (`:827`), `enable_tailscale_on_start`
    (`:833`), `install_hooks` (`:851`).
  - Workers: `monitor_loop` (`:897`), `push_worker` (`:918`), `hook_worker` (`:938`), `updates_loop` (`:1313`).
    `updates_loop` wakes every `procs::TICK`, asks `inner.updates.check_due()` (signed in, and no check yet in this run
    or the last one 6 hours ago) and then `check()`, so a signed-in daemon checks at start and every 6 hours and a
    signed-out one never touches the network.
- Constants: `SETTLE` = 3 s (`:46`); `HOOK_REPLY` = 1500 ms (`:50`); `WSL_POLL` = 3 s (`:53`), `WSL_POLL_TIMEOUT`
  = 10 s (`:55`), `RUNNING_TTL` = 30 s (`:57`), `DISTROS_TTL` = 30 s (`:60`); events broadcast capacity 256.
- WSL (slices A-C):
  - `distros()` (`:598`) answers the installed distros from `wsl::distros`, kept for `DISTROS_TTL` (an empty list is
    asked again: a machine without WSL pays nothing). `/api/wsl/distros` and `browse.rs` share it.
  - `install_wsl_hooks` (`:1116`) runs `hooks::wsl::run` for a started console's distro on a thread of its own, at
    every WSL console start, never at daemon start; `Target::Off` returns at once (the test harness). Not waited on
    by `shutdown`; its `wsl.exe` is killed there.
  - `detect_agent` (`:1156`) judges the console's Windows tree first, so an agent it holds always wins; the distro's
    rows are used only when that tree holds no agent. `tick` (`:629`) keeps a hook-established Linux agent while no
    distro list has arrived, drops it once a list holds no agent, and drops its `linux_distros` entry (`:726`).
  - `linux_loop` (`:1229`) sleeps `WSL_POLL`, probes each distro with consoles, and for a console whose hook named a
    distro probes the named one first and then every other running distro, so a wrong, missing or stopped name
    neither hides a live agent nor keeps a dead one. One probe per distro per cycle (`collect` `:1307`);
    `running_distros` (`:1322`) caches `-l --running -q` for `RUNNING_TTL`; `probe` (`:1344`) runs
    `hooks::wsl::PROBE` through `wsl::output_within` (`WSL_POLL_TIMEOUT`). Nothing is ever started for a stopped
    distro.
  - `apply_hook` (`:349`) splits into `windows_sender` (`:425`, unchanged rules) and `linux_sender` (`:486`): the
    latter is judged by the hook's Linux ancestors alone, never by Windows' process table, lets the first hook
    establish the console's agent, and is dropped when the console's Windows tree holds an agent right now.
  - `shutdown` (`:779`) calls `hooks::wsl::kill_in_flight` first, then aborts and awaits the `linux_loop` task. One
    process scan serves every console (`kill_console_tree_with` `:762`).
- Test hooks (`#[doc(hidden)]`): `advance_clock` (`:676`), `send_event` (`:682`), `delay_hook_checks` (`:688`),
  `set_listen` (`:694`).
- Contracts:
  - `agent_of`: hook state (`Reported::of(kind, pid)`) wins while the same agent process lives. With no report,
    it uses the terminal guess, which can never be `Waiting` for pi/claude/codex (`:226`). Subagents above 0
    force `Working` with "N subagent(s) running" unless the agent is waiting (`:232`). `hooks` is
    `reporting`/`silent` only for pi/claude/codex.
  - `apply_hook` also parks a report a `SubagentWait` replaced (`parked`, pruned with the consoles) and gives it
    back on `SubagentDone`; any other signal drops it. `notify` reads `hooks::Notice` for a title ("te espera",
    "ha terminado", "se detuvo con error", "canceló su turno") and a body, and pushes an error or a question at
    high priority and a cancelled turn at normal. The title names the space and, when its folder is a repository,
    the branch checked out there: `<Agent> <what> en <space> · <branch>` (`Place`, `git.rs` `head_branch`, read from
    HEAD on the filesystem: no `git` process, nothing slow). No repository, a detached HEAD or a failure keeps the
    plain `<Agent> <what> en <space>`.
  - `apply_hook` drops a hook with one `info!` line when no agent has been found yet, the kind differs, or the
    sender is not in the main chain. Before dropping, it falls back to a fresh `tree_now` in case a launcher just
    started the real agent. An accepted hook marks the console `hooked`. A settling `Set{Idle, notify}` recounts
    subagents now.
  - `tick` follows earlier pids that got re-parented (same pid and start time). It keeps `since` for the same
    pid. It fires the held "finished" notices after `SETTLE`. It prunes `reported`, `hooked`, `hook_queues` and
    `streamed` for closed consoles, and saves orphans to `processes.json`.
  - `listens_on`/`is_local` (`:708,892`): hooks are accepted from loopback or any of the daemon's own listen
    addresses. `0.0.0.0` counts as no address.
  - `HYDRO_URL` is the first listen address, or `127.0.0.1:<port>` when listening on all interfaces.

## api.rs — routes

- `router` (`:68`). Routes inside the `auth::require_token` layer (`:103`): spaces, consoles, files, git, github,
  processes, `fs/dirs`, `wsl/distros`, shutdown, devices, `devices/self/push`, audit, orphans, machine, preferences,
  updates, events, `consoles/{id}/helpers` and `consoles/{id}/helpers/cancel`. Routes outside the layer: `/pair` (body limit `PAIR_LIMIT` 4096), `/hooks/{agent}` and `/hooks/{agent}/helpers` (`hooks::BODY_LIMIT`) and `/health`
  (header `x-hydrod-pid`). The fallback is a JSON 404 `not found`. `cors::cors` wraps all of `/api`. The UI is
  served from `ui_dir` with an SPA fallback, through `cache_ui`: the document (`/`, `/index.html` or a deep link) gets
  `cache-control: no-cache`, `/assets/…` (hashed by Vite) `public, max-age=31536000, immutable`, and every other file
  keeps its own headers. `/api/*` never carries them.
- Constants: `UPLOAD_LIMIT` 1 GiB, `PAIR_LIMIT` 4096, `DEVICE_FIELD_MAX` 64 characters.
- `ApiErr(StatusCode, String)` renders as `{"error": …}`. `ApiErr::internal` logs the error and returns
  `internal error`, so use it only for real internal failures.
- Owner-only routes take `auth::Owner`: shutdown, devices list/rename/revoke, pairing, audit, network. A device
  gets 403 `owner only`. The updates actions are the exception: they have handlers of their own and answer a device
  key 403 `only the PC's owner can do this` (`updates::owner_only`).
- `agent_hook` (`:561`) reads `x-hydro-linux` first, then checks, in order: non-local → 403 `hooks are local only`.
  Then secret and console: a correct secret passes even a locked IP; otherwise a locked IP gets 429, a missing
  secret 401, and a wrong secret 401 (audited `auth.failed` with the path only, and counted). Then unknown agent →
  404 `unknown agent`. Only now is the body read — up to `LINUX_BODY_LIMIT` 1 MiB with `x-hydro-linux`, else
  `BODY_LIMIT` 64 KiB (413 `hook event too large`); a larger distro body is reduced by `hooks::shrink`. Then bad
  JSON → 400 `invalid JSON`, `x-hydro-distro` is validated (`hooks::wsl::valid_distro`), and the hook is queued and
  answered 204 within `HOOK_REPLY`.
- `hook_console` shares the hook checks (local only, the console's own secret, lockout) between `agent_hook` and
  `helpers_poll`. `list_helpers`/`cancel_helper` are ordinary authenticated routes (owner or a paired device):
  `pi_main` names the console's Pi main agent (and its chain), `helpers::Registry` holds what it reported, and every
  cancel is audited `helper.cancel` `{console_id, kind, result}` — never an id or a label.
- `stream_console` (`:638`): `join` → then `collect_before_replay` reads the client's size (it reaches the console,
  and its virtual terminal, before the replay) → one binary frame with the replay (`Console::attach`: history rows
  oldest first, then the visible screen with its modes) → `{"type":"replayed"}` → `{"type":"exit"}` if the console
  exited → live binary output. Text frames `ClientMsg::Input`/`Resize{cols, rows, in_use?}`.
- `console_ws` and `events_ws` end when `auth::Session` is cancelled (device revoked), with close 1008
  `device revoked` (`close_revoked`, `:629`). Every new WS route must watch `Extension<auth::Session>`.
- `create_console` audits `console.created`. Default size 80×24 (`max(1)`). An empty `command` is refused before any
  WSL work. A WSL space always gets `wsl::console_command` with its Linux path; a Windows space only with
  `wsl: true`, in `wsl::default_distro` with the Windows cwd (none → 400 `WSL is not installed on this machine`).
  `space_view` derives `Space.wsl` from the cwd on every read (`:123`). `start_console` does the resolving and
  spawning for both `create_console` and `restore_consoles`; `opened` adds the result to the space (`register_console`:
  push, audit `console.created`, WSL hooks), saves the space's list and publishes `spaces`.
- Saved consoles (`remember_consoles`, `restore_consoles`, `store::SavedConsole`): every create, rename, reorder and
  close rewrites the space's `consoles` list in `state.json` from the live consoles, in their order, as
  `{name?, command?, wsl?}` — the `CreateConsole` body each console was created with (`Console.kind`, `console.rs`),
  never output, environment or secret. `remember_consoles` reads the live list under the same store lock as the write,
  so two events can never persist the older list last. A write error is logged and never fails the action. `POST
  /api/spaces/{id}/consoles/restore` (404 `space not found`) creates nothing and answers the live consoles when the
  space has any; otherwise it starts the saved list in order, in the space's cwd, with the saved names (`[]` when
  nothing was saved). It holds `Inner::restore_lock` across the emptiness check and the whole loop, so two clients
  opening a project at once never double it, and it never writes `state.json`: a saved console whose kind no longer
  starts is skipped (the entry stays saved for the next open) and the answer is the consoles that did start, 200; the
  start error is answered only when nothing started. A space deleted mid-restore closes what it started and answers
  404. Deleting a space drops its list with the record; a shutdown writes nothing.
- `get_preferences`/`set_preferences` (`:396-415`): the daemon-wide preferences, any authenticated principal (the
  owner token or a paired device key: a phone changes them from its own Settings). The PUT takes the object
  `{"show_ignored": bool}` only (a bare value or a sequence is a 400 `body must be {"show_ignored": true|false}`),
  stores it through `Store::set_show_ignored` and audits `preferences.updated` with the value, never a path or
  contents. The files tree keeps its own `?all=1`; the preference only sets each client's default.

## console.rs — PTY

- `Console::spawn` (`:298`) sets `TERM=xterm-256color`. With a hook URL it also sets `HYDRO_URL`,
  `HYDRO_CONSOLE_ID` and `HYDRO_HOOK_SECRET` (64 hex, not an API key); without one it removes them. It does not
  remove `GENTLE_PI_AGENTS_*`. `Console.wsl` (`:275`) is the distro of a console started as WSL; `Console.kind`
  (`ConsoleKind`) keeps the `CreateConsole` body it was created with (`command`, `wsl`), which is what the space
  saves for a restore. Every console also
  appends the three to `WSLENV` (`:338-341`, `wslenv` `:755`, the user's own entries kept, ours once), so a console
  where the user types `wsl` gives the agent inside the distro its hooks too.
- Constants: `SCROLLBACK_LINES` 2000, `READ_CHUNK` 16 KiB, `STARTUP_QUERIES` (`:22`, the first `ESC[6n` gets
  `ESC[1;1R` and the first `ESC[c` gets `ESC[?1;2c`; both are stripped from the output), `MIN_COLS` 10,
  `MIN_ROWS` 3, `ALTERNATE_ON` (`:29`, the three ways a program takes the alternate screen: `?1049h`, `?1047h`,
  `?47h`) and `SCANNED` (`:33`), the sequences the reader reads itself.
- `Sizes` / `Client` (`:156-254`): `Client::resize(cols, rows, in_use)`, `Client::input` (an interaction applies
  the client's stored size first), and `Drop` (hand the PTY to the most recent remaining client). Each size
  decision logs at debug level as `console size` (`RUST_LOG=hydrod=debug`).
- Size rule: the PTY takes the size of the client in use. A resize with `in_use: true` claims the PTY, and so does
  typing or a click (`activity::is_interaction`). Without `in_use`, only a client's first size claims it. Store
  passive sizes but do not apply them. Ignore sizes below `MIN_COLS` 10 or `MIN_ROWS` 3 (`:25-26`). When the active
  client leaves, the most recently used client takes over.
- `Shared` holds the console's `vt100::Parser` (rows/cols of the PTY, `SCROLLBACK_LINES` of history) next to the
  exit code, `main` and `modes`. The `pump` thread feeds it every byte it reads, under that one lock, so a replay and
  the subscription that follows it are taken together and nothing is lost or replayed twice. `Console::resize`
  resizes it too. `Shared::feed` splits a read at the first `ALTERNATE_ON` sequence and saves `replay` of the main
  screen there, the last moment the parser holds it; the copy is dropped once the parser is off the alternate screen
  again. `Modes` follows the two modes the screen state cannot carry, focus reporting `?1004` and ConPTY's Windows
  input mode `?9001`, sets and resets in order, `ESC c` clearing them. The `pump` holds back (at most 7 bytes) the
  tail of a read that may start a `SCANNED` sequence or, while it is unanswered, a `STARTUP_QUERIES` query
  (`held_len`), so a sequence or query split across two reads is still seen whole, and flushes it at the end: a
  cursor query split before its last byte would otherwise reach the client and ConPTY would wait for its reply.
- `replay` (bottom of the file) is what `attach` sends, rendered under the lock: the history rows oldest first with
  their attributes (`vt100`'s basic formatted capture, every line feed paired with a carriage return so a client
  stacks the rows, each row ending in `ESC[m` and the row that continues it setting the attributes again, so a
  background colour does not paint the next row), then `state_formatted` of the visible screen, which clears the
  visible area and sets the modes a TUI set (mouse, bracketed paste, application cursor, cursor style), then the
  modes `Modes` keeps. The screen rows are part of the history block too: a terminal keeps as history what scrolls
  above the area the screen draws over, so the client keeps its own copy to scroll up. A program on the alternate
  screen has no history (`vt100` disables it there): it is sent the saved main screen first, then `?1049h` and its
  screen, so a client attaching during a TUI still has the history when the TUI leaves (S1). No protocol change:
  plain escape bytes.
- `attach` renders the replay and subscribes under one lock; `watch` is the subscription `collect_before_replay`
  listens to before it; `exit` is the exit code. `agent_state(since)` delegates to `Activity`.

## activity.rs — terminal guess

- Constants: `QUIET` 4 s, `STARTUP_GRACE` 30 s, `INPUT_GRACE` 8 s, `ECHO` 1 s (`:14-21`).
- `Activity::output/input/state` (`:39,60,73`); `is_interaction` (`:103`), which also counts SGR mouse reports.
- Rules:
  - Only visible text counts as work. Titles, cursor moves, modes, queries, kitty graphics and identical
    positioned repaints do not.
  - `Starting` lasts until `STARTUP_GRACE` has passed with no Enter since the agent was found.
  - Only Enter (`\r`, `\n`, kitty `CSI 13 u`) starts a turn. Output within `ECHO` after another key is echo.
  - `Waiting` needs input, then visible output after it, then quiet.
  - Terminal replies (CPR, DA, OSC color, focus, mouse) are not user input.

## agents.rs — detection

- `Kind {id, label}`: pi, claude, codex, opencode, gemini, aider. `BY_STEM` (`:20`, `gentle-shell` → Pi),
  `BY_PACKAGE` (`:37`, matched inside install paths only), `INTERPRETERS` (`:47`).
- `classify` (`:62`), `main_chain` (`:89`), `runs_for_another` (`:104`, any `--mode` or `driven`), `driven`
  (`:110`, `--input-format stream-json`), `subagents` (`:116`, agent descendants through non-agent processes,
  minus bridges), `nearest` (`:140`). `main_chain_in`/`subagents_in` take an `Origin`: in a `Distro` tree the
  chain follows only an interpreter row into the agent it runs, a Pi subagent is a probe-marked row (counted
  once, whatever it starts) and unmarked Pi helpers are transparent; `Windows` reads as before. The daemon
  keeps each distro's last list for `LINUX_TREE_TTL` (30 s) and holds a turn end while the count is unknown.

## procs.rs — process trees

- `TICK` 1 s, `TRACKED_FILE` `processes.json`. Every process is identified by pid and start time.
- `Table::tree` (`:45`, children must start no earlier than their parent), `Monitor::refresh` (full, CPU and
  memory, holds `sys`), `tree_now` (`:99`, Windows Toolhelp parent snapshot plus `lookup`, never waits for the
  tick), `lookup` (`:134`, separate `looked_up` System), `kill` (`:145`, reverse order, start-time checked),
  `ancestors(max)` (`:177`, Toolhelp on Windows).

## hooks.rs, hooks/install.rs, hooks/wsl.rs, assets/pi-hooks.mjs

- `hooks.rs`:
  - Constants: `AGENTS` = claude, codex, pi (`:20`); `BODY_LIMIT` 64 KiB (`:22`); `TEXT_MAX` 200; forward caps 1024
    characters and 64 array items; `CONSOLE_HEADER` `x-hydro-console` (`:29`); `PIDS_HEADER` `x-hydro-pids` (`:33`);
    `LINUX_HEADER` `x-hydro-linux` (`:37`, Linux ancestors as `pid:name`); `DISTRO_HEADER` `x-hydro-distro` (`:40`,
    `WSL_DISTRO_NAME`); `LINUX_BODY_LIMIT` 1 MiB (`:44`); `PIDS_MAX` 16.
  - `permission_request(agent, event)` (`:166`) is true only for Claude's `PermissionRequest`: the single hook Hydro
    may hold for the phone's answer (`main.rs` reads the same predicate for its own wait).
  - `Signal::{Ignore, Clear, Remind, PromptEnd, SubagentWait, SubagentDone, Activity{text}, Jobs{running},
    Set{state,text,notice}}`, `Notice::{Waiting, Finished, Failed, Cancelled}`, `Reported`, `Finish`,
    `signal(agent, event)` (`:101`), and `SUBAGENT_ASKS` ("Un subagente necesita respuesta"), the only text a
    subagent's question ever gets. `Notice` decides a notification's title, body and priority.
  - Claude and Codex: events with `agent_id` → Ignore. `SessionStart` → Remind. `UserPromptSubmit`,
    `PreToolUse` and `PostToolUse` → Working. `PermissionRequest` → Waiting + notify. `Notification`
    `idle_prompt` (or an untyped "waiting for your input") → Remind. `permission_prompt`, `elicitation_dialog`,
    `elicitation_url_dialog` and untyped → Waiting + notify. `Stop` → Idle + notify. `SessionEnd` → Clear.
  - Codex `notify` (`type`): `agent-turn-complete` → Idle + notify, `approval-requested` → Waiting + notify.
  - Pi: `child` or a mode other than `tui` → Ignore. `session_start` → Remind. `session_shutdown` with
    `reason: "quit"` → Clear (a reload, a new session, a resume or a fork → Ignore). `agent_start` and
    `tool_execution_start` → Working. `ui_prompt_start` → Waiting + notify, except an untitled `kind: "custom"`
    prompt (Pi never titles `ctx.ui.custom`; gentle-shell's Panel is one): Ignore unless `tool_asks`, that is a
    tool in `tools` is named `ask_user…` or exactly `gentle_review`. `blocked_start` (gentle-shell's
    `herdr:blocked`, with the label it blocks on) → Waiting + notify; `blocked_end` and `ui_prompt_end` →
    `PromptEnd`: Working only when the last report was Waiting. `agent_settled` says how the run ended in
    `outcome`: `error` → Error + notify (failed), `aborted` → Idle + notify (cancelled), anything else (and an
    older extension naming none) → Idle + notify (finished). `subagent_wait` → `SubagentWait` (Waiting with
    `SUBAGENT_ASKS`, notify once, the report before it parked), `subagent_done` → `SubagentDone` (gives that
    report back, or Clear when there was none). `compacting` → Working "Compactando contexto"; `activity` →
    `Activity` (a failed compaction, a provider limit, `Todos d/t`) with no state change and no notification.
  - `text` makes one line of at most 200 characters ending in `…`. `shrink` (`:266`) reduces a payload to the
    forward caps, the same way `hydrod hook` does, so a hook from a distro may be up to `LINUX_BODY_LIMIT`.
  - `linux_pids` (`:219`) parses `x-hydro-linux` (at most `PIDS_MAX`, `pid:name`); `linux_rows` (`:234`) turns them
    into `procs::Row`s, so Linux pids never reach `Monitor::lookup`/`tree_now` (they collide with Windows pids).
- `hooks/install.rs`:
  - `HOME_OVERRIDE` `HYDRO_HOOKS_HOME` (`:25`; when set, every agent-dir variable is ignored).
  - `CLAUDE_EVENTS` (8), `CODEX_EVENTS` (6, no Notification), `TIMEOUT` 5 s, Codex `SessionEnd` 3 s.
  - `run(dirs, exe, op)` (`:264`) handles Claude `~/.claude/settings.json` (exec form `hydrod hook claude`), Codex
    `hooks.json` plus `notify` in `config.toml` (only when the user has none), and Pi
    `<agent dir>/extensions/hydro-hooks.js`. The agent dir comes from `~/.gentle-shell/config.json` `home`
    (`isolated` by default, `link`, or a path), then the user's own Pi dir.
  - `run_via(files, dirs, via, op)` (`:269`) is the same over the `Files` trait (`:220`): `Local` (`:232`) is this
    disk, `hooks::wsl::WslFiles` a distro's. `Via::Exe` runs `hydrod hook <agent>`; `Via::Script`
    (`<home>/.hydro/hook.sh`, `:212`) runs `sh <path> <agent>`, and only then is an `sh` entry recognized
    (`is_script` `:397`) — the same install run twice never duplicates, and uninstall removes it.
  - Hydro's entries are recognized by `hydrod … hook <agent>`, or in a distro by `sh <path>/.hydro/hook.sh <agent>`.
    The installer backs up `<file>.hydro-backup` once, on install only. It leaves unparseable files alone and skips
    absent agents. It writes through `.hydro-tmp` and a rename. Uninstall deletes a Hydro-created file once it is
    empty. Changes are audited as `hooks.installed`/`hooks.removed`.
- `hooks/wsl.rs` — Hydro's hooks inside a distro:
  - `SCRIPT` (`:26`, `assets/wsl-hook.sh`) is written to `<home>/.hydro/hook.sh` (`SCRIPT_DIR` `:22`, `SCRIPT_NAME`
    `:24`, marker `# @hydro-hooks`): a POSIX `sh` script, same text in every distro, run as `sh <path> <agent>`.
  - The script does nothing without `HYDRO_URL`, `HYDRO_CONSOLE_ID` and `HYDRO_HOOK_SECRET`; then it posts its
    stdin with `curl --config` on a 0600 temp file (secret never in a process's arguments, 3 s max), sending
    `x-hydro-console`, `x-hydro-linux` (its Linux ancestors from `/proc`, nearest first, at most 16) and
    `x-hydro-distro` (`WSL_DISTRO_NAME`, only when plain). It never fails and never waits longer than the Windows
    hook.
  - `run(wsl, distro, target, op)` (`:40`): reads/writes the distro's files through `wsl.exe -d <d> --exec sh -c
    <fixed script> hydro <paths…>` (`WslFiles`, `:171`), so a path can never add an argument and the write happens
    inside the distro (`cat > tmp` then `mv -f`, no 9P rename); the user's file is backed up once, an unparseable
    one untouched. A symlinked config is written through when its target stays under the home and refused
    otherwise. Every `wsl.exe` call is capped at `EXEC_TIMEOUT` 10 s (`:300`) and killed by `kill_in_flight`
    (`:309`, 5 s) when the daemon stops; a distro that stops answering is reported once (`the distro did not
    answer`), not asked per file.
  - `Target` (`:82`): `DistroHome` (production), `Home(path)` (`HYDRO_WSL_HOOKS_HOME`, tests), `Off` (nothing is
    written). `Target::from_env` (`:95`) reads the environment: an overridden distro home wins, and only
    `HYDRO_HOOKS_HOME` set (no distro override) means `Off`, so a test daemon never writes into a distro the user
    runs (phase 16 L19).
  - `covered_distros_with` (`:128`): `hydrod hooks install|status|uninstall` cover the distros that are already
    running and never start a stopped one; a list that does not answer becomes one failed `wsl` line (`exit 1`).
  - `PROBE` (`:30`, `assets/wsl-probe.sh`) prints `pid US ppid US console US name US mark US arg0 US arg1 …` (`mark` is `1` for a gentle-agents child,
    `GENTLE_PI_AGENTS_CHILD=1`, since Pi overwrites its argv on Linux; it becomes `Row.subagent`) for every
    process that inherited a console's `HYDRO_CONSOLE_ID` (`/proc/*/environ` is filtered, never printed);
    `parse_probe` (`:415`) orders each console's processes parents first (`procs::parents_first`).
    `valid_distro` (`:436`) accepts only plain names (no quotes, no leading `-`, ≤ 64 characters).
- `assets/pi-hooks.mjs`:
  - Starts with the marker `// @hydro-hooks`.
  - `target()` returns null without the three `HYDRO_*` variables, when `GENTLE_PI_AGENTS_CHILD === "1"`, or
    when mode ≠ `tui` (`:21`).
  - Sends `x-hydro-pids: process.pid` (and `x-hydro-linux` from its Linux ancestors when `/proc` exists) and posts
    with a 2 s timeout, swallowing errors.
  - Events: `session_start`, `agent_start`, `tool_execution_start`, `ui_prompt_start` (with Pi's `kind` and
    `tools`, the tools running then, tracked by call id), `ui_prompt_end`, `agent_settled`. Tests: `assets/pi-hooks.test.mjs`.

## helpers.rs — a console's subagents and background jobs (S11)

- `helperList` of an agent's Pi extension is posted on `POST /api/hooks/{agent}/helpers`, which holds that request open
  (the channel a cancel travels back on) — see `api-contract.md` §Hooks. This module owns only what hydrod keeps.
- `Registry` (`:default`) per console: the reporting main agent `pid`, when it last reported, the `Vec<Helper>`, the
  queued `Command`s and the `Notify` that wakes the console's open poll. `report`/`list`/`queue`/`take`/`nudge`/
  `forget`; a list is served only for the pid that reported it and only within `TTL` 60 s, so an agent that exited or
  restarted leaves nothing. `poll_timeout` is `POLL` 10 s, and `set_poll_timeout` lets tests never hold a request.
- `parse_body` takes a report whole or not at all: ≤ `LIST_MAX` 50 entries, kind `subagent|job`, id ≤ 128, status ≤ 32,
  label ≤ 120, no control characters (an escape in a label would be painted); `state_of` rolls gentle-pi's task and job
  statuses into `HelperState` (`queued|running|waiting|done|failed|cancelled`), and an unknown word drops the report.
  Wire types: `Helper`, `HelperKind`, `HelperState` (`hydro-proto`).

## auth.rs

- `Principal::{Owner, Device{id,name}}`, `Who {actor, ip: Option<Peer>}`, `Session(CancellationToken)`, `client_ip`.
- `Peer::{Ip(IpAddr), Tailscale(login)}` with `label()` → `100.64.0.5` or `tailscale:ana@example.com`: what the audit
  log and `Device.last_ip` store.
- `peer(&Daemon, &HeaderMap, &Extensions)` (async): the request's `Peer` for the lockout and the audit. A request
  proxied by `tailscale serve` arrives from loopback with `Tailscale-User-Login`; that header is believed only from a
  loopback peer and only while Serve publishes this daemon (`Daemon::served_by_tailscale`, cached `SERVE_TTL` 30 s).
  A browser cannot set it (CORS allows only `authorization`/`content-type`, so its preflight fails), and a local
  process that can already reads this user's owner token. Anything else keeps the connection's address.
- `require_token`: `Authorization: Bearer <k>` or `?token=`. The owner token is matched in constant time before the
  lockout. Device keys are authenticated under the devices lock, the session is taken there too, and the request then
  counts as a `note_device_use`. Missing or empty keys get 401 and do not count toward the lockout. The `Peer` goes
  into the request extensions for `Who`.
- `Owner` extractor; `constant_time_eq`.

## devices.rs

- `devices.json`, with keys stored only as lowercase-hex SHA-256 and the key itself generated from 3 v4 UUIDs.
  `PERSIST_EVERY` 60 s for use timestamps; `flush` on shutdown.
- `register`, `rename`, `revoke` (sets `revoked_at` once and drops the push token), `set_push_token`,
  `drop_push_token`, `push_targets`, `authenticate` (compares against every record).
- Web Push: each record also holds `web_push: Vec<webpush::Subscription>` (`endpoint`, `p256dh`, `auth`), written by
  `add_web_push` (replacing the same endpoint's keys, and dropping that endpoint from every other device: it belongs
  to the browser that subscribed it last; bounded by `webpush::MAX_PER_DEVICE` and `MAX_TOTAL` through
  `Subscribed::{Added, Replaced, Unchanged, Full}`; a browser that moves takes a place instead of adding one, so only
  an endpoint the daemon does not hold counts against `MAX_TOTAL`), removed by `remove_web_push`/`drop_web_push` (a
  push service that answered 404/410) and dropped with the device by `revoke`. Every browser of every unrevoked device
  comes from `web_push_targets`; `web_push_current(endpoint)` is the holder and the subscription **now** (what a queued
  send is built from), `web_push_of(id)` a device's browsers (what a test notification goes to) and `web_push_holder`
  names the device that would lose an endpoint to another. Never listed: `GET /api/devices` shows the
  `Device` fields only.
- Saves are atomic (`.json.tmp` + rename) and roll back in memory on failure. `rfc3339` (`:199`) gives
  millisecond UTC.

## pairing.rs

- `CODE_TTL` 5 min. `ALPHABET` has 32 symbols without 0/O/1/I. Codes look like `HYD-XXXX-XXXX` (40 bits).
- Only one code is open at a time. `take` is constant time. `restore` reopens a code after a failed
  registration, unless a newer code exists.
- The browser flow (browser-phone T1) uses the same code from a link: `POST /api/pair` is what the link's page calls,
  with its own name/platform (`iOS 17.4 · navegador`), so the browser becomes an ordinary revocable device.

## limit.rs

- `MAX_FAILURES` 10 within `WINDOW` 5 min → `LOCKOUT` 5 min, per `Peer`. `fail` returns true once per lockout, which
  is when `auth.locked` is audited.
- `PROXIED_FAILURES` 50: every failure of a `Peer::Tailscale` also spends a shared proxy budget (`fail_proxied`), so a
  rotation of identities cannot keep guessing after one account is locked (`Daemon::locked_out` also asks
  `proxied_locked`). One account's own guesses stay capped at 10.

## audit.rs

- `audit.jsonl`, rotated at 10 MiB to `audit.1.jsonl` (one generation). `SIGNIN_IDLE` 30 min. Pages default to
  100 events, at most 1000. `MAX_DETAIL_CHARS` 1024 (`:29`).
- `record` (`:45`) keeps `at` strictly increasing, sorts `detail` keys, and only warns on a write error (a failed write never fails the request). `read`
  is lossy UTF-8 and skips bad lines.
- `Filter::page/export`: `invalid limit` and `invalid before` errors. `to_csv` writes RFC 4180 with CRLF.

## approve.rs — Claude's permission request answered from the phone

- `Behavior::{Allow, Deny}` with `parse("allow"|"deny")`, `audit()` → `approval.allow` / `approval.deny` and
  `decision()` → Claude's `{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":…}}}`.
- `Approvals`: at most one open request per console, keyed by a random `Uuid::new_v4().simple()` (32 hex). `open`
  (takes `Arc<Self>`, the `Waiting` keeps it), `of(console_id)` (for the push), `decide(id, behavior)` — the id is
  removed before the answer is sent, so it is single-use — and `close(id)`, which returns whether it was still open. A
  `watch` channel carries the answer to the hook; the hook's task waits on it. Dropping a `Waiting` closes its id, so a
  handler that goes away (its hook's client disconnected) never leaves a dead one behind: a later answer finds nothing
  (404) and the console waits again.
- Timings: `WAIT` 90 s, `HOOK_TIMEOUT_SECS` 100 (what the installed `PermissionRequest` hook gets, leaving room for
  `hydrod hook`), `REPLY` = `WAIT` + 4 s (its read timeout), `POLL` 200 ms (how often the wait checks
  `Console::in_use`).
- The approval is opened inside `lib.rs` `apply_hook`, once the hook is accepted from the console's main agent and only
  for a Claude `PermissionRequest` with no client in use, so a subagent's own request and a hook the daemon dropped
  never hold the console's slot; the request is handed back over `queue_hook`'s reply. `api.rs` `agent_hook` waits
  `HOOK_REPLY` for it and treats a timeout as “no request to wait for”. `wait_approval` releases on expiry (auditing
  `approval.expired` with `{}`) or when a client takes the console (audited by nothing), and only when the close found
  the request still open: one the phone already decided answers with that decision, so no expiry is audited over it.
  `pending_approval`, `decide_approval` and `#[doc(hidden)] set_approval_wait` for tests complete it.
- `api.rs` `decide_approval` (route `/approvals/{id}` inside `require_token`: owner token or a paired device key,
  lockout applies; audited with the actor), `main.rs` `hook`/`decision`: only these two lines of stdout are ever
  printed, and only for a 200 that names `allow` or `deny`; `hydrod hook` rebuilds Claude's decision from that behavior
  (`Behavior::parse(..)?.decision()`), so an `updatedInput`, a `systemMessage` or any field a newer daemon adds never
  reaches Claude, and a 204 prints nothing. `hooks/install.rs` `claude_handler` gives `PermissionRequest` its own
  `timeout`; every other event keeps `TIMEOUT` 5.
- `push.rs` `Notice.approval`: the id goes in `data.approval_id`, looked up by `push_worker` for the console's
  notification (no wire change to `DaemonEvent`). Nothing of the tool, its input, a key or a token is added.

## push.rs

- Credential order: `PROTECTED_FILE` `fcm-service-account.dpapi` (Windows DPAPI, CurrentUser), else the legacy plain
  `SERVICE_ACCOUNT_FILE` `fcm-service-account.json` (migrated to `.dpapi` on first read: write, read back, compare,
  delete; kept on any failure), else the built-in sealed credential (`cfg(hydro_fcm_sealed)`, decrypted in memory
  only), else not configured. The local file is re-read when its mtime or size changes. `use_sealed_for_tests` is a
  test seam, never reachable from the CLI or HTTP. `MESSAGE_MAX` 4000
  bytes. `TITLE_MAX` 200. `TOKEN_MAX` 4096. `CONCURRENCY` 4 phones (the browsers have their own dispatch on their own
  tasks, one notice waiting per endpoint and `webpush::CONCURRENCY` sends at once, so a push service that hangs delays
  no phone and no later notification). `TIMEOUT` 15 s.
  Access tokens renew 60 s before
  expiry.
- `Transport` trait (`:47`); `Google` uses reqwest with rustls. `ServiceAccount::parse` never quotes the file.
  JWTs are RS256 signed with ring.
- The message carries `android.priority` `HIGH` for a question or an error and `NORMAL` for a cancelled turn
  (`Notice.priority`), `ttl 3600s`, `channel_id agents` and `tag` = console id, plus data
  `{console_id, space_id, device_id}` and, for a waiting permission request, `approval_id` (`approve.rs`).
- 404 or `UNREGISTERED` → `Outcome::Unregistered`: the token is dropped and `push.removed` is audited. A 401
  clears the cached access token.
- `setup` copies the file through a temp file and a rename (mode 0600 on Unix; plain write on Windows, inside the
  user's profile) and audits `push.configured`. `status` never shows secrets.

## webpush.rs — Web Push to a browser

- The same notification as `push.rs` ([`Notice`]), sent to the browsers a paired device subscribed: RFC 8030 request,
  RFC 8291 `aes128gcm` payload, RFC 8292 VAPID token. Same privacy: `{title, body, console_id, space_id, state,
  priority}` and nothing of the conversation, a command or a tool input; no `approval_id` (iOS web push has no action
  buttons).
- Constants: `VAPID_FILE` (the key file), `SALT_LEN`/`AUTH_LEN` 16, `P256DH_LEN` 65, `RECORD_SIZE` 4096,
  `MAX_PER_DEVICE` 5, `MAX_TOTAL` 20, `CONCURRENCY` = `MAX_TOTAL` (a browser's push service never makes another browser
  wait; the phones' own limit stays `push::CONCURRENCY` 4), `ENDPOINT_MAX` 1024, `JWT_TTL` 12 h, `JWT_REFRESH` 1 h,
  `SUBJECT` `https://github.com/Hydro-APP/hydro` (an `https` URL: Apple takes a URL or a `mailto:` and refuses a subject
  it cannot use with `403 {"reason":"BadJwtToken"}` — `mailto:…@localhost`, which this was, is one of them, and an iPhone
  then shows nothing; a `mailto:` also sent a mailbox to every push service. The `exp` must stay within a day, which 12 h
  is, and Apple asks that a token not be refreshed more often than hourly), `TTL` `3600`, `TIMEOUT` 15 s, `SERVICES`
  (allowlist: apple, fcm, mozilla, Windows push).
- `Vapid` (`load_or_create`, `public_key`, `authorization`): a P-256 ECDSA pair ring makes on first use, kept as PKCS#8
  in the state dir (DPAPI on Windows, 0600 elsewhere, temp file + rename) and in memory by `WebPush`; `authorization`
  (`sign`) signs an ES256 JWT (`aud` the service's origin from `audience()`, `exp` 12 h, `sub` `SUBJECT`) and returns
  `vapid t=<token>, k=<key>`. `WebPush::authorization` is the one callers use: it keeps the header per push service and
  reuses it while it is younger than `JWT_REFRESH` (1 h), so one token serves every browser of a service for an hour and
  a replace is at least 11 h short of the `exp`. The cache is in memory only: a restart signs a new token before the hour
  is up, which is the one case nothing shorter than a persisted cache avoids. A second service (another `aud`) never
  shares a token.
  A corrupt or unreadable key file is an error the daemon logs and fails that push with, never a reason to make a new
  pair: the subscriptions on disk are bound to the old key, so they keep failing until the owner clears the file (the
  browsers then subscribe again under the new key, `webpush.ts` `resync`).
- `check(endpoint, p256dh, auth)` → `Subscription` or `Invalid` (each with a Spanish `message()`): `https`, no
  credentials, port or fragment, on a path, on `SERVICES`; `p256dh` a point on P-256 (`on_the_curve` proves it with a
  throwaway agreement); `auth` 16 bytes. The SSRF guard: hydrod POSTs to whatever an endpoint names, so the host is
  normalised of trailing dots (`web.push.apple.com.`) before the allowlist **and** the token's `aud` see it, and the
  stored endpoint is still the URL the browser gave.
- `record(keys, plaintext, salt, ecdh_secret, as_public)` is the RFC 8291 derivation (HKDF-SHA256 IKM/CEK/nonce,
  AES-128-GCM, header salt + record size + key, `0x02` delimiter), pinned by its Appendix A vector in the unit tests;
  `encrypt` adds the ephemeral key and the agreement. `urgency` is the notice's own `NotifyPriority`, the same
  `HIGH`/`NORMAL` FCM gets (finished, waiting and error are High; only a cancelled turn is Normal), never a state the
  agent has left by the time the push is sent; `payload` carries it and the `state` `lib.rs` `push_web` reads once,
  before it dispatches anything.
- `Transport` (`Request` → `Reply`) is the seam: `Http` (reqwest/rustls, `TIMEOUT`, `redirect::Policy::none()` as
  `updates.rs` builds its client, `e.without_url()` so no failure quotes an endpoint), `NoWebPush` in `tests/common`, a
  recorder in `tests/webpush.rs`. `Outcome::{Sent, Gone, Failed}`: a 3xx is a failed send, never a request re-sent to
  another host; `Gone` (404/410) drops the subscription and audits `push.web.gone`; any other refusal (a 403, say) is
  `Failed` and keeps the subscription, because only 404/410 mean the service forgot it; a send that fails logs `web
  push to device <id> …` with the status only, never the endpoint.
- `refusal(status, body)` is a 4xx's own `reason` out of the service's JSON (Apple: `BadJwtToken`) and nothing else from
  that body: only a short printable reason survives, so no service makes the daemon quote a payload of its own.
  `lib.rs` `send_web_test` (`POST /api/push/web/test`, `api.rs` `test_web_push`) sends `test_payload()` — `{title:
  "Hydro", body:"Prueba de notificación", priority:"high"}`, no `console_id`, so a tap only opens Hydro — to the
  calling device's browsers one at a time under a `Queue` permit, and answers `Answer {service, status, reason}` per
  browser (never an endpoint), audited `push.web.test` with the results alone. A push service that answers nothing (a
  timeout, a refused connection) is that browser's answer, `status: 0` and reason `sin respuesta` (`unanswered()`), never
  a 500 that would lose the other browsers' answers, the audit and still spend the quota; a 404/410 there drops the
  browser and audits `push.web.gone`, exactly as a notification's send does. `limit::Quota` allows 3 a minute per
  device (429 `demasiadas pruebas de notificaciones, espera un minuto`, which sends nothing); a device with no browser
  is a 409 that spends none. This is how a refusal nobody sees in a log becomes visible in Ajustes.
- `Queue`/`Slot` (`lib.rs` `push_web`): at most one notice waiting per endpoint and one task driving it, so a flood of
  notices starts tasks bounded by the subscriptions (`MAX_TOTAL`), never by the notices. `push(endpoint, notice,
  state)` stores the newest notice (replacing the one queued there, which the notification's tag makes irrelevant) and
  answers `Some(slot)` only when nothing was running, so the caller spawns exactly one task per endpoint; `take` gives
  that task the notice to send now and forgets the slot when nothing waits (the next notice starts a new task);
  `permit` is [`CONCURRENCY`]. The loop reads `devices::web_push_current(endpoint)` right before every send: the device
  that holds the browser **now** and the subscription it holds **now**, never the values captured when the endpoint's
  task started, so a browser that renewed its keys or moved to another device mid-send still opens the notice (L9
  R1/R2); a device revoked, a browser unsubscribed or an endpoint that left gets nothing.
- `lib.rs` `queued_web_pushes()` (doc hidden) counts the pushes queued since start, which is how `tests/webpush.rs`
  knows a notice reached the queue before it lets a hung push service answer (3 tests: the flood, the latest notice, a
  revocation with sends queued).
- `lib.rs` `add_web_push` audits `push.web.unsubscribe` with `{"reason": "moved"}` for the device that loses an
  endpoint to another, never with the endpoint.

## updates.rs — in-app updates

- Purpose: sign in to GitHub with the `hydro-updates` App, ask for access to the private `Hydro-APP/hydro`, and
  report/install newer releases (`odd/tasks/updates.md` S2-S4). `GET /api/updates` and the five owner-only actions
  live here; the wire types are `hydro_proto::UpdateStatus`/`UpdateAccess`/`UpdateSignIn`/`UpdateLatest`/`UpdateInstall`.
- Constants (`:33-64`): `CLIENT_ID` `Iv23liHcgcRG4LbC0Goe` (public: it names the App, it is not a secret),
  `API`/`WEB` (production GitHub; tests point `Config` elsewhere), `REPO` `Hydro-APP/hydro`, `ACCESS_REPO`
  `Hydro-APP/access`, `APPROVED_LABEL` `aprobado`, `PROTECTED_FILE` `github-updates.dpapi`,
  `PLAIN_FILE` `github-updates.json`, `ASSET` `SHA256SUMS.txt`, `LIMIT` 300 MiB, `CHECK_EVERY` 6 h,
  `REFRESH_MARGIN` 5 min, `SLOW_DOWN` 5 s, `TIMEOUT` 30 s, `DOWNLOAD_TIMEOUT` 30 min, `OWNER_ONLY` `only the PC's
  owner can do this`, `REFUSED` `GitHub refused the token; sign in again`.
- Sign-in (`start_sign_in` `:263`, `poll_flow` `:958`): `POST <web>/login/device/code` gives `device_code`,
  `user_code`, `verification_uri` (default `https://github.com/login/device`), `expires_in` (default 900 s) and
  `interval` (default 5 s, at least 1). One `Flow` at a time: a second `POST /api/updates/sign-in` while it runs
  answers the same code and starts nothing. A signed-in machine answers 409 `already signed in` and starts no flow
  at all (`sign_in` `:1050`, checked before `start_sign_in`): the user pressing the button again right after a
  sign-in used to get a second code and lose the session (S8, phase updates L12-L14). The poll loop waits the
  interval on the daemon's `Clock` (a test advances it instead of sleeping), then posts
  `grant_type=urn:ietf:params:oauth:grant-type:device_code`: `authorization_pending` keeps waiting, `slow_down` adds
  `SLOW_DOWN`, any other `error` (`access_denied`, `expired_token`, …) ends the flow. A token answer signs the user
  in and **runs the check before ending the flow** (`updates.check().await`, then `end_flow` `:1013`): the flow
  leaves the status only once `account` (and its access, or the check's `error`) is there, so a client polling while
  `sign_in` exists never sees a signed-in machine with neither. The flow also ends at `expires_at` or when the daemon
  drops (its task holds a `Weak<Inner>`).
- Tokens (`Tokens` `:98`, `token_path` `:829`, `read_tokens`/`write_tokens` `:840,867`): `access_token`, optional
  `refresh_token` and `expires_at` (seconds since the epoch) in `<state>/github-updates.dpapi` — DPAPI-sealed for
  this Windows user, a plain `github-updates.json` off Windows. Written through a `.tmp` file and a rename with
  `dpapi::write_private`; a failed read or write only logs. They are never logged, audited, printed or returned by a
  route. At start the token file decides `signed_in` (an `AtomicBool`, so `status()` never awaits the mutex).
- Refresh (`access(force)` `:671`): a token within `REFRESH_MARGIN` of its expiry, or `force`d after GitHub answered
  401 (every GET retries once that way, `:729`), is renewed with `grant_type=refresh_token`; a failed refresh signs
  the user out and deletes the token file.
- Refusal slot (`refusal` `:167`, `refuse`/`end_session` `:293,298`): a sign-out GitHub forced — a 401 from
  `GET /repos/Hydro-APP/hydro` (`collect` `:342`) or a failed refresh — signs out through `refuse(error)` and keeps
  the reason in `refusal`, which `status` (`:224`) reports as `error` **while signed out**. It is in memory only, so
  a restart drops it; `store_tokens` (`:712`) clears it on the next sign-in or successful refresh, and the user's own
  sign-out (`end_session(None)`) clears it too. So the signed-out view can say `GitHub refused the token; sign in
  again` instead of looking like nothing happened (S8). Never a token.
- Check (`check` `:321`, one at a time through `checking`): `GET /user` → `account`; `GET /repos/Hydro-APP/hydro`
  200 → `granted`, 404 → `read_request`, 401 → sign out; then, only when granted, `read_latest`. The result is an
  in-memory `Report` (a restart asks GitHub again), plus `checked_at` and, on failure, `error`. Each failed check
  logs exactly one `update check failed: <error>` warning (`:330`), in the check's own words and never a token; a
  check that signs the user out leaves nothing of that report behind. `available` compares three numbers
  (`parse_version`; the tag's leading `v` is dropped) and only counts while signed in.
- Access (`read_request` `:380`): the newest issue in `ACCESS_REPO` by this login (`creator=…&state=all&sort=created&
  direction=desc&per_page=1`); open → `requested` + `request_url`, closed with `aprobado` → `invited` +
  `invitation_url`, else `none`. So the owner approves by labelling the issue, and accepting the GitHub invitation is
  what makes the repository readable (`granted`).
- Request (`request_access` `:455`): only from `none`; opens an issue titled `Access request: <login>` whose body is a
  fixed English text with hydrod's version and nothing about the machine; an open request or an invitation is
  answered as it is; signed out or granted → 409.
- Install (`begin_install` `:506`, `download_and_launch` `:522`): only when `available`; downloads
  `Hydro_<version>_x64-setup.exe`
  and `SHA256SUMS.txt` into `<state>/updates/`, streaming into the file and hashing as it goes (`download_file`),
  refusing more than `LIMIT` by `Content-Length` or by total bytes; `verifying` → `sums_match` finds the name and the
  sha256 in `SHA256SUMS.txt` (as `sha256sum` writes it, `*` binary marker allowed); a mismatch deletes the file,
  leaves `install.state: failed` with `checksum did not match` and answers 502; else `launching` and `Launcher::launch`.
- The redirect rule (`open_asset` `:625`): the download client follows no redirect itself (`Policy::none`), so each
  hop is read by hand and the bearer token is kept only while `same_origin` holds — GitHub hands an asset to
  `objects.githubusercontent.com`, and that host must never see the user's token. At most 5 hops.
- `Launcher` (`:67`): `launch(&Path)`. `Process` spawns the installer detached (it outlives hydrod); the tests' `Recorder`
  keeps the path, and `NoLauncher` in `tests/common/mod.rs` panics, so no test ever runs an installer.
- Handlers (`:1044-1121`) are thin: `owner_only`, then the `Updates` method, then `d.audit("updates.<action>", who.actor,
  who.ip, json!({}))`. A device key gets 403 `only the PC's owner can do this` on all five actions and a `status()`
  without `sign_in`.

## dpapi.rs — secrets on disk

- `protect`/`unprotect` (`:8,14`, Windows only): `CryptProtectData`/`CryptUnprotectData` with the current user's key
  and `CRYPTPROTECT_UI_FORBIDDEN`, the block freed with `LocalFree`; the error carries Windows' code, never the
  input. So a copy of the file, or another user of the PC, cannot read it.
- `write_private` (`:50,60`): mode 0600 on Unix, a plain write on Windows (the state dir is in the user's own
  profile). Callers write a `.tmp` and rename.
- Used by `push.rs` (`fcm-service-account.dpapi`) and `updates.rs` (`github-updates.dpapi`); off Windows both keep the
  plain file the platform offers. Nothing here logs or prints the bytes.

## tailscale.rs

- `Cli` trait: `status() -> Status::{NotInstalled, Stopped, Running{ip, dns_name}}` and
  `up() -> Up::{Started, NeedsLogin(url), Failed(why)}`, plus the Serve calls the owner's click may make:
  `serve(port) -> Serve::{Off, On, NotEnabled(link), Failed(why)}` (read-only `tailscale serve status --json`) and
  `serve_on(port)` / `serve_off() -> Changed::{Done, NotEnabled(link), Failed(why)}` (exactly
  `tailscale serve --bg --https=443 http://127.0.0.1:<port>` and `tailscale serve --https=443 off`). `System` is the
  real CLI: `tailscale.exe` on PATH, or `C:\Program Files\Tailscale\tailscale.exe`, started without a window.
- `STATUS_TIMEOUT` 3 s. `UP_TIMEOUT` 20 s, `SERVE_TIMEOUT` 20 s. `LOGIN_WAIT` 10 min: an `up` that is waiting for a
  browser login keeps running.
- `Running` requires `BackendState: Running` plus an IPv4 address.
- `parse_serve(json, port)` reads `Web["<host>:443"].Handlers[*].Proxy`: on only when a handler forwards to this
  daemon's loopback port, so another program's port is off. `serve_link` reads the `https://login.tailscale.com/f/serve…`
  URL Tailscale prints while Serve is not enabled for the tailnet; a change that prints it is `NotEnabled`.
- `lib.rs` `enable_tailscale` is serialized and idempotent and adds a listener on `<ts ip>:<port>`; `set_https` shares
  that serialization (`tailscale_op`). API answers: 409 `tailscale is not installed`, `{"state":"needs_login",
  "login_url"}`, network JSON plus `"state":"ready"`, or 502 `tailscale did not start: …` / `cannot listen on …`.
  `https_of` maps `Serve` + `Status` to the `https` field of `GET /api/network`; `without_urls` strips links from an
  audit reason.

## git.rs

- Read-only endpoints: `status`, `branches`, `diff` (`source=worktree|staged|refs`, refs compared from their merge
  base), `log`,
  `commit`. `TIMEOUT` 30 s. `DIFF_LIMIT` 8 MiB (cut at a file boundary). `UNTRACKED_LIMIT` 2 MiB.
- `GitErr` maps to errors: `not a git repository`, a dubious-ownership hint, `invalid ref`, `unknown ref: <r>`,
  `git failed: <msg>` (500, at most 500 characters).
- Hardening (every call goes through `git()`/`Repo::run`, `src/git.rs:73`): fixed `-c` settings, with fsmonitor and
  protocol off (`:94`), inherited `GIT_*` removed (`:99`), `GIT_NO_LAZY_FETCH=1` (`:79`), repo filter drivers
  emptied (`:199`), refs passed after `--end-of-options` (`:169`), `--no-ext-diff --no-textconv
  --ignore-submodules=all`, pathspecs after `--`. No write endpoints; return git's own error text (`:124`).
- WSL space (`wsl::locate` on the dir): `wsl.exe -d <d> --cd <linux path> --exec env <vars> git <-c …> <args>`, no
  shell, the same `-c` settings and variables (set by `env` in Linux, `:87-91`); stderr decoded from UTF-16 when
  `wsl.exe` itself fails (`:121`); no WSL program → `git failed: cannot run WSL`. Windows git would refuse the
  folder (dubious ownership) and read it slowly over 9P. `remotes(dir, wsl)` serves `browse.rs` and `github.rs`.
- A WSL space's git runs through `wsl::output_within` (`:108`), so it ends when the daemon stops; a `wsl.exe` that
  cannot start reads as `timed out after 30 s`. `github.rs` `gh()` wraps its call in `wsl::while_running` (`:78`),
  so `gh` ends at daemon stop for every space.
- `head_branch(dir)` (sync, `pub(crate)`) is the one thing that does not run git: notifications read it from the
  filesystem. It walks up to the first `.git` (a directory, or a linked worktree's file with `gitdir: <path>`,
  absolute or relative to the folder holding it), reads `HEAD`, and takes `ref: refs/heads/<branch>`; a raw sha
  (detached) or any failure is `None`. Unit tests in `git.rs`.

## files.rs

- `Sandbox` (`:65`): `components` (`:89`) rejects rooted paths, `..` and `:`. `resolve` canonicalizes and
  rejects links that leave the space with 400 `path escapes the space`.
- Constants: `VIEW_LIMIT` 2 MiB, `BINARY_SNIFF` 8000, `TEMP_SUFFIX` `.hydro-upload`, `EDIT_SUFFIX` `.hydro-edit`,
  `WRITE_BODY_LIMIT` 8 MiB.
- Uploads are staged and committed together, with no overwrite unless `overwrite=1` (409 `file exists: …`).
  Windows-reserved names are refused. Audits `file.downloaded`/`file.uploaded`.
- Writing (phase 17 T2) never resolves a path the read side would accept blindly: `entry` (`entry()`) splits the
  client path, refuses `.git` at any depth and a name `valid_upload_name` rejects, canonicalizes only the *parent*
  (must exist, be a directory and stay inside the space) and keeps the last component unresolved, so `rename` and
  `delete` act on a link itself. `write_target` follows that last link while it stays inside the space and refuses a
  directory; `protect` refuses the daemon's state dir even when it sits inside a space. Canonical paths are checked
  too, so a `.git` reached through an 8.3 short name (`GIT~1`) or a junction/link is still refused for write, create,
  mkdir, rename (source and target) and delete; `protect` refuses the state dir itself and every folder that contains
  it, so `rename AppData → Moved` cannot take the token, devices and audit with it.
- `PUT …/file` (`write`, `write_text`): 2 MiB of text, `modified` compared to the file's mtime (409 `file changed on
  disk`, nothing written), binary content and binary targets refused, an existing file over the limit read as 413
  `file too large to edit` and a target that is not valid UTF-8 as 400 `cannot edit a file that is not UTF-8` (at
  most `VIEW_LIMIT + 1` bytes are read for those checks), written to `.<uuid>.hydro-edit` in the same directory and
  renamed over the target. Newlines are never normalized: bytes as sent. A locked target (Windows sharing
  violation / access denied) answers 409 `the file is in use by another program` and leaves the file and no temp.
- `POST …/fs` (`fs_change`, `fs_apply`): `create`, `mkdir`, `rename` (never over an existing target, never into the
  folder's own child: 400 `cannot move a folder into itself`), `delete` (a non-empty directory only with
  `recursive`). Audits `file.created`, `file.dir_created`, `file.renamed`, `file.deleted` and, for both routes,
  `file.rejected` `{space_id, op, path, reason}` — never contents; malformed JSON, a non-UTF-8 body and the body
  limit are audited too (empty path).
- `GET …/file/view` gains `modified` (mtime ms, `mtime_ms`) and, for a file whose bytes are not valid UTF-8,
  `editable: false` (the viewer shows the lossy text but offers no Edit; absent means editable): both additive, and
  `modified` is what the editor sends back with a save. The UI's unsaved-changes guard (`fileEdit.ts`
  `unsavedMessage`, `Viewer.svelte`) asks before switching files and before the page unloads; `forSave` restores the
  line ending most of the original file's lines used.
- Phase 18 T2: `file/view?head=1` (`read_head`) reads at most `VIEW_LIMIT` bytes of a file over the limit (`take`),
  so a 9P/WSL space never loads more; NUL in the sniff or an invalid byte keeps `too_large`, input that only ends
  early (the cut split a character) is cut at `valid_up_to`. The view is `truncated: true`, `editable: false`.
- `GET …/files` (`list`, `list_files`): one `ignore::WalkBuilder` over the root with the tree's filters
  (`standard_filters(!all)`, `hidden(false)`, `require_git(false)`), `follow_links(false)`, `.git` pruned by
  `filter_entry`, names sorted per directory; files only, file links kept when their canonical target is a file
  inside the root. `LIST_LIMIT` 20 000 files and `LIST_BUDGET` 5 s stop the walk with `truncated`; then sorted by
  lowercase path (exact path breaks ties).
- Reads are not protected the way writes are: `view`/`download` (and thus `read_head`) can read `.git` and Hydro's own
  state dir when either lies inside a space (phase 18 L6, advisory, open). Only `entry`/`protect` refuse them, and only
  for writes.

## attachments.rs

- `POST /api/consoles/{id}/attachments`: the phone hands the agent an image, or a browser a file dropped on a console
  (it gives the page no path; `odd/tasks/drop-files.md`). One `file` part, any type, `LIMIT` 20 MiB; written to a temp
  name then renamed into `<state>/attachments/<console>/<8 hex>-<name>`; names keep the base name and its extension
  (ASCII letters/digits, ≤ 16), lose control/reserved characters, whitespace becomes `_`; a device name or nothing left
  falls back to `image.<ext>` (image types), `file.<ext>` or `file`.
- Each attach prunes files older than 7 days; `forget(console)` runs on console and space delete. Audits
  `file.attached` with `{console_id, size}` only.
- `wsl_path` = `wsl::mnt_path(path)` when `runs_wsl`: the console was started as WSL, or a `wsl.exe` runs in its
  process tree now (`Monitor::tree_now`, `:155-168`); absent for a non-drive state dir.

## browse.rs

- `GET /api/fs/dirs?path=` (default: home) lists folder names only, never file contents. Marks git repos.
  `suggested_name` comes from the git remote (read with WSL git for a distro folder), else the folder; a distro's
  own root (`\\wsl.localhost\<distro>`) suggests the distro's name (`distro_name` `:70`).
- `roots` (`:162`): drives, then `\\wsl.localhost\<distro>` per `wsl::distros`; `named_roots` names them
  (`<distro> (WSL)`). The distro list is the daemon's, cached 30 s (`lib.rs:598`), which is what stopped every
  listing from running `wsl.exe -l -v` (about 187 ms per call, phase 16 L11 A4).

## wsl.rs — WSL (slices A-C)

- `locate` (`:21`): `\\wsl.localhost\<d>\…` / `\\wsl$\<d>\…`, either slash, any case, also `\\?\UNC\…` →
  `(distro, /linux/path)`; anything else → `None`, and also a path with `"` or a distro starting with `-` (phase 16
  L12). `mnt_path` (`:42`): `C:\a\b` → `/mnt/c/a/b`, `None` for UNC or relative paths.
- `distros` (`:82`): `<wsl> -l -v`, `LIST_TIMEOUT` 10 s through `output_within`, decoded by `decode` (`:54`, UTF-16LE
  with or without BOM, or UTF-8) and `parse_list` (`:65`, skips the localized header, `*` marks the default); any
  failure → `[]`. `default_distro` (`:94`): the default, else the first. `Daemon::distros` caches it 30 s.
- `command` (`:99`) builds an async `wsl.exe` process with `CREATE_NO_WINDOW`; `sync_command` (`:112`) the blocking
  one. `console_command` (`:250`): `[wsl…, -d, d, --cd, cd]` plus `--exec <command…>` when given (the login shell
  otherwise). `is_wsl_process` (`:261`): `wsl.exe`/`wsl`, any case (not `wslhost.exe`).
- `running_list` (`:231`): `-l --running -q`, so asking never starts a stopped distro; `Ok([])` when WSL is missing
  or the call fails, `Err` only when it does not answer within `CALL_TIMEOUT` 20 s (`:126`) — that is what `hydrod
  hooks …` reports instead of leaving WSL out.
- Stopping (`:131-186`): the process-wide flag (`STOPPING`), the `watch` channel behind it, `stopping` (`:141`),
  `stop` (`:146`), `resume` (`:152`, a new daemon), `output_within` (`:189`, async) and `output_with_timeout` (`:204`,
  blocking). Every call returns `None` instead of waiting once the flag is set, and a new one is never started. A
  daemon stops so no `wsl.exe` of it outlives it; the flag is process-wide, so the tests that set it serialize on
  `STOP_TEST`.
- The accepted residual (phase 16 L23): a hung `wsl.exe` on a heavily loaded machine can still make `hydrod stop`
  miss its 20 s window and report `did not stop`.

## github.rs

- Calls `gh api` without a shell, with `GH_PROMPT_DISABLED`, `GH_HOST=github.com`, no `GH_REPO` and no
  `GH_DEBUG`. Comment text goes only through stdin (`--input -`). `TIMEOUT` 30 s. `redact` removes `ghp_…`-style
  tokens from errors.

## service.rs

- `RUN_FILE` `daemon.json`, `LOG_FILE` `hydrod.log`. `running` (`:103`) trusts the run file only when
  `/api/health`'s `x-hydrod-pid` matches.
- Autostart uses `HKCU\…\Run`, value `Hydro` (`:113-114`). `command_line` quotes arguments. `find_ui_dir`.

## bind.rs, cors.rs, clock.rs, store.rs

- `bind.rs`: `DEFAULT_PORT` 7420. Loopback by default, `--tailscale` (from `tailscale ip -4`), or an exact
  `--bind`. Never all interfaces unless asked.
- `cors.rs`: no `Origin` → untouched. A preflight gets 204 with `*`, `GET, POST, PUT, PATCH, DELETE`,
  `authorization, content-type`, max-age 600. Never credentials.
- `clock.rs`: `Clock` with an offset; `now`, `wall` and `advance` serve pairing expiry, lockouts, agent states,
  push token expiry and audit times.
- `store.rs`: `state.json` (spaces with their saved consoles, `show_ignored`) and `token`. `show_ignored` is
  `#[serde(default)]`, so a state file from before phase 17 loads with it false; `SpaceRecord.consoles` is too, so one
  from before the saved consoles loads with `[]`. `Store::save` writes atomically; `set_show_ignored` puts the old
  value back when the write fails, and `set_space_consoles` puts the old list back (`false` and no write when the space
  is gone). The token file must hold at least 32 characters from `[A-Za-z0-9_-]`, else startup fails.

## main.rs — CLI

- Commands: `serve` (default), `start` (hidden, `CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP`, std handles made
  non-inheritable, waits up to 20 s), `stop` (POST `/api/shutdown`, waits up to 20 s), `status` (exit 3 when not
  running), `autostart on|off|status`, `hook <agent> [json]`, `hooks status|install|uninstall`,
  `push setup <file>|status`.
- `fill_profile_env` (`:228`) runs first, except for `hook`.
- `serve` starts with `windows_ctrl_c::enable`: `start` creates it with
  CREATE_NEW_PROCESS_GROUP, which Windows documents as an implicit `SetConsoleCtrlHandler(NULL, TRUE)`, and that
  "ignore Ctrl+C" is inherited by every child — including the programs in the consoles, which then swallowed the
  `\x03` the UI sends. `serve` clears the flag before any console exists, and its own Ctrl+C stays graceful because
  the shutdown races `tokio::signal::ctrl_c`.
- `serve` warns without the sideloaded `conpty.dll`, installs hooks in the background, enables Tailscale with
  paired devices, and prints `open: …?token=<owner token>` (`:342`).
- `hook` (`:488`): silent and always exit 0. No-op without `HYDRO_*`. Stdin capped at 16 MiB; the body must fit
  `BODY_LIMIT` after `shrink`. Sends `x-hydro-pids` = ancestors. 500 ms connect, 2 s read.
- `--shell`/`--gh` take every following value; `normalize` re-parses swallowed options. `--wsl <program…>` (`:145`,
  put last) names the program that runs WSL; tests pass a fake. `serve` takes `wsl_hooks: Target::from_env()`
  (`:335`), and `hook`/`hooks` (`:552-573`) run this machine's install plus, for every distro already running, the
  same op inside it (`covered_distros`), never starting a stopped one; a distro list that does not answer prints
  `wsl: failed: …` and exits 1.

## crates/hydro-proto/src/lib.rs

- Holds every wire type. `AgentState` (`:56`) is `working | waiting | starting | idle`. `AgentInfo` (`:70`) has
  `activity`, `source` (`hook | terminal`) and `hooks` (`reporting | silent`, omitted for agents without hooks).
- `DaemonEvent` (`:120`) is `{"type":"agent"|"notify",…}`. `ClientMsg` (`:169`) is `input | resize{in_use?}`.
  `ServerMsg` is `replayed | exit`.
- WSL: `Space.wsl: Option<WslLocation{distro, path}>`, `Console.wsl: Option<String>`, `CreateConsole.wsl:
  Option<bool>`, `Attachment.wsl_path`, `ConsoleProcess.linux_processes: Option<Vec<String>>` (`:402`, names of a
  console's processes inside its distro, omitted when empty), `DirListing.named_roots: Option<Vec<Root{name, path}>>`, `WslDistro{name,
  default}`; all `skip_serializing_if = "Option::is_none"` (`:640` pins the old shapes).
- Updates (`:640-748`): `UpdateStatus` (every field but `current`, `access` and `available` omitted when absent; pinned
  by `an_update_status_omits_what_it_does_not_know_and_keeps_apk_url_optional`, `:833`), `UpdateAccount{login}`,
  `UpdateAccess` `unknown|none|requested|invited|granted`, `UpdateSignIn{user_code, verification_uri, expires_at}`,
  `UpdateLatest{version, published_at, notes_url, apk_url?}`, `UpdateInstall{state, error?}` with `UpdateInstallState`
  `downloading|verifying|launching|failed`.
- Helpers (`:139`): `Helper{kind, id, state, label}` with `HelperKind` `subagent|job` and `HelperState`
  `queued|running|waiting|done|failed|cancelled` (a closed roll-up, so no client derives a state from a raw word).
- Add new fields with `#[serde(default)]` so older clients and daemons keep parsing.
