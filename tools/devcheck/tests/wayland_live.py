"""Run from tools/devcheck inside a real Wayland session with niri installed."""
import json
from pathlib import Path
import subprocess
import sys
import time

import gi

gi.require_version("GdkPixbuf", "2.0")
from gi.repository import GdkPixbuf

binary = sys.argv[1] if len(sys.argv) > 1 else "devcheck"


def run(*args):
    out = subprocess.run([binary, *args], stdout=subprocess.PIPE, text=True, timeout=30)
    if out.returncode:
        raise RuntimeError(out.stdout)
    return json.loads(out.stdout)


def capture(label, rgb):
    for attempt in range(10):
        time.sleep(0.2)
        path = run("capture", f"{label}-{attempt}", "--session", session)["file"]
        image = GdkPixbuf.Pixbuf.new_from_file(path)
        pixels = image.get_pixels()
        for y in range(0, image.get_height(), 16):
            for x in range(0, image.get_width(), 16):
                i = y * image.get_rowstride() + x * image.get_n_channels()
                if all(abs(a-b) <= 3 for a, b in zip(pixels[i:i+3], rgb)):
                    return
    raise RuntimeError(f"missing {label} pixels in {path}")


run("doctor", "--wayland")
session = run("start", "--wayland", "--app", "wayland-smoke", "--",
              sys.executable, "examples/wayland.py")["session"]
try:
    run("wait", "colour", "visible", "true", "--session", session)
    capture("green", (53, 204, 114))
    run("invoke", "colour", "--session", session)
    run("expect", "colour", "equals", "true", "--session", session)
    capture("pink", (207, 67, 139))
except BaseException:
    run("stop", "--session", session)
    raise
result = run("finish", "--session", session)
data = json.loads(Path(result["report"]).with_name("results.json").read_text())
assert data["environment"]["display_backend"] == "nested-niri"
assert data["status"] == "passed"
assert session not in run("sessions")
print(result["report"])
