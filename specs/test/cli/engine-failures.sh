#!/usr/bin/env bash
# kinds: failure
# The engine fails: a start Podman refuses leaves the container as it was,
# exits 1 with the engine's reason and is recorded as failed; an engine that
# does not answer is given up at the time limit, not waited for; a pull the
# registry refuses holds no image; a snapshot whose commit fails is not
# listed; an engine whose socket is gone is named by every command; a
# registry file that does not parse is named, never overwritten; an events
# file that cannot be written does not fail the command.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
e="podman:///user"
container web running
container db exited

# the engine refuses the start
echo 'unable to start container "db": crun: executable file `/bin/app` not found: No such file or directory' > "$STUB_DIR/fail.start"
rc=0; "$bin" start container --container "$e/db" > "$work/start.txt" 2>&1 || rc=$?
test "$rc" = 1
grep -q 'executable file `/bin/app` not found' "$work/start.txt"
test "$(cstate db)" = exited
"$bin" list events --container "$e/db" --output json > "$work/events.json" 2> /dev/null
test "$(jq -r '.events[0] | "\(.command)|\(.outcome)"' "$work/events.json")" = 'start container|failed'
rm "$STUB_DIR/fail.start"
"$bin" start container --container "$e/db" > "$work/start-ok.txt" 2>&1
test "$(cstate db)" = running

# the engine does not answer: given up at the time limit
echo 30 > "$STUB_DIR/slow"
t0=$(date +%s)
rc=0; AO_VCFT_PODMAN_TIMEOUT=2 "$bin" verify engine > "$work/slow.txt" 2>&1 || rc=$?
t1=$(date +%s)
rm "$STUB_DIR/slow"
test "$rc" = 1
test $((t1 - t0)) -lt 20
grep -Eq 'no answer|within 2 s|time limit' "$work/slow.txt"

# the registry refuses the pull: no image held, nothing tagged
echo 'initializing source docker://docker.io/library/alpine: reading manifest: unauthorized' > "$STUB_DIR/fail.pull"
rc=0; "$bin" pull image --source docker.io/library/alpine:3 > "$work/pull.txt" 2>&1 || rc=$?
test "$rc" != 0
grep -q 'unauthorized' "$work/pull.txt"
if grep -q '^i\.docker.io_library_alpine' <<<"$(ls "$STUB_DIR")"; then echo "engine-failures.sh:42: this must not have happened" >&2; exit 1; fi
if grep -q '^tag|' <<<"$(calls)"; then echo "engine-failures.sh:43: this must not have happened" >&2; exit 1; fi
rm "$STUB_DIR/fail.pull"

# the commit of a snapshot fails: no snapshot afterwards
echo 'committing container: no space left on device' > "$STUB_DIR/fail.commit"
rc=0; "$bin" create snapshot --container "$e/web" --name s1 > "$work/snapshot.txt" 2>&1 || rc=$?
test "$rc" = 1
grep -q 'no space left on device' "$work/snapshot.txt"
rm "$STUB_DIR/fail.commit"
"$bin" list snapshots --container "$e/web" > "$work/snapshots.txt" 2>&1
grep -qx 'no snapshot' "$work/snapshots.txt"

# the containers are not read: an image or a volume is not called unused
echo 'reading the store: input/output error' > "$STUB_DIR/fail.ps"
"$bin" create volume --volume "$e/volume/kept" > /dev/null 2>&1
"$bin" show volume --volume "$e/volume/kept" > "$work/volume.txt" 2>&1
grep -q 'mounted by: not read: .*input/output error' "$work/volume.txt"
rm "$STUB_DIR/fail.ps"
# the images are not read: no snapshot is overwritten, "no snapshot" is not said
"$bin" create snapshot --container "$e/web" --name kept > /dev/null 2>&1
echo 'reading the store: input/output error' > "$STUB_DIR/fail.images"
: > "$STUB_DIR/calls"
rc=0; "$bin" create snapshot --container "$e/web" --name kept > "$work/again.txt" 2>&1 || rc=$?
test "$rc" = 1
if grep -Eq '(^|\|)commit\|' "$STUB_DIR/calls"; then echo "engine-failures.sh: the snapshot kept was overwritten" >&2; exit 1; fi
rc=0; "$bin" list snapshots --container "$e/web" > "$work/unread.txt" 2>&1 || rc=$?
test "$rc" = 1
rm "$STUB_DIR/fail.images"
"$bin" delete snapshot --container "$e/web" --name kept > /dev/null 2>&1

# the socket is gone: every command names the engine and its reason
touch "$STUB_DIR/unreachable"
rc=0; "$bin" stop container --container "$e/web" > "$work/gone-stop.txt" 2>&1 || rc=$?
test "$rc" != 0
grep -q 'unable to connect to Podman socket' "$work/gone-stop.txt"
rc=0; "$bin" list images > "$work/gone-images.txt" 2>&1 || rc=$?
grep -q 'not reached' "$work/gone-images.txt"
rm "$STUB_DIR/unreachable"
test "$(cstate web)" = running

# an events file that cannot be written: said, and the command still succeeds
mkdir "$work/ro"; chmod 0555 "$work/ro"
AO_VCFT_EVENTS_FILE="$work/ro/sub/events.jsonl" "$bin" stop container --container "$e/web" --timeout 1 > "$work/noevents.txt" 2>&1
test "$(cstate web)" = exited
grep -q "$work/ro/sub/events.jsonl" "$work/noevents.txt"
chmod 0755 "$work/ro"

# a registry that does not parse: named, refused, the file as it was
"$bin" add engine --engine podman://h1 --name h1 > /dev/null 2>&1
reg="$AO_DATA/estm/platforms.yaml"
printf 'engines: [this is: not: yaml\n' > "$reg"
cp "$reg" "$work/broken.yaml"
rc=0; "$bin" list engines > "$work/broken.txt" 2>&1 || rc=$?
test "$rc" = 1
grep -q 'does not parse' "$work/broken.txt"
rc=0; "$bin" add engine --engine podman://h2 > "$work/broken-add.txt" 2>&1 || rc=$?
test "$rc" = 1
cmp "$reg" "$work/broken.yaml"
