#!/usr/bin/env bash
# kinds: functional, stress
# tests: add failover, remove failover, list failovers, status failover, verify start, watch failovers
# CONTAINER FAILOVER THROUGH THE COMMAND (docs/md/failover.md) — three
# simulated nodes (AO_NODE) over ONE estate store, the stand-in engine, a
# stand-in `aoex` that says the edition:
#   1 the community edition refuses add failover and watch failovers; the
#     list and the status stay
#   2 the enterprise edition: an orchestrator's container is never doubled, a
#     floating address is not built; a dry run of add failover writes nothing
#   3 the state the host watch writes (a container on ao01): list failovers,
#     status failover and the gate (verify start) read it — the gate says yes
#     on ao01 "$bin" and no on ao02
#   4 remove failover: what does not fail over is refused; on another node
#     than its host it is refused (a second copy could start); on its host it
#     is taken out of the state
#   5 STRESS: the three nodes' watches run their rounds at once while the
#     list and the status are read in parallel — every read is whole JSON,
#     every watch ends 0 and leaves its beat, the state still reads
# Skips without jq.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
command -v jq > /dev/null || { echo "SKIP: jq is needed"; exit 77; }
for v in "${!AO_@}"; do case "$v" in AO_ACCESS_*|AO_RUN_ID|AO_STEP_ID|AO_USER|AO_TOKEN|AO_NODE|AO_ESTATE_STORE|AO_VCFT_ESTATE_*|AO_VCFT_FAILOVER_*|AO_VVFT_FAILOVER_*) unset "$v" ;; esac; done
store="$tmp/store"; mkdir -p "$store/nodes"
for n in ao01 ao02 ao03; do printf 'node: %s\napi: http://127.0.0.1:9\n' "$n" > "$store/nodes/$n.yaml"; done
printf '0123456789abcdef0123456789abcdef0123' > "$store/node.key"; chmod 600 "$store/node.key"
edition() { printf '#!/bin/sh\necho '"'"'{"edition": "%s", "features": {}}'"'"'\n' "$1" > "$tmp/aoex"; chmod +x "$tmp/aoex"; }
export AO_ESTATE_STORE="$store" AO_VCFT_FAILOVER_STORE="shared:$store" AO_VCFT_ESTATE_ACCOUNT=aoadm AO_VCFT_ESTATE_TIMEOUT=5 AOEX_AO_BIN="$tmp/aoex"
on() { local n="$1"; shift; AO_NODE="$n" "$@"; }
web="podman+node://ao01/system/web"
state="$store/vvft/failover/state"

# 1 the community edition
edition community
rc=0; on ao01 "$bin" add failover --container "$web" > "$work/c-add.txt" 2>&1 || rc=$?
test "$rc" = 1; grep -q 'container failover is part of the edition Enterprise — this estate is open source' "$work/c-add.txt"
rc=0; on ao01 "$bin" watch failovers > "$work/c-watch.txt" 2>&1 || rc=$?
test "$rc" = 1; grep -q 'part of the edition Enterprise' "$work/c-watch.txt"
on ao01 "$bin" list failovers --output json > "$work/c-list.json"
test "$(jq -c '.failovers' "$work/c-list.json")" = '[]'
on ao01 "$bin" status failover --output json > "$work/c-status.json"
test "$(jq -r '.containers' "$work/c-status.json")" = 0
test "$(jq -r '[.hosts[].host] | join(",")' "$work/c-status.json")" = 'ao01,ao02,ao03'

# 2 the enterprise edition: what is never built
edition enterprise
rc=0; on ao01 "$bin" add failover --container kubernetes://api.k8s:6443/shop/web > "$work/k8s.txt" 2>&1 || rc=$?
test "$rc" = 1; grep -q 'vcft never starts a second copy' "$work/k8s.txt"
rc=0; on ao01 "$bin" add failover --container "$web" --address floating:10.0.0.9 > "$work/float.txt" 2>&1 || rc=$?
test "$rc" = 1; grep -q 'floating address' "$work/float.txt"
test ! -e "$state"

