#!/usr/bin/env python3
"""A stand-in of two engines of system containers and of their snapshots:
`incus <socket>` answers Incus's API on a unix socket, `proxmox <port file>`
Proxmox VE's on a port of its own. One container each: web1 (Incus) and 200,
name ct200, on node pve (Proxmox); both run. Every changing call is written
to calls beside the socket or the port file; `full` there makes a snapshot
fail as a storage without snapshots does."""
import http.server, json, os, socketserver, sys, urllib.parse

mode, place = sys.argv[1], sys.argv[2]
here = os.path.dirname(os.path.abspath(place))
snaps, tasks, made = {}, {}, {}


class H(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *a):
        pass

    def address_string(self):
        return "stand-in"

    def answer(self, v, code=200):
        b = json.dumps(v).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(b)))
        self.end_headers()
        self.wfile.write(b)

    def go(self):
        n = int(self.headers.get("Content-Length") or 0)
        body = self.rfile.read(n).decode() if n else ""
        path = urllib.parse.unquote(self.path.split("?")[0])
        if self.command != "GET":
            with open(os.path.join(here, "calls"), "a") as f:
                f.write(f"{self.command} {path} {body}\n")
        (self.incus if mode == "incus" else self.proxmox)(path, body)

    do_GET = do_POST = do_PUT = do_DELETE = go

    # what an act answers: a task that ends well, or as the storage says
    def why(self):
        return "storage does not support snapshots" if os.path.exists(os.path.join(here, "full")) else ""

    def incus(self, path, body):
        ok = lambda m: self.answer({"type": "sync", "status": "Success", "status_code": 200, "error": "", "metadata": m})
        w = path.strip("/").split("/")
        one = {"name": "web1", "type": "container", "status": "Running", "project": "default", "config": {"image.description": "Debian"}, "state": {"pid": 7}}
        if w == ["1.0"]:
            return ok({"auth": "trusted", "api_version": "1.0", "environment": {"server": "incus", "server_version": "6.0"}})
        if w[1] == "operations":
            return ok({"id": w[2], "status": "Failure" if tasks.get(w[2]) else "Success", "err": tasks.get(w[2], "")})
        if w[1:] == ["instances"] and self.command == "GET":
            return ok([one] + [dict(one, name=n, status=s) for n, s in made.items()])
        if self.command == "GET" and w[3:] == ["snapshots"]:
            return ok([dict(s, name=n) for n, s in snaps.items()])
        d, err = json.loads(body or "{}"), ""
        if w[1:] == ["instances"]:
            made[d["name"]] = "Stopped"
        elif w[3:] == ["state"] and w[2] in made:
            made[w[2]] = "Running" if d["action"] == "start" else "Stopped"
        elif self.command == "DELETE" and len(w) == 3:
            made.pop(w[2], None)
        elif self.command == "POST":
            err = self.why()
            if not err:
                snaps[d["name"]] = {"created_at": "2026-01-02T03:04:05Z", "expires_at": d.get("expires_at", "0001-01-01T00:00:00Z"), "stateful": False, "size": 4096}
        elif self.command == "DELETE":
            snaps.pop(w[4], None)
        op = f"op{len(tasks)}"
        tasks[op] = err
        self.answer({"type": "async", "status": "Operation created", "status_code": 100, "error": "", "metadata": {"id": op}})

    def proxmox(self, path, body):
        w = path.split("/api2/json/")[-1].split("/")
        data = lambda v: self.answer({"data": v})
        if w == ["version"]:
            return data({"version": "8.4"})
        if w == ["nodes"]:
            return data([{"node": "pve"}])
        if w[0] == "cluster":
            return data([{"type": "lxc", "vmid": 200, "name": "ct200", "node": "pve", "status": "running", "maxcpu": 1, "maxmem": 1048576}])
        if w[2] == "tasks":
            return data({"status": "stopped", "exitstatus": tasks[w[3]] or "OK"})
        rest = w[4:]
        if rest == ["status", "current"]:
            return data({"status": "running", "uptime": 5})
        if self.command == "GET" and rest == ["snapshot"]:
            return data([dict(s, name=n) for n, s in snaps.items()] + [{"name": "current", "description": "You are here!"}])
        f, err = dict(urllib.parse.parse_qsl(body)), ""
        if self.command == "POST" and rest == ["snapshot"]:
            err = self.why()
            if not err:
                snaps[f["snapname"]] = {"description": f.get("description", ""), "snaptime": 1767323045}
        elif self.command == "DELETE":
            snaps.pop(rest[1], None)
        upid = f"UPID:pve:{len(tasks)}"
        tasks[upid] = err
        data(upid)


class Unix(socketserver.ThreadingMixIn, socketserver.UnixStreamServer):
    daemon_threads = True

    def get_request(self):
        s, _ = super().get_request()
        return s, ("stand-in", 0)


if mode == "incus":
    Unix(place, H).serve_forever()
else:
    s = http.server.ThreadingHTTPServer(("127.0.0.1", 0), H)
    with open(place + ".new", "w") as f:
        f.write(str(s.server_port))
    os.rename(place + ".new", place)
    s.serve_forever()
