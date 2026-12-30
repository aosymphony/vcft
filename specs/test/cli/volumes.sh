#!/usr/bin/env bash
# A volume is created, listed, shown, exported to an archive, imported from
# one (the bytes that come back are the bytes that went in) and deleted; a
# name taken twice, an endpoint that names no volume and a volume that is
# not there are refused.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
e="podman:///user"
"$bin" list volumes --output json > "$work/none.json" 2> /dev/null
test "$(jq -r '.volumes | length' "$work/none.json")" = 0
"$bin" create volume --volume "$e/volume/data1" --label env=test --dry-run true > "$work/dry.txt" 2>&1
grep -q 'DRY RUN' "$work/dry.txt"
test ! -e "$STUB_DIR/v.data1"
"$bin" create volume --volume "$e/volume/data1" --label env=test > "$work/create.txt" 2>&1
grep -q 'volume podman:///user/volume/data1 created' "$work/create.txt"
grep -qx 'env=test' "$STUB_DIR/v.data1"
rc=0; "$bin" create volume --volume data1 > "$work/twice.txt" 2>&1 || rc=$?
test "$rc" != 0
rc=0; "$bin" create volume --volume "$e/data2" > "$work/uri.txt" 2>&1 || rc=$?
test "$rc" = 1
grep -q 'not a volume endpoint URI' "$work/uri.txt"

"$bin" list volumes > "$work/list.txt" 2>&1
grep -Eq '^data1 +podman:///user +local ' "$work/list.txt"
"$bin" show volume --volume data1 > "$work/show.txt" 2>&1
grep -q '^data1 — podman:///user/volume/data1' "$work/show.txt"
grep -q '^mount point: /stub/root/volumes/data1/_data' "$work/show.txt"
rc=0; "$bin" show volume --volume nosuch > "$work/show-none.txt" 2>&1 || rc=$?
test "$rc" = 1
grep -q 'no volume nosuch' "$work/show-none.txt"

printf 'the data of a volume\n' > "$work/in.tar"
"$bin" import volume --volume data1 --source "$work/in.tar" > "$work/import.txt" 2>&1
grep -q 'volume podman:///user/volume/data1 imported from' "$work/import.txt"
"$bin" export volume --volume data1 --archive "$work/out.tar" > "$work/export.txt" 2>&1
cmp "$work/in.tar" "$work/out.tar"
rc=0; "$bin" import volume --volume data1 --source "$work/nosuch.tar" > "$work/import-none.txt" 2>&1 || rc=$?
test "$rc" != 0
rc=0; "$bin" export volume --volume nosuch --archive "$work/none.tar" > "$work/export-none.txt" 2>&1 || rc=$?
test "$rc" != 0
test ! -e "$work/none.tar"

"$bin" delete volume --volume data1 > "$work/delete.txt" 2>&1
grep -q 'volume podman:///user/volume/data1 deleted' "$work/delete.txt"
test ! -e "$STUB_DIR/v.data1"
rc=0; "$bin" delete volume --volume data1 > "$work/delete-none.txt" 2>&1 || rc=$?
test "$rc" = 1

# a volume containers use: refused; with --force they are named, and an AO family's own keep it
"$bin" create volume --volume used > /dev/null 2>&1
"$bin" run container --container app --image docker.io/library/ubuntu:24.04 --volume used:/d > /dev/null 2>&1
rc=0; "$bin" delete volume --volume used > "$work/used.txt" 2>&1 || rc=$?
test "$rc" = 1; grep -q 'containers use it (app)' "$work/used.txt"
"$bin" delete volume --volume used --force true --dry-run true > "$work/used-dry.txt" 2>&1
grep -q 'with it the containers app (running)' "$work/used-dry.txt"; test -e "$STUB_DIR/c.app"
rc=0; "$bin" import volume --volume used --source "$work/in.tar" > "$work/used-import.txt" 2>&1 || rc=$?
test "$rc" = 1; grep -q 'running containers use it (app)' "$work/used-import.txt"; test ! -e "$STUB_DIR/vd.used"
echo 'ao.owner=prot' > "$STUB_DIR/l.app"
rc=0; "$bin" delete volume --volume used --force true > "$work/used-owned.txt" 2>&1 || rc=$?
test "$rc" = 1; test -e "$STUB_DIR/c.app"; test -e "$STUB_DIR/v.used"
rm "$STUB_DIR/l.app"
"$bin" delete volume --volume used --force true > "$work/used-gone.txt" 2>&1
test ! -e "$STUB_DIR/v.used"; test ! -e "$STUB_DIR/c.app"
