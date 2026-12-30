"""Run from crates/rig-verify checkout with rig-verify on PATH after cargo build --examples."""
import json
import os
from pathlib import Path
import signal
import socket
import subprocess
import sys
import time

fixture = sys.argv[1] if len(sys.argv) > 1 else "../../target/debug/demo"

def dc(*args, ok=True):
    r = subprocess.run(["rig-verify", *args], capture_output=True, timeout=20)
    assert (r.returncode == 0) == ok, (args, r.stdout, r.stderr)
    return json.loads(r.stdout)

def until(f):
    end = time.monotonic()+6
    while not f():
        assert time.monotonic() < end
        time.sleep(.025)

def run(*opts):
    return dc("start", "--cli", *opts, "--", "../../target/debug/examples/counter")

def runtime(v):
    m = os.stat(".")
    return Path(f"/tmp/rig-verify-{os.getuid()}-{m.st_dev:x}-{m.st_ino:x}")/v["session"]

def results(v):
    return json.loads(Path(v["report"]).with_name("results.json").read_text())

assert not dc("sessions")
a = run()
b = run("--app","other")
assert len(dc("sessions")) == 2
dc("status", ok=False)
for v in [a,b]:
    path = runtime(v)
    assert path.stat().st_mode & 0o777 == 0o700
    assert (path/"api").stat().st_mode & 0o077 == 0
    with socket.socket(socket.AF_UNIX) as s:
        s.connect(str(path/"api"))
        s.sendall(b'{"op":"hello","seq":9,"token":"wrong","version":1}\n')
        assert json.loads(s.makefile().readline())["error"] == "unauthorized"
    args = ["--session",v["session"]]
    dc("invoke","count",*args)
    assert dc("get","count",*args)["value"] == 1
dc("finish","--session",b["session"])
dc("expect","count","equals","99",ok=False)
dc("expect","count","equals","1")
dc("skip","GPU hardware unavailable")
dc("note","<script>alert(1)</script> password=leaky")
dc("capture","no display",ok=False)
v = dc("finish",ok=False)
assert results(v)["status"] == "failed"
h = Path(v["report"]).read_text()
assert "leaky" not in h and "<script>" not in h and "unavailable" in h and "No screenshot evidence" in h
print("failed",v["report"])
assert not runtime(a).exists() and not runtime(b).exists()
v=run("--idle","1")
until(lambda: not runtime(v).exists())
assert results(v)["status"]=="failed"
v=run()
p=runtime(v)
pid=json.loads((p/"state").read_text())["pid"]
child=int(Path(f"/proc/{pid}/task/{pid}/children").read_text().strip())
os.kill(child,signal.SIGKILL)
until(lambda:not p.exists())
assert results(v)["status"]=="failed"
for sig in (signal.SIGTERM,signal.SIGKILL):
    v=run()
    p=runtime(v)
    pid=json.loads((p/"state").read_text())["pid"]
    os.kill(pid,sig)
    if sig==signal.SIGKILL:
        until(lambda:not Path(f"/proc/{pid}").exists() or ") Z " in Path(f"/proc/{pid}/stat").read_text())
        dc("recover")
    until(lambda:not p.exists())
    assert results(v)["status"]=="failed"
for key in ("version","seq"):
    v=dc("start","--cli","--","/usr/bin/python3","tests/bad.py",key,ok=False)
    assert "wrong protocol" in str(results(v))
def gui():
    return dc("start","--app","covered","--",fixture)
v=gui()
dc("wait","counter.increment","visible","true")
dc("invoke","counter.cover")
assert "covered" in dc("click","counter.increment",ok=False)["error"]
dc("expect","counter.value","equals","0")
dc("capture","Occluded button")
dc("invoke","counter.increment")
dc("expect","counter.value","equals","1")
dc("seek","counter.value","5",ok=False)
dc("finish",ok=False)
print("covered",v["report"])
v=gui()
p=runtime(v)
pid=json.loads((p/"state").read_text())["pid"]
children=[int(x) for x in Path(f"/proc/{pid}/task/{pid}/children").read_text().split()]
niri=[c for c in children if Path(f"/proc/{c}/comm").read_text().strip()=="niri"]
assert len(niri)==1
os.kill(niri[0],signal.SIGTERM)
until(lambda:not p.exists())
assert results(v)["status"]=="failed"
assert not dc("sessions")
print("lifecycle passed")
v=dc("start","--plain","--",fixture)
dc("capture","Plain mapped window")
dc("finish")
assert not runtime(v).exists()
v=dc("start","--cli","--plain","--ready-file","absent-marker","--timeout","1","--","/bin/sleep","10",ok=False)
assert "readiness timeout" in str(results(v))
assert not dc("sessions")
print("plain launch and partial cleanup passed")
