#!/usr/bin/env python3
"""A STAND-IN manager of a Docker Swarm for the vcft scenarios: the Engine
API's answers of a real one (argv[1], lib/docker/fixtures/swarm.json: node1
the manager, node2 a worker) on a unix socket (argv[2]). A node's
specification and a service's removal are kept in memory, so a change is read
back; every change is one line in argv[3]. No engine is asked."""
import json, os, socketserver, sys
from http.server import BaseHTTPRequestHandler

recorded, sock_path, log_path = sys.argv[1:4]
state = json.load(open(recorded))


class Api(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def answer(self, code, obj):
        b = json.dumps(obj).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(b)))
        self.send_header("Connection", "close")
        self.end_headers()
        self.wfile.write(b)
        self.close_connection = True

    def address_string(self):
        return "unix"

    def log_message(self, *a):
        pass

    def service(self, name):
        return next((s for s in state["services"] if name in (s["ID"], s["Spec"]["Name"])), None)

    def changed(self, body=b""):
        with open(log_path, "a") as l:
            l.write(f"{self.command} {self.path.split('?')[0]} {body.decode()}\n")

    def do_GET(self):
        p = self.path.split("?")[0].strip("/").split("/")
        if p == ["info"]:
            return self.answer(200, state["manager"])
        if len(p) == 1 and p[0] in ("version", "nodes", "services", "tasks", "networks", "secrets", "configs"):
            return self.answer(200, state[p[0]])
        if len(p) == 2 and p[0] == "services" and self.service(p[1]):
            return self.answer(200, self.service(p[1]))
        self.answer(404, {"message": "not found"})

    def do_POST(self):
        body = self.rfile.read(int(self.headers.get("Content-Length") or 0))
        p = self.path.split("?")[0].strip("/").split("/")
        node = next((n for n in state["nodes"] if len(p) == 3 and p[0] == "nodes" and n["ID"] == p[1]), None)
        if node is None or p[2] != "update":
            return self.answer(404, {"message": "not found"})
        # as the manager does it: a change of another version than its own is refused
        if f"version={node['Version']['Index']}" not in self.path:
            return self.answer(500, {"message": "rpc error: update out of sequence"})
        self.changed(body)
        node["Spec"] = json.loads(body)
        node["Version"]["Index"] += 1
        self.answer(200, {})

    def do_DELETE(self):
        p = self.path.strip("/").split("/")
        s = self.service(p[1]) if len(p) == 2 and p[0] == "services" else None
        if s is None:
            return self.answer(404, {"message": f"service {p[-1]} not found"})
        self.changed()
        state["services"].remove(s)
        state["tasks"] = [t for t in state["tasks"] if t["ServiceID"] != s["ID"]]
        self.answer(200, {})


class Server(socketserver.ThreadingMixIn, socketserver.UnixStreamServer):
    daemon_threads = True


open(log_path, "a").close()
Server(sock_path, Api).serve_forever()
