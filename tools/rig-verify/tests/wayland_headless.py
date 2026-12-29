"""Headless Wayland (labwc) live test: zero parent display, screencopy, click, keyboard, occlusion."""
import json
import os
from pathlib import Path
import subprocess
import sys

binary = sys.argv[1] if len(sys.argv) > 1 else "rig-verify"
fixture = str(Path(sys.argv[2] if len(sys.argv) > 2 else "../target/debug/egui-demo").resolve())
clean_env = {k: v for k, v in os.environ.items() if k not in ("WAYLAND_DISPLAY", "NIRI_SOCKET", "DISPLAY")}


def dc(*args, ok=True):
    r = subprocess.run(
        [binary, *args],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        timeout=30,
        env=clean_env,
    )
    assert (r.returncode == 0) == ok, (args, r.returncode, r.stdout, r.stderr)
    return json.loads(r.stdout)


doc = dc("doctor", "--headless", "--json")
assert doc["checks"]["headless"] == "verified"
assert doc["headless_capture"] == "decoded PNG"
assert doc["output"]["headless_supported"] is True

dc("start", "--headless", "--app", "headless-demo", "--", fixture)
try:
    dc("wait", "counter.increment", "visible", "true")
    dc("capture", "Headless initial")
    dc("click", "counter.increment")
    dc("expect", "counter.value", "equals", "1")
    dc("key", "space")
    dc("wait", "counter.value", "equals", "2")
    dc("key", "Return")
    dc("wait", "counter.value", "equals", "3")
    dc("invoke", "counter.cover")
    err = dc("click", "counter.increment", ok=False)
    assert "covered" in err["error"], err
    dc("expect", "counter.value", "equals", "3")
    dc("capture", "Headless covered")
except BaseException:
    subprocess.run([binary, "stop"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env=clean_env)
    raise
fin = dc("finish", ok=False)
data = json.loads(Path(fin["report"]).with_name("results.json").read_text())
assert data["environment"]["display_backend"] == "headless-labwc"
assert data["environment"]["output"]["headless_supported"] is True
assert data["renderer"]["toolkit"] == "egui/Wayland"
assert not dc("sessions")
print("headless labwc live suite passed:", data["renderer"], data["environment"]["output"])
