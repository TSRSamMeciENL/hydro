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

- [x] T1 (S7) Monorepo scaffold: Cargo workspace (`crates/hydro-proto`, `crates/hydrod`), `ui/` (Vite+Svelte),
  README, .gitignore — route: inline — commit: 0e46f73
- [x] T2 (S2, S6) Daemon spaces API + token auth + persisted state, with integration tests — inline — 0d1876c
- [x] T3 (S3, S4) PTY consoles + scrollback + WebSocket streaming, with integration tests — inline — d5a3ed6
- [x] T4 (S5) Bind modes (loopback / `--tailscale` / `--bind`) and static UI serving — inline — e50052e
- [x] T5 (S8) Minimal UI: spaces sidebar, console tabs, xterm.js — inline — 24e4ee4
- [x] T6 (S5, S6) Verify (security item 2) + phone check over Tailscale — gentle-ai-verify — 924cea3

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
- L5 (evidence): 24 Rust tests pass (8 spaces, 8 consoles, 2 static UI, 5 bind + 1 auth unit). T2 RED observed (8/8 failed
  against stub); T3/T4 tests written alongside implementation (no separate RED). ConPTY sends ESC[6n on startup and
  blocks until answered → daemon answers the first one. `--tailscale` smoke: listens only on 100.125.66.87, 401 without
  token. Browser e2e (ego-browser): desktop OK; mobile DPR>=2 painted blank with xterm WebGL while buffer was correct →
  WebGL disabled on narrow/coarse-pointer devices; re-verified at 390x844 DPR3 with touch.
- L6 (follow-ups): malformed JSON bodies return axum's plain-text rejection instead of `{"error":...}`; DSR queries after
  startup are only answered when a client is attached; token file has default user ACLs.
- L7 (verify, gentle-ai-verify): S5 met, S6 met; no blockers. Advisories fixed in 924cea3 (token file >=32 chars of
  [A-Za-z0-9_-], absolute cwd, JSON 404 for unknown /api/*), with query-token and traversal regression pins; 28 tests
  pass. Open notes: no WebSocket Origin check (token still required), Bearer scheme case-sensitive, token printed to
  stdout. RDD assess of 924cea3: medium, reviewDue=false (under budget).
- L8 (user): "Si esta funcional" — phone check over Tailscale passed. Phase 1 closed.
