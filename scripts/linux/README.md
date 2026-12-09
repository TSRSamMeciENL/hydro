# Hydro as a client on Linux

Hydro's UI is served by `hydrod` and drives it over HTTP/WebSocket. That means a Linux machine needs **no
daemon at all** to use a Hydro that runs on another machine: it only needs a browser pointed at the daemon
that serves it. This directory holds that client, the "servidor / cliente" split the product does not have
yet as a setting.

Nothing here starts a daemon or opens a port.

## Server side

The daemon must listen beyond loopback, and its owner token (or a paired device key) is the only
authentication:

```sh
hydrod --tailscale        # binds the machine's Tailscale IPv4
hydrod --bind <addr>:7420 # or an exact address
```

Never `--bind 0.0.0.0` on a shared network: that publishes a shell. The token is the only guard.

### This machine as the server

```sh
scripts/linux/hydro-server.sh              # starts hydrod if needed, shows the tray icon, opens the window
scripts/linux/hydro-server.sh --no-window  # daemon and tray icon only
scripts/linux/hydro-server.sh --stop       # stops it; the icon disappears with it
```

Closing the window stops nothing: the daemon keeps serving and the tray icon is what shows it. The icon
opens the window, reports the state and stops the server; it lives exactly as long as the daemon.

`hydro-server.sh` takes an optional `[url]` (the address the window opens when `daemon.json` has none yet): the
installed entry of a server writes its own there, so it must stay accepted.

`hydro-tray.py` talks StatusNotifierItem through `AyatanaAppIndicator3`. Plasma 6 dropped the XEmbed tray,
so `yad --notification` is refused there ("This mode not supported outside X11"); both packages
(`libayatana-appindicator`, `python-gobject`) are in `extra`.

Register it in the menu as its own entry, next to a client one:

```sh
scripts/linux/install-hydro-client.sh http://127.0.0.1:7420 --name "Hydro local" --server
```

There is no native window and no autostart on Linux: `hydrod autostart` is Windows-only (it writes the
`Run` registry key), so the daemon is started by hand or by a systemd user unit of your own.

## Client side

```sh
scripts/linux/install-hydro-client.sh http://100.x.y.z:7420          # registers the desktop entry
scripts/linux/install-hydro-client.sh http://100.x.y.z:7420 --token <key>   # and seeds the key once
scripts/linux/hydro-client.sh http://100.x.y.z:7420                  # run it without installing anything
```

One entry per daemon: `--name` and `--file` keep a second one (a local server, another PC) from overwriting the
first, which would otherwise be the same `hydro.desktop` file.

```sh
scripts/linux/install-hydro-client.sh http://127.0.0.1:7420 --name "Hydro local"
scripts/linux/install-hydro-client.sh http://100.64.0.9:7420 --name "Hydro oficina"
```

- `install-hydro-client.sh` writes `~/.local/share/applications/<file>.desktop` and the icon, and nothing else.
  The default file is `hydro.desktop` labelled `Hydro`; `--name` derives the file name from the label
  (`Hydro local` → `hydro-local.desktop`) and `--file` sets it exactly. Both windows keep the same window class,
  so a dock groups them under one icon.
- The entry points at `hydro.png` (256 px) by absolute path, and the installer renders that family on the spot:
  16/22/24 from `hydro-16.svg` (the hand-tuned small master) and 32 and up from `hydro.svg`. KDE then skips both the
  icon theme and Qt's SVG renderer, which drew a blank sheet for the mark. The tray uses the same idea with
  `hydro-tray`, whose glyph must survive a 22 px slot.

- The window is a Chromium app window (`--app=`, no address bar, no tabs) with its own profile under
  `~/.local/share/hydro-client/profile`, so it never mixes with the everyday browser.
- `--token` opens the window once: the UI takes `?token=` from the URL, keeps it in `localStorage` and drops
  it from the address bar (`ui/src/lib/api.ts:273`). No secret is written to disk by these scripts.
- Firefox has no app-window mode, so a Chromium-based browser is required.

## Why this is not a mode inside the desktop app

`apps/desktop/src-tauri/src/lib.rs` requires the run file of its **own** sidecar daemon and navigates to it,
so the packaged desktop app always starts a daemon on the machine it runs on. A "connect to a machine"
setting (the switch between server and client) needs:

1. a start mode that skips `daemon.rs`'s spawn and asks for a URL plus a key instead;
2. persisting that choice (the run file already carries the URL of a local daemon);
3. `hydrod`'s own flags are already enough on the server side (`--tailscale`, `--bind`, `--port`).

Until then: app on the machine that serves, browser window on the machine that does not.
