---
name: hydro-daemon
description: "Trigger: hydrod, Rust daemon, crates/hydrod, crates/hydro-proto, consoles, PTY, agents, hooks, activity, push, tailscale, devices, pairing, lockout, audit, git endpoints, files, processes, hydrod CLI — module map, invariants, change→files/tests table, TDD through the HTTP/WS API, real-incident pitfalls."
---

# hydro-daemon

## Activation

Load before touching `crates/hydrod/**`, `crates/hydro-proto/**`, or running a hydrod binary. Details:
`references/modules.md`, `references/testing.md` (harness, fakes, throwaway daemon, live e2e),
`references/pitfalls.md`.

## Hard rules

1. Never print environment variables, not even in a console: consoles inherit hydrod's env plus the user's
   `HKCU\Environment` (portable-pty), which holds a secret (leaked in phase 10 L15, phase 12 L10).
2. Never touch the user's hydrod (`127.0.0.1:7420`, state `%APPDATA%\hydro`). Every `hydrod start|stop|status|
   hooks install|uninstall|push setup` you run takes `--state-dir <scratch>` (plus a free port and
   `HYDRO_HOOKS_HOME=<scratch home>` for anything that serves or installs). Without it, `serve` installs hooks into your real home
   (`main.rs:330-336`). Never run `hydrod autostart on|off`: it writes the user's Run key (`service.rs:113`).
3. Git is read-only and hardened: every call goes through `git()`/`Repo::run` (`git.rs:67`); no write endpoints;
   return git's own error text (`git.rs:111`). Hardening: `references/modules.md` (git.rs).
4. Consoles: the PTY takes the size of the client in use (`console.rs:45-145`); passive sizes are stored, not
   applied. Replays start with the TUI modes trimmed off the scrollback (`modes.rs`).
5. Only the main agent counts. The monitor collapses same-kind launcher chains: the main agent is the innermost
   process (`agents.rs:89`). Accept a hook only when the nearest agent pid in `x-hydro-pids` belongs to the main
   chain (`lib.rs:281`). Subagents (`--mode` Pi) and model bridges (Claude `--input-format stream-json`) never
   report. A dropped hook logs one reason line, never payload or secret.
6. Only explicit signals set "waiting": Claude/Codex `PermissionRequest`, Claude `Notification` questions, Codex
   notify `approval-requested`, Pi `ui_prompt_start`. The terminal guess never sets it for pi/claude/codex
   (`lib.rs:220`). Map `SessionStart`/`session_start` and idle reminders to `Signal::Remind`. Remind never
   overrides an open question (`hooks.rs:105,114,148`).
7. Notify once per task. Repeating a state does not notify. When the agent settles while subagents still run,
   hold "finished" until no subagent has run for `SETTLE` 3 s (`lib.rs:44,357,485`). Never notify from terminal
   guesses.
8. Keep hook order. `agent_hook` decides the status code synchronously, queues the hook on the console's worker,
   and answers 204 within `HOOK_REPLY` 1.5 s (`api.rs:527-559`, `lib.rs:259,932`). Never apply a hook inline or
   under the monitor tick's lock: use `Monitor::tree_now`/`lookup` (`procs.rs:99,134`).
9. The owner token always passes the lockout. It is matched in constant time before the lockout check
   (`auth.rs:75-77`). A correct hook secret passes it too (`api.rs:542`). Lockout still applies to device keys,
   wrong keys and `/api/pair`.
10. Push never logs or prints tokens: not the FCM token, the access token, or the key (`push.rs:1-3,279-311`).
    Audit `push.*` events without values (`lib.rs:583`).
11. Tailscale: never install it and never change its settings. Run only `status --json` and a bare `up`
    (`tailscale.rs:1-2,58-60`). Never audit the login URL.
12. Audit never stores keys, tokens, codes, file contents, the query string, or keystrokes (`audit.rs:1-2`,
    `auth.rs:88`). Detail cap and write-error handling: `references/modules.md` (audit.rs).
13. No new dependencies without the parent's approval.

## Where things are

| Area | Code |
|---|---|
| `Daemon`, monitor tick, hook apply, notify, Tailscale enable | `src/lib.rs:90,418,281,386,766` |
| Routes and the auth layer (`/pair`, `/hooks`, `/health` are outside it) | `src/api.rs:68-113` |
| PTY, scrollback + trimmed modes, startup queries, sizes | `src/console.rs:22,45,181`, `src/modes.rs` |
| Terminal state guess | `src/activity.rs:14-21,73` |
| Agent detection, launcher chain, subagents | `src/agents.rs:62,89,116` |
| Hook signals; installer; Pi extension | `src/hooks.rs:82`, `src/hooks/install.rs:185`, `assets/pi-hooks.mjs` |
| Process tree, kill, ancestors | `src/procs.rs:45,145,177` |
| Auth, devices, pairing, lockout | `src/auth.rs:63`, `src/devices.rs:163`, `src/pairing.rs:26`, `src/limit.rs:8-10` |
| Audit, push, Tailscale | `src/audit.rs:45`, `src/push.rs:201`, `src/tailscale.rs:22` |
| Wire types | `crates/hydro-proto/src/lib.rs` (`AgentState:33`, `DaemonEvent:97`, `ClientMsg:142`) |
| CLI (`serve`, `start`, `hook`, `hooks`, `push`) | `src/main.rs:249,369,487,532,554` |

## Decision table

| Change | Touch | Tests |
|---|---|---|
| New agent or launcher shape | `agents.rs` (BY_STEM/BY_PACKAGE, `main_chain`, `runs_for_another`) | `agents.rs` unit, `tests/agents.rs`, `tests/hooks.rs` `a_launcher_chain_is_one_agent…` |
| Hook event mapping | `hooks.rs` signal fns; Pi: `assets/pi-hooks.mjs` | `hooks.rs` unit, `tests/hooks.rs`, `node --test crates/hydrod/assets/pi-hooks.test.mjs` |
| Hooked events list | `hooks/install.rs` `CLAUDE_EVENTS`/`CODEX_EVENTS` | `tests/hooks_install.rs` (its upgrade test is the pattern) |
| State, subagents, notify | `lib.rs` `agent_of`/`apply_hook`/`tick`, `activity.rs` | `activity.rs` unit, `tests/hooks.rs` (`subagents_keep…`, `the_events_socket…`) |
| Console WS, size or replay | `console.rs`, `modes.rs`, `api.rs` `stream_console`, proto `ClientMsg` (UI too) | `tests/consoles.rs` |
| New endpoint | `api.rs` router inside `require_token`, proto types, `auth::Owner` if owner-only, `d.audit(...)` if security-relevant, `cors.rs:14` for a new verb | new or nearby `tests/*.rs`, `tests/machine.rs` CORS |
| Git or files | `git.rs` via `Repo::run`; `files.rs` `Sandbox` | `tests/git.rs` (`repository_defined_filters_never_run`, `partial_clones…`, `bad_refs…`), `tests/files.rs` |
| Devices, pairing, lockout | `devices.rs`, `pairing.rs`, `limit.rs`, `auth.rs` | `tests/devices.rs`, `tests/pairing.rs`, `tests/audit.rs` |
| Push or Tailscale | `push.rs`; `tailscale.rs` + `lib.rs` `enable_tailscale` | `tests/push.rs`, `tests/network.rs` |
| CLI or background service | `main.rs`, `service.rs` | `tests/service.rs`, `help_*` tests |

## How to test

- TDD through the public API. RED: an integration test in `crates/hydrod/tests/<area>.rs` against `common::start`
  (real HTTP and WebSocket on `127.0.0.1:0`) fails first. GREEN: make it pass. Assert the status, the exact
  `{"error":…}` body, and that a rejected request changed nothing.
- Use the fakes, never real waits (`advance_clock`, fake agents, `NoTailscale`/`NoGoogle`, `fake-gh.mjs`). Focused
  test first, then `cargo test --workspace`; commands in `references/testing.md`.

## Pitfalls (real incidents)

Top ones (lockout: rule 9); all: `references/pitfalls.md`.

- The gentle-shell launcher was taken for the main agent; fakes had no launcher. Test real tree
  shapes (phase 12 L3, L7).
- "finished" got lost or overtook an earlier hook; fixed by the queue and `HOOK_REPLY` (phase 12 L11-L13).
- Last resize wins: a passive desktop refit gave the phone PC columns (phase 13 L18-L22, L35).
- Trimmed TUI modes: replays lost taps and swipes (phase 14 L4).
