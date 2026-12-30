#!/usr/bin/env bash
# A snapshot of a container is a commit: taken, listed, shown with who took
# it, reverted to (clone, delete, rename, start) and deleted; a checkpoint
# on a rootless engine is refused before the engine is asked and taken on a
# rootful one; a name taken twice and an unknown snapshot are refused.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
e="podman:///user"
container web running
"$bin" list snapshots > "$work/none.txt" 2>&1
grep -qx 'no snapshot' "$work/none.txt"
"$bin" create snapshot --container "$e/web" --name before-patch --retention 7d --output json > "$work/create.json" 2> /dev/null
test "$(jq -r '"\(.kind)|\(.image)"' "$work/create.json")" = 'commit|localhost/vcft-snapshot/web:before-patch'
grep -q '^commit|--quiet|--change|LABEL ao.vcft.snapshot=before-patch|--change|LABEL ao.vcft.snapshot.of=podman:///user/web' <<<"$(calls)"
rc=0; "$bin" create snapshot --container "$e/web" --name before-patch > "$work/twice.txt" 2>&1 || rc=$?
test "$rc" != 0
rc=0; "$bin" create snapshot --container "$e/nosuch" --name s1 > "$work/noctr.txt" 2>&1 || rc=$?
test "$rc" != 0

"$bin" list snapshots --container "$e/web" --output json > "$work/list.json" 2> /dev/null
test "$(jq -r '.snapshots[] | "\(.name)|\(.kind)"' "$work/list.json")" = 'before-patch|commit'
"$bin" show snapshot --container "$e/web" --name before-patch > "$work/show.txt" 2>&1
grep -q '^before-patch of podman:///user/web — commit' "$work/show.txt"
grep -q '^image: localhost/vcft-snapshot/web:before-patch' "$work/show.txt"
rc=0; "$bin" show snapshot --container "$e/web" --name nosuch > "$work/show-none.txt" 2>&1 || rc=$?
test "$rc" != 0

: > "$STUB_DIR/calls"
"$bin" revert snapshot --container "$e/web" --name before-patch > "$work/revert.txt" 2>&1
grep -q 'reverted to snapshot before-patch (commit)' "$work/revert.txt"
test "$(calls | grep -E '^(tag|container\|clone|rm|rename|start)\|' | cut -d'|' -f1 | paste -sd,)" = 'tag,container,rename,rename,start,rm'
test "$(cstate web)" = running
rc=0; "$bin" revert snapshot --container "$e/web" --name nosuch > "$work/revert-none.txt" 2>&1 || rc=$?
test "$rc" != 0

# a checkpoint needs a rootful engine: refused before the engine is asked
rc=0; "$bin" create snapshot --container "$e/web" --name cp1 --snapshot-kind checkpoint > "$work/checkpoint.txt" 2>&1 || rc=$?
test "$rc" = 1
grep -q 'VCFT1052E' "$work/checkpoint.txt"
if grep -q 'checkpoint' <<<"$(calls)"; then echo "snapshots.sh:39: this must not have happened" >&2; exit 1; fi
touch "$STUB_DIR/rootful"
"$bin" create snapshot --container "$e/web" --name cp2 --snapshot-kind checkpoint --output json > "$work/cp2.json" 2> /dev/null
test "$(jq -r '.kind' "$work/cp2.json")" = checkpoint
grep -q '^container|checkpoint|--export|' <<<"$(calls)"
"$bin" list snapshots --container "$e/web" --output json > "$work/list2.json" 2> /dev/null
test "$(jq -r '[.snapshots[] | "\(.name):\(.kind)"] | sort | join(",")' "$work/list2.json")" = 'before-patch:commit,cp2:checkpoint'

"$bin" delete snapshot --container "$e/web" --name before-patch > "$work/delete.txt" 2>&1
grep -q 'snapshot before-patch deleted' "$work/delete.txt"
grep -qx 'rmi|localhost/vcft-snapshot/web:before-patch' <<<"$(calls)"
rc=0; "$bin" delete snapshot --container "$e/web" --name before-patch > "$work/delete-none.txt" 2>&1 || rc=$?
test "$rc" != 0

# a revert that breaks off leaves the container as it was: nothing of it is deleted first
container keep running
"$bin" create snapshot --container keep --name k1 > /dev/null 2>&1
echo "no space left on device" > "$STUB_DIR/fail.start"
rc=0; "$bin" revert snapshot --container keep --name k1 > "$work/broken.txt" 2>&1 || rc=$?
rm "$STUB_DIR/fail.start"
test "$rc" = 1; grep -q 'no space left on device' "$work/broken.txt"
test -e "$STUB_DIR/c.keep"; test ! -e "$STUB_DIR/c.keep-vcft-aside"
test "$(cat "$STUB_DIR/img.keep")" = docker.io/library/ubuntu:24.04
# a checkpoint whose archive is gone is refused before the container is touched
touch "$STUB_DIR/rootful"
"$bin" start container --container keep > /dev/null 2>&1
"$bin" create snapshot --container keep --name cp1 --snapshot-kind checkpoint > /dev/null 2>&1
find "$AO_DATA" -name cp1.tar.gz -delete
: > "$STUB_DIR/calls"
rc=0; "$bin" revert snapshot --container keep --name cp1 > "$work/gone.txt" 2>&1 || rc=$?
test "$rc" = 1; grep -q 'cp1.tar.gz is not there' "$work/gone.txt"
test "$(cstate keep)" = running
if grep -Eq '^(rm|stop|rename)' <<<"$(calls)"; then echo 'snapshots.sh: the container was touched' >&2; exit 1; fi
