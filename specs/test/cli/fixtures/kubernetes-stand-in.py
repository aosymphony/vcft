#!/usr/bin/env python3
"""A STAND-IN Kubernetes API for the scenario `kubernetes`: it answers what a
real cluster answered (lib/kube/tests/fixtures, recorded from kind) and
writes every request to <dir>/calls as `METHOD path body`.

  kubernetes-stand-in.py <fixtures-dir> <dir>     # writes <dir>/port, serves until killed

A SelfSubjectAccessReview is answered as the recorded cluster answered its
operator (allowed), except where <dir>/reader exists (reads only)."""
import http.server
import json
import os
import sys
import time

FIX, DIR = sys.argv[1], sys.argv[2]
POD = "web-d7d9dff85-k8cfm"
NS, APPS = "/api/v1/namespaces/vcft-test", "/apis/apps/v1/namespaces/vcft-test"
LANE = "/apis/apps/v1/namespaces/lane"  # workloads with former revisions
GET = {
    "/version": "version.json",
    "/api/v1/namespaces": "namespaces.json",
    "/api/v1/pods": "pods.json",
    NS + "/pods": "pods.json",
    NS + "/pods/" + POD: "pod-web.json",
    NS + "/pods/bare": "pod-bare.json",
    NS + "/pods/" + POD + "/log": "log-web.txt",
    "/apis/apps/v1/deployments": "deployments.json",
    "/apis/apps/v1/statefulsets": "statefulsets.json",
    "/apis/apps/v1/daemonsets": "daemonsets-kube-system.json",
    APPS + "/deployments": "deployments.json",
    APPS + "/statefulsets": "statefulsets.json",
    APPS + "/daemonsets": "daemonsets.json",
    APPS + "/deployments/web": "deployment-web.json",
    APPS + "/replicasets/" + POD.rsplit("-", 1)[0]: "replicaset-web.json",
    LANE + "/deployments/web": "deployment-lane.json",
    LANE + "/statefulsets/db": "statefulset-lane.json",
    LANE + "/replicasets": "replicasets.json",
    LANE + "/controllerrevisions": "controllerrevisions.json",
}
CHANGE = {
    ("PATCH", LANE + "/deployments/web"): "deployment-lane.json",
    ("PATCH", LANE + "/statefulsets/db"): "statefulset-lane.json",
    ("PATCH", APPS + "/deployments/web"): "deployment-web.json",
    ("PATCH", APPS + "/deployments/web/scale"): "scale-web.json",
    ("DELETE", NS + "/pods/" + POD): "pod-web.json",
}
NOT_FOUND = '{"kind":"Status","status":"Failure","message":"the server could not find the requested resource","reason":"NotFound","code":404}'
FORBIDDEN = '{"kind":"Status","status":"Failure","message":"forbidden: the stand-in\'s reader cannot change","reason":"Forbidden","code":403}'


def fixture(name):
    with open(os.path.join(FIX, name)) as f:
        return f.read()


class Api(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def answer(self):
        body = self.rfile.read(int(self.headers.get("Content-Length") or 0)).decode()
        with open(os.path.join(DIR, "calls"), "a") as f:
            f.write(f"{self.command} {self.path} {body}\n")
        path = self.path.split("?")[0]
        if path == "/api/v1/pods" and "watch=true" in self.path:
            return self.watch()
        reader = os.path.exists(os.path.join(DIR, "reader"))
        if self.headers.get("Authorization") != "Bearer stand-in-token":
            status, text = 401, '{"kind":"Status","status":"Failure","message":"Unauthorized","reason":"Unauthorized","code":401}'
        elif self.command == "GET" and path == "/api/v1/nodes":
            status, text = 200, '{"kind":"NodeList","items":[{"metadata":{"name":"node-1"}}]}'
        elif self.command == "GET" and path in GET:
            now = os.path.join(DIR, os.path.basename(path) + ".json")  # the scenario's own list
            status, text = 200, open(now).read() if os.path.exists(now) else fixture(GET[path])
        elif self.command == "POST" and path.endswith("/selfsubjectaccessreviews"):
            a = json.loads(body)["spec"]["resourceAttributes"]
            reads = a["verb"] in ("list", "get") and a.get("subresource") != "exec"
            status, text = 201, fixture("ssar-allowed.json" if reads or not reader else "ssar-denied.json")
        elif (self.command, path) in CHANGE:
            status, text = (403, FORBIDDEN) if reader else (200, fixture(CHANGE[(self.command, path)]))
            if status == 200 and path.endswith("/scale"):
                want = json.loads(body)["spec"]["replicas"]
                text = text.replace('"spec":{"replicas":2}', '"spec":{"replicas":%d}' % want)
        else:
            status, text = 404, NOT_FOUND
        data = text.encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Connection", "close")
        self.end_headers()
        self.wfile.write(data)

    def watch(self):
        """The watch of the pods: each line that comes into <dir>/watch is handed on."""
        at = os.path.join(DIR, "watch")
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Connection", "close")
        self.end_headers()
        sent = 0
        try:
            while True:
                text = open(at).read() if os.path.exists(at) else ""
                if len(text) > sent:
                    self.wfile.write(text[sent:].encode())
                    self.wfile.flush()
                    sent = len(text)
                time.sleep(0.05)
        except OSError:
            pass

    do_GET = do_POST = do_PATCH = do_DELETE = answer


srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Api)
with open(os.path.join(DIR, "port.tmp"), "w") as f:
    f.write(str(srv.server_address[1]))
os.rename(os.path.join(DIR, "port.tmp"), os.path.join(DIR, "port"))
srv.serve_forever()
