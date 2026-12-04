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
| T1 | S1-S5, S8, S14 desktop shell restyle | writer | 4df069c |
| T2 | S1, S5, S13 phone screens restyle | writer | 2e637b7 |
| T3 | S9 loading states (review lists, centre views, phone) | writer | 1f467a9 |
| T4 | S10 open folder in Explorer (daemon + Files menu) (Risk: item 2) | writer | 980f79b |
| T5 | S12 phone update through GitHub | writer | 597e9fd |
| T6 | S6 "+" menu and Ajustes Consolas y agentes | writer, after T1 | da71853 |
| T7 | S11 phone download progress + open | writer, after T4 | cdc950c |
| T8 | S7 desktop machine switcher + PC linking (Risk: item 2) | writer, after T1 | 282c426, b13ccb1 |
| T9 | verify all, budget, browser checks | verify | 409a339 (fixes) |
| T11 | S1, S5, S8, S13 icon and style fidelity to the artboards (L6) | verify audit + writer | 81b5a2e, 7a7cbf7 |
| T10 | S15 merge, push, release (v0.1.11) | parent | 192e86c, 8025da0 |

## Log

L1. User: "[Image#1] rediseña la interfaz de hydro, quiero que sea de esta forma y de igual forma el tamaño de los iconnos y estilo pero con los colores de hydro. Lo que necesito que copies es como se ve la interfaaz con iconos y formas ademas de los paneles izquierod y derecho, pero solo estilo la distribucion la mantenemos como tenemos actualmente. Haz una maqueta de eso y me pasas para revisar quieor ver todo el flujo de la app"

L2. Mockup `design/hydro-floating/` built and iterated through the user's feedback (S2-S13 quote each round).

L3. User: "Listo apruebo el diseño de toda la maqueta. Algo importante recuerda que en el exe de windows debe el diseño verse bien en toda la pantalla [Image#12] te mando imagen de como se ve ahora para que veas el aprovechamiento del panel izquierdo que va hazta el tope de la parte superior. Cuando termines de hacer los cambios sube a github y envia release". All 17 artboards approved; the right rail always visible and the violet waiting colour are therefore approved.

L4. T4 (Risk item 2) independent verify: S10 met; advisories fixed in 03f4e95 (hand-quoted Explorer argv, revoked device refused). Real `explorer.exe /select,"…"` check left to T9.

L5. T8 (Risk item 2) independent verify on 282c426: security met, S7 unmet (toast "Abrir" and per-machine waiting counts while a remote is shown). Fixed in b13ccb1; re-verify on b13ccb1: S7 met, low advisories only (race on machine switch mid-request, this PC's online flag, one extra /spaces request). First-load after b13ccb1: 120.994 of 121.00 KiB.

L6. User: "Revisa la maqueta vs lo que esta ahora, poruqe me parece que los iconos y cierta parte del estilo no esta como la maqueta. Asegurate de eso". Spot check: the app's sprite keeps its old glyph shapes (only the stroke changed to 1.6), e.g. `i-tune` horizontal sliders and `i-files` a document, while the mockup uses its own outline set (vertical sliders, stacked rectangles, folder/file with chevrons, monitor/bot/bell/tune in the phone nav). Added T11: fidelity audit (screenshots app vs artboards) then a fix pass for icons and style.

L7. T9 verify on 282c426: S8 and S9 unmet (B1 `//` lines rendered as text in LoadBar/Skeleton, B2 History empty state before the skeleton, B3 left rows 40 px vs right 26 px and filter only from 9 projects, B4 Changes overflow at 296 px) plus narrow/phone advisories. Fixed in 409a339; npm test 714/714; first-load 120.985 KiB. Needs device/Tauri: S11, S12, S14.

L8. T11 audit (on b13ccb1): S1 unmet — every chrome icon kept its old shape, trees use coloured file badges and text chevrons, tabs/buttons/chips/segmented/inputs keep the old compact look; S8 headers 40 vs 44 px; S5 banner shape differs. Full list in odd/tasks/hydro-fidelity → `odd/tasks/hydro-floating-fidelity.md`. Fix in two parallel writers: A (icons + shell + shared components), B (right-panel views + phone project).

L9. Side-by-side shots on b594679 shown to the user (S11 verified in a phone-sized browser: card 4 % → 100 % → "Guardado en Descargas"). Remaining known differences accepted for now: phone project keeps 5 tabs and its extra rows, a tap on a phone file opens it (sheet via ⋮/long press), two mono labels, 100 % pause while saving, branch row above the centre diff. Not verified: Tauri window (S14), real phone (S11 Abrir/Ver, S12), real Explorer.

L10. User: "Asi esta bien de momento lanza la release". Merge feat/hydro-floating into master, push, run release.yml with version 0.1.11.

L11. Release run 47174559127 failed on the APK: Downloads.kt used android.provider.Downloads.ACTION_VIEW_DOWNLOADS (does not exist); fixed to DownloadManager.ACTION_VIEW_DOWNLOADS in 8025da0. Run 47176466352: test, desktop, android, release all success. v0.1.11 published with Hydro_0.1.11_x64-setup.exe, hydro-0.1.11.apk, SHA256SUMS.txt.
