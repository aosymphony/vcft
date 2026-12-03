#!/usr/bin/env bash
# kinds: integration
# needs: podman — a rootless engine with a store of the case's own (CONTAINERS_STORAGE_CONF, CONTAINERS_CONF) and a registry it reaches, and AO_VCFT_LIVE=1
# LIVE, against the real podman: an image pulled by its index digest, a
# volume and a network made, a container run with them, a command executed
# in it, paused and unpaused, snapshotted, changed and reverted (the
# snapshot's file is back), its logs, processes and stats read, its files
# listed and copied out (never exec), stopped and
# deleted with everything the case made — by exact name. Skips (77) without
# AO_VCFT_LIVE=1, without podman, or when CONTAINERS_STORAGE_CONF and
# CONTAINERS_CONF do not name a store of the test's own: the user's own
# containers and images are never touched.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
[ "${AO_VCFT_LIVE:-}" = 1 ] || { echo "SKIP: live — set AO_VCFT_LIVE=1 on a host with podman and a store of the test's own"; exit 77; }
command -v podman > /dev/null || { echo "SKIP: podman is not installed"; exit 77; }
[ -n "${CONTAINERS_STORAGE_CONF:-}" ] && [ -n "${CONTAINERS_CONF:-}" ] || { echo "SKIP: CONTAINERS_STORAGE_CONF and CONTAINERS_CONF must name a store of the test's own"; exit 77; }
unset AO_VCFT_PODMAN_BINARY STUB_DIR
export AO_VCFT_PODMAN_TIMEOUT=300
image="${AO_VCFT_LIVE_IMAGE:-docker.io/library/alpine:latest}"
ctr="vcft-cli-$$"; e="podman:///user"; t="$e/$ctr"; vol="$ctr-vol"; net="$ctr-net"
cleanup() {
    "$bin" delete container --target "$t" --force true > /dev/null 2>&1 || true
    "$bin" delete network --target "$net" --force true > /dev/null 2>&1 || true
    "$bin" delete volume --target "$vol" --force true > /dev/null 2>&1 || true
    podman rmi --force "localhost/vcft-snapshot/$ctr:s1" "localhost/vcft/$ctr:reverted-s1" > /dev/null 2>&1 || true
}
trap cleanup EXIT

"$bin" verify engine > "$work/verify.txt" 2>&1
grep -q 'podman:///user reached' "$work/verify.txt"
"$bin" probe engine --output json > "$work/probe.json" 2> /dev/null
grep -q '"running"' "$work/probe.json"
"$bin" pull image --source "$image" --output json > "$work/pull.json" 2> /dev/null
grep -q '^sha256:' <<<"$(jq -r '.digest' "$work/pull.json")"
"$bin" create volume --target "$vol" > "$work/volume.txt" 2>&1
"$bin" create network --target "$net" > "$work/network.txt" 2>&1
"$bin" run container --target "$t" --image "$image" --volume "$vol:/data" --network "$net" --memory 256MiB --output json > "$work/run.json" 2> /dev/null
test "$(jq -r '.state' "$work/run.json")" = running
"$bin" exec container --target "$t" --command 'echo snap > /marker && echo written' > "$work/exec.txt" 2>&1
grep -qx written "$work/exec.txt"
"$bin" pause container --target "$t" > "$work/pause.txt" 2>&1
"$bin" status container --target "$t" --output json > "$work/status.json" 2> /dev/null
test "$(jq -r '.state' "$work/status.json")" = paused
"$bin" unpause container --target "$t" > "$work/unpause.txt" 2>&1
"$bin" top container --target "$t" > "$work/top.txt" 2>&1
grep -q 'COMMAND' "$work/top.txt"
"$bin" stats container --target "$t" > "$work/stats.txt" 2>&1
grep -q 'memory' "$work/stats.txt"
"$bin" logs container --target "$t" --tail 5 > "$work/logs.txt" 2>&1

"$bin" create snapshot --target "$t" --name s1 > "$work/snap.txt" 2>&1
"$bin" exec container --target "$t" --command 'rm /marker' > /dev/null 2>&1
"$bin" revert snapshot --target "$t" --name s1 --output json > "$work/revert.json" 2> /dev/null
test "$(jq -r '.state' "$work/revert.json")" = running
"$bin" exec container --target "$t" --command 'cat /marker' > "$work/marker.txt" 2>&1
grep -qx snap "$work/marker.txt"
"$bin" list snapshots --target "$t" --output json > "$work/snaps.json" 2> /dev/null
test "$(jq -r '.snapshots[0].name' "$work/snaps.json")" = s1

"$bin" restart container --target "$t" --timeout 1 > "$work/restart.txt" 2>&1
# its files, read only: copied out by podman (cp), never exec
"$bin" list files --target "$t" --path /etc > "$work/files.txt" 2>&1
grep -Eq ' (passwd|os-release)$' "$work/files.txt"
"$bin" show file --target "$t" --path /etc/passwd > "$work/passwd.txt" 2>&1
grep -q '^root:' "$work/passwd.txt"
"$bin" show file --target "$t" --path /bin/busybox --file "$work/busybox.copy" > /dev/null 2>&1 || "$bin" show file --target "$t" --path /bin/sh --file "$work/busybox.copy" > /dev/null 2>&1
test -s "$work/busybox.copy" && test "$(stat -c %a "$work/busybox.copy")" = 600
"$bin" stop container --target "$t" --timeout 1 > "$work/stop.txt" 2>&1
"$bin" delete snapshot --target "$t" --name s1 > "$work/snap-delete.txt" 2>&1
"$bin" delete container --target "$t" > "$work/delete.txt" 2>&1
if podman container exists "$ctr"; then echo "podman-live.sh:63: this must not have happened" >&2; exit 1; fi
"$bin" delete network --target "$net" > "$work/net-delete.txt" 2>&1
"$bin" delete volume --target "$vol" > "$work/vol-delete.txt" 2>&1
if podman volume exists "$vol"; then echo "podman-live.sh:66: this must not have happened" >&2; exit 1; fi
