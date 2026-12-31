#!/usr/bin/env python3
"""A STAND-IN Docker Engine for the vcft scenarios: the Engine API's answers
on a unix socket (argv[1]), its containers held in memory (web running, job
exited), every request line appended to argv[2]. No engine is asked. A case
changes the list while it runs: <argv[2]>.list holds {name: [state, status]};
while <argv[2]>.down is there every answer is 500. <argv[2]>.events, where it
is there, is the engine's event stream: a line a case appends goes to whoever
reads it; <argv[2]>.cut ends the streams that are open, once."""
import json, os, socket, sys, threading, time

sock_path, log_path = sys.argv[1], sys.argv[2]
state = {"web": "running", "job": "exited"}
image = {"web": "nginx:1.27", "job": "alpine:3"}
lock = threading.Lock()


def frame(stream, text):
    b = text.encode()
    return bytes([stream, 0, 0, 0]) + len(b).to_bytes(4, "big") + b


def answer(method, path):
    def ok(obj):
        b = json.dumps(obj).encode()
        return b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: %d\r\n\r\n" % len(b) + b
    p = path.split("?")[0].strip("/").split("/")
    if os.path.exists(log_path + ".down"):
        return b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\n\r\n"
    if method == "GET" and p == ["containers", "json"] and os.path.exists(log_path + ".list"):
        with open(log_path + ".list") as f:
            rows = json.load(f)
        return ok([{"Id": n * 6, "Names": ["/" + n], "Image": "nginx:1.27", "State": s, "Status": t, "Created": 1764000000, "Command": "run", "Ports": [], "Labels": {}, "NetworkSettings": {"Networks": {}}} for n, (s, t) in rows.items()])
    if method == "GET" and p == ["version"]:
        return ok({"Platform": {"Name": "Docker Engine - Community"}, "Version": "27.3.1", "ApiVersion": "1.47", "Os": "linux", "Arch": "amd64"})
    if method == "GET" and p == ["containers", "json"]:
        return ok([{"Id": n * 6, "Names": ["/" + n], "Image": image[n], "State": s, "Status": s, "Created": 1764000000, "Command": "run", "Ports": [], "Labels": {"tier": n}, "NetworkSettings": {"Networks": {"bridge": {}}}} for n, s in state.items()])
    if method == "GET" and p == ["images", "json"]:
        return ok([{"Id": "sha256:" + "1" * 64, "RepoTags": ["nginx:1.27"], "RepoDigests": [], "Size": 187000000, "Created": 1763000000, "Containers": 1}])
    if len(p) >= 3 and p[0] == "containers" and p[1] in state:
        n = p[1]
        if method == "GET" and p[2] == "json":
            return ok({"Id": n * 6, "Name": "/" + n, "Config": {"Tty": False, "Image": image[n], "Labels": {"tier": n}}, "State": {"Status": state[n], "Running": state[n] == "running"}})
        if method == "POST" and p[2] in ("start", "restart"):
            state[n] = "running"
            return b"HTTP/1.1 204 No Content\r\n\r\n"
        if method == "POST" and p[2] in ("stop", "kill"):
            state[n] = "exited"
            return b"HTTP/1.1 204 No Content\r\n\r\n"
        if method == "GET" and p[2] == "logs":
            b = frame(1, "line one\n") + frame(2, "a warning\n")
            return b"HTTP/1.1 200 OK\r\nContent-Length: %d\r\n\r\n" % len(b) + b
        if method == "POST" and p[2] == "exec":
            return ok({"Id": "e1"})
    if method == "POST" and p == ["exec", "e1", "start"]:
        return b"HTTP/1.1 101 UPGRADED\r\nConnection: Upgrade\r\nUpgrade: tcp\r\n\r\n" + frame(1, "hello from web\n")
    if method == "GET" and p == ["exec", "e1", "json"]:
        return ok({"Running": False, "ExitCode": 0})
    b = b'{"message":"no such container"}'
    return b"HTTP/1.1 404 Not Found\r\nContent-Length: %d\r\n\r\n" % len(b) + b


def stream(c, path):
    """GET /events: what is appended from now on, or everything since `since`."""
    since = [int(x[6:]) for x in path.split("?", 1)[-1].split("&") if x.startswith("since=")]
    c.sendall(b"HTTP/1.1 200 OK\r\nDate: " + time.strftime("%a, %d %b %Y %H:%M:%S GMT", time.gmtime()).encode() + b"\r\nTransfer-Encoding: chunked\r\n\r\n")
    with open(log_path + ".events") as f:
        if not since:
            f.seek(0, 2)
        while not os.path.exists(log_path + ".down"):
            if os.path.exists(log_path + ".cut"):
                os.rename(log_path + ".cut", log_path + ".was-cut")
                return
            line = f.readline()
            if not line:
                time.sleep(0.02)
            elif not since or json.loads(line)["time"] >= since[0]:
                b = line.encode()
                c.sendall(b"%x\r\n" % len(b) + b + b"\r\n")


def serve(c):
    try:
        f = c.makefile("rb")
        line = f.readline().decode().strip()
        length = 0
        while True:
            h = f.readline().decode().strip()
            if not h:
                break
            if h.lower().startswith("content-length:"):
                length = int(h.split(":")[1])
        f.read(length)
        method, path = line.split(" ")[:2]
        with lock:
            with open(log_path, "a") as l:
                l.write(f"{method} {path}\n")
            follows = path.startswith("/events") and os.path.exists(log_path + ".events") and not os.path.exists(log_path + ".down")
            if not follows:
                c.sendall(answer(method, path))
        if follows:
            stream(c, path)
    finally:
        c.close()


if os.path.exists(sock_path):
    os.unlink(sock_path)
s = socket.socket(socket.AF_UNIX)
s.bind(sock_path)
s.listen(16)
open(log_path, "a").close()
while True:
    c, _ = s.accept()
    threading.Thread(target=serve, args=(c,), daemon=True).start()
