#!/usr/bin/env python3
"""A STAND-IN OCI REGISTRY for the image-rules scenario: manifests and blobs of
one directory (manifests by repository and tag or digest), uploads, no
referrers. usage: registry-stand-in.py <dir> — writes its port to <dir>/port."""
import hashlib, http.server, os, re, sys

D = sys.argv[1]


def path(kind, repo, ref):
    return os.path.join(D, f"{kind}.{repo.replace('/', '_')}.{ref.replace(':', '-')}")


class R(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a):
        with open(os.path.join(D, "asked"), "a") as f:
            f.write(f"{self.command} {self.path}\n")

    def answer(self, code, body=b"", **head):
        self.send_response(code)
        for k, v in head.items():
            self.send_header(k, v)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        m = re.match(r"/v2/(.+)/(manifests|blobs)/(.+)$", self.path)
        if not m:
            return self.answer(200 if self.path == "/v2/" else 404)
        f = path(m[2], m[1], m[3])
        self.answer(200, open(f, "rb").read()) if os.path.exists(f) else self.answer(404)

    def do_POST(self):
        self.answer(202, Location=self.path + "u1")

    def do_PUT(self):
        b = self.rfile.read(int(self.headers["Content-Length"]))
        d = "sha256:" + hashlib.sha256(b).hexdigest()
        m = re.match(r"/v2/(.+)/(blobs/uploads|manifests)/([^?]+)", self.path)
        kind = "blobs" if m[2] != "manifests" else m[2]
        for ref in {d, m[3]} if kind == "manifests" else {d}:
            with open(path(kind, m[1], ref), "wb") as f:
                f.write(b)
        self.answer(201)


s = http.server.ThreadingHTTPServer(("127.0.0.1", 0), R)
with open(os.path.join(D, "port.new"), "w") as f:
    f.write(str(s.server_address[1]))
os.rename(os.path.join(D, "port.new"), os.path.join(D, "port"))
s.serve_forever()
