"""Tk fixture. Normal launches have no verification listener."""
import json
import os
import socket
import sys
import tkinter as tk

root = tk.Tk()
root.title("Counter")
root.geometry("420x390+100+80")
root.configure(bg="#182936")
value = tk.IntVar(value=0)
step = tk.StringVar(value="1")
selected = tk.BooleanVar()
revision = 0


def increment():
    global revision
    if step.get().isdigit() and 1 <= int(step.get()) <= 99:
        value.set(value.get() + int(step.get()))
        revision += 1


def move():
    root.geometry("+480+180")


def cover():
    overlay.place(in_=button, relwidth=1, relheight=1)
    overlay.lift()


def draw(pos):
    timeline.delete("all")
    timeline.create_line(10, 15, 310, 15, fill="#76929d", width=4)
    x = 10 + 3 * pos
    timeline.create_oval(x-7, 8, x+7, 22, fill="#54e1b5")
    timeline.pos = pos


def label(text):
    return tk.Label(root, text=text, bg="#182936", fg="white", font="fixed 12")


label("COUNTER    /    SESSION").pack(pady=12)
count = label("")
count.configure(textvariable=value, font="fixed 32 bold")
count.pack()
button = tk.Button(root, text="Increment", command=increment, bg="#54e1b5", width=24)
if "--clipped" in sys.argv:
    button.configure(width=3)
button.pack(pady=8)
overlay = tk.Label(root, text="Covered", bg="#ffb766")
label("Step (1–99)").pack()
entry = tk.Entry(root, textvariable=step, justify="center")
entry.pack()
toggle = tk.Checkbutton(root, text="Pinned", variable=selected)
toggle.pack(pady=6)
timeline = tk.Canvas(root, width=320, height=30, bg="#182936", highlightthickness=0)
timeline.pack()
timeline.bind("<Button-1>", lambda e: draw(max(0, min(100, (e.x-10)//3))))
draw(20)
move_btn = tk.Button(root, text="Move", command=move)
move_btn.pack()
cover_btn = tk.Button(root, text="Cover", command=cover)
cover_btn.pack()
controls = {
    "counter": (root, "window", "Counter", []),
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
    n = dict(id=key, parent=None if w is root else "counter", name=name,
             role=role, actions=actions, visible=bool(w.winfo_viewable()),
             focused=root.focus_get() is w, selected=w is toggle and selected.get(),
             enabled=True, window=w.winfo_id(), bounds=[w.winfo_rootx(),
             w.winfo_rooty(), w.winfo_width(), w.winfo_height()])
    if w is button:
        n["revision"] = revision
    elif w is count:
        n["value"] = value.get()
    elif w is entry:
        n.update(value=step.get(), range=[1, 99])
    elif w is timeline:
        n.update(value=w.pos, range=[0, 100])
    return n


def dispatch(q):
    if q["token"] != os.environ["DEV_CHECK_TOKEN"]:
        raise ValueError("unauthorized")
    if q["version"] != 1:
        raise ValueError("unsupported version")
    op, key, v = q["op"], q["id"], q["value"]
    if op == "hello":
        return dict(version=1, renderer="software (Tk/Xvfb)",
                    capabilities=["inspect", "get", "invoke", "set", "text", "select", "seek"])
    if op == "inspect":
        return [node(k) for k in controls if not key or k == key or k.startswith(key+".")]
    n = node(key)
    if op == "get":
        return n
    if op not in n.get("actions", []) or op == "click":
        raise ValueError("unsupported")
    if op == "invoke":
        controls[key][0].invoke()
    elif op in ("set", "text") and str(v).isdigit() and 1 <= int(v) <= 99:
        step.set(str(v))
    elif op == "select" and type(v) is bool:
        selected.set(v)
    elif op == "seek" and type(v) is int and 0 <= v <= 100:
        draw(v)
    else:
        raise ValueError("invalid value")
    root.update_idletasks()
    return node(key)


def handle(sock, mask):
    conn, _ = sock.accept()
    with conn:
        conn.settimeout(2)
        q = {}
        try:
            frame = conn.makefile("rb").readline(65537)
            if len(frame) > 65536 or not frame.endswith(b"\n"):
                raise ValueError("invalid frame")
            q = json.loads(frame)
            reply = {"result": dispatch(q)}
        except (ValueError, KeyError, TypeError, OSError) as exc:
            reply = {"error": str(exc)}
        reply.update(version=1, seq=q.get("seq") if isinstance(q, dict) else None)
        try:
            conn.sendall(json.dumps(reply).encode()+b"\n")
        except OSError:
            pass


if os.getenv("DEV_CHECK_SOCKET") and os.getenv("DEV_CHECK_TOKEN"):
    os.umask(0o077)
    listener = socket.socket(socket.AF_UNIX)
    listener.bind(os.environ["DEV_CHECK_SOCKET"])
    listener.listen()
    root.createfilehandler(listener, tk.READABLE, handle)
root.mainloop()
