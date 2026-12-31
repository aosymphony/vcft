#!/usr/bin/env python3
"""A STAND-IN Docker Engine that can take in and give away a container, for
the move between two engines: argv = socket, state directory. What it holds is
<dir>/state.json (containers, volumes with their content, networks, images);
each request line goes to <dir>/calls. Control files, empty = not set:
<dir>/fail "<METHOD> <part of the path>" (that call is refused, 500),
<dir>/loses a HostConfig key a new container does not get, <dir>/dies a
container ends when it is started. No engine is asked."""
import hashlib, json, os, socket, sys, threading
from urllib.parse import parse_qs, unquote

sock_path, d = sys.argv[1], sys.argv[2]
lock = threading.Lock()


def load():
    with open(d + "/state.json") as f:
        return json.load(f)


def save(s):
    with open(d + "/state.json.new", "w") as f:
        json.dump(s, f)
    os.rename(d + "/state.json.new", d + "/state.json")


def told(name):
    if not os.path.exists(d + "/" + name):
        return ""
    with open(d + "/" + name) as f:
        return f.read().strip()


def reply(code, obj=None, raw=None):
    b = raw if raw is not None else (b"" if obj is None else json.dumps(obj).encode())
    return b"HTTP/1.1 %d X\r\nContent-Length: %d\r\n\r\n" % (code, len(b)) + b


def find(s, name):
    for n, c in s["containers"].items():
        if name in (n, c["Id"]):
            return n, c
    return None, None


def row(n, c):
    ports = [{"IP": "0.0.0.0", "PublicPort": int(b["HostPort"]), "PrivatePort": int(k.split("/")[0]), "Type": k.split("/")[1]}
             for k, l in (c["HostConfig"].get("PortBindings") or {}).items() for b in l]
    return {"Id": c["Id"], "Names": ["/" + n], "Image": c["Config"]["Image"], "State": c["State"]["Status"], "Ports": ports,
            "Labels": c["Config"].get("Labels"), "Mounts": c["Mounts"]}


def create(s, name, body):
    b = json.loads(body)
    if name in s["containers"]:
        return reply(409, {"message": "the name is taken"})
    host = b.pop("HostConfig")
    nets = (b.pop("NetworkingConfig", None) or {}).get("EndpointsConfig", {})
    host.pop(told("loses"), None)
    i = hashlib.sha256((s["id"] + name).encode()).hexdigest()
    b.setdefault("Hostname", i[:12])
    mounts = [{"Type": "volume", "Name": x.split(":")[0], "Destination": x.split(":")[1]} for x in host.get("Binds") or []]
    for m in mounts:
        if m["Name"] not in s["volumes"]:
            return reply(500, {"message": "no volume " + m["Name"]})
    s["containers"][name] = {"Id": i, "Name": "/" + name, "Image": s["images"][b["Image"]], "State": {"Status": "created", "Running": False, "ExitCode": 0},
                             "Config": b, "HostConfig": host, "NetworkSettings": {"Networks": nets}, "Mounts": mounts}
    save(s)
    return reply(201, {"Id": i})


def container(s, method, p, q, body):
    n, c = find(s, p[1])
    if c is None:
        return reply(404, {"message": "no such container"})
    if method == "DELETE":
        if c["State"]["Running"] and "force" not in q:
            return reply(409, {"message": "it runs"})
        del s["containers"][n]
        save(s)
        return reply(204)
    what = p[2]
    if what == "json":
        return reply(200, c)
    if what == "changes":
        return reply(200, [{"Path": x, "Kind": 1} for x in c.get("wrote", [])])
    if what in ("start", "stop"):
        run = what == "start"
        c["State"] = {"Status": "exited", "Running": False, "ExitCode": 7} if run and told("dies") else {"Status": "running" if run else "exited", "Running": run, "ExitCode": 0}
        save(s)
        return reply(204)
    if what == "update":
        c["HostConfig"].update(json.loads(body))
        save(s)
        return reply(200, {"Warnings": None})
    if what == "archive":
        at = q["path"].rstrip("/")
        m = next(m for m in c["Mounts"] if at in (m["Destination"], m["Destination"].rsplit("/", 1)[0]))
        if method == "GET":
            return reply(200, raw=s["volumes"][m["Name"]]["content"].encode())
        if c["State"]["Running"]:
            return reply(500, {"message": "content put into a container that runs"})
        s["volumes"][m["Name"]]["content"] = body.decode()
        save(s)
        return reply(200)
    return reply(404, {"message": "no such call"})


def image(s, method, p, body):
    if p[1] == "load":
        name, i = body.decode().split(" ")
        s["images"][name] = i
        save(s)
        return reply(200, {"stream": "Loaded"})
    if p[1] in s["images"] and p[-1] == "json":
        return reply(200, {"Id": s["images"][p[1]]})
    if p[1] in s["images"] and p[-1] == "get":
        return reply(200, raw=(p[1] + " " + s["images"][p[1]]).encode())
    return reply(404, {"message": "no such image"})


def held(s, method, p, body):
    kind = p[0]
    if p[1] == "create":
        b = json.loads(body)
        s[kind][b["Name"]] = {"Name": b["Name"], "Driver": b.get("Driver"), "Options": b.get("DriverOpts") or b.get("Options"), "Labels": b.get("Labels"), "IPAM": b.get("IPAM"), "content": ""}
        save(s)
        return reply(201, {"Name": b["Name"]})
    if p[1] not in s[kind]:
        return reply(404, {"message": "no such " + kind[:-1]})
    if method == "DELETE":
        del s[kind][p[1]]
        save(s)
        return reply(204)
    if p[-1] == "connect":
        b = json.loads(body)
        find(s, b["Container"])[1]["NetworkSettings"]["Networks"][p[1]] = b["EndpointConfig"]
        save(s)
        return reply(200)
    return reply(200, s[kind][p[1]])


def answer(method, path, body):
    s = load()
    p, _, q = path.partition("?")
    q = {k: v[0] for k, v in parse_qs(q).items()}
    p = [unquote(x) for x in p.strip("/").split("/")]
    fail = told("fail").split(" ", 1)
    if len(fail) == 2 and method == fail[0] and fail[1] in unquote(path):
        return reply(500, {"message": "refused by the stand-in"})
    if p == ["info"]:
        return reply(200, {"ID": s["id"], "Architecture": "x86_64"})
    if p == ["containers", "json"]:
        return reply(200, [row(n, c) for n, c in s["containers"].items() if "all" in q or c["State"]["Running"]])
    if p == ["containers", "create"]:
        return create(s, q["name"], body)
    if p[0] == "containers":
        return container(s, method, p, q, body)
    if p[0] == "images":
        return image(s, method, p, body)
    if p[0] in ("volumes", "networks"):
        return held(s, method, p, body)
    return reply(404, {"message": "no such call"})


def serve(c):
    try:
        f = c.makefile("rb")
        method, path = f.readline().decode().split(" ")[:2]
        length = 0
        while True:
            h = f.readline().decode().strip()
            if not h:
                break
            if h.lower().startswith("content-length:"):
                length = int(h.split(":")[1])
        body = f.read(length)
        with lock:
            with open(d + "/calls", "a") as l:
                l.write(f"{method} {unquote(path)}\n")
            c.sendall(answer(method, path, body))
    finally:
        c.close()


s = socket.socket(socket.AF_UNIX)
s.bind(sock_path)
s.listen(16)
print("ready", flush=True)
while True:
    c, _ = s.accept()
    threading.Thread(target=serve, args=(c,), daemon=True).start()
