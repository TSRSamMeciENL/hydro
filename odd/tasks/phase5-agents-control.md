# Phase 5 — Agents, console control, background daemon, project picker, mobile typing

See the agents running in each console, keep full control of consoles (kill whole process trees, find hung
ones), run hydrod hidden in the background with optional start at login, open projects by browsing folders,
and type straight into the console on the phone.

## Specs

- S1. "No me gusta tener que escribir en un cuadro en movil, tengo que escribir en el cuadro y enviar, hay forma de
  mantener la escritura directo en la consola?" — on touch devices typing goes straight to the console as the user
  types (no send step); keyboard corrections and deletions are sent as backspaces plus new text, never duplicated; a
  keyboard button opens/closes the keyboard; Enter and Backspace on an empty line reach the console.
- S2. "Quisiera que abrir el proyecto no tengo que escribir directamente la ruta y nombre, debe tomar el nombre del
  proyecto en git o el de la carpeta si no encuentra el de git y las rutas debe permitirme elegir las que existan
  dentro de la computadora." — new-space flow browses existing directories (drives, home, up, into folders; git
  repositories marked) and pre-fills the name from the git remote's repository name, else the folder name; editable.
- S3. "No veo los agentes en ejecucion." — detect coding agents running inside each console (Pi/Gentle Shell,
  Claude Code, Codex, OpenCode, Gemini, Aider) from its process tree; show them with a state (working when output
  flows, waiting when quiet) on console tabs and in the spaces sidebar.
- S4. "es posible lo de mantener consolas en segundo plano, es decir que no tenga que estar el programa abierto ...
  si se cierra la app se cierran las consolas eso quiero evitar y una forma de matar las consolas abiertas sea dentro
  de la app y mantener bien control de consolas colgadas." —
  (a) closing a console or space kills its whole process tree (no orphaned agents);
  (b) a Processes panel lists every console of every space with state, agent, PID, CPU, memory and time since last
  output, with kill per console and "close exited";
  (c) background daemon (decision L3): `hydrod start` runs hydrod hidden and returns, `hydrod stop` and
  `hydrod status` control it, `hydrod autostart on|off` registers/removes start at Windows login.
- S5. Build output: no chunk-size warning (code splitting) and no unused-dependency warning.

## Tasks

- [x] T1 (S5) Code splitting + remove unused dependency — inline — b77b9fc
- [x] T2 (S4a, S4b) Console PIDs, process-tree kill, process monitor, /api/processes + Processes panel — inline — 3dabed5, 562e6d0
- [x] T3 (S3) Agent detection and working/waiting state in tabs and sidebar — inline — e3538d4, 562e6d0
- [x] T4 (S4c) `hydrod start|stop|status|autostart` — inline — bd7cad1, 562e6d0
- [x] T5 (S2) Directory browser endpoint + project name + new-space picker UI — inline — 07d288d, 562e6d0
- [x] T6 (S1) Direct mobile typing (diffing hidden input, keyboard toggle) — inline — 7425ea3, 562e6d0
- [x] T7 Independent verify (process kill, autostart, filesystem browsing) + browser e2e — gentle-ai-verify — see L5

## Log

- L1 (user): "No me gusta tener que escribir en un cuadro en movil, tengo que escribir en el cuadro y enviar, hay forma
  de mantener la escritura directo en la consola?. 2. Quisiera que abrir el proyecto no tengo que escribir directamente
  la ruta y nombre, debe tomar el nombre del proyecto en git o el de la carpeta si no encuentra el de git y las rutas
  debe permitirme elegir las que existan dentro de la computadora. 3. No veo los agentes en ejecucion. 4. Quiero
  consultar algo, es posible lo de mantener consolas en segundo plano, es decir que no tenga que estar el programa
  abierto esto no se si es como lo maneja el core de herdr, eso quiero que me expliques como funciona para no tener la
  consola siempre en primer plano y si se cierra la app se cierran las consolas eso quiero evitar y una forma de matar
  las consolas abiertas sea dentro de la app y mantener bien control de consolas colgadas. 5. En consola da esto al
  ahcer el build creo toca optimizar [plugin builtin:vite-reporter] (!) Some chunks are larger than 500 kB after
  minification. ... warning: unused dependency `serde_json` --> crates\hydro-proto\Cargo.toml:9:1"
- L2 (discovery): Pi runs as node ...\pi-coding-agent\dist\bundle\cli.js under node ...\gentle-pi\bin\gentle-shell.mjs;
  Claude as claude.exe; claude/opencode installed via npm. Closing a console today kills only the shell, so agents
  started inside can survive as orphans on Windows.
- L3 (user decision): background mode = "Oculto + arranque con Windows (recomendado)".
- L4 (evidence): RED observed before each unit (processes 6/6, agents 2/3 — the no-agent case passes by design,
  service 3/3, browse 5/5 by removing the route, directInput 10/10). Bugs found while building: the --shell/--gh
  options swallowed every later option (pre-existing); a detached daemon inherited the stdout pipe of `hydrod start`,
  hanging callers (fixed by marking std handles non-inheritable); the test suite once hit its 330 s timeout from that
  hang. Browser e2e: Processes panel (tree, kill, close exited), agent dots/tabs/title with the real Pi (gentle-shell)
  detected and going to waiting when idle, folder picker on a phone viewport (home -> C:\ -> proyectos git ->
  proyect-hydro, name pre-filled), direct typing through an echo TUI: tap = click + keyboard, HOLA IA typed, deleted,
  retyped = sent once each, autocorrect hol->Hola = 4 DEL + "Hola ", Backspace on empty = DEL. Real registry:
  autostart on/status/off round trip, left off. Initial phone load 136 -> 106 KB gzip.
- L5 (verify, gentle-ai-verify): S2, S3, S4b, S5 met; blockers fixed in 562e6d0 with RED-first tests: autostart
  command line mis-quoted paths ending in a backslash or containing quotes; closing a console missed children whose
  launcher exited (re-parented); medium: daemon.json was trusted whenever its URL answered (now /api/health reports
  x-hydrod-pid). Also: agent markers limited to install locations, remote without a repository path -> folder name,
  orphan names from the live process, key-bar keys reset the typing field. 111 Rust tests + 10 UI tests pass. Open:
  anyone able to write the state dir can make /api/orphans kill a same-user process (they can also read the token,
  which already grants a shell); the 4 s working/waiting threshold is a heuristic; hidden windows for git/gh under
  `hydrod start` and no console flash at login are reasoned, not observed; phone e2e on a real device pending.
