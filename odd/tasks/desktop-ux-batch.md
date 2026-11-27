# Desktop UX batch: autosave, file search, compact sidebar, default console, shortcuts

Six desktop requests from one message (L1). Units A-D are independent and run in parallel; E (shortcuts) builds on the
entry points of A and D. No release until the user asks (standing rule from console-repaint S3).

## Specs

S1. User: "Auto guardado de archivos". Decision (L2): "Tras 1 s sin escribir (Recomendado)" — "Como 'afterDelay' de VS Code; se puede apagar en Settings". A file changed on disk (409) always stops autosave and asks; it never overwrites.
S2. User: "Buscar web.php Pruebo con el proyecto de "C:\proyectos git\perseo_hoteles\" y busca el archivo". `routes/web.php` exists there and is not git-ignored; Go to file (Ctrl P) must find it.
S3. User: "Compactar la parte de izquierda de consolas y espacios". Decision (L2): "Nuevo estándar (Recomendado)" — "Filas más bajas, sin encabezado 'This computer' cuando hay una sola máquina, agentes en una línea". User (L6): "Algo importnate, cuando haga lo del sidebar del menu que no pierda el nombre de la rama porque si usan eso" — every project row keeps its git branch name visible (long names truncate with the full name in the title).
S4. User: "Elegir consola predeterminada y elegir consola toca cambiar al dsr clic derecho en el mas de consola y elegir pero si dan izquierdo abrir el predeterminado, añadir gitbash". Decision (L2): "Por dispositivo; PS, cmd, Git Bash, WSL (Recomendado)" — "Cada PC/navegador recuerda la suya; Git Bash solo aparece si está instalado".
S5. User: "Buscador de Files sección derecha debe buscar archivos y carpetas".
S6. User: "Añadir atajos y hacerlos configurables, cómo vscode nueva terminal y nuevo archivo PARA PC empezar con el crear consola crear archivo y continuar con los utiles". Decision (L2): "Estilo VS Code (Recomendado)" — "Ctrl+Shift+` nueva consola (predeterminada), Ctrl+Alt+N nuevo archivo, Ctrl+P ir a archivo, Ctrl+Tab/Ctrl+Shift+Tab cambiar consola, Ctrl+B panel izquierdo, Ctrl+Shift+F buscar en Files". Configurable in Settings → Shortcuts.
S7. User: "Encontre otro bug, en mobile abro una consola y se demora hasta 40 segundos en reflejar en la PC si tienes la app abierta tambien eso toca corregir debe ser instnataneo".

## Tasks

T1 (S2, S5) A. File search: Ctrl P finds files past the list cap; the Files filter searches the whole tree, files and folders. Route: worker. Commit: pending.
T2 (S1) B. Autosave after 1 s, off switch in Settings, 409 stops and asks. Route: worker. Commit: c0962da.
T3 (S3) C. Compact left sidebar as the default. Route: worker. Commit: 9d129a8.
T4 (S4) D. Default console per device, right-click "+" menu (PowerShell, cmd, Git Bash if installed, WSL), left click opens the default. Route: worker. Commit: pending.
T5 (S6) E. Configurable shortcuts (after T1 and T4). Route: worker. Commit: pending.
T6 (S7) Live console list: hydrod emits an event when spaces or consoles change (create, delete, rename, exit); clients refresh at once. After T4 (shares api.rs, lib.rs, App.svelte). Route: worker. Commit: pending.

## Log

