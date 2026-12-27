"""Simultaneous nested Wayland sessions, isolation, compositor loss, and recovery."""
import json
import os
from pathlib import Path
import signal
import socket
import subprocess
import sys
import time

import gi

gi.require_version("GdkPixbuf", "2.0")
from gi.repository import GdkPixbuf

binary = sys.argv[1] if len(sys.argv) > 1 else "devcheck"
GREEN = (53, 204, 114)
PINK = (207, 67, 139)


def dc(*args, ok=True):
    r = subprocess.run([binary, *args], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, timeout=30)
    assert (r.returncode == 0) == ok, (args, r.returncode, r.stdout, r.stderr)
    return json.loads(r.stdout)


def until(pred, timeout=8.0):
    end = time.monotonic() + timeout
    while not pred():
        assert time.monotonic() < end, "timed out waiting for condition"
        time.sleep(0.05)


def runtime(session_id):
    m = os.stat(".")
    return Path(f"/tmp/devcheck-{os.getuid()}-{m.st_dev:x}-{m.st_ino:x}") / session_id


def results(v):
    return json.loads(Path(v["report"]).with_name("results.json").read_text())


def has_color(path, rgb):
    image = GdkPixbuf.Pixbuf.new_from_file(path)
    pixels = image.get_pixels()
    for y in range(64, image.get_height(), 16):
        for x in range(0, image.get_width(), 16):
            i = y * image.get_rowstride() + x * image.get_n_channels()
            if all(abs(a - b) <= 3 for a, b in zip(pixels[i : i + 3], rgb)):
                return True
    return False


def capture_expect(session_id, label, want_rgb, forbid_rgb):
    last_path = None
    for attempt in range(12):
        time.sleep(0.2)
        last_path = dc("capture", f"{label}-{attempt}", "--session", session_id)["file"]
        if has_color(last_path, want_rgb):
            assert not has_color(last_path, forbid_rgb), (
                f"capture {last_path} leaked forbidden color {forbid_rgb}"
            )
            return last_path
    raise RuntimeError(f"missing {label} pixels {want_rgb} in {last_path}")


def child_pids(supervisor_pid):
    text = Path(f"/proc/{supervisor_pid}/task/{supervisor_pid}/children").read_text().strip()
    return [int(x) for x in text.split()] if text else []


def check_client_isolation(supervisor_pid):
    host_niri = os.environ.get("NIRI_SOCKET", "")
    host_wl = os.environ.get("WAYLAND_DISPLAY", "")
    found_app = False
    for pid in child_pids(supervisor_pid):
        comm = Path(f"/proc/{pid}/comm").read_text().strip()
        if "python" in comm:
            found_app = True
            raw = Path(f"/proc/{pid}/environ").read_bytes().split(b"\0")
            env = dict(item.decode("utf-8", "replace").split("=", 1) for item in raw if b"=" in item)
            assert "NIRI_SOCKET" not in env, f"NIRI_SOCKET leaked to app: {env.get('NIRI_SOCKET')}"
            assert "DISPLAY" not in env, f"DISPLAY leaked to app: {env.get('DISPLAY')}"
            assert "DBUS_SESSION_BUS_ADDRESS" not in env, "DBUS leaked to app"
            app_wl = env.get("WAYLAND_DISPLAY", "")
            assert app_wl and app_wl != host_wl and "/wl/wayland-" in app_wl, (
                f"unexpected app WAYLAND_DISPLAY={app_wl} (host={host_wl})"
            )
            if host_niri:
                assert host_niri not in app_wl
    assert found_app, f"did not find python app child under supervisor {supervisor_pid}"


assert not dc("sessions"), "expected no pre-existing sessions"

# 1. Two simultaneous nested Wayland sessions with different visual contents
a = dc("start", "--wayland", "--app", "wl-a", "--", sys.executable, "examples/wayland.py")
b = dc("start", "--wayland", "--app", "wl-b", "--", sys.executable, "examples/wayland.py")
sa, sb = a["session"], b["session"]
try:
    sessions = dc("sessions")
    assert len(sessions) == 2 and sa in sessions and sb in sessions
    # Ambiguous targeting must fail when 2 sessions exist
    dc("status", ok=False)

    for s in (sa, sb):
        p = runtime(s)
        assert p.stat().st_mode & 0o777 == 0o700
        assert (p / "api").stat().st_mode & 0o077 == 0
        with socket.socket(socket.AF_UNIX) as sock:
            sock.connect(str(p / "api"))
            sock.sendall(b'{"op":"hello","seq":9,"token":"wrong","version":1}\n')
            resp = json.loads(sock.makefile().readline())
            assert resp.get("error"), f"expected rejection for wrong token, got {resp}"
        sup_pid = json.loads((p / "state").read_text())["pid"]
        check_client_isolation(sup_pid)
        dc("wait", "colour", "visible", "true", "--session", s)

    # Change ONLY session A to pink; keep session B green
    dc("invoke", "colour", "--session", sa)
    dc("expect", "colour", "equals", "true", "--session", sa)
    dc("expect", "colour", "equals", "false", "--session", sb)

    # Confirm private captures show different contents and no cross-session leakage
    capture_expect(sa, "a-pink", PINK, GREEN)
    capture_expect(sb, "b-green", GREEN, PINK)
except BaseException:
    for s in (sa, sb):
        subprocess.run([binary, "stop", "--session", s], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    raise

ra = dc("finish", "--session", sa)
rb = dc("finish", "--session", sb)
assert results(ra)["status"] == "passed"
assert results(rb)["status"] == "passed"
assert results(ra)["environment"]["display_backend"] == "nested-niri"
assert results(rb)["environment"]["display_backend"] == "nested-niri"
assert not runtime(sa).exists() and not runtime(sb).exists()
assert not dc("sessions")
print("simultaneous sessions & isolation passed")

# 2. Compositor loss (kill nested niri) -> session fails and cleans up
c = dc("start", "--wayland", "--app", "wl-loss", "--", sys.executable, "examples/wayland.py")
sc = c["session"]
pc = runtime(sc)
sup_pid = json.loads((pc / "state").read_text())["pid"]
niri_pids = [pid for pid in child_pids(sup_pid) if Path(f"/proc/{pid}/comm").read_text().strip() == "niri"]
assert len(niri_pids) == 1, f"expected 1 nested niri child, got {niri_pids}"
os.kill(niri_pids[0], signal.SIGTERM)
until(lambda: not pc.exists())
assert results(c)["status"] == "failed"
assert not dc("sessions")
print("compositor loss passed")

# 3. Supervisor SIGKILL -> devcheck recover cleans up and marks failed
d = dc("start", "--wayland", "--app", "wl-recover", "--", sys.executable, "examples/wayland.py")
sd = d["session"]
pd = runtime(sd)
sup_pid = json.loads((pd / "state").read_text())["pid"]
os.kill(sup_pid, signal.SIGKILL)
until(lambda: not Path(f"/proc/{sup_pid}").exists() or ") Z " in Path(f"/proc/{sup_pid}/stat").read_text())
dc("recover")
until(lambda: not pd.exists())
assert results(d)["status"] == "failed"
assert not dc("sessions")
print("supervisor loss and recovery passed")
