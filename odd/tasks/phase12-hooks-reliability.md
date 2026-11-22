# Phase 12 — Reliable agent hooks (real launchers, explicit-only "needs you", visible diagnostics)

The installed app shows "Pi needs a decision" / "Needs you" and "1 subagent running" for idle gentle-shell consoles:
Pi's hooks never count and the real Pi process is taken for a subagent. Fix the agent model against the real process
trees, make "needs you" come only from an explicit agent signal, and make hook health visible. The Android APK with
Firebase moves to phase 13. Branch `fix/phase12-hooks-reliability`, merged into `master`.

## Specs

- S1. "Solo abir las consolas dos de pi y ya esta con bugs de que necesita ayuda y no estoy haciendo nada" — an idle
  agent console never shows "Needs you", the waiting banner or a waiting notification.
- S2. "toca revisar lo de los hooks como funciona porque toca arreglarlo bien, quiero que revises que es lo que
  falta" — audit the whole hook pipeline (install → agent loads it → hook posts → daemon accepts → state → UI/notify)
  for Pi/gentle-shell, Claude Code and Codex, fix every gap found, and verify it end to end against the real agents,
  not only fakes.
- S3. "ahora abri dos consolas de gentle shell y ninguna haciendo nada solo dio el error directamente" — two fresh
  gentle-shell consoles doing nothing show Starting → Idle with `source: "hook"`, no subagents, no "Needs you".
- S4. "El vincular si funciona realmente" — keep phone linking (Tailscale QR) working as is.

## Tasks

- [ ] T1 (S1, S2, S3) hydrod + Pi extension: main agent = innermost process of a launcher chain; subagents only real ones; session_start events; "waiting" only from explicit signals; hook diagnostics; live e2e with real gentle-shell and Claude — gentle-ai-worker (crates/**) — pending
- [ ] T2 (S2) UI: show hook health per agent (reporting / not reporting) — gentle-ai-worker (ui/**) — pending
- [ ] T3 Rebuild installer, independent verify, merge into master — parent + gentle-ai-verify — pending

## Log

- L1 (user, verbatim): "[Image#5] Solo abir las consolas dos de pi y ya esta con bugs de que necesita ayuda y no
  estoy haciendo nada, toca revisar lo de los hooks como funciona porque toca arreglarlo bien, quiero que revises que
  es lo que falta, ahora abri dos consolas de gentle shell y ninguna haciendo nada solo dio el error directamente. El
  vincular si funciona realmente"
- L2 (screenshot): perseo_hoteles Pi console idle at "waiting for input" with the banner "Pi needs a decision · it is
  waiting for your reply"; drawer: Pi "Needs you", second Pi "Working" "1 suba…".
- L3 (parent evidence, live app at 127.0.0.1:7420): `/api/spaces` → both consoles `{"kind":"pi","pid":55900|43304,
  "state":"working","activity":"1 subagent running","source":"terminal"}`. Process tree: `cmd /c gentle-shell.cmd`
  → node.exe 55900 (gentle-shell launcher, `versions\…\gentle-shell…`) → node.exe 55412 (the real Pi, where
  hydro-hooks.js runs) → powershell, uv/python MCP server. Detection picks the launcher as the main agent; the
  extension sends `x-hydro-pids: 55412` ≠ 55900 → every Pi hook is dropped; 55412 counts as a subagent → "1 subagent
  running"; the terminal guess then turns earlier input + output + quiet into "waiting". Tests used a fake Pi without
  the launcher, so this was not caught. `~/.gentle-shell/agent/extensions/hydro-hooks.js` is installed (23:56).
- L4 (parent design for T1): (a) collapse launcher chains: an agent process whose agent child is not a subagent
  (gentle-agents children run `pi --mode rpc` with GENTLE_PI_AGENTS_CHILD=1; Claude bridges run
  `--input-format stream-json`) is the same agent — the main agent is the innermost one; hooks are accepted from any
  pid in that main chain. (b) subagents = agent descendants that are real subagents (`--mode rpc` Pi, non-bridge
  Claude/Codex started by the agent), never the main chain. (c) "waiting"/"Needs you" only from an explicit agent
  signal (Claude PermissionRequest/Notification question, Codex approval, Pi ui_prompt_start); the terminal guess may
  give starting/working/idle but never waiting for hook-capable kinds. (d) Pi extension posts `session_start` on load
  (main TUI only) and Claude gets a `SessionStart` hook → state idle with `source:"hook"`, so hook health is visible
  without prompting. (e) diagnostics: log one line per dropped hook with the reason; `AgentInfo.hooks:
  "reporting"|"silent"` (or similar) so the UI can show it. (f) live e2e: a throwaway hydrod with `HYDRO_HOOKS_HOME`
  pointing at a scratch copy of the real agent config dirs (or the real gentle-shell install with the extension in a
  scratch agent dir via GENTLE_SHELL_HOME/PI_CODING_AGENT_DIR), start real `gentle-shell` and `claude` in consoles
  WITHOUT sending prompts, and assert idle + source hook + 0 subagents + never waiting after 60 s.
