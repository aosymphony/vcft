#!/usr/bin/env bash
# kinds: integration
# tests: migrate container, migrate pod, migrate stack, receive container
# A CONTAINER MOVES TO ANOTHER HOST (docs/md/migration.md) — two nodes of one
# estate (AO_NODE), each a stand-in engine; ao02 does its steps itself, asked
# through its node API (fixtures/node-api-stand-in.py checks the signature as
# the daemon does):
#   1 what speaks against it is named, nothing changed: its volume, its own
#     layer, no such host, a container of that name there, a pod's container
#   2 a dry run asks both hosts and changes nothing
#   3 it moves: made there before it stops here, its volume's data copied
#     after, started there, removed here; the move's files are gone
#   4 what does not start there is taken back and runs here again
#   5 the other node's steps refuse a name that is no move's and a step that
#     is none
# Skips without jq.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
command -v jq > /dev/null || { echo "SKIP: jq is needed"; exit 77; }
me="$(id -un)"
store="$tmp/estate"; stub2="$tmp/engine-ao02"
mkdir -p "$store/nodes" "$stub2" "$AO_DATA/vcft"
export AO_ESTM_COLLECT_SYSTEM_PODMAN=socket AO_ESTATE_STORE="$store" AO_NODE=ao01
(umask 077; printf '%s' 0123456789abcdef0123456789abcdef0123456789abcdef > "$store/node.key")
echo "$digest" > "$stub2/index-digest"
python3 "$here/fixtures/node-api-stand-in.py" "$work/port" "$work/node-api.log" "$store" ao02 "$bin" "$stub2" &
peer=$!
trap 'kill "$peer" 2>/dev/null || true' EXIT
for _ in $(seq 100); do [ -s "$work/port" ] && break; sleep 0.1; done
printf 'node: ao01\napi: http://127.0.0.1:9\n' > "$store/nodes/ao01.yaml"
printf 'node: ao02\napi: http://127.0.0.1:%s\n' "$(cat "$work/port")" > "$store/nodes/ao02.yaml"
a="podman+node://ao01/user?account=$me"; b="podman+node://ao02/user?account=$me"
img="docker.io/library/ubuntu:24.04"
no() { # no <words it says> <arguments of migrate …>: refused, the engine asked to change nothing
    local want="$1" rc=0; shift
    "$bin" migrate "$@" > "$work/no.txt" 2>&1 || rc=$?
    test "$rc" = 1 || { echo "migrate $* ended $rc" >&2; cat "$work/no.txt" >&2; exit 1; }
    grep -qF -- "$want" "$work/no.txt" || { cat "$work/no.txt" >&2; exit 1; }
}
changed() { grep -E '^(create|start|stop|rm|volume\|(create|rm|import)|load|pull)' "$1/calls" 2> /dev/null || true; }

"$bin" pull image --engine "$a" --source "$img" > "$work/pull.txt" 2>&1
"$bin" create volume --volume "$a/volume/web-data" > /dev/null 2>&1
"$bin" create container --container "$a/web" --image "$img" --volume web-data:/data --env MODE=prod > "$work/create.txt" 2>&1
"$bin" start container --container "$a/web" > /dev/null 2>&1
echo 'the data' > "$STUB_DIR/vd.web-data"
before="$(changed "$STUB_DIR")"

