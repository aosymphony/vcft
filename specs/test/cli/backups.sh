#!/usr/bin/env bash
# THE BACKUPS of containers, volumes and pods, written and read by prot (a
# stand-in, fixtures/prot-stand-in.sh): the containers that use the volumes
# are paused while they are read and go on afterwards, also when prot fails;
# a container comes back with its volumes' content under its name, or beside
# it under another one; nothing that is there is written over; the restore
# test leaves nothing behind.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
export AOEX_AO_BIN="$here/fixtures/prot-stand-in.sh"
chains="$AO_DATA/prot/chains/container"
"$bin" create volume --volume data > /dev/null 2>&1
"$bin" run container --container web --image docker.io/library/ubuntu:24.04 --volume data:/data --volume /srv/www:/www > /dev/null 2>&1
echo content-1 > "$STUB_DIR/vd.data"

rc=0; "$bin" backup container --source web --dry-run true > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0; grep -q 'DRY RUN' "$work/o.txt"; test ! -e "$chains"
rc=0; "$bin" list backups > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0; grep -q 'no backup' "$work/o.txt"
: > "$STUB_DIR/calls"
rc=0; "$bin" backup container --source web --output json > "$work/o.json" 2> "$work/o.txt" || rc=$?
test "$rc" = 0
jq -e '.package_id == "1" and .volumes == ["data"] and .left_out == ["/srv/www"]' "$work/o.json" > /dev/null
# paused, read, gone on — in this order
test "$(grep -E '^(pause|volume\|export|unpause)\|' "$STUB_DIR/calls" | cut -d'|' -f1 | tr '\n' ' ')" = 'pause volume unpause '
test "$(cstate web)" = running
test ! -e "$AO_DATA/vcft/backup/container-web"
# prot fails: exit 1, the container goes on
touch "$STUB_DIR/prot-fails"
rc=0; "$bin" backup container --source web > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 1; grep -q 'no space left on the chain' "$work/o.txt"; test "$(cstate web)" = running
rm "$STUB_DIR/prot-fails"
rc=0; "$bin" backup volume --source data --consistency stop > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0; test "$(cstate web)" = running
rc=0; "$bin" backup container --source web --consistency maybe > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 1
rc=0; "$bin" list backups --output json > "$work/o.json" 2>&1 || rc=$?
test "$(jq -r '[.backups[].of] | join(",")' "$work/o.json")" = volume-data,web

# the restore test: started without a network, the check run, nothing left
rc=0; "$bin" verify backup --target web --restore-check true > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0; grep -q 'VCFT1104S' "$work/o.txt"; grep -q -- '--network=none' "$STUB_DIR/calls"
if find "$STUB_DIR" -name '*vcft-test-*' | grep .; then echo 'the restore test left something' >&2; exit 1; fi

# what is there is never written over
rc=0; "$bin" restore container --target web > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 1; grep -q 'a volume data is there' "$work/o.txt"
test "$(cstate web)" = running
# beside it, with a volume of its own, not started
rc=0; "$bin" restore container --target web2 --source "$chains/web" > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0; test "$(cstate web2)" = created; test "$(cat "$STUB_DIR/vd.web2-data")" = content-1
# lost, and brought back
"$bin" delete container --container web --force true > /dev/null 2>&1
"$bin" delete volume --volume data --force true > /dev/null 2>&1
rc=0; "$bin" restore container --target web --dry-run true > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0; grep -q 'DRY RUN' "$work/o.txt"; test ! -e "$STUB_DIR/c.web"
rc=0; "$bin" restore container --target web > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0; test "$(cstate web)" = running; test "$(cat "$STUB_DIR/vd.data")" = content-1
rc=0; "$bin" restore container --target web --package-id 9 > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 1; grep -q 'holds no backup 9' "$work/o.txt"
rc=0; "$bin" restore volume --target data3 --source "$chains/volume-data" > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0; test -e "$STUB_DIR/v.data3"
rc=0; "$bin" restore volume --target data4 --source "$chains/web" > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 1; grep -q 'is a backup of a container' "$work/o.txt"

# a pod and its container
"$bin" create pod --pod shop > /dev/null 2>&1
"$bin" create container --container member --image docker.io/library/ubuntu:24.04 --pod shop > /dev/null 2>&1
rc=0; "$bin" backup pod --source shop > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0; grep -q '1 container(s), 0 volume(s)' "$work/o.txt"
rc=0; "$bin" restore pod --target shop2 --source "$chains/pod-shop" > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0; test -e "$STUB_DIR/p.shop2"; test "$(cstate shop2-member)" = created

# a run that died while it held a container still: the next one lets it go on
mkdir -p "$AO_DATA/vcft/backup/container-old.4242"
touch "$AO_DATA/vcft/backup/container-old.4242.lock"
container old paused
printf '{"engine":"podman:///user","go_on":"unpause","names":["old"]}' > "$AO_DATA/vcft/backup/container-old.4242.held"
"$bin" create volume --volume late > /dev/null 2>&1
"$bin" backup volume --source late > "$work/o.txt" 2>&1
test "$(cstate old)" = running
test -z "$(ls "$AO_DATA/vcft/backup")"
# the chain of a name belongs to the engine its first backup came from: another engine's has its own
mkdir -p "$chains/.of"
printf 'podman:///system/volume/late' > "$chains/.of/volume-late"
"$bin" backup volume --source late --output json > "$work/o.json" 2> /dev/null
jq -e '.chain | endswith("/volume-late@podman____user")' "$work/o.json" > /dev/null
