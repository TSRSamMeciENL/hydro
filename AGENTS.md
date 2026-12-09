# Hydro — agent guide

Hydro lets one person run and watch AI coding agents (gentle-shell/Pi, Claude Code, Codex) in consoles on their PCs
and from their phone. It is a Rust daemon (`crates/hydrod`) that serves a Svelte UI (`ui/`), wrapped by a Tauri
Windows app (`apps/desktop`) and a Tauri Android app (`apps/mobile`), reached over Tailscale, with Firebase push.

## Read before you code

Load the project skills in `.agents/skills/` — they are the source of truth for how the app is built:

| Your task touches | Read |
| --- | --- |
| Anything in this repo (always first) | `.agents/skills/hydro-architecture/SKILL.md` |
| `crates/hydrod`, `crates/hydro-proto`, consoles, agents, hooks, push, Tailscale, git/file endpoints | `.agents/skills/hydro-daemon/SKILL.md` |
| `apps/desktop`, the Windows installer, tray, title bar, desktop layout | `.agents/skills/hydro-desktop/SKILL.md` |
| `apps/mobile`, the APK, phone layout, pairing, push on the phone, terminal input on touch | `.agents/skills/hydro-mobile/SKILL.md` |
| Any UI: styling, tokens, components, icons, brand, breakpoints, bundle size | `.agents/skills/hydro-design/SKILL.md` |

Each `SKILL.md` is short and points to `references/` for detail. History, decisions and incidents per phase live in
`odd/tasks/phase*.md` (Specs quote the user; the Log records what was decided and why).

## Critical rules (all tasks)

1. **Never print environment variables** — not one, not `env`/`set`/`printenv`, not `reg query HKCU\Environment`, not
   inside a Hydro console (consoles inherit the user's Windows environment, which holds a secret). Check presence only.
2. **Never touch the user's running Hydro.** Their hydrod serves `127.0.0.1:7420` from `%APPDATA%\hydro`. For any test
   daemon use a scratch `--state-dir`, a free loopback port and a scratch `HYDRO_HOOKS_HOME` (otherwise hydrod writes
   hooks into the user's real `~/.claude`, `~/.codex`, `~/.gentle-shell`). Never run `hydrod stop` without
   `--state-dir`. Do not use `npm run ui:dev` for checks (it proxies to the user's daemon).
3. Never paste hydrod's startup line (`open: …?token=…`), device keys, push tokens, the signing keystore files or the
   Firebase files (`firebase/`, gitignored) into code, logs or reports.
4. When `target/debug/hydrod.exe` is in use, build with an **absolute** `CARGO_TARGET_DIR`.
5. Known load-sensitive tests: `tests/processes.rs closing_a_console_kills_children_whose_parent_already_exited` and
   `tests/hooks.rs the_hook_command_posts_stdin_to_the_consoles_daemon`. Re-run alone before blaming your change.
6. UI: no new npm dependencies, no web fonts; first-load JS ≤ 145.20 KiB gzip (121.00 raised 20 % when merging upstream v0.1.10 into SamDev; measure as in
   `hydro-architecture/references/build-and-test.md`); put new UI in lazy chunks.
7. Test-first: write the failing test through the public HTTP/WebSocket API (or the module's public functions in
   `ui/tests`), watch it fail, then fix.
8. `master` is the only long-lived branch; work on a short branch and merge back. Browser checks use ego lite.
9. English for code, comments, commit messages and docs; Conventional Commits. **UI copy is not code**: every
   user-facing label, dialog, tooltip, toast and error the UI or the daemon writes is Spanish (neutral, "tú"), the
   only language — code, identifiers, comments, commits and docs stay English (odd/tasks/sidebar-redesign.md S9, L10).
10. **Worktrees and branches**: before starting and before closing a task, run `git worktree list`. For every extra worktree check
    its pending work (`git -C <path> status --short`, commits not in `master`). If anything is pending, ask the user
    what to do; never discard it. Once its task is finished and its branch is merged into `master`, remove the
    worktree (`git worktree remove <path>`) and report it. Never remove one with pending work or unmerged commits.
    The same goes for a feature branch: once merged into `master` and unused, delete it (`git branch -d`).
11. **Build directories are not kept**: every extra `CARGO_TARGET_DIR` a task creates (a worktree's `target/`, a
    scratch target such as `hydro-wt/*-target`) is deleted at the end of the task, together with the worktrees of rule
    10 (it is unused space; rebuilding costs minutes). The main repo's own `target/` stays.
