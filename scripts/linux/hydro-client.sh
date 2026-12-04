#!/usr/bin/env bash
# Hydro as a client-only window on Linux.
#
# Opens a Chromium app window pointing at a Hydro daemon that runs on ANOTHER machine: this
# script starts no daemon, opens no port and serves nothing. The server side must listen beyond
# loopback (`hydrod --tailscale`, or `hydrod --bind <addr>:7420`) and its owner token or a paired
# device key is the only authentication.
#
# Usage: hydro-client.sh [--token <key>] <url>
#   <url>     http://<host>:7420 of the daemon this client drives (loopback, Tailscale, LAN)
#   --token   seeds the key ONCE: the UI keeps it in this profile's localStorage, never on disk here
#
# The window keeps its own browser profile under $XDG_DATA_HOME/hydro-client/profile, so it looks
# and behaves like an app instead of a tab in the everyday browser.
set -euo pipefail

PROFILE="${XDG_DATA_HOME:-$HOME/.local/share}/hydro-client/profile"
URL=""
TOKEN=""

while [ $# -gt 0 ]; do
  case "$1" in
    --token)
      [ $# -ge 2 ] || { echo "hydro-client: --token necesita una clave" >&2; exit 2; }
      TOKEN="$2"; shift 2 ;;
    -h|--help)
      cat <<'EOF'
Usage: hydro-client.sh [--token <key>] <url>
  <url>     http://<host>:7420 of the daemon this client drives (loopback, Tailscale, LAN)
  --token   seeds the key ONCE: the UI keeps it in this profile's localStorage, never on disk here
EOF
      exit 0 ;;
    -*)
      echo "hydro-client: opcion desconocida: $1" >&2; exit 2 ;;
    *)
      URL="$1"; shift ;;
  esac
done

if [ -z "$URL" ]; then
  echo "hydro-client: falta la URL del servidor, por ejemplo http://100.x.y.z:7420" >&2
  exit 2
fi
case "$URL" in
  http://*|https://*) ;;
  *) echo "hydro-client: la URL tiene que empezar con http:// o https://" >&2; exit 2 ;;
esac
URL="${URL%/}"
ORIGIN="$URL"
case "$URL" in
  */\?*|*\#*) echo "hydro-client: pasa solo el origen, sin ?token ni #fragmento" >&2; exit 2 ;;
esac

# Firefox has no app-window mode, so a Chromium is required: it is the only way to get a window
# with no address bar, no tabs and its own icon on the taskbar.
browser() {
  local candidate
  for candidate in google-chrome-stable google-chrome chromium chromium-browser brave-browser microsoft-edge; do
    if command -v "$candidate" >/dev/null 2>&1; then
      command -v "$candidate"
      return 0
    fi
  done
  return 1
}

if ! BROWSER="$(browser)"; then
  echo "hydro-client: hace falta un navegador Chromium (google-chrome, chromium, brave o edge); Firefox no tiene modo app" >&2
  exit 1
fi

# A desktop notification beats a silent exit: from a .desktop launcher there is no terminal to read.
tell() {
  if command -v notify-send >/dev/null 2>&1; then
    notify-send -a Hydro "Hydro" "$1" >/dev/null 2>&1 || true
  fi
  printf 'hydro-client: %s\n' "$1" >&2
}

if ! curl -sf --max-time 4 -o /dev/null "$ORIGIN/health"; then
  tell "no llego a $ORIGIN, revisa que el hydrod del servidor este en marcha y escuchando en Tailscale"
  exit 1
fi

TARGET="$ORIGIN/"
if [ -n "$TOKEN" ]; then
  TARGET="$ORIGIN/?token=$TOKEN"
fi

mkdir -p "$PROFILE"
exec "$BROWSER" \
  --app="$TARGET" \
  --class=Hydro \
  --user-data-dir="$PROFILE" \
  --no-first-run \
  --no-default-browser-check \
  --window-size=1280,860
