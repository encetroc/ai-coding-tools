"""Run from crates/rig-verify inside a real Wayland session with niri installed."""
import json
from pathlib import Path
import struct
import subprocess
import sys
import time
import zlib

binary = sys.argv[1] if len(sys.argv) > 1 else "rig-verify"
fixture = str(Path(sys.argv[2] if len(sys.argv) > 2 else "../../target/debug/demo").resolve())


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


def run(*args):
    out = subprocess.run([binary, *args], stdout=subprocess.PIPE, text=True, timeout=30)
    if out.returncode:
        raise RuntimeError(out.stdout)
    return json.loads(out.stdout)


def capture(label, rgb):
    for attempt in range(10):
        time.sleep(0.2)
        path = run("capture", f"{label}-{attempt}", "--session", session)["file"]
        w, h, bpp, pixels = read_png_rgb(path)
        stride = w * bpp
        for y in range(0, h, 16):
            for x in range(0, w, 16):
                i = y * stride + x * bpp
                if all(abs(a - b) <= 3 for a, b in zip(pixels[i : i + 3], rgb)):
                    return
    raise RuntimeError(f"missing {label} pixels in {path}")


run("doctor", "--wayland", "--json")
session = run(
    "start", "--wayland", "--app", "wayland-smoke", "--", fixture, "--colour"
)["session"]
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
