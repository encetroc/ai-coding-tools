"""Native GTK 4 test surface for the nested devcheck smoke test."""
import json
import os
import socket

import gi

gi.require_version("Gdk", "4.0")
gi.require_version("Gtk", "4.0")
gi.require_version("GdkWayland", "4.0")
from gi.repository import Gdk, GdkWayland, GLib, Gtk

if any(k in os.environ for k in ("DISPLAY", "NIRI_SOCKET", "WAYLAND_SOCKET")):
    raise RuntimeError("unexpected inherited desktop route")
display = Gdk.Display.get_default()
if not isinstance(display, GdkWayland.WaylandDisplay):
    raise RuntimeError("expected native Wayland")

window = Gtk.Window(title="devcheck Wayland")
window.set_default_size(360, 240)
button = Gtk.Button(label="Change colour")
window.set_child(button)
css = Gtk.CssProvider()
css.load_from_data(b"""
button { background: #35cc72; color: black; }
button.changed { background: #cf438b; }
""")
Gtk.StyleContext.add_provider_for_display(display, css, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)


def change(*_):
    button.add_css_class("changed")


button.connect("clicked", change)


def dispatch(q):
    if q["version"] != 1 or q["token"] != os.environ["DEV_CHECK_TOKEN"]:
        raise ValueError("invalid handshake")
    if q["op"] == "hello":
        return dict(version=1, capabilities=["get", "invoke"])
    if q["id"] != "colour" or q["op"] not in ("get", "invoke"):
        raise ValueError("unsupported operation")
    if q["op"] == "invoke":
        button.emit("clicked")
    return dict(id="colour", name="Change colour", role="button",
                actions=["invoke"], enabled=True, visible=button.get_mapped(),
                value=button.has_css_class("changed"))


def handle(*_):
    conn, _ = listener.accept()
    with conn:
        conn.settimeout(2)
        q = {}
        try:
            q = json.loads(conn.makefile("rb").readline(65537))
            reply = dict(result=dispatch(q))
        except (ValueError, KeyError, TypeError, OSError) as exc:
            reply = dict(error=str(exc))
        reply.update(version=1, seq=q.get("seq") if isinstance(q, dict) else None)
        conn.sendall(json.dumps(reply).encode() + b"\n")
    return True


window.present()
listener = socket.socket(socket.AF_UNIX)
listener.bind(os.environ["DEV_CHECK_SOCKET"])
listener.listen()
GLib.io_add_watch(listener.fileno(), GLib.IO_IN, handle)
GLib.MainLoop().run()
