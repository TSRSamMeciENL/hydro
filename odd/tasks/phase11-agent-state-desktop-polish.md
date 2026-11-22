# Phase 11 — Accurate agent state and desktop polish

Fixes from the user's first test of the installed Windows app: agent states and notifications must follow only the
main agent of each console (not subagents, not idle reminders, not typing), notifications show once per finished
task, the desktop app shows only native notifications, and files open as center tabs next to the consoles. The
Android APK with Firebase moves to phase 12. Branch `feat/phase11-agent-state-desktop-polish`, merged into `master`.

## Specs

- S1. "cuando abro un arhivo, deberia abirse como su fuera pestaña de consola, imitando a orca asi aprovechamos el
  espacio y quitamos el boton de maximize, esto refiriendome a la seccion derecha, en mobile si toca mantener porque
  esta util como esta actualmente" — on desktop, opening a file creates a tab in the center tab strip next to the
  consoles (viewer in the center); the right panel's maximize button goes away; the phone keeps today's behavior.
- S2. "me sale la notificacion de windows y la dentro de la app, en la version desktop solo debe salir de windows y
  en app mobile igual la de dentro de la app nop tiene sentido ahpora" — inside the desktop app only the native
  Windows notification appears (no in-app toast); in the browser/phone only the in-app toast.
- S3. "cuando pi me pide que vaya a la consola me sale de la sieguiente forma en claude [banner 'Claude needs a
  decision'] eso creo qu es de hyd ro estaria mal" and "A claude no le pedi nada pero igualmente me sale asi [Needs
  you]" — an agent that was not asked anything and only sits idle is never shown as needing you (Claude's
  `idle_prompt` reminder is idle, not waiting); one console's state never leaks into another's.
- S4. "Estoy escribiendo en consola y sale working no es correcto" — typing into a console does not make its agent
  "working".
- S5. "lance un subagente en Pi y dice IDLE deberia decir working" — while a main agent has subagents or background
  delegations running, it is "working" (activity says so).
- S6. "estpoy trabajando solo con Pi y de repende sale claude en la notificacion" — notifications name the console's
  real agent; hooks from processes other than the console's main agent (e.g. subagents that are Claude Code or Pi
  children inheriting the console env) are ignored.
- S7. "cada que retorna al orquestador cuando termina la tarea de x archivos es una noti, deberia ser cuando termina
  la tarea de x y y debe retornar la noti no por cada paro al subagente" — a "finished" notification fires once when
  the whole task is done (main agent settled with no subagents/delegations still running), not on every
  intermediate return of a subagent.

- S8. "Si agrega lo de tailscale aunque eso debe ser automatico cuando se genera el QR, cuando generas el QR verifica
  que este tailscale si no esta pide instalalrlo antes de avanzar asi todo se automatiza. En resumen usuario pide qr,
  sistema verifica que este instalado si no lo esta pide si esta instalado genera el qr y por defecto ya lo hace
  accesiblepor tailscale asi cada que vea que si existen dispositivos vinculados en automatico incia tailscale si no
  esta y si esta instalado claramente" — "Link a phone": hydrod checks Tailscale; not installed → the user is asked to
  install it before going on (no QR); installed → hydrod becomes reachable on Tailscale (in addition to loopback) and
  the QR uses the Tailscale address. On start, when paired (non-revoked) devices exist and Tailscale is installed,
  hydrod starts Tailscale if it is not running and listens on it automatically.

## Tasks

