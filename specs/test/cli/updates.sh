#!/usr/bin/env bash
# A container gets another image: previewed, made again with everything it
# was made with, the former one kept; rolled back, and forward again; one
# that does not start is put back. A setting the engine changes at once does
# not make it again. Its software is read from its own files, each version
# with its source.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
e="podman:///user"; t="$e/web"
command -v jq > /dev/null || { echo "SKIP: jq is needed"; exit 77; }
"$bin" run container --container "$t" --image docker.io/library/nginx:1.27 --publish 8080:80 --volume data:/data --secret db=PASS --restart always --health-cmd true > "$work/run.txt" 2>&1
grep -q -- '--secret|db,type=env,target=PASS' <<<"$(calls)"
"$bin" pull image --source docker.io/library/nginx:1.28 > "$work/pull.txt" 2>&1

"$bin" update container --container "$t" --image docker.io/library/nginx:1.28 --dry-run true > "$work/dry.txt" 2>&1
grep -q 'would run: [^ ]* create .*--publish 8080:80.*docker.io/library/nginx:1.28' <<<"$(tr '=' ' ' < "$work/dry.txt")"
test "$(grep -c '^create|' <<<"$(calls)")" = 1
"$bin" update container --container "$t" --image docker.io/library/nginx:1.28 > "$work/update.txt" 2>&1
grep -q 'VCFT1032S' "$work/update.txt"
test "$(cat "$STUB_DIR/img.web") $(cstate web)" = "docker.io/library/nginx:1.28 running"
test "$(cat "$STUB_DIR/img.web-vcft-previous") $(cstate web-vcft-previous)" = "docker.io/library/nginx:1.27 exited"
"$bin" rollback container --container "$t" > "$work/back.txt" 2>&1
test "$(cat "$STUB_DIR/img.web") $(cat "$STUB_DIR/img.web-vcft-previous")" = "docker.io/library/nginx:1.27 docker.io/library/nginx:1.28"
"$bin" rollback container --container "$t" > "$work/forward.txt" 2>&1
test "$(cat "$STUB_DIR/img.web")" = docker.io/library/nginx:1.28

# at once: no new container
n="$(grep -c '^create|' <<<"$(calls)")"
"$bin" update container --container "$t" --memory 512MiB > "$work/memory.txt" 2>&1
test "$(grep -c '^create|' <<<"$(calls)")" = "$n"
# the new one does not start: the former one is back
echo "OCI runtime error: exec format error" > "$STUB_DIR/fail.start@web"
rc=0; "$bin" update container --container "$t" --image docker.io/library/nginx:1.27 > "$work/broken.txt" 2>&1 || rc=$?
rm "$STUB_DIR/fail.start@web"
test "$rc" = 1
test "$(cat "$STUB_DIR/img.web")" = docker.io/library/nginx:1.28
container kept running ao.owner=prot
rc=0; "$bin" update container --container "$e/kept" --image docker.io/library/nginx:1.28 > "$work/owned.txt" 2>&1 || rc=$?
test "$rc" = 1
container alone running
rc=0; "$bin" rollback container --container "$e/alone" > "$work/alone.txt" 2>&1 || rc=$?
test "$rc" = 1

container gone exited; container gone-vcft-previous exited
"$bin" delete container --container "$e/gone" > "$work/gone.txt" 2>&1
test ! -e "$STUB_DIR/c.gone"; test ! -e "$STUB_DIR/c.gone-vcft-previous"

# a pod without containers has nothing to update
"$bin" create pod --pod "$e/pod/p1" > /dev/null 2>&1
rc=0; "$bin" update pod --pod "$e/pod/p1" --pull true > "$work/pod.txt" 2>&1 || rc=$?
test "$rc" = 1
rc=0; "$bin" rollback pod --pod "$e/pod/p1" > "$work/pod-back.txt" 2>&1 || rc=$?
test "$rc" = 1

# the software: unknown until read, then with its source
"$bin" list software --container "$t" --output json > "$work/none.json" 2> /dev/null
test "$(jq -r '.software.os' "$work/none.json")" = unknown
printf "%064d" 5 > "$STUB_DIR/id.web"; fs="$STUB_DIR/fs.web"; mkdir -p "$fs/usr/lib" "$fs/etc" "$fs/lib/apk/db"
printf 'NAME="Alpine Linux"\nVERSION_ID=3.21.3\nPRETTY_NAME="Alpine Linux v3.21"\n' > "$fs/usr/lib/os-release"
printf 'P:busybox\nV:1.37.0-r12\nA:x86_64\nF:bin\nR:busybox\n\nP:bash\nV:5.2.37-r0\nA:x86_64\nF:bin\nR:bash\n\n' > "$fs/lib/apk/db/installed"
"$bin" detect software --container "$t" --dry-run true > "$work/software-dry.txt" 2>&1
! grep -q '^cp|' <<<"$(calls)" || exit 1
"$bin" detect software --container "$t" --output json > "$work/software.json" 2> "$work/software.err"
test "$(jq -r '[.software.os, .software.os_source, .software.packages_source, .software.application] | join("|")' "$work/software.json")" = 'Alpine Linux v3.21|os-release|apk|unknown'
test "$(jq -r '.packages[] | select(.name == "busybox") | .version' "$work/software.json")" = 1.37.0-r12
test -n "$(jq -r '.software.application_reason' "$work/software.json")"
"$bin" show container --container "$t" > "$work/show.txt" 2>&1
grep -q '^software: Alpine Linux v3.21; application unknown' "$work/show.txt"
! grep -q '^exec|' <<<"$(calls)" || exit 1
