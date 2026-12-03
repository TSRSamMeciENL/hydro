# Hydro floating redesign and new review/console features

Implement the approved mockup `design/hydro-floating/` (17 artboards, approved whole in L8) in the real app: floating
panels with Hydro colours, the "+" Consola/Agente choice, consoles and agents configurable in Ajustes, desktop access to
other installations, loading states, open folder in Explorer, phone download progress and updates through GitHub.
The artboards are the visual reference; the layout keeps today's distribution. Ship it as a release.

## Specs

S1. User: "rediseña la interfaz de hydro, quiero que sea de esta forma y de igual forma el tamaño de los iconnos y estilo pero con los colores de hydro. Lo que necesito que copies es como se ve la interfaaz con iconos y formas ademas de los paneles izquierod y derecho, pero solo estilo la distribucion la mantenemos como tenemos actualmente." Reference: artboards 01-07, 09 (desktop + dialogs + system board): rounded floating panels on a glowing backdrop with an 8 px gutter, 16 px line icons (stroke 1.6), 26 px tree rows, uppercase section labels, Hydro tokens. The right Revisión rail (Archivos, Cambios, Historial, PRs) is always visible at the far right (44 px), the panel opens to its left.

S2. User: "se ve mucho texto en la parte izquierda de la app, por ejemplo no necesito cuantos cambios estoy por encima y por debajo y en la zona del agente veo que dice consola y agente al lado del proyecto eso no entiendo por que seria necesario". Project rows show no `±N`/`+N −N`; agent rows show no "· consola N"/"· agente" after the project name.

S3. User: "En la parte central veo muy cargada la zona superior, a lo mucho deberiamos ver solo la rama porque repites informacion realmente." The console context bar shows only the branch (narrow desktop: the Vista central selector plus the branch).

S4. User: "En la parte izquierda subiste mucho los agentes, debe ser como ya lo teniamos configurado, como la siguiente imagen y me refiero a como se ve ek espacio aprovechado no el estilo." Left panel: projects at the top, free space, Agentes pinned at the bottom, then Procesos + Ajustes, as today.

S5. User: "para las decisiones en general cambia ese color naranje se ve poco estetico realmente y mejora las formas." "Te necesita" uses violet (`--waiting #c9b6ff`, `--on-waiting #2a1659`, `--waiting-container #352a5a`, `--on-waiting-container #e9ddff`, tint `rgba(201,182,255,0.07)`) with tonal shapes (thin border, pill "Responder", accent bar); git "modified" keeps amber through `--git-mod #e2c08d`.

S6. User: "al dar clic izquierdo en el + para añadir consola, deberia preguntar consola o agente, y asi mismo dejarlo configurable en settings, y como sabes uso gentle-shell pero hay mas entonces el como se llama a la consola debe ser en texto, soporta los nativos y luego una opcion de \"comando personalizado\"" / "debe ser al darle el + en la barra central donde salen las pestañas y solo debe salir consola o agente, de ahi en settings debe tener lo que tu quieres configurar en settings donde configuramos la cosnola predeterminada y demas" / "mas compacto solo agente o consola con un icono pequeño representativo, no el comando que va a ejecutar." Artboards 10-11:
- The "+" of the tab strip opens a small menu with exactly two items: `>_` Consola and a robot icon Agente; no commands shown. Each opens its default.
- Ajustes → "Consolas y agentes": "Al hacer clic en +" Preguntar | Agente | Consola; Consolas list (PowerShell `pwsh -NoLogo`, Símbolo del sistema `cmd`, Git Bash `bash --login`, WSL) and Agentes list (gentle-shell, Claude Code `claude`, Codex `codex`, OpenCode `opencode`, Gemini CLI `gemini`, custom), each command editable text, a radio picks the default of each kind; "Agregar comando personalizado" (nombre, comando, tipo Agente|Consola, usar como predeterminado).

S7. User: "debes permitir acceder a otras instalaciones, como existe el vincular no solo debe ser para movil debes dar chance a poder agregar en PC tambien". Artboards 12-13: the machine name in the left brand row is a menu listing linked machines (state, waiting count) + "Conectar a otro equipo…" + "Vincular un teléfono o PC…"; a PC pairs with another Hydro using the same pairing code (over Tailscale) and Ajustes shows "Equipos que abro desde aquí" and "Pueden entrar a este equipo". Selecting another machine shows its projects, agents, tabs and Revisión.