# 1 what speaks against it
no 'the volume web-data is on this host' container --container "$a/web" --host host:ao02
no 'no engine of host:ao09' container --container "$a/web" --host host:ao09 --copy-storage true
no 'already' container --container "$a/web" --host host:ao01 --copy-storage true
echo '{"changed":["/etc","/run"],"added":["/etc/mine","/run/pid"]}' > "$STUB_DIR/diff.web"
no '/etc/mine' container --container "$a/web" --host host:ao02 --copy-storage true
echo running > "$stub2/c.web"; echo "$img" > "$stub2/img.web"; : > "$stub2/l.web"
no 'a container web is there already' container --container "$a/web" --host host:ao02 --copy-storage true --discard-changes true
rm "$stub2/c.web" "$stub2/img.web" "$stub2/l.web"
# another container writes to the volume: its copy would not be whole
"$bin" create container --container "$a/writer" --image "$img" --volume web-data:/in > /dev/null 2>&1
"$bin" start container --container "$a/writer" > /dev/null 2>&1
no 'the volume web-data is written to by writer too' container --container "$a/web" --host host:ao02 --copy-storage true --discard-changes true
"$bin" delete container --container "$a/writer" --force true > /dev/null 2>&1
before="$(changed "$STUB_DIR")"
# a must rule of the suite against the other host (a stand-in of `aoex vift list placement-rules`): refused by its name
printf '#!/bin/sh\n[ "$1 $2" = "list placement-rules" ] || exit 9\necho '"'"'{"rules":[{"name":"keep-off","rule":"off","workloads":["web"],"hosts":["ao02"],"strength":"must"}]}'"'"'\n' > "$work/aoex-vift"; chmod +x "$work/aoex-vift"
export AOEX_VIFT_BIN="$work/aoex-vift"
no 'the rule keep-off: it keeps off ao02' container --container "$a/web" --host host:ao02 --copy-storage true --discard-changes true
unset AOEX_VIFT_BIN

# 2 the dry run
"$bin" migrate container --container "$a/web" --host host:ao02 --copy-storage true --discard-changes true --dry-run true --output json > "$work/dry.json" 2> /dev/null
test "$(jq -r '"\(.dry_run)|\(.changed)"' "$work/dry.json")" = 'true|false'
grep -q 'volume export' "$work/dry.json"
test "$(changed "$STUB_DIR")" = "$before"
test -z "$(changed "$stub2")"

# 3 it moves
"$bin" migrate container --container "$a/web" --host host:ao02 --copy-storage true --discard-changes true --timeout 10s --output json > "$work/move.json" 2> "$work/move.txt" || { cat "$work/move.txt" >&2; exit 1; }
test "$(jq -r '"\(.ok)|\(.state)|\(.moved_to)|\(.copied_volumes[0])"' "$work/move.json")" = "true|running|$b/web|web-data"
test ! -e "$STUB_DIR/c.web"
test "$(cat "$stub2/c.web")" = running
test "$(cat "$stub2/vd.web-data")" = 'the data'
grep -qx -- '--env=MODE=prod' "$stub2/w.web"
test -e "$STUB_DIR/v.web-data"
test -z "$(ls -A "$store/vcft/moves")"
# the steps came to ao02 signed, in their order
test "$(jq -r 'select(.argv[0] == "receive" and .refused == null) | .argv[.argv | index("--step") + 1]' "$work/node-api.log" | tail -3 | tr '\n' ' ')" = 'check make start '
"$bin" list events --output json > "$work/events.json" 2> /dev/null
grep -q 'migrate container' "$work/events.json"

# 4 what does not start there is taken back, and runs here again
"$bin" create container --container "$a/db" --image "$img" > /dev/null 2>&1
"$bin" start container --container "$a/db" > /dev/null 2>&1
echo 'the port is taken' > "$stub2/fail.start"
no 'it runs here again' container --container "$a/db" --host host:ao02 --timeout 5s
grep -q 'the port is taken' "$work/no.txt"
rm "$stub2/fail.start"
test "$(cstate db)" = running
test ! -e "$stub2/c.db"
# … and what is not made there never stops here
stops="$(grep -c '^stop' "$STUB_DIR/calls")"
echo 'no space left on device' > "$stub2/fail.create"
no 'it stays here' container --container "$a/db" --host host:ao02
rm "$stub2/fail.create"
test "$(grep -c '^stop' "$STUB_DIR/calls")" = "$stops"
test "$(cstate db)" = running

# a pod moves as a whole; its container alone does not
"$bin" create pod --pod "$a/pod/app" > /dev/null 2>&1
"$bin" create container --container "$a/app-a" --image "$img" --pod app > /dev/null 2>&1
"$bin" start pod --pod "$a/pod/app" > /dev/null 2>&1
no 'migrate pod' container --container "$a/app-a" --host host:ao02
"$bin" migrate pod --pod "$a/pod/app" --host host:ao02 --output json > "$work/pod.json" 2> "$work/pod.txt" || { cat "$work/pod.txt" >&2; exit 1; }
test ! -e "$STUB_DIR/p.app"
test -e "$stub2/p.app"
test -e "$stub2/c.app-a"

