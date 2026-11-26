# Pitfalls (real incidents)

Each entry comes from an incident in `odd/tasks/phase*.md`, cited by phase and Log id.

- Detection took the gentle-shell launcher for the main agent; every Pi hook was dropped and the real Pi counted as a
  subagent (phase 12 L3, L7).
- Claude `idle_prompt` mapped to waiting → false "Needs you"; subagent hooks named the wrong agent (phase 11 L7).
- A Pi startup dialog's `ui_prompt_start` was hidden by a later `session_start` (phase 12 L10).
- A hook handler cancelled on client disconnect could lose `Stop` (phase 12 L12-L13).
- hydrod started from a stripped environment gave consoles literal `%USERPROFILE%` paths; caches landed in a project
  (phase 10 L14-L15).
- Built-in ConPTY drops mouse modes; ConPTY startup queries (`ESC[6n`, `ESC[c`) must be answered by the daemon
  (phase 1 L5, phase 2 L7, phase 6 L4).
- Last resize won: a passive desktop client forced PC width onto the phone (phase 13 L18-L22, L35).
- CORS lacked `PUT`, so the Android app's push registration failed preflight (phase 13 L8).
- Lockout checked before the owner token let any web page lock the desktop out (phase 7 L10).
- Unbounded unauthenticated `/api/pair` fields rotated the audit log (phase 7 L10).
- Repo-local git filter drivers ran on status/diff (phase 3 L5).
- `hydrod start` child inherited the caller's stdout pipe and hung it (phase 5 L4).
- A plausible hypothesis (DECCKM) was false; reproduce before fixing (phase 13 L20).
- Load-sensitive tests: `processes.rs` `closing_a_console_kills_children_whose_parent_already_exited`
  (phase 9 L10) and `hooks.rs` `the_hook_command_posts_stdin_to_the_consoles_daemon` (phase 12 L7, L11-L12).
- A fake that answers instantly hides UI/daemon ordering races: `poll_flow` ended the GitHub device flow before the
  check read the account, so the status went from "a code is waiting" to "signed in, access unknown" and the UI,
  which polled only while `sign_in` existed, stopped there and showed "Get updates" for good — the user signed in
  twice (odd/tasks/updates.md S8, L12). The check now runs before `end_flow`, `POST /api/updates/sign-in` on a
  signed-in machine answers 409 `already signed in`, and the UI polls until `account` or the check's `error` (or the
  code's expiry) instead of until `sign_in` disappears. Test the ordering, not just each answer. Same entry: WebView2
  and Android's WebView ignore `target="_blank"` without a handler of their own — WebView2 asks the host for a new
  window and drops it (`on_new_window`, desktop), Android's WebView navigates its own view to the URL (`hydroOpen`,
  phone) — so every "opens in the browser" claim needs a handler on each platform (S8, L11, L13, T6, T8).