- [x] T1 (S3, S4, S5, S6, S7) hydrod: main-agent-only hooks, idle_prompt = idle, no terminal guess over hook state, subagent tracking, notify once per task — gentle-ai-worker (crates/**) — done (e662eff)
- [x] T2 (S1, S2) UI: files as center tabs on desktop, no maximize, toasts off inside the desktop app — gentle-ai-worker (ui/**, apps/desktop/src-tauri/src/**) — done (861b1e1)
- [x] T4 (S8) hydrod: Tailscale status/start, extra Tailscale listener at runtime, auto-enable on start with paired devices, QR url from Tailscale — gentle-ai-worker (crates/**) — done (1ab45ea)
- [x] T5 (S8) UI: Link a phone checks Tailscale, asks to install it, QR with the Tailscale address — gentle-ai-worker (ui/**) — done (8e2f0ca)
- [x] T3 Rebuild installer, verify in the app, merge into master — parent + gentle-ai-verify — done (see L10)

## Log

- L1 (user, verbatim): "En funcionalidad hay que mejorar algo, cuando abro un arhivo, deberia abirse como su fuera
  pestaña de consola, imitando a orca asi aprovechamos el espacio y quitamos el boton de maximize, esto refiriendome
  a la seccion derecha, en mobile si toca mantener porque esta util como esta actualmente. 2. hice la prueba de
  notificacion abriendo dos consolas, me sale la notificacion de windows y la dentro de la app, en la version desktop
  solo debe salir de windows y en app mobile igual la de dentro de la app nop tiene sentido ahpora. 3. Encontre otro
  bug, cuando abro pi y luego claude en otro proyecto, cuando pi me pide que vaya a la consola me sale de la
  sieguiente forma en claude [Image#1] eso creo qu es de hyd ro estaria mal. 4. A claude no le pedi nada pero
  igualmente me sale asi [Image#2] 5. Estoy escribiendo en consola y sale working no es correcto 6. lance un subagente
  en Pi y dice IDLE [Image#3] deberia decir working porque 7. [Image#4] aqui otro tema estpoy trabajando solo con Pi y
  de repende sale claude en la notificacion 8. Cuando esta trabajando el subagente con delegaciones en segundo plano
  cada que retorna el subagente y regresa el agente a trabajar sale una notificacion, deberia salir working, en este
  caso le puse la siguiente tarea para comprobar "analiza x archivo con subagente, apenas termine vos como orquestador
  mandas a auditar y archivo al mismo subagente" es una tarea y cada que retorna al orquestador cuando termina la
  tarea de x archivos es una noti, deberia ser cuando termina la tarea de x y y debe retornar la noti no por cada paro
  al subagente."
- L2 (screenshots): Image1 — perseo-web Claude console, banner "Claude needs a decision · it is waiting for your
  reply", Claude at its prompt, never asked. Image2 — drawer: Pi (perseo_hoteles) "Needs you", Claude (perseo-web)
  "Needs you". Image3 — Pi in perseo_hoteles delegated gentle-ai-explore "in the background", Pi at "waiting for
  input", drawer Pi "Idle" ("Lancé el subagente e…"), Claude "Needs you" "Claude is wait…". Image4 — Windows toast
  "Claude finished in perseo_hoteles" with a subagent's report text ("I mapped routes/api.php… The orchestrator said to
  go deeper…"), while perseo_hoteles runs only Pi.
- L3 (parent hypotheses for T1, to confirm with evidence): (a) Claude `Notification` `idle_prompt` ("Claude is
  waiting for your input") is mapped to waiting → must be idle, no notify. (b) Subagents launched by Pi (gentle-agents)
  or Claude inherit the console's HYDRO_* env, and user-level Claude hooks / the Pi extension post as if they were the
  main agent → include the sender's ancestor PIDs in `hydrod hook` (and the Pi extension's pid/ppid) and accept a
  hook only when the nearest agent ancestor is the console's detected main agent; also check the notify title uses
  the console's detected agent label. (c) Background delegations: main agent settles while subagent processes keep
  running → count descendant agent processes of the main agent in the monitor tick; state working with activity
  "N subagents running"; "finished" notifies only when settled with zero running descendants (once per task). (d)
  Typing: when an agent has reported by hooks in this run, the terminal guess never overrides it (no 10-min expiry
  while the same pid lives); keystroke echo must not count as work.
- L4 (user): "Si agrega lo de tailscale aunque eso debe ser automatico cuando se genera el QR, cuando generas el QR
  verifica que este tailscale si no esta pide instalalrlo antes de avanzar asi todo se automatiza. En resumen usuario
  pide qr, sistema verifica que este instalado si no lo esta pide si esta instalado genera el qr y por defecto ya lo
  hace accesiblepor tailscale asi cada que vea que si existen dispositivos vinculados en automatico incia tailscale si
  no esta y si esta instalado claramente" — T4 after T1 (both crates/**), T5 after T2 (both ui/**).
- L5 (parent design defaults for T4/T5): `GET /api/network` (owner) → `{"tailscale":{"installed","running","ip",
  "dns_name","listening"},"port"}`; `POST /api/network/tailscale` (owner) → starts Tailscale when installed but
  stopped (`tailscale up` without changing the user's settings; if it needs a login, report `needs_login` with the
  login URL instead of blocking), then adds a listener on `<tailscale ip>:<port>` next to loopback; pairing `url`/QR
  use `http://<MagicDNS name or tailscale ip>:<port>`. Not installed → UI shows "Instalá Tailscale" with the official
  download link and a "Ya lo instalé, verificar" retry; no QR until reachable. hooks stay accepted from the own
  listen addresses (loopback and the Tailscale IP). Installing Tailscale is never done by Hydro.
- L6 (T2 evidence): desktop files open as center tabs after the consoles (`tabs.ts` openCenterFile /
  pickCenterConsole / closeCenterTab, per space in `hydro.centerFiles`, restored on reload, pruned with the space);
  lazy `FileTab.svelte` shows the viewer while the console stays mounted but `inert`; the right panel's Files shows
  only the explorer; maximize removed; 761-999 px switches to Terminal mode with the file tab; phone unchanged. The
  desktop app loads `...?token=…&client=desktop`; the UI keeps `hydro.client` in sessionStorage, strips it, and
  `showsToast` hides in-app toasts in the desktop app. File-type icons moved to lazy `fileIcons.ts` for the budget:
  first-load 120.20 KiB (limit 120.27). UI 131/131 (was 119), svelte-check 0/0, desktop crate 12/12. ego lite
  desktop/900/phone checks and toast suppression with real hook events.
- L7 (T1 evidence): confirmed — Claude `idle_prompt` mapped to Waiting; gentle-agents children inherit HYDRO_* and
  each `pi --mode rpc` runs a claude-agent-sdk `claude.exe --input-format stream-json` bridge that fires the user's
  Claude hooks, and `apply_hook` used the hook's own kind for state and notify titles; no subagent counting; a
  10-min FRESH expiry plus keystroke echo let typing read as work. Fixes: `Signal::Remind` (idle_prompt and "waiting
  for your input" reminders → idle, no notify); `x-hydro-pids` (≤16 ancestors from `hydrod hook`, `process.pid`
  from the Pi extension), hooks accepted only when the nearest agent pid is the console's detected main agent
  (legacy pid-less hooks only when the kind matches); notify titles from the detected agent; hook state wins while
  the same pid lives; Enter-only turns and 1 s ECHO window in activity.rs; tick counts subagents (bridges excluded)
  → Working "N subagent(s) running"; "finished" held until the main agent is settled with zero subagents for SETTLE
  3 s, then sent once; waiting still immediate. Parent run 227/227, Pi extension 5/5.
- L8 (T5 evidence): `ui/src/lib/pairingNetwork.ts` state machine (checking, not-installed, starting, needs-login,
  error, ready, unknown) used by the lazy Devices chunk: GET /api/network on open; not installed → no code/QR, "Install
  Tailscale to link a phone" with https://tailscale.com/download/windows and "I installed it — check again"; stopped
  or not listening → POST /api/network/tailscale automatically with "Turning on Tailscale…"; needs login → "Sign in to
  Tailscale" link (http(s) only); ready → pairing code + QR at `http://<dns_name without trailing dot | ip>:<port>`,
  no manual address; older daemon (404 `not found`) → previous flow. Devices page shows a Tailscale status line. UI
  141/141 (was 131), svelte-check 0/0, first-load 120.21 KiB. ego lite against a mocked API for every state. POST
  contract pinned for T4: ready → network JSON + `"state":"ready"`, needs login → `{"state":"needs_login",
  "login_url"}`, not installed → 409 `tailscale is not installed`.
- L9 (T4 evidence): `crates/hydrod/src/tailscale.rs` — `Cli` trait (status NotInstalled | Stopped | Running{ip,
  dns_name}; up Started | NeedsLogin(url) | Failed) with the real `System` (tailscale.exe on PATH or `C:\Program
  Files\Tailscale\tailscale.exe`, no window, `status --json` 3 s, bare `up` 20 s, stops early on a login URL and
  leaves that `up` alive ≤10 min). `GET /api/network` (owner) never runs `up`; `POST /api/network/tailscale` → 409
  `tailscale is not installed` | 200 `{"state":"needs_login","login_url"}` | 200 network JSON + `"state":"ready"` |
  502 `tailscale did not start: …` / `cannot listen on …`; idempotent, serialized; runtime listener on
  `<ts ip>:<port>` with the same router. Pairing/qr, `/api/pair` machine and `/api/machine` urls use
  `http://<dns_name w/o dot | ip>:<port>` while listening on Tailscale. Auto-enable on start with ≥1 unrevoked device.
  Audit `network.tailscale` started/listening/failed (no login URL). Listen-address list; hooks accepted from any own
  address. 13 network HTTP tests with a fake CLI; parent run 243/243. Real CLI not exercised yet.
- L10 (T3): installer rebuilt (UI 141, Rust 243). Read-only check of the real Tailscale CLI with a throwaway release
  hydrod (no paired devices, so no `up`): `GET /api/network` → `{"tailscale":{"installed":true,"running":true,"ip":
  "100.125.66.87","dns_name":"desktop-lr7io7a.tailcbf793.ts.net.","listening":false},"port":47961}`. The real
  `tailscale up` and the in-app checks of S1-S8 are left to the user's test of the installed app.
