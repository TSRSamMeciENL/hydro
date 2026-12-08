---
name: hydro-daemon
description: "Trigger: hydrod, Rust daemon, crates/hydrod, crates/hydro-proto, consoles, PTY, agents, hooks, activity, push, tailscale, devices, pairing, lockout, audit, git, files, processes, CLI — module map, invariants, change→files/tests table, TDD through the HTTP/WS API, pitfalls."
---

# hydro-daemon

## Activation

Load before touching `crates/hydrod/**`, `crates/hydro-proto/**`, or running a hydrod binary. Details:
`references/modules.md`, `references/testing.md` (harness, fakes, throwaway daemon, live e2e), `references/pitfalls.md`.

## Hard rules

1. Never print environment variables, not even in a console: consoles inherit hydrod's env plus the user's
   `HKCU\Environment` (portable-pty), which holds a secret (leaked in phase 10 L15, phase 12 L10).
2. Never touch the user's hydrod (`127.0.0.1:7420`, state `%APPDATA%\hydro`). Every `hydrod` command takes
   `--state-dir <scratch>` (plus a free port and `HYDRO_HOOKS_HOME=<scratch home>` for what serves or installs);
   without it `serve` installs hooks into your real home (`main.rs:331-337`). Never run `hydrod autostart on|off`: it
   writes the user's Run key (`service.rs:113`).
3. Git is read-only and hardened: every call goes through `git()`/`Repo::run` (`git.rs:73`); no write endpoints;
   return git's own error text (`git.rs:124`). Hardening: `references/modules.md` (git.rs). A WSL space runs the
   distro's git the same way: `wsl.exe -d <d> --cd <linux path> --exec env GIT_…=… git …` (`git.rs:87-91`).
4. Consoles: the PTY takes the size of the client in use (`console.rs:45-145`); passive sizes are stored. A replay
   starts with the TUI modes trimmed off the scrollback (`modes.rs`).
5. Only the main agent counts. The monitor collapses same-kind launcher chains: the main agent is the innermost
   process (`agents.rs:89`). Accept a hook only when the nearest agent pid in `x-hydro-pids` belongs to the main
   chain (`lib.rs:287`). Subagents (`--mode` Pi) and model bridges (Claude `--input-format stream-json`) never
   report; a dropped hook logs one reason line, never payload or secret.
6. Only explicit signals set "waiting": Claude/Codex `PermissionRequest`, Claude `Notification` questions, Codex
   notify `approval-requested`, Pi `ui_prompt_start` (with `tool_asks`), Pi's `herdr:blocked` and a subagent's question.
   The terminal guess never sets it for pi/claude/codex (`lib.rs:226`). Map `SessionStart`/`session_start` and idle
   reminders to `Signal::Remind`, which never overrides an open question (`hooks.rs:105,114,148`).
7. Notify once per task. Repeating a state does not notify. When the agent settles while subagents or Pi
   background jobs still run, hold "finished" until neither has run for `SETTLE` 3 s (`lib.rs:46,362,491`). A job is
   only a count (`event: "jobs"`); never a command. A Claude `Stop` may not be the end of the turn: when the user's
   `~/.claude/settings.json` holds another non-`async` command hook on `Stop` (gentle-ai's review stop hook can print
   `decision: "block"`), hold "finished" for `STOP_HOLD` 30 s, released by any working hook or by the continuation's
   own `Stop` (`stop_hook_active`); without such a hook it finishes at once. Only this machine's settings are read,
   never a distro's or a project's. Never notify from terminal guesses. A Pi `error` is a state of its own; a cancelled
   turn is idle, "Cancelado", at normal push priority (a question or an error is high), and shutdown reason `quit`
   clears it.
8. Keep hook order. `agent_hook` decides the status code synchronously, queues the hook on the console's worker,
   and answers 204 within `HOOK_REPLY` 1.5 s (`api.rs:553-586`, `lib.rs:265,938`). Never apply a hook inline or
   under the monitor tick's lock: use `Monitor::tree_now`/`lookup` (`procs.rs:99,134`).
9. Only Claude's `PermissionRequest` may wait, and only away from the PC: the daemon holds it for the phone's answer
   (`approve.rs`, `POST /api/approvals/{id}`) and `hydrod hook` prints Claude's decision; an expiry or a client in use
   answers 204 at once, as every other hook does. Detail and audit: `references/modules.md` (approve.rs).
10. The owner token always passes the lockout: it is matched in constant time before the check (`auth.rs:75-77`), and
    a correct hook secret too (`api.rs:568`). Lockout still applies to device keys, wrong keys and `/api/pair`.
11. Push never logs or prints tokens: not the FCM token, the access token or the key (`push.rs:1-3,279-311`).
    Audit `push.*` events without values (`lib.rs:588`).
