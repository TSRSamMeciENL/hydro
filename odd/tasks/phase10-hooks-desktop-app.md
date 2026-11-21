# Phase 10 — Agent hooks, live events and the Windows desktop app

Agents report their real state to hydrod through hooks (Claude Code, Codex, gentle-shell/Pi), hydrod pushes events
live, and a Tauri desktop app for Windows wraps the UI with tray, autostart and native notifications that say what
the agent is doing. Android (APK + Firebase FCM) follows in the next phase. Branch `feat/phase10-hooks-desktop-app`,
merged into `master` at the end.

## Specs

- S1. "Entonces hagamos los hooks y de una vez la app ahi testeo interfaz y funcionalidad" — agents report turn
  start, turn end, needing input/permission and the current activity through hooks; hook state takes priority over
  the terminal-activity guess.
- S2. Notifications: "debe ser eficiente, push para mobile, y notificaciones de windows reales que diga que hace el
  agente". Only main-agent events notify, never background subagents or commands. Efficient = pushed, not polled.
- S3. Hook installation: "Automático" — Hydro installs its hooks into Claude Code, Codex and gentle-shell (Pi) by
  itself.
- S4. App lifecycle: "Lo que se me ocurre es que como es un proceso padre, al cerrar con la ventana minimiza y que en
  la bandeja de windows salga el proceso en segundo plano y con clic derecho finalizar procesos donde cierra toda la
  app" — closing the window hides it to the tray; the tray's right-click menu ends everything (app, hydrod, consoles).
- S5. Start with Windows: "La app (recomendado)" — the app starts at login, minimized to the tray, and starts hydrod;
  one login entry.
- S6. Installer: "NSIS setup.exe (recomendado)" — per-user NSIS installer.

## Tasks

- [ ] T1 (S1, S2) hydrod: console hook env, `POST /api/hooks/{agent}`, `hydrod hook` CLI, hook state + activity, event bus and `/api/events` — gentle-ai-worker (crates/**) — pending
- [ ] T2 (S3) Automatic hook installation for Claude Code, Codex and Pi (backup, idempotent, no-op outside Hydro) — gentle-ai-worker (crates/**, hooks assets) — pending
- [ ] T3 (S1, S2) UI: live updates from `/api/events`, show what the agent is doing — gentle-ai-worker (ui/**) — pending
- [ ] T4 (S2, S4, S5, S6) Tauri app: hydrod sidecar, tray (close hides, right-click quit ends all), autostart, single instance, native notifications, NSIS — gentle-ai-worker (apps/desktop/**) — pending
- [ ] T5 Build and install the NSIS app, verify hooks, notifications and tray end to end; full build/run commands — gentle-ai-verify — pending

## Log

- L1 (user): "Entonces hagamos los hooks y de una vez la app ahi testeo interfaz y funcionalidad"
- L2 (user, earlier): "debe ser eficiente, push para mobile, y notificaciones de windows reales que diga que hace el
  agente"; notifications only on agent events, never on background subagents or commands.
- L3 (user answers): daemon — "Lo que se me ocurre es que como es un proceso padre, al cerrar con la ventana minimiza
  y que en la bandeja de windows salga el proceso en segundo plano y con clic derecho finalizar procesos donde cierra
  toda la app"; start with Windows — "La app (recomendado)"; installer — "NSIS setup.exe (recomendado)"; hooks —
  "Automático". Android: the user installs Android Studio + JDK 17; push via Firebase FCM (next phase).
- L4 (parent design defaults from the exploration, for review):
  - Env per console: `HYDRO_URL` (loopback), `HYDRO_CONSOLE_ID`, `HYDRO_HOOK_SECRET` (random per console, never the
    owner token). `POST /api/hooks/{agent}` (agent = claude|codex|pi) authenticates with that secret
    (`Authorization: Bearer`), 4 KiB-ish body limit (raise for Claude payloads only as needed, truncate fields), loopback
    only; bad secrets count toward the lockout and are audited once; good hook calls are not audited.
  - Hooks are no-ops when `HYDRO_CONSOLE_ID` is absent, so agents run outside Hydro (e.g. herdr) are unaffected.
  - Subagent filter: Claude — drop events carrying `agent_id`, ignore `SubagentStop`; Codex — ignore Subagent*;
    Pi — skip when `GENTLE_PI_AGENTS_CHILD === "1"` or `ctx.mode !== "tui"`.
  - Signals: Claude `UserPromptSubmit` (working), `PreToolUse` (activity = tool), `PermissionRequest` and
    `Notification` permission/idle (waiting + message), `Stop` (done/idle + last message summary); Codex the same
    events via `hydrod hook` command hooks, plus `notify` agent-turn-complete; Pi `agent_start`, `tool_execution_start`,
    `ui_prompt_start` (waiting), `agent_settled`.
  - `AgentInfo` gains `activity: { text, since }` (optional) and `source: "hook" | "terminal"`; hook state wins while
    fresh (until the next hook or 10 min), else the activity.rs guess.
  - Event bus: `tokio::broadcast`; `GET /api/events` WebSocket (`?token=` like consoles) sends `agent` changes
    (console id, kind, state, activity, source) and `notify` events (title, body, console id, kind) — the UI and the
    desktop app consume it; FCM will reuse it in phase 11.
  - Desktop app in `apps/desktop` (Tauri v2), bundle identifier `ec.perseo.hydro`, hydrod as sidecar with
    conpty.dll/OpenConsole.exe beside it; attaches to an already running hydrod for the same state dir; tray menu
    "Show Hydro" / "Quit Hydro (closes consoles)"; quit runs the daemon shutdown. Notifications tested only from the
    installed build (AppUserModelID).
