# Phase 1 — Spaces and consoles

Hydro: a lightweight herdr-like workspace for coding agents. Phase 1 delivers the Rust daemon `hydrod`
(spaces, multiple consoles per space, persistent PTY sessions, WebSocket API, Tailscale-only binding)
and a minimal web UI with xterm.js, reachable from the phone browser over Tailscale.

## Specs

- S1. "quiero poder ver mis agentes, spaces, y dentro de cada space varias consolas" — Phase 1 scope: spaces
  and multiple consoles per space (agent detection is a later phase).
- S2. Spaces: create (name + working directory), list, rename, delete. Spaces persist across daemon restarts
  in a JSON state file. Deleting a space kills its consoles.
- S3. Consoles: create inside a space (default shell, cwd = space directory), list, delete (kills the process).
  Consoles keep running when no UI is attached; reattaching replays recent output (scrollback buffer).
- S4. Terminal streaming over WebSocket: server sends PTY output; client sends input and resize.
  Several clients may watch the same console at once.
- S5. "que se conecte con app movil con tailscale, la idea es poder hacer todo lo que te dije desde el movil
  tambien" — the daemon binds to loopback by default or to the Tailscale IP (`--tailscale`), never 0.0.0.0
  implicitly, and serves the web UI itself so the phone browser works over the tailnet.
- S6. Every API and WebSocket request requires a bearer token (header `Authorization: Bearer <t>` or
  `?token=<t>` for WebSocket/browser). The token is generated on first start and stored in the state dir;
  wrong/missing token → HTTP 401 with no side effects.
- S7. "Orca era una alternativa pero el consumo de recursos se me hizo excesivo." — keep the daemon a single
  Rust binary and the UI a small bundle (Svelte + xterm.js); no Electron.
- S8. Minimal UI: sidebar with spaces (create/delete), per-space console tabs (create/close), xterm.js terminal
  that fits and resizes; works on a phone-sized viewport.

## Tasks

- [ ] T1 (S7) Monorepo scaffold: Cargo workspace (`crates/hydro-proto`, `crates/hydrod`), `ui/` (Vite+Svelte),
  README, .gitignore — route: inline — commit: pending
- [ ] T2 (S2, S6) Daemon spaces API + token auth + persisted state, with integration tests — inline — pending
- [ ] T3 (S3, S4) PTY consoles + scrollback + WebSocket streaming, with integration tests — inline — pending
- [ ] T4 (S5) Bind modes (loopback / `--tailscale` / `--bind`) and static UI serving — inline — pending
- [ ] T5 (S8) Minimal UI: spaces sidebar, console tabs, xterm.js — inline — pending
- [ ] T6 (S5, S6) Verify (security item 2) + phone check over Tailscale — gentle-ai-verify — pending

## Log

- L1 (user, original request): "te cuento quiero iniciar un proyecto para hacer una herramienta tipo herdr quiero
  poder ver mis agentes, spaces, y dentro de cada space varias consolas. Lo que no tiene herdr por lo que uqieor
  hacerla aparte es que necesito ver el diff de github dentro de la app, ver el proyecto el esquema ver las lineas
  de codigo indentadas bien para poder hacer revisiones, tambien quiero que se conecte con app movil con tailscale,
  la idea es poder hacer todo lo que te dije desde el movil tambien y poder descargar archivos y subir. Orca era una
  alternativa pero el consumo de recursos se me hizo excesivo. Como empezamos?"
- L2 (decisions): daemon in Rust; mobile = native app (planned: Tauri 2 mobile reusing the same UI); agents run only
  on this Windows PC; diff priority = local git first, then GitHub PRs.
- L3 (user): "dALE YA ESTA" — Rust installed (rustc 1.100, MSVC); authorized repo scaffold + Phase 1.
  pnpm not installed → use npm workspaces. Tailscale IP 100.125.66.87.
- L4 (later phases, out of Phase 1): file tree + code viewer (Shiki) + upload/download; git diff local then GitHub PRs;
  agent detection/status; Tauri 2 desktop + Android app.