12. Tailscale: never install it or change its settings. Run only `status --json` and a bare `up`
    (`tailscale.rs:1-2,58-60`). Never audit the login URL.
13. Audit never stores keys, tokens, codes, file contents, the query string, or keystrokes (`audit.rs:1-2`,
    `auth.rs:88`). Detail cap and write errors: `references/modules.md` (audit.rs).
14. No new dependencies without approval.
15. WSL (phase 16 A-C): a space is in WSL only by its cwd, `\\wsl.localhost\<d>\…` or `\\wsl$\<d>\…`
    (`wsl::locate`, `wsl.rs:21`); its consoles and git go through `wsl.exe -d <d> --cd <p> [--exec …]`, no Linux
    shell between (`wsl.exe` prints UTF-16, `wsl::decode`). A distro's agent comes from its hooks and a 3 s `/proc`
    probe; `wsl::output_within` and `hooks::wsl::kill_in_flight` bound every call, so a hung `wsl.exe` never outlives
    the daemon. Detail: `references/modules.md`.

## Where things are

Per-area file:line index: `references/modules.md` (Where things are).

## Decision table

| Change | Touch | Tests |
|---|---|---|
| New agent or launcher shape | `agents.rs` (BY_STEM/BY_PACKAGE, `main_chain`, `runs_for_another`) | `agents.rs` unit, `tests/agents.rs`, `tests/hooks.rs` `a_launcher_chain_is_one_agent…` |
| Hook event mapping | `hooks.rs` signal fns; Pi: `assets/pi-hooks.mjs` | `hooks.rs` unit, `tests/hooks.rs`, `node --test crates/hydrod/assets/pi-hooks.test.mjs` |
| Permission answered from the phone | `approve.rs`, `api.rs` `agent_hook`/`decide_approval`, `main.rs` `hook`/`decision`, `push.rs` `Notice.approval`, `hooks/install.rs` `claude_handler` | `approve.rs` unit, `tests/approvals.rs`, `tests/hooks_install.rs` (the timeout upgrade) |
| Hooked events list | `hooks/install.rs` `CLAUDE_EVENTS`/`CODEX_EVENTS` | `tests/hooks_install.rs` (its upgrade test is the pattern) |
| State, subagents, notify | `lib.rs` `agent_of`/`apply_hook`/`tick`, `activity.rs` | `activity.rs` unit, `tests/hooks.rs` (`subagents_keep…`, `the_events_socket…`) |
| Console WS or size | `console.rs`, `modes.rs`, `api.rs` `stream_console`, proto `ClientMsg` (UI too) | `tests/consoles.rs` |
| New endpoint | `api.rs` router inside `require_token`, proto types, `auth::Owner` if owner-only, `d.audit(...)` if security-relevant, `cors.rs:14` for a new verb | new or nearby `tests/*.rs`, `tests/machine.rs` CORS |
| Git or files | `git.rs` via `Repo::run`; `files.rs` `Sandbox` | `tests/git.rs` (`repository_defined_filters_never_run`, `partial_clones…`, `bad_refs…`), `tests/files.rs` |
| Devices, pairing, lockout | `devices.rs`, `pairing.rs`, `limit.rs`, `auth.rs` | `tests/{devices,pairing,audit}.rs` |
| Push or Tailscale | `push.rs`; `tailscale.rs` + `lib.rs` `enable_tailscale` | `tests/push.rs`, `tests/network.rs` |
| CLI or background service | `main.rs`, `service.rs` | `tests/service.rs`, `help_*` tests |
| WSL spaces, consoles, distros, hooks in a distro, `wsl_path` | `wsl.rs`; `hooks/wsl.rs`; `api.rs` `create_console`/`agent_hook`; `git.rs` `git()`; `browse.rs` `roots`; `attachments.rs` `runs_wsl` | `wsl.rs`/`hooks/wsl.rs` unit, `tests/wsl.rs`, `tests/wsl_hooks.rs`, `tests/wsl_paths.rs` (fake `fixtures/fake-wsl.mjs`; real-WSL tests skip without a distro) |

## How to test

- TDD through the public API: RED is an integration test in `crates/hydrod/tests/<area>.rs` against `common::start`
  (real HTTP and WebSocket on `127.0.0.1:0`) that asserts the status, the exact `{"error":…}` body and that a
  rejected request changed nothing; GREEN makes it pass.
- Use the fakes, never real waits (`advance_clock`, fake agents, `NoTailscale`/`NoGoogle`, `fake-gh.mjs`). Focused
  test first, then `cargo test --workspace`; commands in `references/testing.md`.

## Pitfalls (real incidents)

All of them, with phase/Log ids: `references/pitfalls.md` (gentle-shell launcher taken for the main agent, phase 12
L3, L7; lost "finished", phase 12 L11-L13; last resize winning, phase 13 L18-L22, L35; trimmed TUI modes, phase 14 L4).
