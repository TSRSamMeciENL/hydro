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

- S5. "Hay como hacer que la app ocupe toda la ventana y se vea con este estilo ? mas que todo la parte de arriba de la
  barra donde esta el minimizar cerrar y agrandar ventana, quiero aprovechas mas los espacios" — the desktop app uses a
  frameless window with Hydro's own compact title bar (Herdr style): brand, tabs and window controls in one top row.
- S6. "tambien quiero hacer mas compacto donde señalo quiero que se aproveche mejor el espacio en el centro [...] una
  fuente bien pequeña o ubicar en otro lado la ruta y nombre de proyecto con la misma finalidad" — the project name
  and path stop taking a header row in the center (small font, moved into the top bar or the tab row).
- S7. "el panel lateral derecho al estar colapsado que se vea mas chico los iconos en modo desktop" — the collapsed
  right rail is narrower with smaller icons and small labels on desktop.

## Tasks

- [x] T1 (S1, S2, S3) hydrod + Pi extension: main agent = innermost process of a launcher chain; subagents only real ones; session_start events; "waiting" only from explicit signals; hook diagnostics; live e2e with real gentle-shell and Claude — gentle-ai-worker (crates/**) — done (3d2d4b9)
- [x] T2 (S2) UI: show hook health per agent (reporting / not reporting) — gentle-ai-worker (ui/**) — done (0eafc89)
- [x] T4 (S5, S6, S7) Frameless desktop window with Hydro title bar, compact center header, slimmer right rail — gentle-ai-worker (ui/**, apps/desktop/**) — done (842a80b)
- [x] T5 (S2) `hydrod hook` latency: measure, make the pid walk cheap, keep the test reliable — gentle-ai-worker (crates/**) — done (fe9444c)
- [x] T6 (S1, S2) Hook handling never lost: answer after validation, apply in arrival order off the request — gentle-ai-worker (crates/**) — done (daad7a0)
- [x] T3 Rebuild installer, independent verify, merge into master — parent + gentle-ai-verify — done (installer 5.80 MiB, merged into master)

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
- L5 (user, verbatim): "Hay como hacer que la app ocupe toda la ventana y se vea con este estilo ? [Image#7] mas que
  todo la parte de arriba de la barra donde esta el minimizar cerrar y agrandar ventana, quiero aprovechas mas los
  espacios tambien quiero hacer mas compacto donde señalo quiero que se aproveche mejor el espacio en el centro
  [Image#8] el panel lateral derecho al estar colapsado que se vea mas chico los iconos en modo desktop y una fuente
  bien pequeña o ubicar en otro lado la ruta y nombre de proyecto con la misma finalidad". Image7: Herdr — no OS title
  bar; one 36 px top row with the brand, open tabs ("π - proyect-hydro", "pwsh") and on the right "+", "Files",
  "Changes" and min/max/close; a small 11 px "gentle-shell C:\proyectos git\proyect-hydro" line above the terminal;
  dense sidebar. Image8: Hydro — red marks on the center header (project name + path chip row) and on the collapsed
  right rail (large icons + labels).
- L6 (parent design for T4): Tauri `decorations: false`; the UI (served from http://127.0.0.1) draws the title bar
  only when `hydro.client === "desktop"`; window actions (minimize, toggle maximize, close → hide to tray as today,
  start dragging / double-click maximize) through a Tauri capability scoped to the remote origin
  `http://127.0.0.1:*` with only those window permissions (no shell, fs or other plugins); Windows snap keeps
  working; resize borders stay usable. Browser/phone layouts unchanged. First-load budget 120.27 KiB (now 120.21):
  keep the title bar tiny and lazy-load anything else.
- L7 (T1 evidence): main agent = innermost process of a same-kind launcher chain (gentle-shell.mjs → pi cli.js;
  codex npm wrapper → native binary), hooks accepted from any chain pid with a fresh-snapshot fallback; subagents
  only `--mode` Pi children and non-bridge agents; pi/claude/codex never "waiting" from the terminal guess (idle);
  Pi extension posts `{"event":"session_start","mode":"tui"}` → idle; Claude `SessionStart` added (8 events,
  idempotent upgrade); dropped hooks logged with a reason, no payload/secret; `AgentInfo.hooks` and events `hooks`:
  `"reporting"|"silent"` (pi/claude/codex only). Live e2e with real gentle-shell ×2 + Claude, scratch config, no
  prompts, 75 s: Claude idle/hook/reporting at 2.4 s, both Pi at ~22 s; 0 waiting, 0 notify, 0 subagents. Codex not
  installed (unit test only). Parent run 247/249: known flaky processes test + the 300 KB stdin hook test under load
  (passes 3/3 alone in ~3 s) — both load-sensitive. Open: drop GENTLE_PI_AGENTS_* from console env (only matters when
  hydrod itself starts inside a gentle-agents child).
- L8 (T4 evidence): `decorations: false` + shadow; lazy `TitleBar.svelte` (36 px) only when `?client=desktop` and
  Tauri invoke exists: Hydro mark + connection dot, console/file tabs + "+", project name/path (11 px, click copies),
  minimize / maximize-restore / close (= hide to tray); `data-tauri-drag-region="deep"`, double-click maximize; snap
  and edge resize verified with real mouse input. Capability `capabilities/window.json` (window main, remote
  `http://127.0.0.1:*` only): core:window allow-minimize, allow-toggle-maximize, allow-internal-toggle-maximize,
  allow-is-maximized, allow-close, allow-start-dragging — other commands rejected by ACL (pinned by
  `tests/capabilities.rs`). Error page turns the system frame back on. Center header row removed; collapsed rail 46
  px, 18 px icons, 10 px labels. UI 147/147 (was 141), svelte-check 0/0, desktop crate 12 + 2; first-load 120.25 KiB
  (limit 120.27, margin 0.02).
- L9 (T2 evidence): lazy `ui/src/lib/hooks.ts` (`hookHealth` reporting / silent / pending within a 30 s starting
  grace / null for older daemons; texts "Reporting through hooks" and "Not reporting through hooks — state is guessed
  from the terminal"); `hooks` carried from /api/spaces and /api/events; desktop drawer dot for silent agents; tab
  tooltips; Processes chip "hooks: reporting / not reporting"; Settings › General "Agent hooks" with the restart
  hint. Phone-only paired-machine helpers moved to lazy `probe.ts` to fit the budget: first-load 120.254 KiB (limit
  120.27). UI 152/152 (was 147), svelte-check 0/0; ego lite with reporting and silent fake Pi consoles.
- L10 (T3 verify, gentle-ai-verify at 0eafc89): S3, S5, S6, S7 and the hooks-install upgrade met (249 Rust, 152 UI,
  12+2 desktop, 6 pi-hooks; live gentle-shell ×2 inner Pi, idle/hook/reporting ~10 s, 0 waiting/notify/subagents;
  only the 6 window commands from http://127.0.0.1:*, everything else "not allowed by ACL", localhost/127.0.0.1.2
  refused; user files and running app unchanged). F1 (blocker): gentle-pi's first-launch dialog sent ui_prompt_start
  (waiting + notify) and 0.2 s later session_start set idle while the dialog stayed open. Fixed: Pi `session_start`
  and Claude `SessionStart` map to `Signal::Remind` (idle unless a question is open); regression test
  `a_session_start_never_hides_a_prompt_the_user_still_has_to_answer` RED (Idle) → GREEN. Advisories: browser wide
  layout also lost the header row (matches L8); any 127.0.0.1 port in the main window gets the 6 window commands.
  The verifier again printed HKCU\Environment (ENGRAM_CLOUD_TOKEN) — verifiers must never dump env.
- L11: `the_hook_command_posts_stdin_to_the_consoles_daemon` failed in 3 of 4 full runs (fake agent did not finish
  `hydrod hook` within 15 s, tests/hooks.rs:65) even without parallel writers; suspected cost of the ancestor-pid walk
  in `hydrod hook` (Claude kills hooks after 5 s) → T5.
- L12 (T5 evidence): the L11 failures were a test-harness race (Control::send wrote the JSON in many small writes;
  the fake agent polled every 100 ms, parsed a half line and crashed), not `hydrod hook` latency. Harness fixed
  (single write, complete lines only; test `the_fake_agent_runs_a_command_once_its_whole_line_is_written` RED →
  GREEN). Product: Windows Toolhelp32 parent-pid walk for `ancestors`, separate `System` for `Monitor::lookup` (no
  waiting behind the tick), `hook` skips `fill_profile_env`. p95 with 300 KB stdin: release idle 274 → 112 ms, release
  under load 817 → 144 ms, daemon lookup wait 99 → 0 ms. New latency test (<3 s each after a warm-up). Parent run
  253/253. Open (T6): Stop/agent_settled and the launcher fallback still take `monitor.snapshot()` under the tick's
  lock (held up to 14.8 s under load) while `hydrod hook` waits 2 s — a "finished" hook could be lost if the handler
  is cancelled on disconnect.
- L13 (T6 evidence): `agent_hook` decides every status synchronously (403/401/429/404/400/413, audit), then queues the
  hook on a daemon-owned per-console worker (`queue_hook`/`hook_worker`, weak daemon ref, pruned in tick) that runs
  `apply_hook` in arrival order; the handler waits ≤ `HOOK_REPLY` 1.5 s then answers 204. Settle recount and launcher
  fallback use `Monitor::tree_now(root)` (Toolhelp parents + only the tree's processes; no tick lock). RED: Stop lost
  when the 500 ms client gave up during a 3 s check; Stop notified before the earlier slower PreToolUse. GREEN both.
  Parent run 256/256 (writer: 256 twice).
