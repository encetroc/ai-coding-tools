"""Validate the real captures and regenerate without a display or browser."""
from pathlib import Path
import base64, json, subprocess, sys
from html.parser import HTMLParser

class Offline(HTMLParser):
    def handle_starttag(self, tag, attrs):
        assert tag not in ("script", "iframe", "link", "object")
        for key, value in attrs:
            if key in ("src", "href"):
                assert value.startswith("data:image/png;base64,")
            assert not key.startswith("on")

def check(p):
    data = json.loads((p/"results.json").read_text())
    html = (p/"report.html").read_text()
    Offline().feed(html)
    assert data["status"] in html and data["manual_acceptance"]=="pending"
    assert html.count("<li>") >= len(data["plan"].get("manual",[]))
    assert "Manual acceptance pending" in html and " checked" not in html
    assert "url(" not in html and "default-src 'none'" in html
    for event in data["steps"]:
        assert event["kind"] in html
        for name in event.get("comparison",[]) + ([event["image"]] if "image" in event else []):
            assert base64.b64encode((p/name).read_bytes()).decode() in html
    return data

def dc(*args,code=0):
    r=subprocess.run(["rig-verify",*args],capture_output=True)
    assert r.returncode==code, r.stdout
    return Path(json.loads(r.stdout)["report"]).parent

p=Path(sys.argv[1]).parent
data=check(p)
assert data["status"]=="passed"
images=[p/e["image"] for e in data["steps"] if "image" in e]
assert len(images)==3
old=(p/"report.html").read_bytes()
dc("report",p)
assert (p/"report.html").read_bytes()==old
r=dc("compare",*images[:2],"--app","regression","--region","0,0,700,400",code=1)
assert check(r)["steps"][0]["actual"]["changed"]>0
print("regression",r/"report.html")
v=dc("run","--previous",p,"--max-ms","5000","--contains","generated.txt","verified","--","python3","examples/generate.py")
assert any(e["status"]=="measurement" for e in check(v)["steps"])
print("cli",v/"report.html")

# Same application state, deliberately clipped control. Compare the button area only.
fixture = sys.argv[2] if len(sys.argv) > 2 else "../../target/debug/demo"
subprocess.run(["rig-verify","start","--app","layout","--",fixture,"--clipped"],check=True)
try:
    subprocess.run(["rig-verify","wait","counter.increment","visible","true"],check=True)
    subprocess.run(["rig-verify","expect","counter.value","equals","0"],check=True)
    subprocess.run(["rig-verify","capture","Clipped increment label"],check=True)
finally:
    clipped=dc("finish")
new_image=next(clipped.glob("*.png"))
visual=dc("compare",images[0],new_image,"--region","0,100,700,120","--ratio","0.001","--app","layout-regression",code=1)
assert check(visual)["steps"][0]["actual"]["ratio"]>.001
print("layout regression",visual/"report.html")
