"""Native Wayland regression suite using the egui fixture."""
import json
import os
from pathlib import Path
import subprocess
import sys

binary = sys.argv[1] if len(sys.argv) > 1 else "rig-verify"
fixture = str(Path(sys.argv[2] if len(sys.argv) > 2 else "../target/debug/egui-demo").resolve())


def dc(*args, ok=True, env=None):
    r = subprocess.run(
        [binary, *args],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        timeout=30,
        env=env,
    )
    assert (r.returncode == 0) == ok, (args, r.returncode, r.stdout, r.stderr)
    return json.loads(r.stdout)


def results(v):
    return json.loads(Path(v["report"]).with_name("results.json").read_text())


# 0. Verify doctor reports private virtual pointer + output info + host_renderer
doc = dc("doctor", "--wayland", "--json")
assert doc["checks"]["wayland"] == "verified"
assert "zwlr_virtual_pointer_v1" in doc["input"], doc["input"]
assert doc["output"]["compositor"] == "niri"
assert doc["output"]["logical"]["width"] > 0
assert doc["host_renderer"]["api"] == "vulkan" and doc["host_renderer"]["devices"], doc["host_renderer"]
print("doctor input, output & host_renderer verified:", doc["input"], doc["output"]["logical"])

# 1. Real clicks, keyboard, move, set, text, select, seek, capture
v = dc("start", "--wayland", "--app", "demo-wl", "--plan", "examples/plan.json", "--", fixture)
try:
    dc("wait", "counter.increment", "visible", "true")
    inspected = dc("inspect")
    assert any(n["id"] == "counter.increment" for n in inspected)
    dc("capture", "Initial state")
    dc("click", "counter.increment")
    dc("expect", "counter.value", "equals", "1", "--criterion", "first")
    dc("key", "space")
    dc("wait", "counter.value", "equals", "2")
    dc("key", "Return")
    dc("wait", "counter.value", "equals", "3")
    dc("set", "counter.step", "5")
    dc("invoke", "counter.increment")
    dc("expect", "counter.value", "equals", "8", "--criterion", "step")
    dc("capture", "After changing the step")
    dc("note", "The updated count is readable at this window size.")
    dc("invoke", "counter.move")
    dc("click", "counter.increment")
    dc("wait", "counter.value", "equals", "13")
    dc("text", "counter.step", "3")
    dc("select", "counter.pin", "true")
    dc("expect", "counter.pin", "selected", "true")
    dc("seek", "counter.timeline", "80")
    dc("expect", "counter.timeline", "equals", "80")
    dc("capture", "Moved window and custom position")
except BaseException:
    subprocess.run([binary, "stop"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    raise
fin = dc("finish")
hw = results(fin)
assert hw["status"] == "passed"
assert hw["environment"]["display_backend"] == "nested-niri"
assert hw["environment"]["output"]["compositor"] == "niri"
assert hw["renderer"]["toolkit"] == "egui/Wayland"
assert hw["renderer"]["app_id"] == "devcheck.counter"
assert hw["renderer"]["class"] == "hardware", f"expected hardware renderer, got {hw['renderer']}"
print("demo.sh port passed (hardware):", hw["renderer"], "metrics:", hw["metrics"])

# 2. Occlusion & negative cases
v2 = dc("start", "--wayland", "--app", "covered-wl", "--", fixture)
try:
    dc("wait", "counter.increment", "visible", "true")
    dc("invoke", "counter.cover")
    err = dc("click", "counter.increment", ok=False)
    assert "covered" in err["error"], err
    dc("expect", "counter.value", "equals", "0")
    dc("capture", "Occluded button")
    dc("invoke", "counter.increment")
    dc("expect", "counter.value", "equals", "1")
    dc("seek", "counter.value", "5", ok=False)
except BaseException:
    subprocess.run([binary, "stop"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    raise
fin2 = dc("finish", ok=False)
assert results(fin2)["status"] == "failed"
print("occlusion & negative cases passed")

# 3. Plain launch on Wayland
v3 = dc("start", "--wayland", "--plain", "--", fixture)
try:
    dc("capture", "Plain mapped window")
except BaseException:
    subprocess.run([binary, "stop"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    raise
fin3 = dc("finish")
assert results(fin3)["status"] == "passed"
print("plain launch passed")

# 4. Software renderer separation (LIBGL_ALWAYS_SOFTWARE=1 on child only)
v4 = dc("start", "--wayland", "--app", "demo-wl-sw", "--", "/usr/bin/env", "LIBGL_ALWAYS_SOFTWARE=1", fixture)
try:
    dc("wait", "counter.increment", "visible", "true")
    dc("click", "counter.increment")
    dc("expect", "counter.value", "equals", "1")
    dc("capture", "Software renderer")
except BaseException:
    subprocess.run([binary, "stop"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    raise
fin4 = dc("finish")
sw = results(fin4)
assert sw["status"] == "passed"
assert sw["renderer"]["class"] == "software", f"expected software renderer, got {sw['renderer']}"
print("software renderer separation passed:", sw["renderer"], "metrics:", sw["metrics"])
assert not dc("sessions")
