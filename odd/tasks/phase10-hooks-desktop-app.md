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

- S7. "al ingresar a settings tiene que ser modal, pero grande" — Settings opens as a large modal over the current
  view (desktop), not as a page.
- S8. "cuando trate de ver el diff o los changes de un proyecto dio error no decia cual error solo dio error" — the
  Changes/diff view of a project (seen on perseo-ads) must work, and any error must say what failed.

- S9. "todas las confirmaciones en un modal tambiend e desicion porque me sale el del navgeador y se ve feo" — every
  confirmation uses an in-app decision modal, never the browser's confirm/alert/prompt.
- S10. "que por defecto salga colapsado el panel derecho" — the right panel starts collapsed when the user has no
  saved preference.

## Tasks

- [x] T1 (S1, S2) hydrod: console hook env, `POST /api/hooks/{agent}`, `hydrod hook` CLI, hook state + activity, event bus and `/api/events` — gentle-ai-worker (crates/**) — done (7830162)
- [x] T2 (S3) Automatic hook installation for Claude Code, Codex and Pi (backup, idempotent, no-op outside Hydro) — gentle-ai-worker (crates/**, hooks assets) — done (commit: see L9)
- [x] T3 (S1, S2) UI: live updates from `/api/events`, show what the agent is doing — gentle-ai-worker (ui/**) — done (cb72cdf)
- [x] T4 (S2, S4, S5, S6) Tauri app: hydrod sidecar, tray (close hides, right-click quit ends all), autostart, single instance, native notifications, NSIS — gentle-ai-worker (apps/desktop/**) — done (see L7)
- [x] T6 (S7, S8, S9, S10) Settings as a large modal; reproduce and fix the Changes/diff error and show the real error text — gentle-ai-worker (ui/**, crates/hydrod/**) — done (commit: see L13)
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
- L5 (T1 evidence, pending commit): per-console `HYDRO_URL`/`HYDRO_CONSOLE_ID`/`HYDRO_HOOK_SECRET` (64 hex, not an
  API key); `POST /api/hooks/{claude|codex|pi}` with `Authorization: Bearer <secret>` + `X-Hydro-Console`, checks in
  order: non-local 403 `hooks are local only`, >64 KiB 413, bad secret 401 (counted + audited; correct secret passes a
  lockout), unknown agent 404 `unknown agent`, bad JSON 400 `invalid JSON`, else 204. Mapping: Claude/Codex
  UserPromptSubmit/PreToolUse/PostToolUse → working, PermissionRequest/Notification → waiting (notify), Stop → idle
  (notify), SessionEnd clears; Codex notify agent-turn-complete/approval-requested; Pi body
  `{event, mode?, child?, toolName?, args?, message?, last_message?, prompt?}` (child or mode≠tui dropped). Text one
  line ≤200 chars. Hook state applies to the same detected kind for <10 min. `AgentInfo` + `activity {text, since}`
  and `source hook|terminal`. `GET /api/events` WS: `{"type":"agent",...}` on every change and
  `{"type":"notify",console_id,space_id,kind,title,body}` with title "<Label> is waiting in <space>" / "<Label>
  finished in <space>", only on notifying hook transitions. `hydrod hook <AGENT> [JSON]`: silent, exit 0, no-op
  outside Hydro, 500 ms connect / 2 s read timeouts. 194 tests. Parent decisions: correct secret bypasses lockout;
  no notify on Claude idle_prompt; terminal guesses never notify; hooks of another kind ignored; no agent shown
  before detection. Change requested: accept hooks from the daemon's own listen address (user runs `--tailscale`).
  Unverified until T5: exact Codex PermissionRequest/approval-requested and Claude last_assistant_message fields.
- L6 (T1 done): hooks also accepted from the daemon's own listen address (Tailscale-only bind); `HYDRO_URL` is the
  listen address, or `127.0.0.1:<port>` when listening on 0.0.0.0. Parent run: 194/195, the only failure the
  pre-existing flaky processes test.
- L7 (T4 evidence): Tauri v2 app in `apps/desktop` (own Cargo workspace and npm package, `@tauri-apps/cli` dev
  dependency), identifier `ec.perseo.hydro`. Boot: `hydrod status` → attach, else `hydrod start --port <p>
  --state-dir <dir> --ui-dir <resources>/ui/dist`, wait for /api/health, open `<url>/?token=<owner token>`. Close
  hides to tray; tray "Show Hydro" / "Quit Hydro (closes consoles)" (quit = `hydrod stop`); single instance.
  Autostart: first boot runs `hydrod autostart off`, registers "Hydro Desktop" with `--minimized`, marker file keeps a
  later user opt-out. Notifications: `/api/events` `notify` → native toast, backoff 1-30 s. NSIS currentUser;
  hydrod.exe, conpty.dll and OpenConsole.exe side by side in $INSTDIR. Env: HYDRO_STATE_DIR, HYDRO_PORT,
  HYDRO_NO_AUTOSTART. 11 unit tests (parent rerun ok). First installer built with the pre-T1 hydrod (5.2 MiB); T5
  rebuilds it. Toast click shows the window only until T3's `#console=<id>` exists.
- L8 (T3 evidence): `ui/src/lib/events.ts` — one `/api/events` socket per machine (own key for paired ones),
  backoff 1-30 s, `agent` messages applied immediately (re-applied over in-flight refreshes), 30 s safety refresh
  while live and the old 2.5 s polling while down or on older daemons. Activity "<text> · 3m ago" in tab tooltips,
  drawer rows, phone agents/header/rows and machine cards; the waiting banner shows the agent's real question.
  `notify` → in-app toast (visible page only, one per console, max 3, 10 s, "Open" focuses the console, also on the
  phone); `#console=<id>` focuses a console and clears the hash. Lazy-only helpers moved from api.ts to `transfer.ts`
  to keep first-load JS at 120.03 KiB (limit 120.27). Processes CPU/memory polls 10 s while live. 112/112 tests (was
  101), svelte-check 0/0. ego lite: PreToolUse shown in 96 ms and permission banner + toast in 226 ms with no
  /api/spaces requests.
- L9 (T2 evidence): `crates/hydrod/src/hooks/install.rs` runs at every hydrod start (and `hydrod hooks
  status|install|uninstall`): Claude `~/.claude/settings.json` exec-form command hooks (`hydrod.exe hook claude`, 5 s)
  on UserPromptSubmit, PreToolUse, PostToolUse, PermissionRequest, Notification, Stop, SessionEnd; Codex
  `~/.codex/hooks.json` (`"hydrod.exe" hook codex`) on the same minus Notification, and `notify` in config.toml only
  when none exists; Pi/gentle-shell extension `<agent dir>/extensions/hydro-hooks.js` (agent dir resolved like
  gentle-shell's resolveHome; here `~/.gentle-shell/agent`). Entries recognized by `hydrod … hook <agent>`, path
  updated in place, `<file>.hydro-backup` once, unparseable files left alone, uninstall removes only Hydro's, absent
  agents skipped, writes via temp + rename, audited as hooks.installed/hooks.removed. `HYDRO_HOOKS_HOME` overrides the
  home (tests, throwaway daemons). New deps: toml_edit 0.25, serde_json preserve_order (audit details pinned sorted).
  Docs-verified fields; added Claude `elicitation_url_dialog` and Pi `ui_prompt_end`. Parent run 214/215 (only the
  known flaky processes test), Pi extension 5/5; the user's real ~/.claude, ~/.codex, ~/.gentle-shell untouched.
  For the user: Codex asks to trust the hooks in `/hooks` (again if the hydrod path changes); Claude may show a
  hooks-changed notice once; avoid alternating the dev hydrod and the installed app.
- L10 (user, testing the scratch app): "Lo que si me di cuenta, al ingresar a settings tiene que ser modal, pero
  grande, luego cuando trate de ver el diff o los changes de un proyecto dio error no decia cual error solo dio
  error" — project was perseo-ads (C:\proyectos git\perseo-ads) in the verifier's app with the release hydrod.
- L11 (T5 verify, gentle-ai-verify at 0d94d74): S1 pass (Claude and Pi hooks end to end with the release hydrod,
  subagent/child events dropped, 401/400/413 as specified), S2 partial (notify frames correct and received by the
  app; native toasts need the installed build), S3 pass (scratch homes: install/idempotent/uninstall, user hooks and
  notify kept), S4 partial (close hides, single instance; tray Quit untestable by automation), S5 untested (needs
  the installed app), S6 pass by inspection (hydro-desktop.exe, hydrod.exe, conpty.dll, OpenConsole.exe, ui/dist side
  by side; currentUser). The user's real ~/.claude/settings.json unchanged (size, mtime, sha256); no ~/.codex; no
  gentle-shell extensions folder. Finding fixed inline: uninstall left `{}` files and a backup holding Hydro's own
  hooks when Hydro had created the file — now backups are made only on install and a Hydro-created file that
  becomes empty is deleted (tests `uninstall_deletes_files_hydro_created_and_never_backs_up_hydros_own_entries`,
  `uninstall_restores_a_users_codex_config_byte_for_byte`; RED 2 failed, GREEN 17/17).
- L12 (user): "Cierto y todas las confirmaciones en un modal tambiend e desicion porque me sale el del navgeador y se
  ve feo, tambien que por defecto salga colapsado el panel derecho" — added to the running T6 writer.
- L13 (T6 evidence): S8 — every git failure was mapped to `ApiErr::internal` → `{"error":"internal error"}`, the bare
  "error" the user saw; now git's own `fatal:`/`error:` text is returned as `git failed: <msg>` (≤500 chars) and
  timeouts as `timed out after 30 s`; the UI shows the daemon's `error`, else `HTTP <status> <reason>`, `Cannot reach
  hydrod: …` or `Invalid answer from hydrod …`, never empty; Changes shows branch-list failures, History shows
  commit-detail errors, lazy views show load failures. perseo-ads endpoints all answer 200 today (working-tree diff
  13.5 MB because of 346 stray files, see L14); the user's exact failure was not reproduced. S7 — Settings is a large
  Sheet dialog (`large`: min(960px, 92vw) × min(720px, 88dvh)) on desktop, lazy `Settings.svelte`, Esc/✕/scrim
  close, focus back to the console; phone keeps the page. S9 — promise-based `ask()` + lazy `Ask.svelte` replace all
  7 `confirm()` calls (forget machine, delete space, disconnect, revoke device, overwrite on upload, kill console,
  kill orphans); danger style for destructive, Esc/scrim cancel, Enter confirm. S10 — right panel collapsed when
  `hydro.panelCollapsed` is absent. UI 119/119 (was 112), svelte-check 0/0, git tests 19/19, workspace 218 (writer),
  first-load JS 120.26 KiB (limit 120.27).
- L14 (finding): perseo-ads got 346 untracked files under a literal `%USERPROFILE%\AppData\Local\Temp\jiti\…` folder
  from gentle-shell run in the verifier's app console: portable-pty rebuilds the console env from the registry and
  expands REG_EXPAND_SZ TEMP with the hydrod process env, which lacked USERPROFILE when launched from a stripped
  environment. T7 writer hardens hydrod. The stray folder in perseo-ads awaits the user's decision.
- L15 (T7 evidence): `fill_profile_env()` (Windows) runs first in `main` and fills missing or empty USERPROFILE,
  HOMEDRIVE, HOMEPATH, APPDATA and LOCALAPPDATA from the known-folder API, so portable-pty's registry expansion of
  REG_EXPAND_SZ TEMP/TMP/GOPATH/Path works even when hydrod starts from a stripped environment; existing values are
  never overwritten. Test `consoles_get_expanded_profile_paths_when_hydrod_starts_without_userprofile` RED (`TEMP is
  "%USERPROFILE%\AppData\Local\Temp"`) → GREEN. Parent workspace run 218/219 (known flaky processes test only). The
  stray `%USERPROFILE%` folder in perseo-ads deleted with the user's approval. Note: an unfiltered `reg query
  HKCU\Environment` during diagnosis printed the user's ENGRAM_CLOUD_TOKEN into the session transcript; the user was
  told to rotate it.
