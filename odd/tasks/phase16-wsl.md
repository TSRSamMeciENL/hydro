# Phase 16 — Hydro with WSL

Make every Hydro feature work when projects or agents live in WSL on a Windows machine. Done in slices: A (WSL
projects and consoles, attach path), B (agents and hooks inside WSL), C (polish). Branch `feat/wsl-projects`.
WSL installed on the dev PC (L6).

## Specs

- S1. "Hay un tema, con windows toca hacer compatible con el uso de WSL porque no detecta las rutas de wsl"
- S2. "Necesito que todas las funcionalidades de la app funcionen en WSL" — all of: the path the 📎 button types,
  projects in WSL, agents inside WSL, anything else.
- S3. Usage "Ambos": projects whose code lives in the Linux filesystem (`\\wsl.localhost\<distro>\home\...`) AND
  projects in `C:\...` whose agent runs inside WSL (`/mnt/c/...`).
- S4. WSL2 networking is "Mirrored" (Linux reaches Windows' 127.0.0.1).
- S5. "No funciona correctamente lo de notificacines, mande una tarea en este caso que use dos subagentes \"Crea un
  ODD donde crees un archivo con lorem ipsum con un worker y luego ejecuta el explore con otro subagente todo en
  segundo plano\" Me notifico al crear el odd, me notifico cuando termino ek primer subaagente y delego el segundo,
  esta mal porque debe notificarme cuando termina toda la tarea. Probe en WSL, probe en windows normal y parece que
  no hay este problema porque me notifico al crear la tarea y al finalizar la tarea"
- S6. "aqui sale 1 subagent running, en windows, cuando estoy con wsl no me sale nada de eso del conteo de
  subagentes y running. El comportamiendo de WSL debe ser identico ald e windows"
- S7. "Cuando en modo movil abro gentle-shell y doy clic en panel, se crea la notificacion de que el agente necesita
  ayuda pero solo abri el panel donde veo las tareas agentes delegados etc, luego doy en ESC y ya no sale esa
  notificacion"
- S8. "A veces sale working pero no esta haciendo nada el agente en WSL"

## Contract (slice A; all new fields optional, omitted when absent, so older clients/daemons keep working)

- `Space.wsl`: `{"distro": "Ubuntu-24.04", "path": "/home/francisco/proj"}` when `cwd` is
  `\\wsl.localhost\<distro>\…` or `\\wsl$\<distro>\…` (case-insensitive, either slash); absent otherwise.
- `Console.wsl`: the distro name when the console runs WSL; absent otherwise.
- `CreateConsole.wsl`: `true` asks for a WSL console in a Windows space (default distro, `--cd <Windows cwd>`); WSL
  spaces always get WSL consoles. A Windows space with `wsl:true` when WSL is missing → 400
  `{"error":"WSL is not installed on this machine"}`.
- `GET /api/wsl/distros` → `[{"name": "Ubuntu-24.04", "default": true}]`; `[]` when WSL is absent (never an error).
- `GET /api/fs/dirs`: `roots` stay plain paths (drives, then `\\wsl.localhost\<distro>`); new optional
  `named_roots: [{name, path}]` names them (`<distro> (WSL)`). The UI derives names itself when absent.
- `Attachment.wsl_path`: `/mnt/<drive lower>/…` (forward slashes) when the console runs WSL (spawned as WSL, or
  `wsl.exe` in its process tree); absent otherwise. The UI types `wsl_path ?? path`.

## Contract (slice B; decided in L15)

- Hook command inside a distro: a POSIX `sh` script hydrod writes into the distro user's home (run as
  `sh <script> <agent>`, no exec bit needed). It does nothing without `HYDRO_URL`, `HYDRO_CONSOLE_ID` and
  `HYDRO_HOOK_SECRET`; otherwise it posts its stdin with `curl` to `$HYDRO_URL/api/hooks/<agent>` with the console and
  secret headers plus its Linux ancestors (`/proc`, nearest first, pid and name). It never fails, never waits more than
  the Windows hook does, and the secret never appears in any process's arguments.
- Install: whenever a WSL console starts (a WSL space, `CreateConsole.wsl`), in the background without delaying the
  console (idempotent, so agents installed later are picked up; L17), into the default user's `~/.claude`, `~/.codex`, gentle-shell/Pi agent directories that exist,
  with the same rules as Windows (backup once, unparseable files untouched, entries recognized and updated in place,
  `hydrod hooks uninstall` removes them). Never at daemon start, never starting a stopped distro on its own.
- Environment: every console passes the three `HYDRO_*` variables into WSL through `WSLENV` (appended to the user's
  own value), so a PowerShell console where the user types `wsl` works too.
- `POST /api/hooks/{agent}`: unchanged for Windows senders. A hook carrying Linux ancestors is judged by them: only
  the console's main agent counts (subagents and bridges dropped), still bound to the console by its secret and to
  this machine by the local-address check.
- Detection: an agent in a WSL console is found from the distro's process list (one cheap query per distro every few
  seconds, only while it has consoles; processes belong to the console whose `HYDRO_CONSOLE_ID` they inherited) and
  from its hooks; it ends when its process is gone. Same `Agent` wire type, same events and notifications.
- Mirrored networking only (S4): with NAT the hook cannot reach `127.0.0.1` and the state falls back to none.

## Tasks