L1. User's request verbatim: "Ahora vamos a ver los siguientes casos - Auto guardado de archivos
- Buscar web.php Pruebo con el proyecto de "C:\proyectos git\perseo_hoteles\" y busca el archivo
- Compactar la parte de izquierda de consolas y espacios
- Elegir consola predeterminada y elegir consola toca cambiar al dsr clic derecho en el mas de consola y elegir pero si dan izquierdo abrir el predeterminado, añadir gitbash
- Buscador de Files sección derecha debe buscar archivos y carpetas
- Añadir atajos y hacerlos configurables, cómo vscode nueva terminal y nuevo archivo PARA PC empezar con el crear consola crear archivo y continuar con los utiles"
L2. Decisions asked and answered: autosave "Tras 1 s sin escribir (Recomendado)"; default console "Por dispositivo; PS, cmd, Git Bash, WSL (Recomendado)"; sidebar "Nuevo estándar (Recomendado)"; shortcuts "Estilo VS Code (Recomendado)".
L3. Map (explore mwz6lfzq-3-el07, read-only): editor saves only on Ctrl+S (`FileEditor.svelte:736,870`), 409 "file changed on disk" path exists, drafts in sessionStorage. Ctrl P lists `GET /spaces/{id}/files[?all=1]` (`files.rs:350-395`, `LIST_LIMIT = 20_000` `files.rs:27`, `LIST_BUDGET = 5 s` `:29`), walk sorted by name. The user's machine has "Ignored files" shown (phone Settings screenshot), so `all=1` walks `node_modules` (and `vendor`) before `routes`: likely cause of S2, to confirm. Files filter matches only loaded tree nodes by name (`explorer.ts:53-80`). Sidebar `Drawer.svelte`, tokens `app.css:53-59`. New console: `App.svelte:709 newConsole`, `consoleKind.ts` asks Windows vs WSL; `CreateConsole.command` already works; default shell `platform_shell()` `lib.rs:1587`; no Git detection. Shortcuts: only `quickKey` global (`App.svelte:112,876`); xterm has no custom key handler; device prefs live in localStorage. First-load 118.68 / 121.00 KiB.
L4. S7 cause (parent, read): with the events socket up the UI refreshes spaces only every 30 s (ui/src/lib/events.ts:69 pollEvery(live) = 30_000, App.svelte:567) and DaemonEvent (crates/hydro-proto/src/lib.rs:126-145) has no event for spaces/consoles changes. Fix: a new event type that older clients ignore (they keep the 30 s safety net).
L5. Side bug (not in this batch's scope): user: "Encontre otro bug mira uqe esta consola me esta preguntando algo pero Hydro nunca me aviso" (perseo-general, Pi, header "hooks not reporting", gentle-shell "Allow recognized data-loss command?" prompt). Explore mwz6xbd3-8-k869: the prompt goes through ctx.ui.select, which Pi wraps with ui_prompt_start, so it would notify if hooks reported; the cause is that this Pi process never had a hook accepted (`hooks` Silent, lib.rs:351), with no drop line and no recent auth.failed — most likely it started without the HYDRO_* env or without loading the extension (not confirmable without reading env). Options offered: terminal-screen fallback + diagnostics, diagnostics only, nothing. User chose "Nada por ahora" (restart that Pi and watch whether it happens again).
L6. User added to S3: "Algo importnate, cuando haga lo del sidebar del menu que no pierda el nombre de la rama porque si usan eso". Sent to the T3 worker mid-task.
L7. T2 (worker mwz6vwt9-5-8voi): ui/src/lib/autosave.ts state machine (idle/pending/saving/conflict, AUTOSAVE_DELAY 1000, localStorage `hydro.autosave`, default on) + 13 tests; FileEditor save() split into attempt()/autosaveWrite()/save(), unmount and pagehide flush, 409 latches until Reload/Keep mine; Settings "Autosave" row (desktop and phone). RED 9 behavioural failures, GREEN 13/13; ui 490/490, check 0/0; first-load delta +0.011 KiB (lazy chunk). Not observed in a browser.
L8. T3 (worker mwz6vwtm-6-3mj2): ui/src/lib/drawerRows.ts (heading rule, agents label, one-line agent detail) + 5 tests incl. a pin that `.br` (branch) is drawn on every project row and never hidden; Drawer.svelte project rows 26->22 px, agent rows 46->22 px, section labels 24->20 px, no machine heading with a single machine; app.css adds `--row-tight: 22px` only. Observed with ego lite on a scratch daemon (before/after/hover): branches stay visible on hover, truncated at 64 px with the full name in the title. Parent saw drawer-after-hover.png. Not observed: 2+ machine groups, the 761-999 px range.
L9. Commit slice boundary: c0962da + 9d129a8 = 681 authored lines (T2, T3); further units land as their own commits. First-load of the shared tree was 120.34 KiB while T1/T4 were in progress (cap 121.00): measure again at integration.
