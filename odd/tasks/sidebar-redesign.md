# Sidebar redesign: collapsible left panel, context bar, type scale, standard overlays, default console click

Desktop UI redesign approved on the gentle-design canvas: `design/hydro-sidebar/01-rail-and-context-bar.html` (chosen
artboard, implement "tal cual") with the font option C of `04-font-options.html` and the system of
`03-system-type-and-overlays.html`. `02-hide-and-center-tabs.html` is an alternative, not to implement.

## Specs

S1. User: "Toca hacer un rediseño, se ve muy compacto la parte de la izquierda [...] quiero rediseño de esa zona". Left
panel as artboard 01: project rows 40 px (28 px avatar, name 14 px weight 500, on the right the amber waiting badge, the
`±N` changed-files count and the branch, truncated with the full name in `title`); the agents block is anchored to the
bottom of the panel, at least 40 % and at most 50 % of its height; projects and agents each stop at half the height and
scroll inside. User: "cuando haya muchos proyectos o muhcos agentes no pasa del medio generando scroll interno". User:
"Los agentes deben estar de arriba hacia abajo" — the first agent sits right under the Agents header. User: "aunque
hayan pocos agentes debe verse asi" — agent rows are always two lines, 56 px (agent icon 26 px; project + console name,
state chip; activity on one line with an ellipsis). The Agents header counts agents and "N need you" (waiting only). A
"Filter projects" field appears from 9 projects. Footer keeps Processes/Devices and Settings.
S2. User: "boton de colapsar". User: "mira como estoy usando esto ya es de la app, debe permitir colapsar asi tambien
usando media pantalla por eso es la idea de colapsar". A collapse button at the top right of the panel folds it to a
52 px rail (project avatars at the top with the waiting count, agent icons with their state ring at the bottom, every
button with `aria-label` and `title`); a button on the rail expands it. Works on wide (≥ 1000 px) and narrow desktop
(761–999 px, e.g. a window snapped to half of a 1920 px monitor); the phone (≤ 760 px) is unchanged. Shortcut
Ctrl+Shift+B (works with a console focused). The state is saved per width class (wide and half), so the panel can be
open full screen and collapsed at half screen.
S3. User: "que los cambios se vean en la consola central, asi mismo los PR". Decision (L3): "abrir el diff y el PR en el
área central". The console's status line becomes a 32 px context bar: branch, a "N changes" button and a "#N open"
button (only when the branch has a PR), the agent icon + state, the activity text. "N changes" opens the changed files
and the diff in the centre as a "Changes N" tab next to the consoles; "#N open" opens that PR in the centre as a tab
(title, state, head → base, Markdown body, comments, files). Only data Hydro already has (no CI checks, no
ahead/behind). At narrow desktop the mode switch (Terminal · Files · Changes N · History · PRs N) sits at the right end
of the context bar and the two buttons are hidden there.
S4. User: "cambiemos de fuente de general [...] Aumenta un poco la fuente, mira que los paneles derechos e izquierods
tengan una fuente coherente asi mismo en toda la app". Then: "dame propuestas de fuentes quiero una un poco menos
cuadrada"; decision (L6): "La C". The interface uses `--font` = "Segoe UI Variable Text", "Segoe UI", Roboto,
system-ui, sans-serif; data (branches, paths, counters, avatars, section labels) uses `--mono` (Cascadia). One type
scale for the whole app: title 600 16/22, body 14/20, meta 12/16 (`--mono` for data), label 600 11.5/16 uppercase
.08em. Right-panel rows 32 px, tab strip 36 px, left panel default width 296 px (resizable 240–420). Terminal and editor
fonts unchanged.
S5. User: "revisa ademas el estilo del proyecto, modales hojas que este estandarizado". One recipe per layer (artboard
03): dialogs (Sheet dialog/large, Settings, NewSpace, Devices, ConsoleKind, Ask) on `--surface-container`, `--r-md`,
`--shadow-dialog`, scrim 0.5, 48 px header with the title and a × on the right (Ask too), actions right-aligned
(secondary text button, then primary filled/danger), Esc in the capture phase closing only the top layer; menus and
popovers (ConsoleMenu, TabStrip menus, Files context menu, QuickOpen) on `--surface-high`, `--r-sm`, `--shadow-pop`,
32 px items with the shortcut on the right; floating notices (Toasts, UpdateNotice) on `--surface-highest`, `--r-sm`,
`--shadow-pop`, actions on the right then ×; the inline WaitingBanner on `--waiting-container`, `--r-sm`; the phone
bottom sheet keeps `--r-xl` on top and 52 px items with the same title, surface, shadow and scrim.
S6. User: "otro tema clic izquierdo debe abrir la por defecto". Decision (L7): "Me pregunta Windows/WSL en vez de abrir
directo". A plain (left) click on the new-console "+" opens the device's default console; with no saved default it
opens the machine's Windows default console at once, without the Windows/WSL question. The right-click menu is
unchanged.
S7. User: "apruebo los mockup asi como estan haras tal cual incluso como se ve tal cual". The desktop UI matches
artboard 01 (with the font of S4) and the overlays match artboard 03, checked side by side in ego lite at 1440×900 and
960×1000.
S8. User: "Recuerda que en settings debes colocar la opcion para elegir consola predeterminada entre ellas wsl". Settings
(desktop) has a "Consola predeterminada" choice listing the kinds of `GET /api/shells` (PowerShell, Command Prompt, Git
Bash when installed, the WSL distro) plus "ninguna" (back to the Windows default of S6); it reads and writes the same
per-device default the "+" menu uses (`hydro.shellDefault.<machine>`), so both stay in sync.
S9. User: "adicional cambia el idioma a español a todo el sistema, por defecto y nativo". Decisions (L10): "Solo español
(Recomendado)" — no language switch; scope "Interfaz de escritorio y teléfono", "Notificaciones nativas y push",
"Mensajes del daemon y del CLI" (the tray menu, the installer and Tauri's native strings stay as they are). Every
user-facing string of the UI (desktop and phone: screens, dialogs, menus, agent states, shortcuts, errors, toasts), the
native and push notification texts and the daemon's API error messages and CLI help/output are Spanish (natural,
neutral Spanish; product names, file paths, git terms such as branch names and commands stay as they are). Code,
identifiers, comments, commit messages and docs stay English (AGENTS.md rule 9 covers artifacts, not UI copy).
S10. User (screenshot of the installed v0.1.9 desktop app at 1920x1080): "el ejecutable de pc casi no se parece al mockup". Then: "realmente deeria parecerse al mockup, el panel derecho yo lo colapse a proposito ese esta bien, pero toca acomodar el panel izquierdo a como deberia ser para aprovechar mejor el espacio, el layout debe ocupar hasta donde aparece las consolas". In the desktop app (Tauri, frameless window with the page title bar) the layout matches artboard 01: the left panel spans the full window height, its top row (Hydro brand + connection dot + collapse button, 36 px) sits on the same row as the console tabs, and the tab strip / title bar starts at the panel's right edge (rail: at 52 px); no empty row at the top of the panel. The centre console is not a framed card: context bar and terminal fill the centre edge to edge. Console tabs follow the S4 scale (14 px, agent icon, project sub-label) like the artboard. Agent rows never cut the console name to "con…" before the project name is shown (artboard: "proyect-hydro console 1" + state, activity on the second line; an idle agent shows its last activity or the state words, never an empty second line). The right panel keeps starting collapsed (user's choice) but its rail labels (Archivos, Cambios, Historial, PRs) are not clipped. The title-bar search keeps its label readable ("Ir a un archivo"). Checked in the desktop app mode at 1920x1080 and 1440x900, and at half screen 960 wide.
S11. User (screenshot: a file clicked in the right panel's Cambios tab shows its diff squeezed inside the panel): "otro tema no se supone que el diff de los cambios iba a verse en medio ?". Decision (L25): "Diff en el centro desde Cambios, Historial y PRs (Recomendado)" — "Cualquier diff que abras desde el panel derecho se muestra en el centro, con ese archivo o commit elegido; el panel derecho queda como lista." Clicking a changed file in Cambios opens the centre "Cambios N" tab with that file selected; clicking a commit in Historial opens that commit's diff in the centre (its own centre tab); clicking a PR (or a PR file) in PRs opens the centre "#N" tab. The right panel stays a list and keeps its selection highlight. Phone and narrow desktop (where the switch already uses the full centre) are unchanged.

## Tasks

T1 (S6) Plain click on "+" opens the default console, Windows default when none is saved. Route: worker. Commit: 0de8601.
T2 (S4, S5) Type scale, font C and density tokens; standard overlays. Route: worker. Commit: 6182cd7.
T3 (S1, S2) Left panel redesign, collapse button and 52 px rail on wide and narrow desktop, Ctrl+Shift+B. Route: worker
(after T1, T2). Commit: b76dfaa.
T4 (S3) Context bar with Changes and PR buttons; Changes and PR as centre tabs; narrow-desktop mode switch in the bar.
Route: worker (after T3). Commit: b297ce9.
T5 (S7) Side-by-side browser verification against artboards 01 and 03, budget and full UI suite. Route: gentle-ai-verify.
Commit: 0bccbce (fixes; verification L17-L18).
T6 (S8) Default console choice in Settings, shared with the "+" menu. Route: worker (after T2). Commit: fda6340.
T7 (S9) Spanish UI copy, desktop and phone, after T4 so it covers the new views. Route: worker. Commit: 15e29c3.
T8 (S9) Spanish daemon API errors, CLI help/output and notification/push texts. Route: worker (now, disjoint from ui/). Commit: b3f597a.
T9 (S10) Desktop app fidelity: full-height left panel up to the tab row, unframed centre, tab scale, agent row text, right rail labels, title-bar search label; verified in the desktop app mode at 1920x1080. Route: worker, then gentle-ai-verify. Commit: 7b39e7d.
T10 (S11) Right-panel diffs open in the centre (Cambios, Historial, PRs). Route: worker after T9 (same files). Commit: 4ce3ef7.

## Log

L1. User's requests verbatim (one conversation, in order):
- "Tenemos un tema, que paso con lo de colapsar la parte de la izquierda, no esta implementado"
- "Toca hacer un rediseño, se ve muy compacto la parte de la izquierda [Image#1] quiero rediseño de esa zona boton de
  colapsar y que los cambios se vean en la consola central, asi mimso los PR, dame propuesta de diseño y cambiemos de
  fuente de general usa la mono, revisa ademas el estilo del proyecto, modales hojas que este estandarizado, ademas haz
  que los agentes se vean de abajo hacia arriba ocupando un poco del ancho predeterminado, cuando haya muchos proyectos o
  muhcos agentes no pasa del medio generando scroll interno por lo que en el mockup debes mostrar diseño con pocos
  proyectos, pocos agentes y muchos. Aumenta un poco la fuente, mira que los paneles derechos e izquierods tengan una
  fuente coherente asi mismo en toda la app"
- Canvas comments on 01: "Esta muy compacto lo de proyecto y la de agentes esta muy baja para ser solo dos por defecto
  debe ser un poco mas alta"; "Los agentes deben estar de arriba hacia abajo"; "Diminuye un poco el padding" (waiting
  badge); "De forma general iguala la maquete y la parte de agentes haz que empiece de un poco mas arriba por defecto,
  refiriendome a la parte izquierda"; "[Image#2] aunqeu hayan pocos agentes debe verse asi"; "[Image#4] mira como estoy
  usando esto ya es de la app, debe permitir colapsar asi tambien usando media pantalla por eso es la idea de colapsar";
  "Ahora para el mockup antes de aplicar dame propuestas de fuentes quiero una un poco menos cuadrada".
- "La C y apruebo los mockup asi como estan haras tal cual incluso como se ve tal cual, otro tema clic izquierdo debe
  abrir la por defecto"
L2. Diagnosis before the design: on master the left panel only hides with Ctrl+B on wide windows (App.svelte
`leftHidden`), with no button, not persisted, and Ctrl+B is a plain Ctrl+letter the focused console keeps
(shortcuts.ts terminal rule); desktop-ux-batch S3 had read "compactar" as denser rows.
L3. Decision (ask): direction "01 · Riel + barra de contexto (Recomendado)"; the centre interpretation of S3 (diff and
PR open in the centre) shown in artboard 01 cases 3-4 and approved with the mockups (L1 last message).
L4. Design: `design/hydro-sidebar/` — 01 (chosen, handed off), 02 (alternative), 03 (system: type scale and overlay
recipe), 04 (font options; C chosen). Style audit (explore mwzhr96k-1-e1dq): ten text sizes in use, drawer rows 22 px vs
review rows 26 px, five shadows, three scrim opacities, four dialog radii and backgrounds, Esc bubbling in Sheet vs
capture in Ask.
L5. Budget note: first load was 120.916 KiB of 121.00 after desktop-ux-batch T5 (L12 there): the new sidebar and the
centre Changes/PR views must ship in lazy chunks (`{#await}` with `{:catch}`), and CSS-only changes are preferred in the
first-load path.
L6. Decision: font option "C" (Segoe UI Variable Text for the interface, Cascadia for data).
L7. Decision (ask): the "+" left-click problem is "Me pregunta Windows/WSL en vez de abrir directo".
L8. T1 (worker mwzir240-2-g1av): `clickShell(shells, saved)` in consoleMenu.ts (saved default while offered, else the first non-WSL kind, else `{}` = the daemon default for an older daemon); App.svelte plain click uses it, no `/wsl/distros` fetch. RED (missing export) then GREEN: ui 534/534, svelte-check 0/0, first load 120.949 KiB. Phone still asks (not in S6). hydro-desktop skill line updated by the parent.
L9. User: "Recuerda que en settings debes colocar la opcion para elegir consola predeterminada entre ellas wsl, adicional cambia el idioma a español a todo el sistema, por defecto y nativo".
L10. Decisions (ask): "Solo español (Recomendado)"; scope: "Interfaz de escritorio y teléfono", "Notificaciones nativas y push", "Mensajes del daemon y del CLI" (not tray/installer/title bar). T5 (verification) moves after T7.
L11. T2 (worker mwzir248-3-vor6): app.css type tokens (--t-title/body/meta/label), --row 32, --strip 36, --shadow-dialog/--shadow-pop/--scrim; review views on the scale; one recipe per overlay layer; shared `isTopLayer` (last [data-layer]) so Escape in the capture phase closes only the top layer; Ask has a 48 px header with ×. New ui/tests/overlays.test.ts + style.test.ts (RED 13/15 on a base copy, GREEN 15/15). Parent updated the pinned density in tokens.test.ts (26→32, 32→36, S4) and trimmed the hydro-desktop skill line under its 950-word cap. ui 549/549, svelte-check 0/0, first load 120.990 KiB (10 bytes left): T3 must free budget (lazy Sheet/drawer). Browser (ego lite, scratch daemon): fonts, 32 px rows, dialog recipe, one Escape closes only Ask over Settings, phone 390x844 no page scroll. Not checked: 761-999 px, Android WebView; MachineMenu rows 64 px.
L12. T6 (worker mwzj987l-6-ghb9): consoleMenu.ts `defaultConsoleChoices`, `chooseDefault`, `shellsOrToday`; Settings General tab "Default console" radiogroup (Windows default + `GET /api/shells` kinds, todayKinds fallback), lazy imports; Settings `.lbl` got `flex: none` (labels collapsed to 0 px when the dialog overflowed). RED (missing export) then GREEN 5/5 incl. preserve (plus click follows the Settings choice). Browser (scratch daemon): pick Git Bash in Settings → "+" menu shows it default, and back. First load 120.784 KiB on the shared tree (no growth). Not checked: Tauri app, 761-999 px.
L13. T3 (worker mwzj9876-5-zbu2): lazy `Sidebar.svelte` (brand + collapse) around `Drawer.svelte` (open panel) or `SidebarRail.svelte` (52 px rail); `panels.ts` desktopClass + load/saveLeftCollapsed (`hydro.sidebar.wide|half`), DEFAULTS.left 296, bounds 240-420; `sidebar.ts` agentRows/showsProjectFilter/matchesProject/needYou; toggleSidebar default Ctrl+Shift+B; Sheet lazy from App.svelte. RED then GREEN, ui 566/566 after the parent trimmed hydro-design SKILL.md under 950 words; check 0/0; first load 119.933 KiB (1.07 KiB headroom). Browser (scratch daemon) at 1440x900 open/rail, 960x1000 open/rail with Ctrl+Shift+B from a focused console, 390x844 unchanged. Deviations from artboard 01: no magnifier in the filter, flat project list without Windows/WSL group headings (WSL badge kept), rail foot shows Processes + Settings. Not observed: agent rows with a real agent (unit-tested only) — T5 must check them.
L14. T4 (worker mwzk1d9k-7-99yl): `contextBar.ts` (openPr by head+state, buttons, modeEntries) and `centerTabs.ts` review-tab model; ConsoleStatus is the 32 px context bar (PR list fetched with the existing 30 s status refresh: one `gh` call per visible space, 400 hidden for spaces without a GitHub remote); lazy CenterChanges/CenterPr as centre tabs after the file tabs, × / Esc / picking a tab returns to the console; narrow mode switch at the right end of the bar. RED then GREEN, ui 581/581, check 0/0, first load 120.645 KiB (0.355 left). Browser (scratch daemon + scratch repo) at 1440x900, 960x1000 open/rail, 390x844 unchanged; PR pill/tab verified with stubbed `/github/prs`. Deviations: no commit box in the centre (hydrod has no commit endpoint), PR tab label "#42" without "open", hook health moved to the agent tooltip. Not observed with a real agent or a live PR.
L15. T7 (worker mwzkon42-8-7uuk): every UI string Spanish (tú), `<html lang="es">`, agent states Trabajando / Te necesita / Iniciando / Inactivo, nav Equipos/Agentes/Alertas/Ajustes, mode switch Terminal · Archivos · Cambios · Historial · PRs; xterm textarea aria-label Spanish; `pairing.ts pairError` and `pairingNetwork.fromError` accept English and Spanish daemon texts (reconcile with T8). Tests retargeted to the exact Spanish strings, ui 581/581, check 0/0, first load 120.855 KiB (0.145 left). Browser (scratch daemon) at 1440, 960, 390, 360: no English left, no overflow; "Ir a un archivo…" ellipsizes at 960 (title has it). AGENTS.md rule 9 and skills updated.
L16. T8 (worker mwziwpwe-4-d5h7): Spanish API error bodies (api, files, git, github, updates, wsl, tailscale…), CLI help/output (main, bind, service, store, dpapi, hooks install/status, push), notification texts ("X te espera en N", "Esperando tu respuesta", "Permiso: …") and desktop startup errors + toast action "Ver consola". Kept English: clap chrome (Usage/Commands/Options), the router 404 body `not found` (pairingNetwork matches it), tray/installer/window title (L10), logs, wire values. Pairing error texts aligned to the Spanish keys ui/src/lib/pairing.ts expects. cargo test --workspace 516/516, desktop crate 30+2, clippy no new warnings. The parent checked apps/desktop does not parse hydrod output text.
L17. T5 (verify mwzm2yht-9-36pg): ui 581/581, check 0/0, first load 120.855 KiB, cargo 516/516, desktop 30+2; differential vs master: 12 API errors and 4 CLI commands keep their status/exit codes. Met: S2, S3 (PR pill not observed: no PR), S4, S5 (toast not captured), S6, S8. Real agent (user-authorised `claude` run in a scratch-daemon console; Write denied): Te necesita on row, rail ring, badge, banner, phone; then Trabajando and Inactivo. Not met: S1 agent rows 64 px (Drawer `.nav-item` gap), S9 default console title "console N" (api.rs) and NewSpace "Name", S7 at 960 px the context bar/mode switch sit above the tab strip (artboard 01 cases 5-6: under it). Lesser: "N te necesita" right-aligned instead of inline after the count. Trusted folder added to ~/.claude.json: the scratch repo `alpha` under the session temp dir. Scratch removed by the parent.
L18. T5 fixes (worker mwzmys9m-a-hp7w): agent rows 56 px (row-gap 0) with 26 px icon, "N te necesita" inline after the count, narrow context bar rendered after the tab strip, NewSpace "Nombre", Settings hooks block in Spanish, default console title "consola N" (saved names kept; api-contract reference and proto doc updated by the parent). New ui/tests/spanishCopy.test.ts scans visible copy for English. RED then GREEN: ui 587/587, check 0/0, first load 120.853 KiB, cargo workspace all green, consoles 24/24. Browser (scratch daemon): 1440 agent row 56 px / icon 26; 960 tabs at y 0, bar at y 36. "N te necesita" position measured with a stubbed span.
L19. User: "si mergea y genera para la actualizacion". Merged feat/sidebar-redesign into master (723eabb, branch deleted), pushed; release v0.1.9 started (run 46086223772, version given).
L20. Release run 46086223772 failed in Desktop installer at "Check the built-in push credential opens": the step parsed `hydrod push status` for the English `push: built in (`, which T8 translated to `push: incluido en la build (` (exit 0, the credential did open). An item-3 consumer the T8 grep and the verifier missed (.github/workflows/release.yml). Test and Android APK succeeded; release skipped, no tag. Fix: the step matches the Spanish prefix; release re-run as v0.1.9 on the fixed commit.
L21. Release run 46087310404 on `77fdbc2`: Test, Desktop installer, Android APK and GitHub release succeeded (~11 min). Release `v0.1.9`. Not yet installed or tested by the user.
L22. User: "el ejecutable de pc casi no se parece al mockup" (screenshot of v0.1.9 at 1920x1080). Parent diagnosis: T5 verified the browser UI at 1440x900, never the desktop app's chrome (TitleBar) nor 1920 px; gaps: empty 36 px row at the top of the left panel (brand lives in the title bar), framed centre console, 12 px tabs, agent row "proyect-hydro con…" with an empty second line, right rail labels clipped in Spanish, title-bar search "Ir a un ar…".
L23. User: "realmente deeria parecerse al mockup, el panel derecho yo lo colapse a proposito ese esta bien, pero toca acomodar el panel izquierdo a como deberia ser para aprovechar mejor el espacio, el layout debe ocupar hasta donde aparece las consolas". Branch fix/desktop-fidelity.
L24. User: "otro tema no se supone que el diff de los cambios iba a verse en medio ?" (screenshot: diff of design/hydro-m3/01-desktop-comp… inside the right panel). Parent: the context-bar button opens the centre (T4), but the right panel still opened its own diff (T4 kept the panel "working as before").
L25. Decision (ask): "Diff en el centro desde Cambios, Historial y PRs (Recomendado)".
L26. T9 (worker mwzstsua-1-vm34): `titleBarLeft` in panels.ts; in the app chrome the drawer is full height and its brand row is the title bar's left end (drag region), TitleBar starts at 296 / 52 / 0; centre unframed; console tabs 14 px + 18 px icon + project sub-label; agent row keeps the project name whole, second line falls back to the Spanish state word; review rail 52 px; search box 288 px. New ui/tests/desktopFidelity.test.ts (RED 10/10 on base, GREEN). ui 597/597, check 0/0, first load 120.871 KiB. Verified by emulating the app chrome in ego lite (`?client=desktop` + __TAURI_INTERNALS__) at 1920x1080, 1440x900, 960x1000 and the phone; the real Tauri app was not run (same identifier as the installed app: single instance would hand off to the user's window). Residual: with a non-reporting agent the hooks dot can truncate the console label.
L27. T10 (worker mwztdxf0-2-b6jq): centerTabs.ts `file` on changes/pr + `commit` tab; ReviewPanel `onreview`; Changes/History/Pulls hand their pick to the centre on wide desktop (list-only panel with highlight), lazy CenterCommit; 6 lazy-only symbols moved to sprite-lazy.svg (new sprite.test.ts). RED then GREEN, ui 606/606, check 0/0, first load 120.937 KiB (0.063 left). Browser (scratch daemon, emulated chrome) 1920: Cambios file → "Cambios 3" with that file, commit → "a99d06c" tab, PR #42 (stubbed) → "#42"; 960 and 390 keep in-place views.
L28. Verify (mwzu8kwx-3-o16i, emulated desktop chrome, scratch daemon): every S10 item and S11 pick met at 1920, 1440, 960 and 390; no regressions (S2, S3, phone); ui 606/606, check 0/0, first load 120.937 KiB. Non-blocking deviations: hooks dot truncates the console label, diff panes keep their own border in the centre views, 6 px resize handle instead of a hairline. Advisories pre-existing on master: at 960 a review mode hides the title-bar tabs; History commit header said "files" — fixed by the parent test-first (RED 3/4, GREEN 4/4; ui 607/607).
L29. Merged fix/desktop-fidelity into master (8711550, branch deleted); release run 46103379880 succeeded (~11 min): `v0.1.10` with the installer, the APK and SHA256SUMS.txt. Not yet installed by the user; the panel brand row drag region needs a check in the real app.
