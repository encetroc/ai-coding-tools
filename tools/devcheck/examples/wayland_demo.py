"""Native GTK 4 Counter fixture for Wayland regression tests (port of examples/demo.py)."""
import json
import os
import socket
import sys

import gi

gi.require_version("Gdk", "4.0")
gi.require_version("GdkWayland", "4.0")
gi.require_version("Gtk", "4.0")
from gi.repository import Gdk, GdkWayland, Gio, GLib, Gtk

if any(k in os.environ for k in ("DISPLAY", "NIRI_SOCKET", "WAYLAND_SOCKET")):
    raise RuntimeError("unexpected inherited desktop route")


def renderer_info(window):
    renderer = window.get_renderer()
    name = type(renderer).__name__ if renderer is not None else "unknown"
    lower = name.lower()
    if "cairo" in lower or "software" in lower:
        api, cls = "cairo", "software"
    elif "vulkan" in lower:
        api, cls = "vulkan", "hardware"
    elif "gl" in lower or "ngl" in lower:
        api, cls = "opengl", "hardware"
    else:
        api, cls = "unknown", "unknown"
    surface = window.get_surface()
    scale = float(surface.get_scale()) if surface is not None else float(window.get_scale_factor())
    return {
        "name": name,
        "api": api,
        "class": cls,
        "scale": scale,
        "window_size": [window.get_width(), window.get_height()],
        "app_id": "devcheck.counter",
        "toolkit": "GTK4/Wayland",
    }


def widget_bounds(window, widget):
    ok, rect = widget.compute_bounds(window)
    if not ok:
        return [0, 0, 0, 0]
    return [
        round(rect.origin.x, 2),
        round(rect.origin.y, 2),
        round(rect.size.width, 2),
        round(rect.size.height, 2),
    ]


def is_occluded(window, widget, bounds):
    if bounds[2] <= 0 or bounds[3] <= 0:
        return True
    cx = bounds[0] + bounds[2] / 2.0
    cy = bounds[1] + bounds[3] / 2.0
    picked = window.pick(cx, cy, Gtk.PickFlags.DEFAULT)
    while picked is not None:
        if picked is widget:
            return False
        picked = picked.get_parent()
    return True


app = Gtk.Application(
    application_id="devcheck.counter",
    flags=Gio.ApplicationFlags.NON_UNIQUE,
)
GLib.set_prgname("devcheck.counter")


