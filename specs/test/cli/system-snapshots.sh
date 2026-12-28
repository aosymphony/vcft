#!/usr/bin/env bash
# tests: create snapshot, list snapshots, show snapshot, revert snapshot, delete snapshot, run container, delete container
# The snapshots of a system container, kept by its own engine: on Incus and
# on Proxmox VE (stand-ins of their APIs, fixtures/system-stand-in.py) a
# snapshot is taken with its retention, listed, shown, gone back to and
# deleted; a dry run says the call and changes nothing; a name that is
# there, one that is not, a checkpoint, a name Proxmox VE does not take and a
# storage without snapshots are refused, in the engine's words. On Incus a
# container is made from an image of the public server, started and deleted;
# what an application container alone has is refused, and a running one is
# deleted by force alone.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
mkdir -p "$work/i" "$work/p"
python3 "$here/fixtures/system-stand-in.py" incus "$work/i/incus.sock" & i=$!
python3 "$here/fixtures/system-stand-in.py" proxmox "$work/p/port" & p=$!
trap 'kill "$i" "$p" 2>/dev/null || true' EXIT
for _ in $(seq 100); do [ -S "$work/i/incus.sock" ] && [ -s "$work/p/port" ] && break; sleep 0.1; done
umask 077
printf 'URL=http://127.0.0.1:%s\nTOKEN_ID=ao@pve!c\nTOKEN=s3cr3t-value\n' "$(cat "$work/p/port")" > "$work/pve.env"
"$bin" add platform --platform proxmox://pve1 --name pve1 --credentials "$work/pve.env" > "$work/add.txt" 2>&1 || { cat "$work/add.txt"; exit 1; }
"$bin" add engine --engine "incus:///system?socket=$work/i/incus.sock" --name inc > "$work/add.txt" 2>&1 || { cat "$work/add.txt"; exit 1; }
refused() { local why="$1" rc=0; shift; "$bin" "$@" > "$work/refused.txt" 2>&1 || rc=$?; test "$rc" != 0; grep -q -- "$why" "$work/refused.txt" || { cat "$work/refused.txt"; exit 1; }; }

for at in "i|incus:///system?socket=$work/i/incus.sock/web1|POST /1.0/instances/web1/snapshots" "p|proxmox://pve1/pve/200|POST /api2/json/nodes/pve/lxc/200/snapshot"; do
    d="$work/${at%%|*}"; rest="${at#*|}"; c="${rest%%|*}"; call="${rest#*|}"
    "$bin" list snapshots --container "$c" --output json 2> /dev/null | jq -e '.snapshots == []' > /dev/null
    "$bin" create snapshot --container "$c" --name before --retention 7d --dry-run true > "$work/dry.txt" 2>&1 || { cat "$work/dry.txt"; exit 1; }
    grep -q 'nothing was changed' "$work/dry.txt"
    test ! -e "$d/calls"
    "$bin" create snapshot --container "$c" --name before --retention 7d --output json > "$work/made.json" 2> "$work/err.txt" || { cat "$work/err.txt"; exit 1; }
    test "$(jq -r '"\(.ok)|\(.name)|\(.kind)"' "$work/made.json")" = 'true|before|engine'
    grep -qF "$call " "$d/calls"
    "$bin" list snapshots --container "$c" --output json 2> /dev/null | jq -e '.snapshots | length == 1 and .[0].name == "before" and .[0].at == "2026-01-02T03:04:05Z" and .[0].retention != ""' > /dev/null
    "$bin" show snapshot --container "$c" --name before > "$work/show.txt" 2> /dev/null; grep -q 'kept by its engine' "$work/show.txt"
    refused 'exists already' create snapshot --container "$c" --name before
    refused 'rootful Podman engine' create snapshot --container "$c" --name other --snapshot-kind checkpoint
    refused 'other' revert snapshot --container "$c" --name other
    "$bin" revert snapshot --container "$c" --name before > "$work/o.txt" 2>&1 || { cat "$work/o.txt"; exit 1; }
    "$bin" list events --container "$c" --output json 2> /dev/null | jq -e '[.events[].detail] | any(startswith("reverted to snapshot before"))' > /dev/null
    "$bin" delete snapshot --container "$c" --name before > "$work/o.txt" 2>&1 || { cat "$work/o.txt"; exit 1; }
    "$bin" list snapshots --container "$c" --output json 2> /dev/null | jq -e '.snapshots == []' > /dev/null
    touch "$d/full"
    refused 'storage does not support snapshots' create snapshot --container "$c" --name after
done
grep -qF 'PUT /1.0/instances/web1 {"restore":"before","stateful":false}' "$work/i/calls"
grep -qF 'POST /api2/json/nodes/pve/lxc/200/snapshot/before/rollback start=1' "$work/p/calls"
grep -q 'retention%3D7d' "$work/p/calls"
refused 'a letter' create snapshot --container proxmox://pve1/pve/200 --name 1st
! grep -rq 's3cr3t-value' "$work/refused.txt" "$work/o.txt" "$work/made.json" || exit 1

inc="incus:///system?socket=$work/i/incus.sock"
"$bin" run container --container "$inc/web2" --image debian/12 --memory 512MiB --label env=test --dry-run true > "$work/o.txt" 2>&1 || { cat "$work/o.txt"; exit 1; }
! grep -q 'POST /1.0/instances {' "$work/i/calls" || exit 1
"$bin" run container --container "$inc/web2" --image debian/12 --memory 512MiB --label env=test --output json > "$work/made.json" 2> "$work/err.txt" || { cat "$work/err.txt"; exit 1; }
test "$(jq -r '"\(.ok)|\(.state)|\(.image)"' "$work/made.json")" = 'true|running|debian/12'
grep -q 'POST /1.0/instances {.*"limits.memory":"536870912".*"user.env":"test"' "$work/i/calls"
refused 'exists already' create container --container "$inc/web2" --image debian/12
refused 'an application container' create container --container "$inc/web3" --image debian/12 --publish 80:80
refused 'stop it first' delete container --container "$inc/web2"
"$bin" delete container --container "$inc/web2" --force true > "$work/o.txt" 2>&1 || { cat "$work/o.txt"; exit 1; }
grep -q '^DELETE /1.0/instances/web2 ' "$work/i/calls"
"$bin" list containers --engine "$inc" --output json 2> /dev/null | jq -e '[.containers[].name] == ["web1"]' > /dev/null