# 3 the state the host watch writes: a container on ao01
mkdir -p "$state"
printf '{"n":1,"at":"2026-12-06T12:00:00Z","by":"ao03","why":"test","hosts":{},"vms":{"u-1":{"name":"db","host":"ao02","run":true,"priority":0,"cpus":1,"memory_mib":1,"definition":"d"}},"containers":{"container/system/web":{"name":"web","kind":"container","part":"system","host":"ao01","run":true,"priority":5,"cpus":0,"memory_mib":0,"definition":"d","address":"route"}}}' > "$state/1.json"
on ao02 "$bin" list failovers --output json > "$work/list.json"
test "$(jq -r '.failovers | length' "$work/list.json")" = 1
test "$(jq -r '.failovers[0] | "\(.host)|\(.state)|\(.priority)|\(.uri)"' "$work/list.json")" = "ao01|off|5|$web"
on ao02 "$bin" list failovers > "$work/list.txt"
grep -Eq '^container +web +ao01 +off +5 ' "$work/list.txt"
on ao02 "$bin" status failover --output json > "$work/status.json"
test "$(jq -r '.hosts[] | select(.host == "ao01") | "\(.containers)|\(.container_watch)"' "$work/status.json")" = '1|off'
test "$(jq -r '.containers' "$work/status.json")" = 1
on ao01 "$bin" verify start --container "$web" --output json > "$work/gate-yes.json"
test "$(jq -r '.allowed' "$work/gate-yes.json")" = true
rc=0; on ao02 "$bin" verify start --container podman+node://ao02/system/web --output json > "$work/gate-no.json" 2> "$work/gate-no.err" || rc=$?
test "$rc" = 1; reason=$(jq -r '.reason' "$work/gate-no.json"); grep -q ao01 <<<"$reason"

# 5 STRESS (before the removal): three watches at once, the reads beside them
pids=""
for n in ao01 ao02 ao03; do
    AO_VCFT_FAILOVER_ROUNDS=4 on "$n" "$bin" watch failovers > "$work/watch.$n.txt" 2>&1 &
    pids="$pids $!"
done
for i in $(seq 12); do
    on "ao0$((i % 3 + 1))" "$bin" list failovers --output json > "$work/r-list.$i.json" 2> "$work/r-list.$i.err" &
    pids="$pids $!"
    on "ao0$((i % 3 + 1))" "$bin" status failover --output json > "$work/r-status.$i.json" 2> "$work/r-status.$i.err" &
    pids="$pids $!"
done
failed=0
# shellcheck disable=SC2086
for p in $pids; do wait "$p" || failed=$((failed + 1)); done
test "$failed" = 0
for i in $(seq 12); do
    test "$(jq -r '.failovers | length' "$work/r-list.$i.json")" = 1
    test "$(jq -r '.containers' "$work/r-status.$i.json")" = 1
done
for n in ao01 ao02 ao03; do
    grep -q 'watching' "$work/watch.$n.txt"
    test "$(jq -r '.node' "$store/vcft/failover/beats/$n.json")" = "$n"
done
on ao03 "$bin" list failovers --output json > "$work/after.json"
test "$(jq -r '.failovers[0].name' "$work/after.json")" = web

# 4 remove failover
rc=0; on ao01 "$bin" remove failover --container podman+node://ao01/system/other > "$work/rm-none.txt" 2>&1 || rc=$?
test "$rc" = 1; grep -q 'it does not fail over' "$work/rm-none.txt"
rc=0; on ao02 "$bin" remove failover --container podman+node://ao02/system/web > "$work/rm-there.txt" 2>&1 || rc=$?
test "$rc" = 1; grep -q 'the estate has it on ao01' "$work/rm-there.txt"
on ao01 "$bin" remove failover --container "$web" --dry-run true > "$work/rm-dry.txt" 2>&1
test "$(on ao01 "$bin" list failovers --output json | jq -r '.failovers | length')" = 1
on ao01 "$bin" remove failover --container "$web" --output json > "$work/rm.json"
test "$(jq -r '"\(.ok)|\(.id)"' "$work/rm.json")" = 'true|container/system/web'
test "$(on ao02 "$bin" list failovers --output json | jq -r '.failovers | length')" = 0
echo "container-failover: ok"
