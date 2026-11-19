# Hydro

A lightweight workspace for coding agents: spaces, several consoles per space, code review
(diff, project tree, highlighted code) and a mobile client over Tailscale.

## Layout

- `crates/hydrod` — the daemon (Rust): spaces, PTY consoles, HTTP/WebSocket API, serves the UI.
- `crates/hydro-proto` — wire types shared with clients.
- `ui/` — web UI (Svelte + xterm.js), served by the daemon; later wrapped by Tauri 2 (desktop + Android).

## Development

```sh
cargo test            # daemon tests
npm install && npm run ui:build
cargo run -p hydrod   # http://127.0.0.1:7420
```
