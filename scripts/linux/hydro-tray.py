#!/usr/bin/env python3
"""Hydro's server tray icon, for desktops that only speak StatusNotifierItem.

Closing the Hydro window says nothing about the daemon: it keeps serving with no window at all. This icon is
what shows it is still up, and the menu opens the window, reports the state or stops it.

Plasma 6 dropped the XEmbed tray, so `yad --notification` is refused there ("This mode not supported outside
X11"). AyatanaAppIndicator3 talks to the same StatusNotifierItem interface Plasma 6 shows, and both packages
(`libayatana-appindicator`, `python-gobject`) are in Arch's `extra`.

Usage: hydro-tray.py [--stop]      (--stop stops the daemon; the icon disappears on its own)
"""
import json
import os
import subprocess
import sys

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("AyatanaAppIndicator3", "0.1")
from gi.repository import AyatanaAppIndicator3 as AppIndicator  # noqa: E402
from gi.repository import GLib, Gtk  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
LABEL = "Hydro servidor"
POLL_MS = 3000


def state_dir():
    """The daemon's state dir: `HYDRO_STATE_DIR`, else the data dir hydrod uses on Linux by default."""
    explicit = os.environ.get("HYDRO_STATE_DIR")
    if explicit:
        return explicit
    base = os.environ.get("XDG_DATA_HOME") or os.path.join(os.environ.get("HOME", ""), ".local", "share")
    return os.path.join(base, "hydro")


def hydrod():
    """This repo's release build when it is there, else `hydrod` from PATH."""
    local = os.path.join(ROOT, "target", "release", "hydrod")
    return local if os.access(local, os.X_OK) else "hydrod"


def call(*args):
    """Runs hydrod with the state dir this icon watches, and never lets it print a token."""
    return subprocess.run(
        [hydrod(), *args, "--state-dir", state_dir()],
        capture_output=True,
        text=True,
    )


def running():
    return call("status").returncode == 0


def run_file():
    try:
        with open(os.path.join(state_dir(), "daemon.json"), "r", encoding="utf-8") as handle:
            return json.load(handle)
    except (OSError, ValueError):
        return None


def token():
    try:
        with open(os.path.join(state_dir(), "token"), "r", encoding="utf-8") as handle:
            return handle.read().strip()
    except OSError:
        return ""


def icon():
    """The tray art, smallest master first: hydro.svg is the 1024 px app tile, made for 48 px and up, and at the tray's
    22 px its glyph collapses into what reads as a blank page. hydro-16.svg is the hand-tuned master for exactly this."""
    icons = os.path.join(os.environ.get("XDG_DATA_HOME") or os.path.join(os.environ.get("HOME", ""), ".local", "share"),
                         "icons", "hicolor")
    for candidate in (
        os.path.join(icons, "22x22", "apps", "hydro-tray.png"),
        os.path.join(icons, "24x24", "apps", "hydro-tray.png"),
        os.path.join(icons, "16x16", "apps", "hydro-tray.png"),
        os.path.join(icons, "scalable", "apps", "hydro-tray.svg"),
        os.path.join(ROOT, "apps", "desktop", "icons-src", "hydro-16.svg"),
    ):
        if os.path.isfile(candidate):
            return os.path.abspath(candidate)
    return "utilities-terminal"


def open_window(_item=None):
    info = run_file()
    if not info:
        notify("El servidor no está en marcha")
        return
    key = token()
    args = [os.path.join(HERE, "hydro-client.sh"), info["url"].rstrip("/")]
    if key:
        args.extend(["--token", key])
    subprocess.Popen(args, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def notify(text):
    subprocess.run(["notify-send", "-a", LABEL, LABEL, text], capture_output=True)


def report_state(_item=None):
    out = call("status")
    line = (out.stdout or out.stderr or "").strip().splitlines()
    notify(line[0] if line else f"Sin respuesta (código {out.returncode})")


def stop(_item=None):
    """Stopping the server closes every console and kills the agents running in them: it is asked first."""
    dialog = Gtk.MessageDialog(
        modal=True,
        message_type=Gtk.MessageType.WARNING,
        buttons=Gtk.ButtonsType.OK_CANCEL,
        text="¿Detener el servidor Hydro?",
        secondary_text="Se cierran todas sus consolas y los agentes que corren en ellas.",
    )
    dialog.set_default_response(Gtk.ResponseType.CANCEL)
    confirmed = dialog.run() == Gtk.ResponseType.OK
    dialog.destroy()
    if not confirmed:
        return
    call("stop")
    Gtk.main_quit()


def gone():
    """The icon lives exactly as long as the daemon: a stop from anywhere makes it disappear."""
    if running():
        return True
    print("hydro-tray: hydrod ya no responde; el icono se cierra", flush=True)
    Gtk.main_quit()
    return False


def main():
    if "--stop" in sys.argv[1:]:
        call("stop")
        return 0
    if not running():
        print("hydro-tray: hydrod no está en marcha", file=sys.stderr)
        return 1

    indicator = AppIndicator.Indicator.new(
        "hydro-server", icon(), AppIndicator.IndicatorCategory.APPLICATION_STATUS
    )
    indicator.set_status(AppIndicator.IndicatorStatus.ACTIVE)
    indicator.set_title(LABEL)

    menu = Gtk.Menu()
    for label, handler in (
        ("Abrir ventana", open_window),
        ("Estado", report_state),
        (None, None),
        ("Detener el servidor…", stop),
    ):
        if label is None:
            menu.append(Gtk.SeparatorMenuItem())
            continue
        item = Gtk.MenuItem(label=label)
        item.connect("activate", handler)
        menu.append(item)
    menu.show_all()
    indicator.set_menu(menu)
    # A middle click on the icon opens the window, the closest AppIndicator gets to a left click.
    for item in menu.get_children():
        if isinstance(item, Gtk.MenuItem) and item.get_label() == "Abrir ventana":
            indicator.set_secondary_activate_target(item)
            break

    GLib.timeout_add(POLL_MS, gone)
    Gtk.main()
    return 0


if __name__ == "__main__":
    sys.exit(main())
