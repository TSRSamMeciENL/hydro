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

- [x] T1 (S1, S2, S3) Desktop typing, collapsible right panel, Open project sheet — gentle-ai-worker (ui/**) — done (commit: see L6)
- [ ] T2 (S4) Agent state analysis and fix — gentle-ai-worker (crates/**) — pending
- [ ] T4 (S1) Blank new console on WebGL: new console mounted after the first stays unpainted — gentle-ai-worker (ui/**) — pending
- [ ] T3 Browser verify desktop/phone + full build and run commands — gentle-ai-verify — pending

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
