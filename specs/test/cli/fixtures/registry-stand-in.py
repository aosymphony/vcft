#!/usr/bin/env python3
"""A STAND-IN OCI REGISTRY for the image-rules and the registries scenarios:
manifests and blobs of one directory (manifests by repository and tag or
digest), uploads, no referrers; its catalogue and a repository's tags are
what its manifests' files say, two names a page (Link: rel="next"); where
<dir>/login holds <user>:<password> every call wants that login (Basic);
<dir>/no-catalog makes the catalogue a 404.
usage: registry-stand-in.py <dir> — writes its port to <dir>/port."""
import base64, hashlib, http.server, json, os, re, sys, urllib.parse

D = sys.argv[1]


def path(kind, repo, ref):
    return os.path.join(D, f"{kind}.{repo.replace('/', '_')}.{ref.replace(':', '-')}")


class R(http.server.BaseHTTPRequestHandler):
    def end_headers(self):
        # HTTP/1.0 without it: the caller may use the connection again before it sees the close
        self.send_header("Connection", "close")
        super().end_headers()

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

    def signed_in(self):
        f = os.path.join(D, "login")
        if not os.path.exists(f):
            return True
        want = "Basic " + base64.b64encode(open(f).read().strip().encode()).decode()
        if self.headers.get("Authorization") == want:
            return True
        self.answer(401, b'{"errors":[{"message":"authentication required"}]}', **{"WWW-Authenticate": 'Basic realm="stand-in"'})
        return False

    def names(self):
        """{repository: [tags]} of the manifests kept (tags only, no digests)."""
        out = {}
        for f in sorted(os.listdir(D)):
            if f.startswith("manifests."):
                repo, tag = f[len("manifests."):].split(".", 1)
                if not tag.startswith("sha256-"):
                    out.setdefault(repo.replace("_", "/"), []).append(tag)
        return out

    def page(self, key, names, url):
        q = urllib.parse.parse_qs(urllib.parse.urlparse(self.path).query)
        last = q.get("last", [""])[0]
        rest = [n for n in names if n > last]
        head = {"Content-Type": "application/json"}
        if len(rest) > 2:
            head["Link"] = f'<{url}?last={urllib.parse.quote(rest[1])}&n=2>; rel="next"'
        self.answer(200, json.dumps({key: rest[:2]}).encode(), **head)

    def do_GET(self):
        if not self.signed_in():
            return
        p = urllib.parse.urlparse(self.path).path
        if p == "/v2/_catalog":
            if os.path.exists(os.path.join(D, "no-catalog")):
                return self.answer(404, b'{"errors":[{"message":"the catalogue is not given"}]}')
            return self.page("repositories", sorted(self.names()), p)
        t = re.match(r"/v2/(.+)/tags/list$", p)
        if t:
            tags = self.names().get(t[1])
            return self.page("tags", sorted(tags), p) if tags else self.answer(404, b'{"errors":[{"message":"repository name not known to registry"}]}')
        m = re.match(r"/v2/(.+)/(manifests|blobs)/(.+)$", self.path)
        if not m:
            return self.answer(200, b"{}", **{"Docker-Distribution-Api-Version": "registry/2.0"}) if self.path == "/v2/" else self.answer(404)
        f = path(m[2], m[1], m[3])
        self.answer(200, open(f, "rb").read()) if os.path.exists(f) else self.answer(404)

    def do_POST(self):
        self.answer(202, Location=self.path + "u1")

    def do_PUT(self):
        if not self.signed_in():
            return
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
