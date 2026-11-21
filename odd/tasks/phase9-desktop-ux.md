# Phase 9 — Desktop UX fixes and reliable agent state

Fixes found by the user testing master (948a43b): desktop consoles do not accept typing, the right panel cannot be
minimized, "Open project" takes the whole page, and agent states flip between working and needs-attention while an
agent is only loading. Branch `fix/phase9-desktop-ux`, merged back into `master` at the end (user keeps only master).

## Specs

- S1. "En la version de escritorio no esta permitiendo escribir" — on the desktop layout (≥761 px) typing into a
  console must reach the shell/agent exactly as on the phone layout and as before the redesign.
- S2. "en escritorio ademas la parte de la derecha al dar clic en el icono que tiene abierto en primer pllano debe
  permitir minimizar para aprovechar mas el espacio de consola" — clicking the right panel's active tab collapses the
  panel so the console takes the space; clicking a tab again expands it. The collapsed state persists like the
  panel width.
- S3. "al añadir el proyecto debes colocar como hoja no como pagina entera" — "Open project" opens as a sheet over
  the current view, not as a full page.
- S4. "al ejecutar gentle-shell empieza a ejecutar bugs con las alertas, sale en un momento working en otro que
  necesita atencion y muchas veces no es asi solo esta cargando, entonces eso toca analizar como solventar" —
  analyze why the working / waiting (needs you) state is wrong for agents such as gentle-shell, and fix it so a
  loading agent is not reported as needing attention.

## Tasks

