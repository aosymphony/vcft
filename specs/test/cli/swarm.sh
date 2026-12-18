#!/usr/bin/env bash
# A Docker Swarm through its manager: list nodes gives each node its role,
# availability and running containers; list secrets and list configs give
# names, never a content; update node drains a node and sets it active again,
# a dry run and a node that has the value already change nothing; delete
# workload removes a service with its tasks and nothing else. A target that
# is no swarm, an availability there is none, a node and a service that are
# not there and a single task are refused. The manager is a stand-in with a
# real one's answers (fixtures/swarm-stand-in.py).
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
command -v jq > /dev/null || { echo "SKIP: jq is needed"; exit 77; }
# a unix socket's path is limited to 108 bytes: not under the case's directory
socks="$(mktemp -d /tmp/vcft-swarm.XXXXXX)"; sock="$socks/m1.sock"; log="$work/changes.log"
python3 "$here/fixtures/swarm-stand-in.py" "$root/lib/docker/fixtures/swarm.json" "$sock" "$log" &
manager=$!
trap 'kill "$manager" 2>/dev/null || true; rm -rf "$socks"' EXIT
for _ in $(seq 50); do [ -S "$sock" ] && break; sleep 0.1; done
test -S "$sock"
(umask 077; echo "URL=unix://$sock" > "$work/cred")
"$bin" add platform --platform swarm://m1 --credentials "$work/cred" > "$work/add.txt" 2>&1

nodes() { "$bin" list nodes "$@" --output json 2> /dev/null | jq -r '[.nodes[] | "\(.hostname)|\(.role)|\(.availability)|\(.containers)"] | join(" ")'; }
test "$(nodes)" = 'node1|manager|active|2 node2|worker|active|2'
test "$(nodes --platform swarm://m1)" = 'node1|manager|active|2 node2|worker|active|2'
"$bin" list nodes > "$work/nodes.txt" 2>&1
grep -Eq '^node1 +manager \(leader\) +active +ready ' "$work/nodes.txt"
"$bin" list secrets --output json > "$work/secrets.json" 2> /dev/null
test "$(jq -r '[.secrets[].name] | join(" ")' "$work/secrets.json")" = shop_key
"$bin" list configs --platform swarm://m1 --output json > "$work/configs.json" 2> /dev/null
test "$(jq -r '[.configs[].name] | join(" ")' "$work/configs.json")" = shop_conf
# the manager gives a config's content: it is not passed on
content="$(jq -r '.configs[0].Spec.Data' "$root/lib/docker/fixtures/swarm.json")"
test -n "$content"; test "$content" != null
! grep -qF -- "$content" "$work/configs.json" || exit 1
rc=0; "$bin" list secrets --platform docker://m1 > "$work/no-swarm.txt" 2>&1 || rc=$?
test "$rc" = 2; grep -q VCFT1077E "$work/no-swarm.txt"

"$bin" update node --node swarm://m1/node/node2 --availability drain --dry-run true > "$work/dry.txt" 2>&1
grep -q 'Availability=drain' "$work/dry.txt"
test ! -s "$log"
"$bin" update node --node swarm://m1/node/node2 --availability drain > "$work/drain.txt" 2>&1
test "$(nodes)" = 'node1|manager|active|2 node2|worker|drain|2'
grep -q '"Role": *"worker"' "$log"
"$bin" update node --node swarm://m1/node/node2 --availability drain > "$work/again.txt" 2>&1
grep -q 'nothing to change' "$work/again.txt"
test "$(wc -l < "$log")" = 1
"$bin" update node --node swarm://m1/node/node2 --availability active > "$work/active.txt" 2>&1
test "$(nodes)" = 'node1|manager|active|2 node2|worker|active|2'
rc=0; "$bin" update node --node swarm://m1/node/node2 --availability off > "$work/off.txt" 2>&1 || rc=$?
test "$rc" != 0; grep -q drain "$work/off.txt"
rc=0; "$bin" update node --node swarm://m1/node/node9 --availability pause > "$work/node9.txt" 2>&1 || rc=$?
test "$rc" = 1; grep -q node9 "$work/node9.txt"
test "$(wc -l < "$log")" = 2

workloads() { "$bin" list workloads --platform swarm://m1 --output json 2> /dev/null | jq -r '[.workloads[].name] | sort | join(" ")'; }
test "$(workloads)" = 'j1 logger shop_web'
"$bin" delete workload --workload swarm://m1/service/shop_web --dry-run true > "$work/del-dry.txt" 2>&1
grep -q 'would be deleted with its 2 task(s)' "$work/del-dry.txt"
rc=0; "$bin" delete workload --workload swarm://m1/shop_web.2 > "$work/task.txt" 2>&1 || rc=$?
test "$rc" = 1; grep -q 'starts another in its place' "$work/task.txt"
test "$(workloads)" = 'j1 logger shop_web'
"$bin" delete workload --workload swarm://m1/service/shop_web > "$work/del.txt" 2>&1
test "$(workloads)" = 'j1 logger'
test "$(nodes)" = 'node1|manager|active|1 node2|worker|active|1'
test "$(tail -1 "$log" | xargs)" = 'DELETE /services/shop_web'
rc=0; "$bin" delete workload --workload swarm://m1/service/shop_web > "$work/gone.txt" 2>&1 || rc=$?
test "$rc" = 1
"$bin" list configs > "$work/configs.txt" 2>&1
grep -q '^shop_conf ' "$work/configs.txt"
