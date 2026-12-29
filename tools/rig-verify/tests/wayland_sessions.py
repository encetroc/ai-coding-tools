"""Simultaneous nested Wayland sessions, isolation, compositor loss, and recovery."""
import json
import os
from pathlib import Path
import signal
import socket
import struct
import subprocess
import sys
import time
import zlib

binary = sys.argv[1] if len(sys.argv) > 1 else "rig-verify"
fixture = str(Path(sys.argv[2] if len(sys.argv) > 2 else "../target/debug/egui-demo").resolve())
GREEN = (53, 204, 114)
PINK = (207, 67, 139)


def read_png_rgb(path):
    raw = Path(path).read_bytes()
    assert raw[:8] == b"\x89PNG\r\n\x1a\n"
    pos = 8
    idat = bytearray()
    w = h = color_type = 0
    while pos < len(raw):
        length = struct.unpack(">I", raw[pos : pos + 4])[0]
        ctype = raw[pos + 4 : pos + 8]
        chunk = raw[pos + 8 : pos + 8 + length]
        pos += 12 + length
        if ctype == b"IHDR":
            w, h, bit_depth, color_type, _, _, _ = struct.unpack(">IIBBBBB", chunk)
            assert bit_depth == 8 and color_type in (2, 6), (bit_depth, color_type)
        elif ctype == b"IDAT":
            idat.extend(chunk)
        elif ctype == b"IEND":
            break
    bpp = 3 if color_type == 2 else 4
    stride = w * bpp
    data = zlib.decompress(bytes(idat))
    out = bytearray(h * stride)
    prev = bytes(stride)
    idx = 0
    for y in range(h):
        ftype = data[idx]
        idx += 1
        row = bytearray(data[idx : idx + stride])
        idx += stride
        if ftype == 1:
            for i in range(bpp, stride):
                row[i] = (row[i] + row[i - bpp]) & 0xFF
        elif ftype == 2:
            for i in range(stride):
                row[i] = (row[i] + prev[i]) & 0xFF
        elif ftype == 3:
            for i in range(stride):
                a = row[i - bpp] if i >= bpp else 0
                row[i] = (row[i] + ((a + prev[i]) >> 1)) & 0xFF
        elif ftype == 4:
            for i in range(stride):
                a = row[i - bpp] if i >= bpp else 0
                b = prev[i]
                c = prev[i - bpp] if i >= bpp else 0
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pr = a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
                row[i] = (row[i] + pr) & 0xFF
        out[y * stride : (y + 1) * stride] = row
        prev = bytes(row)
    return w, h, bpp, out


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
    return Path(f"/tmp/rig-verify-{os.getuid()}-{m.st_dev:x}-{m.st_ino:x}") / session_id


def results(v):
    return json.loads(Path(v["report"]).with_name("results.json").read_text())


def has_color(path, rgb):
    w, h, bpp, pixels = read_png_rgb(path)
    stride = w * bpp
    for y in range(64, h, 16):
        for x in range(0, w, 16):
            i = y * stride + x * bpp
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
        if "egui-demo" in comm:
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
    assert found_app, f"did not find egui-demo child under supervisor {supervisor_pid}"


assert not dc("sessions"), "expected no pre-existing sessions"

# 1. Two simultaneous nested Wayland sessions with different visual contents
a = dc("start", "--wayland", "--app", "wl-a", "--", fixture, "--colour")
b = dc("start", "--wayland", "--app", "wl-b", "--", fixture, "--colour")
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
c = dc("start", "--wayland", "--app", "wl-loss", "--", fixture, "--colour")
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
d = dc("start", "--wayland", "--app", "wl-recover", "--", fixture, "--colour")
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
