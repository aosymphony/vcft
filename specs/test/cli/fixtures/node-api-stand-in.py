#!/usr/bin/env python3
"""A STAND-IN FOR A PEER NODE'S GUI DAEMON — its node API for vcft
(op/guip daemon/src/nodeapi.rs, `POST /api/v1/node/vcft/run`), for the CLI
scenario estate.sh. It checks a call as the daemon does: the four
X-AO-Node headers, the time within 90 s, the calling node written in the
estate store, the HMAC-SHA256 of the estate's node key over
"v1\\n<node>\\n<time>\\n<nonce>\\nPOST\\n<path>\\n<sha256 of the body>", a nonce
taken once, the command one a node runs for a peer — and then runs
`<aoex-vcft> <argv>` as the peer node (AO_NODE, AO_VCFT_FORWARDED,
AO_VCFT_BY, the peer's own stand-in engine), answering {code, stdout,
stderr}. Every call is appended to <log> (one JSON line).

usage: node-api-stand-in.py <port-file> <log> <store> <node> <aoex-vcft> <peer-stub-dir>
"""
import hashlib, hmac, http.server, json, os, subprocess, sys, time

port_file, log, store, node, binary, stub = sys.argv[1:7]
FORWARDABLE = {
    "list containers", "list pods", "list images", "list volumes", "list networks", "list snapshots", "list workloads", "show container", "show pod", "show image", "show volume",
    "show network", "show engine", "show snapshot", "status container", "logs container", "top container", "stats container", "stats engine", "verify platform", "verify engine",
    "probe engine", "start container", "stop container", "restart container", "kill container", "pause container", "resume container", "delete container", "update container", "migrate container", "migrate pod", "receive container",
    "start pod", "stop pod", "restart pod", "restart workload", "scale workload", "create snapshot", "revert snapshot", "delete snapshot",
}
seen = set()


class H(http.server.BaseHTTPRequestHandler):
    def end_headers(self):
        # HTTP/1.0 without it: the caller may use the connection again before it sees the close
        self.send_header("Connection", "close")
        super().end_headers()

    def log_message(self, *a):
        pass

    def answer(self, code, body):
        b = json.dumps(body).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(b)))
        self.end_headers()
        self.wfile.write(b)

    def do_POST(self):
        body = self.rfile.read(int(self.headers.get("Content-Length", "0")))
        h = lambda k: (self.headers.get(k) or "").strip()
        frm, t, nonce, sig = h("X-AO-Node"), h("X-AO-Node-Time"), h("X-AO-Node-Nonce"), h("X-AO-Node-Sig")
        why = None
        key = open(os.path.join(store, "node.key")).read().strip().encode()
        text = f"v1\n{frm}\n{t}\n{nonce}\nPOST\n{self.path}\n{hashlib.sha256(body).hexdigest()}".encode()
        if self.path != "/api/v1/node/vcft/run":
            why = "no such route"
        elif not (frm and t and nonce and sig):
            why = "not signed"
        elif abs(time.time() - int(t)) > 90:
            why = "out of the window"
        elif not os.path.exists(os.path.join(store, "nodes", frm + ".yaml")):
            why = f"{frm} is no node of this estate"
        elif not hmac.compare_digest(hmac.new(key, text, hashlib.sha256).hexdigest(), sig):
            why = "the signature is not the estate's node key's"
        elif (frm, nonce) in seen:
            why = "this call was taken already (its nonce)"
        seen.add((frm, nonce))
        req = json.loads(body or b"{}")
        argv = [a for a in req.get("argv", []) if isinstance(a, str)]
        cmd = " ".join([a for a in argv if not a.startswith("-")][:2]) if argv else ""
        with open(log, "a") as f:
            f.write(json.dumps({"from": frm, "by": req.get("by"), "argv": argv, "refused": why}) + "\n")
        if why:
            return self.answer(401, {"error": f"node call refused: {why}"})
        if cmd not in FORWARDABLE:
            return self.answer(403, {"error": f"`{cmd}` is no command a node runs for a peer"})
        env = dict(os.environ, AO_NODE=node, AO_VCFT_FORWARDED=frm, AO_VCFT_BY=req.get("by", ""), STUB_DIR=stub)
        env.pop("AO_SESSION", None)
        p = subprocess.run([binary] + argv, env=env, stdin=subprocess.DEVNULL, capture_output=True, text=True)
        self.answer(200, {"code": p.returncode, "stdout": p.stdout, "stderr": p.stderr})


s = http.server.ThreadingHTTPServer(("127.0.0.1", 0), H)
with open(port_file + ".tmp", "w") as f:
    f.write(str(s.server_address[1]))
os.rename(port_file + ".tmp", port_file)
s.serve_forever()
