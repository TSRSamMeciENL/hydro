#!/usr/bin/env bash
# The local Hydro SERVER: starts hydrod when it is not running, keeps its tray icon up and opens the window.
#
# Closing the window stops nothing: the daemon keeps serving (consoles, agents, the phone) and the tray icon is
# what shows it. This is the counterpart of hydro-client.sh, which only ever drives another machine's daemon.
#
# Usage: hydro-server.sh [[url]] [--no-window] [--stop]
#   (no option)   start the daemon if needed, show the tray icon and open the window
#   --no-window   start the daemon and show the tray icon only
#   --stop        stop the daemon; the tray icon disappears with it
#   url           where to open the window when daemon.json has no address yet; the installed entry of the
#                 server passes its own, so this must stay accepted
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"

usage() {
  cat <<'EOF'
Usage: hydro-server.sh [[url]] [--no-window] [--stop]
  (no option)   start the daemon if needed, show the tray icon and open the window
  --no-window   start the daemon and show the tray icon only
  --stop        stop the daemon
  url           open the window at this address when daemon.json has none yet

HYDRO_STATE_DIR chooses the state dir (default: $XDG_DATA_HOME/hydro).
EOF
}

WINDOW=1
URL_ARG=""
for arg in "$@"; do
  case "$arg" in
    --no-window) WINDOW=0 ;;
    --stop) STOP=1 ;;
    http://*|https://*) URL_ARG="${arg%/}" ;;
    -h|--help) usage; exit 0 ;;
    *) echo "hydro-server: opcion desconocida: $arg" >&2; usage >&2; exit 2 ;;
  esac
done
STOP="${STOP:-0}"

HYDROD="${HYDROD:-}"
if [ -z "$HYDROD" ]; then
  if [ -x "$ROOT/target/release/hydrod" ]; then
    HYDROD="$ROOT/target/release/hydrod"
  elif command -v hydrod >/dev/null 2>&1; then
    HYDROD="$(command -v hydrod)"
  else
    echo "hydro-server: no encuentro hydrod; compilalo con 'cargo build --release -p hydrod'" >&2
    exit 1
  fi
fi

STATE="${HYDRO_STATE_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/hydro}"
ARGS=(--state-dir "$STATE")

running() { "$HYDROD" status "${ARGS[@]}" >/dev/null 2>&1; }

if [ "$STOP" = 1 ]; then
  "$HYDROD" stop "${ARGS[@]}"
  exit 0
fi

if ! running; then
  # `hydrod start` prints the owner token in its own `open: …?token=…` line: it is captured and dropped here,
  # never echoed.
  if ! "$HYDROD" start "${ARGS[@]}" >/dev/null 2>/tmp/hydro-server-start.err; then
    echo "hydro-server: hydrod no arranco; mira $STATE/hydrod.log" >&2
    tail -3 /tmp/hydro-server-start.err >&2 || true
    exit 1
  fi
fi

URL="$(sed -n 's/.*"url":"\([^"]*\)".*/\1/p' "$STATE/daemon.json" 2>/dev/null || true)"
[ -n "$URL" ] || URL="${URL_ARG:-http://127.0.0.1:7420}"
URL="${URL%/}"

# One icon, however many times the window is opened: a second tray would just be a second icon.
if ! pgrep -f "python3 $HERE/hydro-tray.py" >/dev/null 2>&1 && ! pgrep -f "$HERE/hydro-tray.py" >/dev/null 2>&1; then
  if command -v python3 >/dev/null 2>&1; then
    # Its log is what tells a click apart from a crash: never /dev/null.
    setsid python3 "$HERE/hydro-tray.py" >>"$STATE/hydro-tray.log" 2>&1 &
  fi
fi

if [ "$WINDOW" = 0 ]; then
  printf 'Hydro servidor en marcha en %s\n' "$URL"
  printf 'El icono de la bandeja abre la ventana o lo detiene. Para pararlo: %s --stop\n' "$0"
  exit 0
fi

TOKEN="$(cat "$STATE/token" 2>/dev/null || true)"
if [ -n "$TOKEN" ]; then
  exec "$HERE/hydro-client.sh" --token "$TOKEN" "$URL"
fi
exec "$HERE/hydro-client.sh" "$URL"
