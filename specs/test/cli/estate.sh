#!/usr/bin/env bash
# THE ESTATE: one container table over the nodes (docs/md/estate.md). An
# estate store of the case's own names three nodes (vvft's files: nodes/,
# node.key): ao01 is this one, ao02 answers through a stand-in of its GUI
# daemon's node API (fixtures/node-api-stand-in.py — it checks the signature
# as the daemon does and runs this aoex-vcft as ao02 over ao02's own
# stand-in engine), ao03 does not answer. Each node's rootful Podman
# (podman+node://<node>/system) and the account's own
# (podman+node://<node>/user?account=<account>) are platforms by
# themselves: list platforms names them, list containers shows every node's
# containers in one table (ao02's asked of ao02, ao03 named unreached) with
# node, engine, digest, uptime, CPU and memory, class and owner, and its
# filters keep their rows; an infrastructure container is read only (a stop
# refused, exit 3; estm.class.infra.acts=restart — the estate's classes —
# lets its restart through, its old name vcft.class.infra.acts too, said);
# an act on ao02's container is handed to ao02, a session there refused
# (exit 2); another account's Podman is never reached (exit 2); check names
# the findings of the classes; import platforms moves this node's own
# registry into the estate's; a store that is not there is said (exit 1).
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
# every node's rootful Podman through its socket (estm.collect.system-podman,
# the estate's setting; the peer's stand-in inherits it)
export AO_ESTM_COLLECT_SYSTEM_PODMAN=socket
me="$(id -un)"
store="$tmp/estate"
mkdir -p "$store/nodes"
umask 077
printf '%s' 0123456789abcdef0123456789abcdef0123456789abcdef > "$store/node.key"
umask 022
stub2="$tmp/engine-ao02"
mkdir -p "$STUB_DIR/system" "$stub2/system"
python3 "$here/fixtures/node-api-stand-in.py" "$work/port" "$work/node-api.log" "$store" ao02 "$bin" "$stub2" &
peer=$!
trap 'kill "$peer" 2>/dev/null || true' EXIT
for _ in $(seq 50); do [ -s "$work/port" ] && break; sleep 0.1; done
port="$(cat "$work/port")"
printf 'node: ao01\napi: http://127.0.0.1:9\n' > "$store/nodes/ao01.yaml"
printf 'node: ao02\napi: http://127.0.0.1:%s\n' "$port" > "$store/nodes/ao02.yaml"
printf 'node: ao03\napi: http://127.0.0.1:9\n' > "$store/nodes/ao03.yaml"
export AO_ESTATE_STORE="$store" AO_NODE=ao01

# ao01: the rootful engine runs the infrastructure, the account's own a service
put() { # put <dir> <name> <state> <image> [label=value…]
    local d="$1" n="$2" s="$3" i="$4"; shift 4
    echo "$s" > "$d/c.$n"; echo "$i" > "$d/img.$n"; : > "$d/l.$n"
    for l in "$@"; do echo "$l" >> "$d/l.$n"; done
}
put "$STUB_DIR/system" ceph-eae8-mon-ao01 running quay.io/ceph/ceph@sha256:0123456789abcdef0123
put "$STUB_DIR/system" keycloak-pg running docker.io/library/postgres:18 env=prod
put "$STUB_DIR" web running docker.io/library/nginx:1.27
put "$stub2/system" keycloak-pooler exited docker.io/edoburu/pgbouncer:1.26
put "$stub2" ao-greptime running docker.io/greptime/greptimedb:v0.12 PODMAN_SYSTEMD_UNIT=ao-greptime.service
put "$stub2" lab1 running docker.io/library/ubuntu:24.04 lab=anna
put "$stub2" sandbox exited docker.io/library/ubuntu:24.04 class=test

# the platforms: every node's own two, ao03's too
"$bin" list platforms --output json > "$work/platforms.json" 2> /dev/null
test "$(jq -r '[.platforms[] | select(.auto) | .uri] | sort | join(" ")' "$work/platforms.json")" = "podman+node://ao01/system podman+node://ao01/user?account=$me podman+node://ao02/system podman+node://ao02/user?account=$me podman+node://ao03/system podman+node://ao03/user?account=$me"
test "$(jq -r '.platforms[] | select(.uri == "podman+node://ao02/system") | "\(.reach)|\(.state)|\(.transport)"' "$work/platforms.json")" = 'ao02|on its node|node api'
test "$(jq -r '.store' "$work/platforms.json")" = "$store"

