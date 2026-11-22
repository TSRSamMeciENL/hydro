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