- [x] T1 (S1-S3, slice A) Daemon: a space whose cwd is `\\wsl.localhost\<d>\…` or `\\wsl$\<d>\…` is a WSL space
  (`Space.wsl {distro, path}`, optional field); `GET /api/wsl/distros`; `/fs/dirs` roots list the distros; consoles of a
  WSL space start `wsl.exe -d <d> --cd <linux path>`; `CreateConsole.wsl` opens a WSL console in a Windows space
  (`--cd C:\…`); `Console.wsl` distro; attachments answer `wsl_path` (`/mnt/<drive>/…`) when the console is WSL
  (spawned so, or `wsl.exe` in its process tree). Unit tests for path translation; WSL integration tests skip when
  WSL is absent. — worker (crates/**)
- [x] T2 (S1-S3, slice A) Git for WSL spaces through `wsl.exe -d <d> --cd <path> -- git …` (same hardening args);
  `gh` likewise. — worker (crates/hydrod/src/git.rs, github.rs)
- [x] T3 (S2, slice A) UI: distros as roots in the new-project picker, a "WSL console" choice for Windows spaces, a
  WSL badge on spaces/consoles, 📎 types `wsl_path ?? path`. — worker (ui/**)
- [x] T4 (S2, S4, slice B; c027186, real-agent check L28/L29; codex and claude interactive unverified) Agents in WSL: install hooks into the distro's `~/.claude`, `~/.codex`, `~/.gentle-shell`
  (command via interop `/mnt/c/.../hydrod.exe hook` or a Linux shim), `WSLENV` for `HYDRO_URL`, `HYDRO_CONSOLE_ID`,
  `HYDRO_HOOK_SECRET`, accept hooks from WSL consoles without Windows pids (secret-bound), detect the agent inside the
  distro. Verified against real claude/codex/pi in WSL. — design review before code (security: hooks)
- [ ] T5 (slice C) Git over 9P performance, CRLF/filemode false diffs, anything found in real use; L11 A3 (badge on a
  mixed-slash cwd) and A4 (`/fs/dirs` cost, root `suggested_name`, distro case).
- [ ] T6 Docs/skills, verify (gentle-ai-verify), beta build into `beta/` (stable outputs preserved), merge.
- [x] T7 (S5-S8, after the user tried beta wsl3; f4de682, b601ad8, 7b150f2, c54c2bb; verified L33-L35) Agent state parity in WSL: count a distro agent's subagents as
  Windows does (map in L30), hold the turn-end notification while they run, show "N subagent(s) running"; a passive
  overlay (gentle-shell Panel) is not a question; no stale `working` once the agent waits for input.

## Log

- L1 (user): "Hay un tema, con windows toca hacer compatible con el uso de WSL porque no detecta las rutas de wsl"
- L2 (user): "Necesito que todas las funcionalidades de la app funcionen en WSL" (selected: 📎 path, WSL projects,
  agents in WSL, other).
- L3 (exploration, gentle-ai-explore): no WSL handling exists. `create_space` accepts UNC (`api.rs:153-159`);
  `browse.rs roots()` only drive letters (`:139-145`); consoles spawn `powershell.exe` with `cwd` (`console.rs:181-207`,
  `lib.rs:963-969`); git is Windows git (`git.rs:67-96`, dubious ownership on 9P); agents only from the Windows
  process tree (`agents.rs:62-84`) — Linux processes are invisible; hooks installed only in Windows homes
  (`hooks/install.rs:188-192`), env not in `WSLENV`, pids are Linux/interop so `apply_hook` drops them
  (`lib.rs:285-307`), loopback-only check passes with mirrored networking (`api.rs:541-543`); attachments return a
  Windows path (`attachments.rs:143`).
- L4 (user answers): usage "Ambos"; networking "Mirrored"; order "Primero mergear la fase 15" (merged 8d68d69).
- L5 (blocker): WSL is not installed on the dev PC ("El Subsistema de Windows para Linux no está instalado"). User:
  "Yo te aviso cuando esté instalado".
- L6 (user): "Ya esta instalado WSL". Checked: `Ubuntu-24.04` (default, WSL2, user `francisco`), `networkingMode=mirrored`,
  `/usr/bin/git` present; claude/codex/node/gh not installed inside WSL yet (needed for slice B checks).
- L7 (T1/T2 worker): roots kept as strings plus `named_roots` (additive). Consoles and git use `wsl -d <d> --cd <p>
  --exec …` (no Linux shell between, args reach git untouched); git env set via `env` inside WSL. gh unchanged: it only
  calls `gh api repos/<owner>/<name>`, and owner/name now come from WSL git. Real-WSL tests skip without a distro.
- L8 (T3 worker): first-load JS 120.397 KiB of 120.40 — no headroom left; the space badge is CSS on the path.
- L9 (evidence): together, `cargo test --workspace` 0 failed (incl. 3 real-WSL tests), ui 256/256, svelte-check 0,
  first-load 120.397 KiB. User: "aprnas termines para porque reaudamos despues" — paused here.
  NEXT: gentle-ai-verify (Risk item 2: git hardening via `wsl --exec env`, console spawn; item 3: additive contract),
  browser check (ego lite, scratch hydrod) of picker distros / WSL console chooser / badges, first-load budget decision
  (2 bytes left), docs/skills (daemon modules, api-contract, mobile/desktop), beta build into `beta/`, then slice B.
- L10 (user): "odd/tasks/phase16-wsl.md reanuda esa task". Commits so far: T1/T2 ab144b6, T3 6152632.
- L11 (gentle-ai-verify, slice A, real `Ubuntu-24.04`, scratch daemon): no blocker. Every Contract bullet met; the
  "WSL missing" cases (400, `[]`) only through the fake `wsl.exe` tests; real `gh` not run. `cargo test --workspace`
  320 passed; svelte-check 0; first-load 120.397 KiB. Risk 3: Windows-space JSON byte-identical to 8d68d69. Risk 2:
  repository-defined commands (filter, textconv, diff.external, fsmonitor, pager) never ran in a WSL space; args after
  `--exec` reach git untouched. Browser (ego lite): picker lists `Ubuntu-24.04 (WSL)`, Windows/WSL console choice,
  badges. Advisories: A1 `wsl.exe` does not honour `\"` in its own option values, so a cwd with `"` (only by
  hand-editing `state.json`; `create_space` rejects it) injected `--exec`; A2 distro names like `--exec` accepted from
  `state.json`; A3 a mixed-slash cwd (`\\WSL$/…`) gets no badge (the picker never writes one); A4 every `/fs/dirs` runs
  `wsl.exe -l -v` (~187 ms vs 51 ms), a distro root's `suggested_name` is the whole UNC path, distro case is kept as
  typed.
- L12 (fix, 43ca487): `wsl::locate` answers `None` for a path with `"` and for a distro starting with `-` (A1, A2).
  RED then GREEN: hydrod lib 68 passed, `tests/wsl.rs` 10 passed (3 real-WSL). A3 and A4 left for T5.
- L13 (docs, 64a5873 + e2f6814): the five skills describe slice A and say slice B is not built; stale `path:line`
  references from phase 15 re-anchored. `agentSkills.test.ts` caps SKILL.md at 950 words: architecture and daemon were
  already over at 8d68d69, the docs commit pushed the other three over; detail moved to `references/`, `npm test -w ui`
  256/256. Still out of range, older than this phase: `hydro-desktop/SKILL.md` refs `panels.ts:138-140`,
  `panels.ts:143-145`, `tabs.ts:201-228`. Slice boundary: slice A ends at e2f6814 (about 1850 changed lines, 7 commits).
- L14 (exploration for T4; gentle-ai-explore unavailable, `invalid_request`, done inline): `apply_hook` drops every
  hook of a console with no detected agent (`lib.rs` `apply_hook`, "no agent found in the console yet"), and a WSL
  console's Windows tree holds only `wsl.exe`; the sender check needs Windows pids (`agents::nearest`, `main.chain`);
  `agent_hook` itself only needs the secret and a local address (`api.rs` `agent_hook`). `install::run(dirs, exe, op)`
  writes `exe hook <agent>` into `Dirs.home` and recognizes its entries by program name (`is_hydrod`). Consoles set the
  three `HYDRO_*` variables (`console.rs:204-206`) and no `WSLENV`. In `Ubuntu-24.04` (user `francisco`): `curl`
  present; node, codex, gh, pi, gentle-shell absent; `claude` resolves to the Windows npm shim through the interop
  PATH (not a Linux install); no `~/.claude`, `~/.codex`, `~/.gentle-shell`.
- L15 (user decisions): hook in WSL "Script Linux con curl (recomendado)"; install "Al abrir una consola WSL
  (recomendado)"; detection "Hooks + sondeo liviano (recomendado)"; first-load budget "Subir el límite" (amount not
  given yet: ask with a measured number only if slice B needs first-load JS).
- L16 (build, slice A code at b71e79e): `beta/Hydro_0.1.0_x64-setup-beta-wsl.exe` (7,121,004 bytes, sha256
  f49e9063…) and `beta/hydro-beta-wsl-release.apk` (9,723,287 bytes, sha256 d34600f9…, signer CN=Hydro, O=Perseo,
  C=EC, v2). The installer's hydrod holds the WSL strings and its `ui/dist` is this branch's build. 10 stable outputs
  hashed before and after: identical (release APK and the desktop sidecar were overwritten by the build and restored
  from backup). Incident: a `which` probe in Git Bash echoed `$PATH` in the worker's own output (no secret-named
  variable); use `command -v` only.
- L17 (gentle-ai-explore, retried at the user's request "reintenta el explore ya me reloguee con grok"; refinements
  to the slice B contract): (a) the recognizers (`is_hydrod`, `is_claude_hook`, `is_codex_hook`, `is_codex_notify`,
  `install.rs:246-265,363-367`) must also accept `sh <path ending in the fixed script name> <agent>`, or a second
  install duplicates and uninstall leaves entries; the command holds the Linux path, never the UNC one. (b) Pi sends
  through the extension (`assets/pi-hooks.mjs`, `fetch`, one pid), not the script: the same extension adds the Linux
  ancestors when `/proc` exists, its Windows post unchanged. (c) `replace` (`install.rs:458-464`) renames over the
  destination, which may fail on 9P: prove it against the real distro and fall back safely. (d) Touching
  `\\wsl.localhost\<distro>` starts a stopped distro: install only after its console started. (e) Linux pids must
  never go through `monitor.lookup`/`tree_now`/`Table::tree` (pid collisions with Windows, `start_time` rule); build
  `Row`s and call `classify`/`main_chain`/`nearest`/`subagents` directly. (f) A hook with Linux ancestors may itself
  establish the console's agent, so the first hook is not lost before the first poll. (g) The process probe reads
  `/proc/*/environ` only to print console ids, never the block (it holds the secret). (h) `hydrod hooks uninstall`
  and `status` also cover running distros, never starting a stopped one. (i) Install runs at every WSL console start
  instead of once per run (the agent directories may appear later).
- L18 (T4 worker, c027186): hook script `assets/wsl-hook.sh` installed as `<home>/.hydro/hook.sh`, run as
  `sh <path> <agent>`, posts with `curl --config` on a 0600 temp file plus `x-hydro-linux` (Linux ancestors); probe
  `assets/wsl-probe.sh` every 3 s per distro with consoles; distro files written inside Linux through `wsl.exe`
  (`cat > tmp && mv -f`), which sidesteps L17 (c); `hooks/install.rs` behind `Files`/`Via`; `apply_hook` split into
  `windows_sender` (unchanged) and `linux_sender`; `WSLENV` on every console; `hydrod hooks` covers running distros.
  `cargo test --workspace` 334 passed, 0 failed; pi-hooks node tests 7 passed. Not covered: `/api/processes` still
  shows only `wsl.exe` for a WSL console (T5); real claude/codex/pi; an agent whose `/proc` name does not classify
  waits for the poll and may lose its first hook.
- L19 (incident): test daemons had no override for the distro home, so the existing real-WSL console tests installed
  Hydro's hooks into the user's real `Ubuntu-24.04` home (`~/.hydro/hook.sh`, `hydro-hooks.js` in the gentle-shell and
  Pi extension directories) and the worker's report wrongly said they were gone. Fixed at the root: `Config.wsl_hooks`
  is a `hooks::wsl::Target` (`DistroHome` | `Home(path)` | `Off`), the test harness defaults to `Off`, production uses
  `DistroHome`; full suite re-run with the real home's mtimes unchanged. User on the leftovers: "Borralos
  (recomendado)"; the three files (Hydro's marker checked) and `~/.hydro` removed by the parent. Rule: any daemon or
  `hydrod hooks` run for a check sets a scratch distro home (`HYDRO_WSL_HOOKS_HOME`) as well as `HYDRO_HOOKS_HOME`.
- L20 (gentle-ai-verify on 8f159b0, real `Ubuntu-24.04`, fake agents; early finding fixed in 8f159b0: `hydrod
  start/serve` now uses `Target::from_env`, and only `HYDRO_HOOKS_HOME` set means no distro is touched). Suites green
  (`cargo test --workspace` 335 passed, node 7 passed); Windows senders and Windows install byte-identical to base;
  no injection; secret never in arguments; real home untouched. S4 met. S2 unmet, four reproduced blockers:
  B1 a hook with Linux ancestors replaces a Windows console's main agent and notifies (`lib.rs:461`, `:482`);
  B2 the probe lists `/proc` in text order but `main_chain` expects parents first, so a child with a longer pid
  becomes the main agent (`assets/wsl-probe.sh:4`); B3 an agent started by typing `wsl` in a Windows console stays
  forever after its process ends (the probe only covers `console.wsl`, `lib.rs:1119`, `:592`); B4 events over 64 KiB
  get 413 from the script (`wsl-hook.sh:71`, `hooks.rs:22`) while the Windows `hydrod hook` reduces them first.
  Advisories: M1 a hung `wsl.exe` makes every install hang forever and `hydrod stop` fail (`hooks/wsl.rs:242`, no
  timeout); M2 a hook without or with a garbled `x-hydro-linux` to a console whose agent is Linux goes through the
  Windows process lookups (`lib.rs:419`, `:435`); M3 on Windows a user's own `sh …/.hydro/hook.sh <agent>` entry is
  taken for Hydro's; M4 rewritten distro files become mode 0600 and a symlinked `settings.json` becomes a regular
  file; M5 SIGKILL leaves the script's 0600 config file in `$TMPDIR`; M6 a same-user process with a forged
  `HYDRO_CONSOLE_ID` shows an agent in that console (same Linux user, accepted); cost: 20 `wsl.exe` per minute per
  distro with consoles, a probe 0.26-0.35 s (1.1-1.5 s with 445 processes). Unverified: stopped distro, NAT, real
  agents, Pi inside the distro (no Linux node), full scan for the secrets (blocked by the guard).
- L21 (fix round 7c5b991 and its re-verification by gentle-ai-verify). Fixes: B1 a Linux hook is dropped when the
  console has a Windows agent; B2 `procs::parents_first`; B3 the script sends `x-hydro-distro` (`WSL_DISTRO_NAME`),
  validated and used only if it is a running distro; B4 hooks with `x-hydro-linux` may be 1 MiB and are reduced
  server-side with `hooks::shrink` (same result as the Windows `hydrod hook`, checked with 300 KiB); M1 a 10 s
  timeout on install/status/uninstall `wsl.exe`; M2, M3, M4. Verdict: S3 met, S4 met (Mirrored only); B2, B3, B4, M2,
  M3 closed; S2 not fully met. Open: R1 B1 timing variant, a Linux subagent's hook arriving before the first tick
  finds the Windows agent establishes a Linux agent, notifies, and the distro list wins in the tick (`lib.rs:606`);
  R2 up to 1 MiB is buffered before the local-address and secret checks (`api.rs:105`, `:571`); R3 a wrong, missing or
  no-longer-running distro name makes a live agent vanish or a dead one stay (`lib.rs:523`, `:621`); R4 concurrent
  installs in one daemon share `<file>.hydro-tmp` ("mv: cannot stat"), and a directory named `hooks.json` reports
  "installed"; R5 `wsl::running` has no timeout (`wsl.rs:126`), `hydrod stop` still fails after 21 s with hung
  installs, `hydrod hooks status` takes 61 s. Accepted: the 413 body for an oversized hook is now
  `{"error":"hook event too large"}` instead of axum's plain text (status unchanged; the API's errors are JSON);
  events over 1 MiB from a distro are lost; about 17-20 `wsl.exe` per minute per distro with consoles; a symlinked
  config becomes a regular file (T5). `tests/hooks.rs dropped_hooks_are_logged_…` is a third load-sensitive test (it
  reads the log before the drop is applied): failed once in the full run, 5/5 alone. Suite: 343 passed, 1 failed
  (that one).
- L22 (round 5c19b64 for R1-R6 and its verification). R1 closed (12 runs, hook at 0-5000 ms: never `claude`, no
  notification; `linux_sender` looks at the console's Windows tree, `detect_agent` judges it first). R2 closed (the
  local-address and secret checks run before the body is read; flood memory equals base; an oversized post without a
  valid secret is now 401/404 instead of 413 and a wrong secret counts toward the lockout; an authenticated Windows
  sender only sees the accepted JSON 413). R3 partly verified, R4 green in the suite only (WSL degraded: 16-31 s per
  `wsl.exe` call under 70% host CPU). R5 NOT closed: with a hung `wsl -l --running -q` (`running_distros`, `lib.rs`
  ~1270, a tokio process outside `kill_in_flight`) `hydrod stop` fails at 20 s and the daemon exits minutes later;
  `hydrod hooks status` says nothing about WSL when that list hangs. New `hydrod start --wsl <program…>` (command line
  only). Suite red in 3 of 3 runs (351-352 passed): (a) `a_hook_body_is_not_read_…` connection aborted because the
  401 arrives while the client still sends (test problem); (b) `dropped_hooks_are_logged_…` captures other tests'
  lines but not its own since `logged()` became a process-wide subscriber (test problem); (c)
  `real_a_daemon_stops_with_hung_installs…` is R5; (d) `real_an_agent_in_a_windows_console_ends_…` undecided (15 s
  window, slow WSL). The distro "restarts" seen during verification are WSL's idle shutdown (clean shutdowns in the
  journal about 60 s after its last process ended, no crash, `/tmp` wiped): hydrod has no code that stops WSL.
  User: "bAJO WSL YA ESTA INSTALADO GENTLE-SHELL TU MISION ES REVISAR CLAUDE Y OPENCODE INSTALALO TIENES DISPOSICION
  ABSOLUTA BAJO WSL PARA QUE HAGAS TU ENTORNO DE RPUEBAS": claude 2.1.331 and codex-cli 0.171.0 installed with npm
  under the user's nvm (Codex taken for "opencode"; Hydro has no OpenCode support); logins are the user's.
- L23 (third fix round, worker, and the user's decision). User: "no opencode es otro y codex oteo instala los dos para
  tus pruebas": opencode 1.19.6 installed next to codex-cli 0.171.0 and claude 2.1.331 (Hydro has no OpenCode
  support; it is a test subject only). Round: measured cause of the minutes was not the distro list but axum's
  graceful drain waiting for requests inside a hung `wsl.exe`, and one full process scan per console at shutdown
  (14.65 s for 6 consoles under load). Now every `wsl.exe` call races a process-wide stop (`wsl::stop`/`stopping`/
  `output_within`), `kill_in_flight` kills and waits (5 s cap) and runs when shutdown is requested, the distro poll
  task is aborted, one scan serves all consoles; `hydrod hooks …` prints `wsl: failed: …` (exit 1) when the running
  distros cannot be listed; the 401 test accepts an aborted connection; the agent-ends test waits 6x a measured
  `wsl.exe` call; real-WSL `Scratch` keeps the distro up. `hydrod stop` with a hung `wsl.exe`: 0.6-2.2 s unloaded.
  Still open, accepted by the user ("dale opcion 1"): in the loaded full suite (runs 359/359, 358/359, 357/359)
  `hydrod stop` took 11.8 s once and failed twice with "did not stop" at 20.3 s — R5 survives only with a hung
  `wsl.exe` AND a heavily loaded machine; `dropped_hooks_are_logged_…` failed 1 of 10 runs of the `hooks` binary,
  cause undiagnosed. The worker's report named these failures "left behind"; its own logs say otherwise.
- L24 (independent verification of d70d705, Risk item 4). Shutdown: met with the accepted residual; no panic path
  from `block_on` (reached only from `spawn_blocking`), spawn-after-stop windows are theoretical. Blocker found and
  fixed: `hydrod hooks …` exited 1 on a machine without WSL or when `wsl -l --running -q` fails; now only a list that
  does not answer is a failure (`wsl::running_list`; RED `left: Err("wsl.exe exited with Some(1): ")`, test
  `hydrod_hooks_without_wsl_covers_no_distro_and_does_not_fail`). Verifier's suite: 358/359, the failure being the
  known load-sensitive `closing_a_console_kills_children_whose_parent_already_exited` (not re-run alone). Open
  advisories → T5: git and `gh` in a WSL space keep their own 30 s timeout and ignore the stop (`git.rs:27,88,105`,
  `github.rs:22`), so a hung git `wsl.exe` can outlast `hydrod stop`; `kill_in_flight` blocks an async worker up to
  5 s (`main.rs:369`); the stop flag is process-wide (tests only).
- L25 (T5 scope, from the explorer's map; reversible choices made by the parent, told to the user). Git commands in
  a WSL space already run inside the distro, so 9P and CRLF/filemode no longer affect status/diff: no git override
  is added (`core.autocrlf`/`core.filemode` would hide real changes); untracked bodies, the file tree and the folder
  picker stay on `\wsl$`. T5 is: (a) A3 — WSL badge for mixed-slash titles, CSS only (`ui/src/app.css:125-127`);
  (b) A4 — cache the installed-distro list about 30 s in `/fs/dirs` (`browse.rs:139-148`) and suggest the distro's
  name for a distro root (`browse.rs:43-60`); distro case is left as typed; (c) `/api/processes`: optional
  `linux_processes` on `ConsoleProcess` (omitted when empty), names only, from `linux_trees`, never mixed into
  `processes`, `trees`, `tracked` or orphans; shown in `Processes.svelte` (lazy chunk); (d) a symlinked agent config
  in a distro: write through the link when its target stays under that home, otherwise fail and leave the link
  (`hooks/wsl.rs` `WslFiles::write`); (e) git and `gh` calls for a WSL space end when the daemon stops (L24).
- L26 (slice C implemented 99f8dc1, verified, and the budget). Items (a)-(e) of L25 implemented test-first by a
  worker; independent verification: (b)-(e) met, (a) unmet — the CSS rewrite dropped `::after` from the space-row
  selector, so every WSL space row took the badge's styles and no badge was drawn (slice A's badge broken too);
  fixed by the parent with a test that requires `::after` on every badge selector. Suite at 99f8dc1: 377 passed,
  1 failed (`a_daemon_leaves_no_wsl_exe_behind_…` "stopped after 11.25 s", the accepted residual); ui 257/257.
  First-load JS 120.401 KiB (the lazy chunk's new hash in the entry, no new first-load code). User, asked for the
  new limit after choosing to raise it: "121.00 KiB" — the budget is 121.00 KiB from here on.
  Advisories left open: a `wsl.exe` that cannot start reads as "timed out after 30 s" for a WSL space's git
  (`git.rs:108`); a home reached through a symlink, or given with a trailing slash, refuses every symlinked config
  (`hooks/wsl.rs:233`); a dangling link gets its target created and uninstall then removes the link; a symlinked
  parent directory is not checked (as before); the distro cache has no single-flight; the "N proc" count adds the
  distro's processes while CPU and memory stay Windows-only; `gh` ends at daemon stop for every space.
- L27 (T6: docs, final checks, beta of slices B and C). Skills docs for slices B and C committed `fcbc734` (all
  SKILL.md under 950 words, ui 258/258). The badge fix and the budget text were verified independently (browser check
  with ego lite on a static page: chip drawn on `.nav-item` and `.proj` for every WSL prefix, rows keep their own
  styles; first-load 120.401 of 121.00 KiB). `cargo test --workspace --no-fail-fast` at `fcbc734`: 366 passed, 0
  failed, 27 binaries (L26's "377 passed, 1 failed" was a miscount: 365 and 1 of the same 366). Beta built from
  `fcbc734`: `beta/Hydro_0.1.0_x64-setup-beta-wsl2.exe` (7,209,066 bytes, sha256 76e48042…) and
  `beta/hydro-beta-wsl2-release.apk` (9,723,287 bytes, sha256 136db66c…, signer CN=Hydro, O=Perseo, C=EC, v2); the
  installer's hydrod holds `x-hydro-linux` and `linux_processes`; 15 existing outputs hashed before and after:
  identical. Neither was installed or run. Still open before the merge: the real-agent check of slice B (claude,
  codex, gentle-shell inside Ubuntu), waiting for the user's logins.
- L28 (user: «listo ya esta en todos opencode tiene modelos gratuitos pero gentle-shell claude y codex principalmente
  ya estan logueados en wsl haz las priebas», then «algo importante no interrumpas mi trabajo rn mi pc acrual proaue
  estoy usando hydro»). Real-agent check of slice B in `Ubuntu-24.04`, against a scratch hydrod (own state dir and
  port, scratch `HYDRO_HOOKS_HOME`, `HYDRO_WSL_HOOKS_HOME=/home/francisco`); the user's daemon was not touched.
  Every console was a WSL console in a WSL space under `/tmp`, and `linux_processes` listed the distro's processes.
  - claude 2.1.331, `claude -p`: detected; hooks reported (working with the prompt, then idle with the answer).
  - gentle-shell, interactive: detected as pi; hooks reported (source hook, idle at the end of the turn). In `-p` the
    extension stays silent by design.
  - opencode 1.19.6, `opencode run`: detected (no hooks exist for it).
  - codex-cli 0.171.0, `codex exec`: detected, hooks silent. Cause: Codex passes the `notify` event as an argument
    with nothing on stdin and `wsl-hook.sh` forwarded only stdin, so it posted an empty body. Fixed test-first in
    `f006ec6` (`real_the_script_posts_the_event_codex_notify_passes_as_an_argument`); re-run with the real agent:
    idle from its hook with the answer.
  - Not verified: codex interactive (it asks the user to review hooks before running them, "Continue without
    trusting (hooks won't run)"; the check did not get past that dialog, and `hooks.json` events never fired in
    `codex exec` either) and claude interactive (the check's answer to the folder-trust dialog made claude exit).
  - Seen, not fixed: a Codex waiting in a first-run dialog showed "working, 2 subagents running" from the terminal
    guess; one empty name in a console's `linux_processes`.
  - Afterwards the hooks were uninstalled from the real Ubuntu home (`hydrod hooks uninstall`): script, both
    extensions, `~/.codex/hooks.json` and the entries in `~/.claude/settings.json` and `~/.codex/config.toml` gone.
    Left behind: an empty `~/.hydro`, a 22-byte `~/.claude/settings.json`, Codex's own trust entries for the `/tmp`
    test folders in `~/.codex/config.toml`.
- L29 (user: «reconstruye y prueba ademas haz la ptueba que delegue un subagente con un proceso de 10 segundos en
  gentle shell luego que tegrese automaticamente el lrauestador delegue 10 segundl mas, al finalizar te debe
  reportar, el hook solo debe tomarlo una sola vez»). Chained-subagent check with the real gentle-shell,
  interactive, in a WSL console of a scratch hydrod at `5c3d634`, counting `notify` frames of `GET /api/events` for
  that console (watched 45 s past the first). The orchestrator delegated one subagent, then a second when the first
  returned, then answered "finished": exactly one notification ("Pi finished in real", body "finished") at the
  end, and the agent was never idle from its hooks between the two delegations. Two earlier runs proved nothing
  (the prompt was typed before gentle-shell finished loading).
  - Limits: the subagents (gentle-ai-explore) answered that they cannot run shell commands, so no literal
    `sleep 10` ran; each delegation still took over a minute. One run only.
  - Seen, not fixed: twice while a subagent ran (about 30 s each) the console's agent fell back to
    `starting`/`working` with `source=terminal`, `hooks=silent`, then returned to the hook's state. No notification
    came from it. Not compared with a Windows console.
  - Hooks uninstalled from the real Ubuntu home again afterwards (`hydrod hooks uninstall` covers a distro only
    while it runs).
- L30 (user, after trying beta wsl3: S5-S8 quoted above, part of a nine-item list; the other five items and the
  desktop layout bug are tracked outside this phase). Map (gentle-ai-explore `mwurd5b3-1-47au`), not yet proven by a
  test:
  - S5/S6: Windows counts subagents by walking the agent's process tree (`agents::subagents`, `agents.rs:103-140`;
    `agent_of` forces Working and the text at `lib.rs:285-289`; `windows_sender` recounts at hook time and stores
    `Finish` instead of notifying, `lib.rs:404-406`, `:465-468`; `tick` notifies after `SETTLE` 3 s at 0). In a
    distro the probe row comes from `/proc/<pid>/comm` and `/proc/<pid>/cmdline` (`hooks/wsl.rs:415-423`), and pi
    sets `process.title` (`pi`, child `pi-rpc`), which on Linux overwrites argv: `--mode rpc` and the package path
    are gone, so `classify` (`agents.rs:61-84`) misses the child and the count stays 0. `linux_sender` uses the last
    probe map and a missing entry counts as 0 (`lib.rs:558-563`); a failed probe drops the snapshot
    (`lib.rs:1304-1308`). The child's environ holds `GENTLE_PI_AGENTS_CHILD=1` and the probe already opens environ.
    Never count a `pi` row without that mark: it is the TUI.
  - S7: every `ui_prompt_start` becomes Waiting + notify (`hooks.rs:173`); the Panel is `ctx.ui.custom` with no
    title; `pi-hooks.mjs:129-133` forwards only `event` and `title`, dropping `kind` (`custom` vs
    `select`/`confirm`/`input`/`editor`). Applies to Windows consoles too.
  - S8 candidates: `ui_prompt_end` sets Working with no later settle (`hooks.rs:174`); a probe `main_chain` pid that
    differs from the hook's pid makes the agent `source=terminal`, `hooks=silent` (seen in L29).
  - The notification "al crear el odd" on both platforms is a real turn end before any subagent exists; unchanged.
- L31 (T7 fix `f4de682`; real check by the parent: scratch hydrod, real gentle-shell in a WSL console, the user's S5
  prompt, hooks in the real Ubuntu home). Result of the one valid run: exactly one `notify` ("Pi finished", at the
  end, +798 s); "2 subagents running" / "1 subagent running" shown with `working`, `source=hook` while the
  background subagents ran. S5 and S6 hold. Still wrong (S8):
  - The agent fell to `starting|source=terminal|hooks=silent` many times (+405..+483 s, +759..+832 s), and showed
    "2 subagents running" before anything was delegated (+172 s) and after the subagents ended (+786 s).
  - Cause seen in a second run that logged the probe rows next to `GET /api/processes` (`agent.pid`), gentle-shell
    idle: the chain is `652 node-MainThread [node …/bin/gentle-shell]` -> `2581 pi [pi]` (the TUI, the pid hooks
    name). Pi starts short-lived children that `classify` takes for Pi: `18251<2581 gentle-ai
    [/…/node_modules/gentle-pi/.gentle-a…]` (a native binary inside the package) and `19957<2581 pi [pi]` (an
    unmarked fork with the TUI's title). While one lives, `main_chain` descends into it: `agent.pid` went 2581 ->
    18251 -> 2581, each change a new agent (`starting` for the startup grace, hooks `silent`); in that run the
    hooks never reported again in 270 s (`idle|terminal` to the end), as in an earlier run where 300 s passed
    without `source=hook`. When the TUI stays the main agent, such a child counts as a subagent instead.
  - Two earlier runs were void (console creation answered 400 once, unexplained and not seen again; prompt typed
    before gentle-shell had loaded).
- L32 (fix `b601ad8`, worker `mwuv1xg8-3-89nr`): in a distro tree (`agents::Origin::Distro`) the main chain follows
  only a script launcher (an interpreter row) into the agent it runs, and an unmarked Pi row is never a subagent;
  Windows trees are read as before. Worker's suite: 380 passed, 0 failed. Real check repeated by the parent (same
  setup and prompt as L31): one `notify`, at the end (+411 s); "1 subagent running" / "2 subagents running" only
  while the two background subagents ran; after the prompt the agent never left `source=hook`,
  `hooks=reporting` (0 `terminal`/`starting` frames); idle at the end. Before the first hook (startup) the state
  is still the terminal guess, as on Windows. Not explained by evidence: why hooks stayed silent for 270 s in the
  L31 diagnostic run (the worker's reading: the report was bound to a helper's pid that then died; not proven).
  Known limit: the distro count is the last probe's (3 s), so a subagent started just before a turn end can be
  missed. Hooks removed from the real Ubuntu home afterwards (checked).
- L33 (independent verify of T7 at `b601ad8`, `gentle-ai-verify`, read-only; then the parent's fix) Verdict: S5, S6
  and S8 met; S7 unmet. Blocker B1, Windows and WSL: Pi's runner sends every `ctx.ui.custom` as `kind: "custom"`
  with no title (`withUIPrompt("custom", undefined, …)`), and gentle-pi's `ask_user_question`, `ask_user_choice`
  and the review consent dialog ask through it, so `f4de682` swallowed those questions (agent stayed `working`,
  no "waiting" notification); the suite only covered a titled `custom`, a shape Pi never sends. Fix (test first,
  RED seen in both `pi-hooks.test.mjs` and `tests/hooks.rs`, `left: Working, right: Waiting`): the extension
  tracks the running tools by call id and names them (`tools`) on `ui_prompt_start`; `hooks::pi()` takes an
  untitled `custom` for a question only when one of those tools has a word that asks the user in its name
  (`ask`, `question`, `confirm`, `consent`, `approve`, `approval`, `permission`, `review`). The Panel opened
  while any other tool runs (`subagent_run`, `bash`) still asks nothing. Known limit: a tool of another
  extension that asks through `custom` under a name without those words is not seen as a question. Suite after
  the fix: 380 passed with `HYDRO_HOOKS_HOME` exported by mistake (2 `wsl_hooks` tests fail by design with it:
  the override leaves WSL out); those 2 pass without it. Verifier's advisories, all present at the baseline and
  not fixed: A1 a probe that never answers again after a count above 0 holds the turn end and shows
  "1 subagent running"; A2 another distro's empty list ends a hook-named console whose own distro fails; A3 a
  `custom` overlay ending while a real question is open shows Working; A4 an orphaned marked subagent becomes
  the main agent after the TUI exits; A5 a same-user process with a newline in its arguments can inject a probe
  line marked as a subagent of another console. Not verified: the real gentle-shell Panel and a real
  `ask_user_question` in a console.
- L34 (independent verify of `7b150f2`, read-only; then the parent's fix) Verdict: the questions are caught, but S7
  unmet again: the word rule also matched `gentle_review_run`, `gentle_review_capture` and `gentle_review_scope`
  (`review`), so the Panel opened while a review runs read as a question. Confirmed from Pi's source by the
  verifier: `tool_execution_start` is awaited before the tool runs and `tool_execution_end` is always sent
  (errors, aborts, parallel and truncated calls); a call from a codemode script emits its own start/end. Fix
  (test first, RED: `gentle_review_run: the Panel asks nothing`, `left: Some(Set { state: Waiting … })`): a tool
  asks only when its name starts with `ask_user` or is exactly `gentle_review`; the extension also clears its
  running tools at `session_start` and `agent_settled`. Known limits: the review consent dialog opened by
  `gentle_review_run` (instead of `gentle_review`) is not seen as a question; neither is another extension's
  tool that asks through `custom`. After the fix: `pi-hooks.test.mjs` 10/10, lib 85/85, `tests/hooks.rs` 38/38
  (full suite not re-run after this narrowing).
- L35 (independent verify of `c54c2bb`, read-only) S7 met, no blocker: the Panel beside `gentle_review_run`,
  `_capture`, `_scope`, `codemode` or `gentle_guide` asks nothing; `ask_user_question`, `ask_user_choice` (also
  from codemode) and `gentle_review` still ask; clearing the extension's running tools at `session_start` and
  `agent_settled` drops nothing live (Pi awaits every tool call before `agent_settled`; reload refuses while
  streaming). Verifier found no `ui.custom` call in `gentle_review_run` itself (L34's first limit may not exist;
  deeper helpers not traced). Names now match case-sensitively. Not verified by anyone: a real gentle-shell
  Panel and a real `ask_user_question` in a Hydro console. Skills updated for T7 (daemon modules, api-contract).
- L36 (T7 closed; beta wsl4) `cargo test --workspace` at `9f0abc6` without `HYDRO_HOOKS_HOME`: 381 passed, 0 failed;
  ui 258/258. Beta built from `9f0abc6`: `beta/Hydro_0.1.0_x64-setup-beta-wsl4.exe` (7,219,620 bytes, sha256
  e010510b…); no new APK (no `ui/` or `apps/` change since wsl3, the fixes are in hydrod). Four stable outputs
  hashed before and after: identical. Not installed or run. `beta/` was found empty before the build (earlier
  betas gone, not removed by the agent). Left for the user's test: the real gentle-shell Panel and a real agent
  question in a console, background subagents and stale Working, in WSL and Windows.