- [x] T1 (S1, S2, S3) Desktop typing, collapsible right panel, Open project sheet — gentle-ai-worker (ui/**) — done (d9ffac7)
- [x] T2 (S4) Agent state analysis and fix — gentle-ai-worker (crates/**) — done (commit: see L10)
- [~] T4 (S1) Blank new console on WebGL: new console mounted after the first stays unpainted — gentle-ai-worker (ui/**) — not reproducible, no change (see L9)
- [~] T3 Browser verify desktop/phone + full build and run commands — gentle-ai-verify — moved to the app phase (user tests in the Tauri app, L8)

## Log

- L1 (user): "En la version de escritorio no esta permitiendo escribir, en escritorio ademas la parte de la derecha
  al dar clic en el icono que tiene abierto en primer pllano debe permitir minimizar para aprovechar mas el espacio
  de consola. Ademas al añadir el proyecto debes colocar como hoja no como pagina entera. Tambien al ejecutar
  gentle-shell empieza a ejecutar bigs con las alertas, sale en un momento working en otro que necesita atencion y
  muchas veces no es asi solo esta cargando, entonces eso toca analizar como solventar, y si elimina las ramas que
  soin feat y dejemos solo master de momento, cuando corrjas lo del diseño me avisas para probar y me dejas los
  comandos completos para hacer build y levantar el proyecto, una vez terminemos esto empezamos con la app"
- L2 (parent): feat/* branches and worktrees hydro-security / hydro-redesign deleted after checking all were merged
  into master and clean. Current state detection: `crates/hydrod/src/lib.rs:82,127-138` marks an agent Waiting when
  its console printed nothing for a while, else Working (`console.rs` `last_output`).
- L3 (user): "Usa ego lite para las pruebas no edge, ingresa a la URL que genere abre una consola y mira si te sale
  lo que escriba eso seria todo" — browser checks use ego-browser (ego lite), not headless Edge.
- L4 (user): "Si ya me dejo eso quedo resuelto quizas fue algo puntual" — S1 no longer reproduces for the user.
  Keep the bounded focus fix the T1 writer found (focus stays on the clicked console tab / drawer item, App.svelte
  :799, :658, :677) and confirm typing in ego lite once; no further S1 investigation.
- L5 (user): "Ahh perfecto si logro replicarlo entonces que lo corrija, ahora gentle-shell realmente es pi pero ojo
  con eso se escribe gentle-shell por si haras pruebas, y que sean con ego lite" — keep the S1 focus fix; the agent
  started by the `gentle-shell` command is Pi underneath and must be detected as such (S4); all browser tests in
  ego lite.
- L6 (evidence T1): S1 focus fix — `focusOnPick(touch, phone)` in `ui/src/lib/tabs.ts`; `focusConsole()` focuses xterm
  after tick() when a console is picked (tab, banner Open, openConsole, selectSpace, closing Open project) on
  mouse/keyboard non-phone layouts; phone path untouched. S2 — clicking the active right-panel tab collapses it to an
  81 px rail (console 616 → 1081 px at 1440); any tab expands it at the saved width; `hydro.panelCollapsed` in
  `panels.ts`; no resize handle while collapsed; aria-expanded tabs. S3 — Open project is a `Sheet` with a `dialog`
  variant (640×640 centered ≥761 px, 85dvh bottom sheet on phones), Esc/scrim/✕ close, console stays mounted.
  `npm test` 93/93 (was 90), svelte-check 0/0, first-load JS +0.40 KiB. Checked in ego lite at 1440×900 and 390×844.
  Found while reproducing S1 in ego lite and NOT fixed in T1: after "+" New console the new console stays blank
  (WebGL canvas never paints, no `.xterm-rows`) although input and output reach the PTY; a reload shows it. Per L5
  ("si logro replicarlo entonces que lo corrija") this becomes T4.
- L7 (evidence T2, uncommitted): `crates/hydrod/src/activity.rs` — only visible text counts as work (titles, cursor,
  modes, queries, kitty graphics and identical repaints do not); `starting` for 30 s after the agent process is
  found, then `working`/`idle` until the user types; `waiting` only after user input + visible output + 4 s quiet
  (8 s input grace); terminal auto-replies are not user input. `AgentState` adds `starting` and `idle`
  (`"working" | "waiting" | "starting" | "idle"`). gentle-shell (powershell → cmd → node gentle-shell.mjs → pi) is
  detected as Pi (new test). Live capture: old rule flipped working/waiting 8 times in 40 s; new rule
  starting → working → idle, never waiting. Remaining: trust dialogs or questions without prior input show `idle`;
  a changing status-line clock counts as work — agent hooks replace this (next phase). UI labels for the two new
  states passed to the T4 writer. Blocking: tests/processes.rs `closing_a_console_kills_children_whose_parent_
  already_exited` failed 3 of 4 runs with T2 applied (15 s limit) — differential run against d9ffac7 pending.
- L8 (user): "Entonces hagamos los hooks y de una vez la app ahi testeo interfaz y funcionalidad" — answers: the user
  installs Android Studio + Java 17 themselves; Android push via Firebase (FCM); order: agent hooks + Windows Tauri
  app first, APK when the SDK is ready. Environment: no Android SDK/NDK, Java 1.8 only, no Tauri CLI, WebView2
  157 present, Rust target x86_64-pc-windows-msvc only.
- L9 (T4): the blank new console did not reproduce in 8 ego lite trials (new consoles 2-7, 24 tab switches, fresh tab
  and window); every console painted. The L6 symptom is explained by ego lite painting ~1 frame/s when unfocused
  and by PSReadLine overwriting wrapped input, not by WebGL (25 contexts, 0 lost). No Terminal.svelte change.
  Side finding left open: Terminal.svelte:93-104 loads the WebGL addon after a dynamic import without checking
  `disposed` (small leak on fast tab switches). Added the two new agent states to the UI: `agentState.ts`
  (`agentLook`), Starting = grey static ring, Idle = neutral chip, no animation; counters, title badge and banner
  stay on "waiting" only; machine cards count working agents only. `npm test` 101/101 (was 93), svelte-check 0/0,
  first-load JS +0.10 KiB.
- L10 (T2 verification): workspace 176/177 with T2; the only failure is tests/processes.rs
  `closing_a_console_kills_children_whose_parent_already_exited` (15 s poll at processes.rs:31-37). Differential at
  the same time: d9ffac7 without T2 failed 2 of 3, with T2 passed 3 of 3 → pre-existing flaky test, not a T2
  regression; left as a known issue for the next phase (widen the wait or make the re-parent check event-based).