def on_activate(application):
    display = Gdk.Display.get_default()
    if not isinstance(display, GdkWayland.WaylandDisplay):
        raise RuntimeError("expected native Wayland")

    css = Gtk.CssProvider()
    css.load_from_data(b"""
    window { background: #182936; color: white; }
    button.increment { background: #54e1b5; color: #102028; font-weight: bold; }
    label.cover { background: #ffb766; color: #102028; font-weight: bold; }
    label.count { font-size: 32px; font-weight: bold; }
    """)
    Gtk.StyleContext.add_provider_for_display(
        display, css, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION
    )

    window = Gtk.ApplicationWindow(application=application, title="Counter")
    window.set_default_size(420, 440)

    state = {"value": 0, "step": "1", "revision": 0, "timeline": 20, "moved": False}

    outer = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
    outer.set_margin_top(16)
    outer.set_margin_bottom(16)
    outer.set_margin_start(16)
    outer.set_margin_end(16)
    window.set_child(outer)

    header = Gtk.Label(label="COUNTER / SESSION")
    outer.append(header)

    count = Gtk.Label(label="0")
    count.add_css_class("count")
    outer.append(count)

    overlay = Gtk.Overlay()
    button = Gtk.Button(label="Inc" if "--clipped" in sys.argv else "Increment")
    button.add_css_class("increment")
    button.set_size_request(40 if "--clipped" in sys.argv else 220, 44)
    overlay.set_child(button)

    cover_label = Gtk.Label(label="Covered")
    cover_label.add_css_class("cover")
    cover_label.set_hexpand(True)
    cover_label.set_vexpand(True)
    cover_label.set_visible(False)
    overlay.add_overlay(cover_label)
    outer.append(overlay)

    step_label = Gtk.Label(label="Step (1-99)")
    outer.append(step_label)

    entry = Gtk.Entry()
    entry.set_text("1")
    outer.append(entry)

    toggle = Gtk.CheckButton(label="Pinned")
    outer.append(toggle)

    timeline = Gtk.Scale.new_with_range(Gtk.Orientation.HORIZONTAL, 0, 100, 1)
    timeline.set_value(20)
    outer.append(timeline)

    move_btn = Gtk.Button(label="Move")
    outer.append(move_btn)

    cover_btn = Gtk.Button(label="Cover")
    outer.append(cover_btn)

    def increment(*_):
        txt = entry.get_text()
        if txt.isdigit() and 1 <= int(txt) <= 99:
            state["value"] += int(txt)
            state["revision"] += 1
            count.set_label(str(state["value"]))

    def move(*_):
        state["moved"] = not state["moved"]
        outer.set_margin_top(64 if state["moved"] else 16)
        outer.set_margin_start(48 if state["moved"] else 16)

    def cover(*_):
        cover_label.set_visible(True)

    button.connect("clicked", increment)
    move_btn.connect("clicked", move)
    cover_btn.connect("clicked", cover)
    timeline.connect("value-changed", lambda s: state.__setitem__("timeline", int(round(s.get_value()))))

    controls = {
        "counter": (window, "window", "Counter", []),
        "counter.increment": (button, "button", "Increment", ["click", "invoke"]),
        "counter.value": (count, "label", "Count", []),
        "counter.step": (entry, "textbox", "Step", ["set", "text"]),
        "counter.pin": (toggle, "checkbox", "Pinned", ["select"]),
        "counter.timeline": (timeline, "slider", "Position", ["seek"]),
        "counter.move": (move_btn, "button", "Move", ["invoke"]),
        "counter.cover": (cover_btn, "button", "Cover", ["invoke"]),
    }

    def node(key):
        if key not in controls:
            return {"id": key, "state": "absent"}
        w, role, name, actions = controls[key]
        bounds = widget_bounds(window, w)
        n = dict(
            id=key,
            parent=None if w is window else "counter",
            name=name,
            role=role,
            actions=actions,
            visible=bool(w.get_mapped()),
            focused=bool(w.has_focus()),
            selected=bool(w is toggle and toggle.get_active()),
            enabled=bool(w.get_sensitive()),
            window="devcheck.counter",
            bounds=bounds,
            occluded=False if w is window else is_occluded(window, w, bounds),
        )
        if w is button:
            n["revision"] = state["revision"]
        elif w is count:
            n["value"] = state["value"]
        elif w is entry:
            n.update(value=entry.get_text(), range=[1, 99])
        elif w is timeline:
            n.update(value=int(round(timeline.get_value())), range=[0, 100])
        return n

    def dispatch(q):
        if q["token"] != os.environ["DEV_CHECK_TOKEN"]:
            raise ValueError("unauthorized")
        if q["version"] != 1:
            raise ValueError("unsupported version")
        op, key, v = q["op"], q["id"], q["value"]
        if op == "hello":
            return dict(
                version=1,
                renderer=renderer_info(window),
                capabilities=["inspect", "get", "invoke", "set", "text", "select", "seek"],
            )
        if op == "inspect":
            return [node(k) for k in controls if not key or k == key or k.startswith(key + ".")]
        n = node(key)
        if op == "get":
            return n
        if op not in n.get("actions", []) or op == "click":
            raise ValueError("unsupported")
        if op == "invoke":
            controls[key][0].emit("clicked")
        elif op in ("set", "text") and str(v).isdigit() and 1 <= int(v) <= 99:
            entry.set_text(str(v))
        elif op == "select" and type(v) is bool:
            toggle.set_active(v)
        elif op == "seek" and type(v) is int and 0 <= v <= 100:
            timeline.set_value(v)
        else:
            raise ValueError("invalid value")
        return node(key)

    window.present()

    if os.getenv("DEV_CHECK_SOCKET") and os.getenv("DEV_CHECK_TOKEN"):
        os.umask(0o077)
        listener = socket.socket(socket.AF_UNIX)
        listener.bind(os.environ["DEV_CHECK_SOCKET"])
        listener.listen()

        def handle(*_):
            conn, _ = listener.accept()
            with conn:
                conn.settimeout(2)
                q = {}
                try:
                    raw = conn.makefile("rb").readline(65537)
                    if len(raw) > 65536 or not raw.endswith(b"\n"):
                        raise ValueError("invalid frame")
                    q = json.loads(raw)
                    reply = {"result": dispatch(q)}
                except (ValueError, KeyError, TypeError, OSError) as exc:
                    reply = {"error": str(exc)}
                reply.update(version=1, seq=q.get("seq") if isinstance(q, dict) else None)
                try:
                    conn.sendall(json.dumps(reply).encode() + b"\n")
                except OSError:
                    pass
            return True

        GLib.io_add_watch(listener.fileno(), GLib.IO_IN, handle)


app.connect("activate", on_activate)
sys.exit(app.run([]))