S8. User: "mira la proprcion y aprovechamiento de espacios entre el panel derecho e izquierdo me da la sensacion de que no se ve igual espacios y tamaño de fuente". Left and right panels share default width (296 px), header height, search field, row height, font size and list padding.

S9. User: "cuando quiero ver hoisyorial, cambios y demas cuando carga no hay un loading especifico, puede ser esqueleto o loading lo que esteticamente sea mejor en todo lo que inbvolucre cargas pesadas." Artboards 14-15, PC and phone: first load → skeleton shaped like the real list (files tree, changes, history, PRs, PR/commit view, diff) shown after 150 ms; a 2 px `--primary` progress bar under the panel header while loading; reload with data visible → only the bar, data stays; error → reason + "Reintentar"; reduced motion stops the shimmer.

S10. User: "el abrir carpeta a mas de copiar ruta y las opciones que ya existen, en el panel derecho al ver los archivos." Artboard 16: folder context menu adds "Abrir en el Explorador" (Shift+Alt+R); file menu adds "Mostrar en el Explorador" (folder opened with the file selected). It runs on the PC that runs that hydrod; when viewing another machine the label is "Abrir en <equipo>"; hidden on the phone.

S11. User: "Al momento de descargar el archivo en movil debe mostrar procentaje de descarga para saber que esta procesando, tambien una opcion para abrir descargado." Artboard 17 screens 1-3: a download card with percentage, "X de Y MB · velocidad", progress bar and cancel; when done "Guardado en Descargas" with "Abrir" and "Ver en Descargas".

S12. User: "en movil cuando ves actualizcion y quieras descargar que abra la app de github si esta instalada si no que abra el navegador eos en automatico". Artboard 17 screens 4-5: "Descargar desde GitHub" opens the release URL; Android hands it to the GitHub app when installed, otherwise the default browser, without asking.

S13. User: "en movil haz este header mas compacto en todo el diseño movil porque ocupa mucho espacio". Phone top bar 44 px, title 15 px one line with ellipsis, subtitle 11.5 px, back/menu buttons 34 px.

S14. User: "recuerda que en el exe de windows debe el diseño verse bien en toda la pantalla [...] el aprovechamiento del panel izquierdo que va hazta el tope de la parte superior." In the Tauri desktop window the left panel runs to the top edge and the title bar (tabs, search, window buttons) starts at the left panel's right edge, filling the full window, maximized and restored.

S15. User: "Cuando termines de hacer los cambios sube a github y envia release". Merge to master, push, run the release workflow.

## Tasks

| ID | Specs | Route | Commit |
|---|---|---|---|
| T1 | S1-S5, S8, S14 desktop shell restyle | writer | |
| T2 | S1, S5, S13 phone screens restyle | writer | |
| T3 | S9 loading states (review lists, centre views, phone) | writer | |
| T4 | S10 open folder in Explorer (daemon + Files menu) | writer | |
| T5 | S12 phone update through GitHub | writer | |
| T6 | S6 "+" menu and Ajustes Consolas y agentes | writer, after T1 | |
| T7 | S11 phone download progress + open | writer, after T4 | |
| T8 | S7 desktop machine switcher + PC linking (Risk: item 2) | writer, after T1 | |
| T9 | verify all, budget, browser checks | verify | |
| T10 | S15 merge, push, release | parent | |

## Log

L1. User: "[Image#1] rediseña la interfaz de hydro, quiero que sea de esta forma y de igual forma el tamaño de los iconnos y estilo pero con los colores de hydro. Lo que necesito que copies es como se ve la interfaaz con iconos y formas ademas de los paneles izquierod y derecho, pero solo estilo la distribucion la mantenemos como tenemos actualmente. Haz una maqueta de eso y me pasas para revisar quieor ver todo el flujo de la app"

L2. Mockup `design/hydro-floating/` built and iterated through the user's feedback (S2-S13 quote each round).

L3. User: "Listo apruebo el diseño de toda la maqueta. Algo importante recuerda que en el exe de windows debe el diseño verse bien en toda la pantalla [Image#12] te mando imagen de como se ve ahora para que veas el aprovechamiento del panel izquierdo que va hazta el tope de la parte superior. Cuando termines de hacer los cambios sube a github y envia release". All 17 artboards approved; the right rail always visible and the violet waiting colour are therefore approved.
