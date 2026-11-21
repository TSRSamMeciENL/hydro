# Hydro

A lightweight workspace for coding agents: spaces, several consoles per space, code review
(diff, project tree, highlighted code) and a mobile client over Tailscale.

## Layout

- `crates/hydrod` — the daemon (Rust): spaces, PTY consoles, HTTP/WebSocket API, serves the UI.
- `crates/hydro-proto` — wire types shared with clients.
- `ui/` — web UI (Svelte + xterm.js), served by the daemon; later wrapped by Tauri 2 (desktop + Android).

## Development

```sh
npm install && npm run ui:build
npm run conpty        # Windows: newer ConPTY so TUIs (Pi, vim, htop) get mouse input
cargo test            # daemon tests
cargo run -p hydrod   # http://127.0.0.1:7420
```

On Windows the built-in ConPTY drops the mouse-mode requests TUI apps send, so taps and clicks never reach
them. `npm run conpty` downloads Microsoft's `Microsoft.Windows.Console.ConPTY` package (MIT, pinned version and
SHA-256) into `vendor/`, and the build copies `conpty.dll` and `OpenConsole.exe` next to `hydrod.exe`.

## Running in the background

`hydrod` owns the consoles: closing the browser, the phone app or the UI never closes them. Closing `hydrod` does,
so run it in the background:

```sh
hydrod start --tailscale      # runs hidden (no window) and prints the URL to open; logs in <data dir>/hydro/hydrod.log
hydrod status                 # running? (exit code 3 when not)
hydrod stop                   # closes every console's process tree, then exits
hydrod autostart on --tailscale   # start hidden at Windows login (per-user Run key, no admin rights)
hydrod autostart off | status
```

The **Processes** panel (sidebar) lists every console of every space with its process tree, CPU, memory and idle
time; closing a console kills its whole tree. Processes a crashed run left behind are listed there to be killed.

On phones, typing goes through the input bar under the terminal (mobile keyboards duplicate text when typing
directly into a terminal); taps reach the app as mouse clicks and vertical swipes as the mouse wheel.