# THE TABLE: this node's containers, ao02's asked of ao02, ao03 named
"$bin" list containers --output json > "$work/all.json" 2> "$work/all.err"
test "$(jq -r '[.containers[] | "\(.node)/\(.name)"] | sort | join(" ")' "$work/all.json")" = 'ao01/ceph-eae8-mon-ao01 ao01/keycloak-pg ao01/web ao02/ao-greptime ao02/keycloak-pooler ao02/lab1 ao02/sandbox'
test "$(jq -r '.containers[] | select(.name == "keycloak-pg") | "\(.platform)|\(.platform_name)|\(.class)|\(.acts)|\(.cpus // "-")|\(.memory_bytes)|\(.cpu_percent)|\(.mem_bytes)"' "$work/all.json")" = 'podman+node://ao01/system|ao01-system|infra|none|-|1073741824|1.0|1000000'
test "$(jq -r '.containers[] | select(.name == "ceph-eae8-mon-ao01") | "\(.class)|\(.digest)|\(.uptime_s > 0)"' "$work/all.json")" = 'infra|0123456789ab|true'
test "$(jq -r '.containers[] | select(.name == "ao-greptime") | "\(.uri)|\(.class)|\(.reached_by)"' "$work/all.json")" = "podman+node://ao02/user?account=$me/ao-greptime|service|ao02"
test "$(jq -r '.containers[] | select(.name == "lab1") | "\(.class)|\(.lab_owner)"' "$work/all.json")" = 'lab|anna'
test "$(jq -r '.containers[] | select(.name == "web") | .class' "$work/all.json")" = null
test "$(jq -r '[.unreached[] | select(.node == "ao03")] | length' "$work/all.json")" = 2
grep -q 'VCFT1047W' "$work/all.err"
# ao02 was called as a node of the estate, signed, by the account that asked
test "$(jq -rs '[.[] | select(.refused == null and (.argv | index("--platform")))] | length' "$work/node-api.log")" = 2
"$bin" list containers > "$work/all.txt" 2>&1
grep -Eq '^NODE +ENGINE +CONTAINER +IMAGE +DIGEST +STATE +UPTIME +PORTS +CPU +MEM +POD/WORKLOAD +CLASS +OWNER +LABELS$' "$work/all.txt"
grep -Eq '^ao01 +ao01-system +keycloak-pg +library/postgres:18 +- +running +[0-9dhms ]+ +- +1.0% +977 KiB/1 GiB +- +infra +- +env=prod$' "$work/all.txt"
grep -Eq "^ao02 +ao02-$me +lab1 +library/ubuntu:24.04 .* lab +anna +lab=anna$" "$work/all.txt"

# THE FILTERS: node, class, engine, state, owner
"$bin" list containers --node ao02 --output json > "$work/f-node.json" 2> /dev/null
test "$(jq -r '[.containers[].name] | sort | join(",")' "$work/f-node.json")" = 'ao-greptime,keycloak-pooler,lab1,sandbox'
"$bin" list containers --class infra --output json > "$work/f-class.json" 2> /dev/null
test "$(jq -r '[.containers[].name] | sort | join(",")' "$work/f-class.json")" = 'ceph-eae8-mon-ao01,keycloak-pg,keycloak-pooler'
"$bin" list containers --class none --output json > "$work/f-none.json" 2> /dev/null
test "$(jq -r '[.containers[].name] | join(",")' "$work/f-none.json")" = web
"$bin" list containers --engine ao01-system --state running --output json > "$work/f-engine.json" 2> /dev/null
test "$(jq -r '[.containers[].name] | sort | join(",")' "$work/f-engine.json")" = 'ceph-eae8-mon-ao01,keycloak-pg'
"$bin" list containers --state stopped --owner none --output json > "$work/f-state.json" 2> /dev/null
test "$(jq -r '[.containers[].name] | sort | join(",")' "$work/f-state.json")" = 'keycloak-pooler,sandbox'
"$bin" list containers --owner anna --output json > "$work/f-owner.json" 2> /dev/null
test "$(jq -r '[.containers[].name] | join(",")' "$work/f-owner.json")" = lab1
rc=0; "$bin" list containers --class nope > "$work/f-bad.txt" 2>&1 || rc=$?
test "$rc" = 1
grep -q 'infra · service · lab · test · none' "$work/f-bad.txt"
# one node's platform asked by its URI: ao02's, handed to ao02
"$bin" list containers --platform "podman+node://ao02/system" --output json > "$work/one.json" 2> /dev/null
test "$(jq -r '[.containers[].name] | join(",")' "$work/one.json")" = keycloak-pooler

# THE CLASSES' ACTS: the infrastructure is read only
rc=0; "$bin" stop container --container podman+node://ao01/system/keycloak-pg > "$work/stop-infra.txt" 2>&1 || rc=$?
test "$rc" = 3
grep -q 'VCFT1082E' "$work/stop-infra.txt"
test "$(cat "$STUB_DIR/system/c.keycloak-pg")" = running
calls_before="$(grep -c '^--remote|--url|unix:///run/podman/podman.sock|stop' "$STUB_DIR/system/calls" || true)"
test "$calls_before" = 0
# the old name vcft.class.infra.acts is read one release as estm.class.infra.acts, and said
AO_VCFT_CLASS_INFRA_ACTS=restart "$bin" restart container --container podman+node://ao01/system/keycloak-pg > "$work/restart-infra.txt" 2>&1
grep -q 'VCFT1093W.*vcft.class.infra.acts.*estm.class.infra.acts = restart' "$work/restart-infra.txt"
rc=0; AO_ESTM_CLASS_INFRA_ACTS=restart "$bin" stop container --container podman+node://ao01/system/keycloak-pg > /dev/null 2>&1 || rc=$?
test "$rc" = 3
"$bin" list events --output json > "$work/events.json" 2> /dev/null
jq -e '[.events[] | select(.outcome == "refused" and (.detail | test("class infra")))] | length >= 2' "$work/events.json" > /dev/null

# AN ACT ON ANOTHER NODE'S CONTAINER: handed to that node; a session is not
"$bin" stop container --container "podman+node://ao02/user?account=$me/ao-greptime" > "$work/stop-peer.txt" 2>&1
test "$(cat "$stub2/c.ao-greptime")" = exited
jq -rs '.[-1].argv | join(" ")' "$work/node-api.log" > "$work/peer-argv.txt"
grep -q '^stop container --container podman+node://ao02/user' "$work/peer-argv.txt"
rc=0; "$bin" exec container --container "podman+node://ao02/user?account=$me/ao-greptime" --command id > "$work/exec-peer.txt" 2>&1 || rc=$?
test "$rc" = 2
grep -q 'VCFT1078E' "$work/exec-peer.txt"
# another account's own Podman is never reached
rc=0; "$bin" list containers --platform "podman+node://ao01/user?account=nosuchaccount" > "$work/other.txt" 2>&1 || rc=$?
test "$rc" = 2
grep -q 'VCFT1080E' "$work/other.txt"

# CHECK: the self-test, and every container held to its class's rules
"$bin" check --output json > "$work/check.json" 2> "$work/check.err"
test "$(jq -r '.ok' "$work/check.json")" = true
test "$(jq -r '[.container_findings[] | .finding] | map(select(test("without an owner"))) | length' "$work/check.json")" = 1
test "$(jq -r '[.container_findings[] | select(.class == "infra") | .target] | join(",")' "$work/check.json")" = 'podman+node://ao02/system/keycloak-pooler'
grep -q 'VCFT1083W' "$work/check.err"
AO_ESTM_CLASS_SERVICE_NODES='!ao02' "$bin" check --output json > "$work/check-nodes.json" 2> /dev/null
jq -e '[.container_findings[] | select(.class == "service" and (.finding | test("does not allow")))] | length == 1' "$work/check-nodes.json" > /dev/null

# IMPORT PLATFORMS: this node's own registry into the estate's
mkdir -p "$AO_HOME/config/vcft/credentials/incus"
printf 'engines:\n- uri: incus://127.0.0.1:19110\n  name: incus-lab\n- uri: podman:///user\n  name: user\n- uri: kubernetes://kubevirt-lab:16443\n  name: kubevirt-lab\n  labels:\n    class: test\n' > "$AO_HOME/config/vcft/engines.yaml"
printf 'TOKEN=x\n' > "$AO_HOME/config/vcft/credentials/kubernetes_kubevirt-lab_16443.env"
printf 'cert\n' > "$AO_HOME/config/vcft/credentials/incus/client.crt"
"$bin" import platforms --dry-run true --output json > "$work/import-dry.json" 2> /dev/null
test "$(jq -r '[.written[].uri] | join(" ")' "$work/import-dry.json")" = 'incus://127.0.0.1:19110 kubernetes://kubevirt-lab:16443'
test ! -e "$store/estm/platforms.yaml"
"$bin" import platforms --output json > "$work/import.json" 2> /dev/null
test "$(jq -r '.written[] | select(.uri == "incus://127.0.0.1:19110") | .reach' "$work/import.json")" = ao01
test "$(jq -r '.skipped[0].uri' "$work/import.json")" = 'podman:///user'
test "$(stat -c %a "$store/vcft/credentials/kubernetes_kubevirt-lab_16443.env")" = 600
test -f "$store/vcft/credentials/incus/client.crt"
"$bin" import platforms --output json > "$work/import2.json" 2> /dev/null
test "$(jq -r '.written | length' "$work/import2.json")" = 0
rc=0; "$bin" import platforms --node ao02 > "$work/import-other.txt" 2>&1 || rc=$?
test "$rc" = 2
# old-spelling: --target <node> had its release; refused since v1.1.34 (exit 2), naming --node
rc=0; "$bin" import platforms --target ao02 > "$work/import-old.txt" 2>&1 || rc=$?
test "$rc" = 2
grep -q -- '--target is an old spelling, refused since v1.1.34 — write --node' "$work/import-old.txt"
"$bin" list platforms --output json > "$work/platforms2.json" 2> /dev/null
test "$(jq -r '.platforms[] | select(.uri == "kubernetes://kubevirt-lab:16443") | "\(.class)|\(.reach)"' "$work/platforms2.json")" = 'test|any'

# A STORE THAT IS NOT THERE: said, no registry of its own started
rc=0; AO_ESTATE_STORE="$tmp/not-mounted" "$bin" list containers > "$work/gone.txt" 2>&1 || rc=$?
test "$rc" = 1
grep -q 'is not there' "$work/gone.txt"
test ! -e "$tmp/not-mounted"
