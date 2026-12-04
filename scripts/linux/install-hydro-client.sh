#!/usr/bin/env bash
# Registers Hydro as a CLIENT-ONLY desktop entry on this machine.
#
# It writes a .desktop file that runs hydro-client.sh in a Chromium app window, plus the icon.
# Nothing here starts a daemon: this machine only drives the daemon of the server it points at.
#
# One entry per daemon: `--name` and `--file` keep a second one (a local server, another PC) from
# overwriting the first, which would otherwise be the same hydro.desktop file. `--server` registers this
# machine's own daemon instead: it starts hydrod, keeps the tray icon up and opens the window.
#
# Usage: install-hydro-client.sh <url> [--token <key>] [--name <label>] [--file <slug>] [--server]
#
# Writes only to $XDG_DATA_HOME (default ~/.local/share): applications/<file>.desktop and the icon.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
DATA="${XDG_DATA_HOME:-$HOME/.local/share}"
APPS="$DATA/applications"
ICON="$DATA/icons/hicolor/scalable/apps/hydro.svg"

URL=""
TOKEN=""
NAME="Hydro"
NAMED=0
FILE=""
SERVER=0

usage() {
  cat <<'EOF'
Usage: install-hydro-client.sh <url> [--token <key>] [--name <label>] [--file <slug>] [--server]
  <url>     http://<host>:7420 of the daemon this client drives
  --token   optional: opens the window once so the UI stores the key in its profile
  --name    menu label, to keep a second entry apart (default: Hydro)
  --file    .desktop file name, without .desktop (default: hydro, or the slug of --name)
  --server  this machine runs the daemon: the entry starts hydrod and shows its tray icon
EOF
}

slugify() {
  printf '%s' "$1" | tr '[:upper:]' '[:lower:]' | sed 's/[^a-z0-9][^a-z0-9]*/-/g; s/^-//; s/-$//'
}

while [ $# -gt 0 ]; do
  case "$1" in
    --token)
      [ $# -ge 2 ] || { echo "install-hydro-client: --token necesita una clave" >&2; exit 2; }
      TOKEN="$2"; shift 2 ;;
    --name)
      [ $# -ge 2 ] || { echo "install-hydro-client: --name necesita una etiqueta" >&2; exit 2; }
      NAME="$2"; NAMED=1; shift 2 ;;
    --file)
      [ $# -ge 2 ] || { echo "install-hydro-client: --file necesita un nombre" >&2; exit 2; }
      FILE="$2"; shift 2 ;;
    --server) SERVER=1; shift ;;
    -h|--help) usage; exit 0 ;;
    -*) echo "install-hydro-client: opcion desconocida: $1" >&2; exit 2 ;;
    *) URL="$1"; shift ;;
  esac
done

if [ -z "$URL" ]; then
  echo "install-hydro-client: falta la URL del servidor, por ejemplo http://100.x.y.z:7420" >&2
  usage >&2
  exit 2
fi
case "$URL" in
  http://*|https://*) ;;
  *) echo "install-hydro-client: la URL tiene que empezar con http:// o https://" >&2; exit 2 ;;
esac
case "$URL" in
  *%*) echo "install-hydro-client: la URL no puede llevar %" >&2; exit 2 ;;
esac
URL="${URL%/}"

# Name of the .desktop file: given, derived from the label, or the historical `hydro`.
if [ -z "$FILE" ]; then
  if [ "$NAMED" = 1 ]; then
    FILE="$(slugify "$NAME")"
    [ -n "$FILE" ] || FILE="hydro"
  else
    FILE="hydro"
  fi
