# Console restore and background jobs

Two corrections on `feat/compact-redesign`, same worktree. No redesign. Do not touch the user's running Hydro (`127.0.0.1:7420`, `%APPDATA%\hydro`).

## Specs

S1. User: "al momento de tener varias pestañas por ejemplo 5 consolas en un espacio, estoy en la segunda, cuando cambio de espacio y regreso al principal me manda a la ultima en vez de la que estaba."

S2. User: "Toca hacer que identifique los jobs porque no esta idle esta ejecutando algo en segundo plano." The Hydro agent chip must not read Idle while that Pi console has a background job running (Pi's JOBS panel, `bash_background` / `monitor`). Identify it as background work, not as a subagent. Do not scrape the terminal.

S3. Switching spaces remembers the console that was active in the space you leave, and restores it when you come back. If that console is gone (or the space was not visited since Hydro started), the first console of the space (L5; was the last). Phone and desktop share `selectSpace`. A poll or events refresh must not snap the restored console back to the last one. In-memory is enough; do not persist across reload.

S4. A Pi hook may report `{ "event": "jobs", "running": <non-negative integer>, "mode": "tui" }`. `running` > 0 keeps the agent Working unless it is Waiting, with activity text "1 background job running" or "N background jobs running". `running` 0 clears that hold. `agent_settled` while jobs are still running does not notify finished; the held finish fires when the count returns to 0, the same hold subagents already use. No job command, label, path, or output is sent or stored. A missing jobs owner, a child session, or a non-tui mode changes nothing. An older hook that never sends `jobs` stays as it is.

## Tasks

- T1 (S1, S3) — `ui`: remember and restore the active console per space. Route: inline worker. Commit: none.
- T2 (S2, S4) — `hydrod` hooks: count Pi background jobs and hold Idle. Route: inline worker. Commit: none.

## Log

L1. User: "Quiero que corrijas algo, dentro de este mismo worktree, pasa que al momento de tener varias pestañas por ejemplo 5 consolas en un espacio, estoy en la segunda, cuando cambio de espacio y regreso al principal me manda a la ultima en vez de la que estaba. 2. Toca hacer que identifique los jobs porque no esta idle esta ejecutando algo en segundo plano."
L2. T1 (S1, S3) committed `141a9cf`. `rememberConsole` / `recallConsole` in `ui/src/lib/tabs.ts`; `selectSpace` remembers the console you leave and restores it; `refresh` uses the same recall when the active id is gone. RED `node --test tests/consoleMemory.test.ts` exit 1 (missing export); GREEN 5/5; `npm test -w ui` 416/416; `npm run check -w ui` 0/0. App wiring is not under a component test. In-memory only.
L3. T2 (S2, S4) committed `5d0b936`. Hook posts only `{event:jobs, running, mode}` from gentle-pi's jobs service (`gentle:desktop:jobs-service` / schema v1); reads once on discovery so a job already running is not missed. Daemon `Signal::Jobs` holds Working ("1 background job running" / "N background jobs running") unless Waiting, and holds the finished notification until the count is 0, on the subagent SETTLE timer. RED hook test exit 1 (session_start only); GREEN `node --test crates/hydrod/assets/pi-hooks.test.mjs` 14/14. Worker: `cargo test -p hydrod --test hooks` 39/39 and `--lib hooks::` 18/18, CARGO_TARGET_DIR under the OS temp dir. The user's running hydrod ignores an unknown `jobs` event until a new build is installed and a new Pi session loads the hook.
L4. Beta wsl7 built from `456079b` (tree clean except untracked `design/hydro-m3/`). `beta/Hydro_0.1.0_x64-setup-beta-wsl7.exe` (7,304,293 bytes, sha256 6a0418af…) and `beta/hydro-beta-wsl7-release.apk` (9,788,823 bytes, sha256 62f2e0a9…). First-load 118.776 KiB. Stable outputs hashed before and after: identical. Neither installed nor run. wsl6 left in `beta/`.
L5. User: "algo mas cuando selecciono un proyecto y el mismo tiene abierto varias consolas, debe seleccionarse la primer consola no la ultima puedes hacer ese cambio tambien" — chose "Primera, salvo que ya estuviste ahi, pero si por ejemplo cierro hydro y vuelvo a abrir que se abra la primer consola". S3 fallback is now the first console; the memory stays in-memory, so after a restart a space opens on its first console. RED `node --test tests/consoleMemory.test.ts` 2 fail (c3/c5 vs c1); GREEN `npm test -w ui` 816/816, `npm run check -w ui` 0/0.
