#!/usr/bin/env bash
# A container is created from an image the engine does not hold: the image
# is pulled by the digest the registry's index names, checked and tagged;
# run container creates and starts; a registry whose content differs is
# refused and the pulled image removed; pull image holds what is there
# already; commit container makes an image; delete container needs a
# stopped container or --force.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
e="podman:///user"
img="docker.io/library/ubuntu:24.04"

rc=0; "$bin" create container --container "$e/c1" > "$work/noimage.txt" 2>&1 || rc=$?
test "$rc" != 0
grep -q -- '--image' "$work/noimage.txt"
"$bin" create container --container "$e/c1" --image "$img" --env A=1 --publish 8081:80 --label env=test --command "sleep 60" --dry-run true > "$work/dry.txt" 2>&1
grep -q 'DRY RUN: nothing changed' "$work/dry.txt"
test ! -e "$STUB_DIR/c.c1"
if grep -q '^pull|' <<<"$(calls)"; then echo "container-lifecycle.sh:18: this must not have happened" >&2; exit 1; fi

"$bin" create container --container "$e/c1" --image "$img" --memory 1GiB --label env=test --output json > "$work/create.json" 2> /dev/null
test "$(jq -r '"\(.state)|\(.pulled.digest)|\(.pulled.verified)|\(.memory)"' "$work/create.json")" = "created|$digest|index|1GiB"
grep -qx "pull|--quiet|docker.io/library/ubuntu@$digest" <<<"$(calls)"
grep -qx "tag|docker.io/library/ubuntu@$digest|$img" <<<"$(calls)"
test "$(cstate c1)" = created
grep -qx 'env=test' "$STUB_DIR/l.c1"
rc=0; "$bin" create container --container "$e/c1" --image "$img" > "$work/twice.txt" 2>&1 || rc=$?
test "$rc" != 0

"$bin" run container --container "$e/c2" --image "$img" > "$work/run.txt" 2>&1
grep -q 'podman:///user/c2: created from docker.io/library/ubuntu:24.04; running' "$work/run.txt"
test "$(cstate c2)" = running
test "$(calls | grep -c '^pull|')" = 1

"$bin" pull image --source "$img" --output json > "$work/pull-held.json" 2> /dev/null
test "$(jq -r '.pulled' "$work/pull-held.json")" = false
"$bin" pull image --source docker.io/library/alpine:3 > "$work/pull.txt" 2>&1
grep -q "docker.io/library/alpine:3 on podman:///user: $digest (verified: index)" "$work/pull.txt"
# a registry that lies: what lands is not what its index names — refused, removed
printf 'sha256:%064d' 9 > "$STUB_DIR/pull-digest"
rc=0; "$bin" pull image --source docker.io/library/debian:12 > "$work/lies.txt" 2>&1 || rc=$?
test "$rc" != 0
if { _cap=$("$bin" list images 2> /dev/null) && grep -q 'debian' <<<"$_cap"; }; then echo "container-lifecycle.sh:42: this must not have happened" >&2; exit 1; fi
rm "$STUB_DIR/pull-digest"
# a digest given: pulled by it, the registry's index is not asked
pinned="sha256:$(printf '%064d' 5)"
"$bin" pull image --source docker.io/library/debian:12 --digest "$pinned" > "$work/digest.txt" 2>&1
grep -q "$pinned (verified: pinned)" "$work/digest.txt"
grep -qx "pull|--quiet|docker.io/library/debian@$pinned" <<<"$(calls)"
! grep -q 'manifest|inspect|docker.io/library/debian:12$' <<<"$(calls)" || test "$(calls | grep -c 'manifest|inspect|docker.io/library/debian:12$')" = 1

"$bin" commit container --container "$e/c2" --name localhost/c2-image:1 > "$work/commit.txt" 2>&1
grep -q 'podman:///user/c2: committed as localhost/c2-image:1' "$work/commit.txt"
"$bin" list images > "$work/images.txt" 2>&1
grep -q '^localhost/c2-image:1 ' "$work/images.txt"
rc=0; "$bin" commit container --container "$e/nosuch" --name localhost/x:1 > "$work/commit-none.txt" 2>&1 || rc=$?
test "$rc" != 0

rc=0; "$bin" delete container --container "$e/c2" > "$work/delete-running.txt" 2>&1 || rc=$?
test "$rc" != 0
test -e "$STUB_DIR/c.c2"
"$bin" delete container --container "$e/c2" --force true --dry-run true > "$work/delete-dry.txt" 2>&1
grep -q 'DRY RUN: nothing changed' "$work/delete-dry.txt"
test -e "$STUB_DIR/c.c2"
"$bin" delete container --container "$e/c2" --force true > "$work/delete-force.txt" 2>&1
test ! -e "$STUB_DIR/c.c2"
"$bin" delete container --container "$e/c1" > "$work/delete.txt" 2>&1
grep -q 'container podman:///user/c1 deleted' "$work/delete.txt"
test ! -e "$STUB_DIR/c.c1"
rc=0; "$bin" delete container --container "$e/c1" > "$work/delete-none.txt" 2>&1 || rc=$?
test "$rc" != 0
"$bin" list events --output json > "$work/events.json" 2> /dev/null
for c in 'create container' 'run container' 'commit container' 'delete container'; do
    jq -e --arg c "$c" '.events[] | select(.command == $c and .outcome == "ok")' "$work/events.json" > /dev/null
done