# a stack moves as a whole, its definition with it; one of its containers alone does not
mkdir -p shop
printf 'services:\n  web:\n    image: docker.io/library/ubuntu:24.04\n    environment: {PASSWORD: hush-hush}\n    depends_on: [db]\n  db: {image: "docker.io/library/ubuntu:24.04", volumes: ["data:/data"]}\nvolumes: {data: {}}\n' > shop/compose.yaml
"$bin" apply stack --source shop --engine "$a" > "$work/stack.txt" 2>&1 || { cat "$work/stack.txt" >&2; exit 1; }
echo 'the orders' > "$STUB_DIR/vd.shop_data"
no 'migrate stack' container --container "$a/shop-web-1" --host host:ao02 --copy-storage true
no 'the volume shop_data is on this host' stack --stack "$a/stack/shop" --host host:ao02
no 'vcft did not bring it up' stack --stack "$a/stack/nosuch" --host host:ao02 --copy-storage true
"$bin" migrate stack --stack "$a/stack/shop" --host host:ao02 --copy-storage true --dry-run true > "$work/stack-dry.txt" 2>&1
test ! -e "$stub2/c.shop-db-1"
test "$(cstate shop-db-1) $(cstate shop-web-1)" = 'running running'
# what does not start there: all of it is taken back, all of it runs here again
echo 'the port is taken' > "$stub2/fail.start"
no 'it runs here again' stack --stack "$a/stack/shop" --host host:ao02 --copy-storage true --timeout 5s
rm "$stub2/fail.start"
test "$(cstate shop-db-1) $(cstate shop-web-1)" = 'running running'
test ! -e "$stub2/c.shop-db-1"; test ! -e "$stub2/c.shop-web-1"; test ! -e "$stub2/v.shop_data"
from="$(wc -l < "$STUB_DIR/calls")"; from2="$(wc -l < "$stub2/calls")"
"$bin" migrate stack --stack "$a/stack/shop" --host host:ao02 --copy-storage true --timeout 10s --output json > "$work/stack.json" 2> "$work/stack.txt" || { cat "$work/stack.txt" >&2; exit 1; }
test "$(jq -r '"\(.ok)|\(.moved_to)|\(.copied_volumes[0])"' "$work/stack.json")" = "true|$b/stack/shop|shop_data"
test "$(cat "$stub2/c.shop-db-1") $(cat "$stub2/c.shop-web-1")" = 'running running'
test "$(cat "$stub2/vd.shop_data")" = 'the orders'
test ! -e "$STUB_DIR/c.shop-db-1"; test ! -e "$STUB_DIR/c.shop-web-1"
# stopped from the last to the first, started from the first to the last
test "$(tail -n +$((from + 1)) "$STUB_DIR/calls" | grep '^stop' | grep -o 'shop-[a-z]*-1' | paste -sd' ')" = 'shop-web-1 shop-db-1'
test "$(tail -n +$((from2 + 1)) "$stub2/calls" | grep '^start' | grep -o 'shop-[a-z]*-1' | paste -sd' ')" = 'shop-db-1 shop-web-1'
! grep -q hush-hush "$STUB_DIR/calls" "$stub2/calls" "$work/stack.json" "$work/stack.txt" || exit 1
"$bin" list stacks --engine "$a" --output json 2> /dev/null | jq -e '[.stacks[] | select(.name == "shop")] == []' > /dev/null
test -n "$(find "$tmp" -path '*stacks*ao02*shop/current.json')"

# 5 the steps on the other node
for args in "--move ../x --step check" "--move nosuch --step check" "--move x --step all"; do
    rc=0; "$bin" receive container --engine "$a" $args > "$work/receive.txt" 2>&1 || rc=$?
    test "$rc" = 1 || { cat "$work/receive.txt" >&2; exit 1; }
done
echo "migrate-container: ok"
