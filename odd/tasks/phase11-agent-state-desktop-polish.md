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

## Tasks

- [ ] T1 (S3, S4, S5, S6, S7) hydrod: main-agent-only hooks, idle_prompt = idle, no terminal guess over hook state, subagent tracking, notify once per task — gentle-ai-worker (crates/**) — pending
- [ ] T2 (S1, S2) UI: files as center tabs on desktop, no maximize, toasts off inside the desktop app — gentle-ai-worker (ui/**, apps/desktop/src-tauri/src/**) — pending
- [ ] T3 Rebuild installer, verify in the app, merge into master — parent + gentle-ai-verify — pending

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