fi
case "$FILE" in
  */*|.*) echo "install-hydro-client: --file no puede llevar barras ni empezar con punto" >&2; exit 2 ;;
esac
case "$FILE" in
  *[!a-zA-Z0-9._-]*) echo "install-hydro-client: --file solo admite letras, numeros, punto, guion y guion bajo" >&2; exit 2 ;;
esac
ENTRY="$APPS/$FILE.desktop"
ENTRY_ICON="$ICON"

chmod +x "$HERE/hydro-client.sh" "$HERE/hydro-server.sh"
mkdir -p "$APPS" "$(dirname "$ICON")"
install -m 0644 "$ROOT/apps/desktop/icons-src/hydro.svg" "$ICON"

# Icon art, two families from the two masters: 16/22/24 come from hydro-16.svg (the hand-tuned small master, the one the
# tray draws) and 32 and up from hydro.svg. The entry points at the 256 PNG by absolute path: KDE then skips the icon
# theme and Qt's SVG renderer, both of which showed a blank sheet instead of the mark. No renderer: the SVG is used.
TRAY_SVG="$DATA/icons/hicolor/scalable/apps/hydro-tray.svg"
install -m 0644 "$ROOT/apps/desktop/icons-src/hydro-16.svg" "$TRAY_SVG"
ICON_PNG="$DATA/icons/hicolor/256x256/apps/hydro.png"
if command -v rsvg-convert >/dev/null 2>&1; then
  for size in 16 22 24; do
    mkdir -p "$DATA/icons/hicolor/${size}x${size}/apps"
    rsvg-convert -w "$size" -h "$size" "$ROOT/apps/desktop/icons-src/hydro-16.svg" \
      -o "$DATA/icons/hicolor/${size}x${size}/apps/hydro-tray.png" || true
    rsvg-convert -w "$size" -h "$size" "$ROOT/apps/desktop/icons-src/hydro-16.svg" \
      -o "$DATA/icons/hicolor/${size}x${size}/apps/hydro.png" || true
  done
  for size in 32 48 64 128 256 512; do
    mkdir -p "$DATA/icons/hicolor/${size}x${size}/apps"
    rsvg-convert -w "$size" -h "$size" "$ROOT/apps/desktop/icons-src/hydro.svg" \
      -o "$DATA/icons/hicolor/${size}x${size}/apps/hydro-tray.png" || true
    rsvg-convert -w "$size" -h "$size" "$ROOT/apps/desktop/icons-src/hydro.svg" \
      -o "$DATA/icons/hicolor/${size}x${size}/apps/hydro.png" || true
  done
  if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "$DATA/icons/hicolor" >/dev/null 2>&1 || true
  fi
fi

if [ "$SERVER" = 1 ]; then
  LAUNCHER="$HERE/hydro-server.sh"
  ROLE="servidor"
  COMMENT="Hydro como servidor: arranca hydrod, su icono en la bandeja y la ventana en $URL"
else
  LAUNCHER="$HERE/hydro-client.sh"
  ROLE="cliente"
  COMMENT="Hydro como cliente: consolas y agentes del servidor en $URL"
fi

# Exec keeps the launcher script and the URL quoted: both can contain spaces on a real machine.
cat > "$ENTRY" <<EOF
[Desktop Entry]
Type=Application
Version=1.0
Name=$NAME
GenericName=Consolas y agentes
Comment=$COMMENT
Exec="$LAUNCHER" "$URL"
Icon=$ENTRY_ICON
Terminal=false
Categories=Development;
Keywords=hydro;consola;terminal;agentes;
StartupWMClass=Hydro
EOF
chmod 0644 "$ENTRY"
[ -f "$ICON_PNG" ] && sed -i "s|^Icon=.*|Icon=$ICON_PNG|" "$ENTRY"

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$APPS" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -t "$DATA/icons/hicolor" >/dev/null 2>&1 || true
fi

printf 'Hydro (%s) registrado como "%s" en %s\n' "$ROLE" "$NAME" "$ENTRY"
printf 'Abrelo desde el menu de aplicaciones o con: %s "%s"\n' "$HERE/hydro-client.sh" "$URL"

# Seeding the key: the UI takes ?token once, keeps it in localStorage and drops it from the address
# bar, so nothing secret is ever written by this installer. A server entry does not need one: the
# launcher reads the token of its own daemon.
if [ "$SERVER" = 1 ] && [ -n "$TOKEN" ]; then
  echo "install-hydro-client: --token sobra con --server; el servidor lee su propia clave" >&2
fi
if [ "$SERVER" = 0 ] && [ -n "$TOKEN" ]; then
  printf 'Sembrando la clave en el perfil del cliente (se guarda en el navegador, no en disco)...\n'
  setsid "$HERE/hydro-client.sh" --token "$TOKEN" "$URL" >/dev/null 2>&1 &
fi
