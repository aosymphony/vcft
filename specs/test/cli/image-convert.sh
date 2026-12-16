#!/usr/bin/env bash
# An image becomes a file an HPC runtime starts: convert image saves it from
# the engine and has apptainer build the SIF, or has enroot import it through
# the account's own Podman; a dry run says the calls and writes nothing; a
# file that is there is kept; a build that fails leaves neither half a file
# nor the archive between; an unknown format and an image that is not there
# are refused. apptainer and enroot are stand-ins that keep their arguments.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
command -v jq > /dev/null || { echo "SKIP: jq is needed"; exit 77; }
tools="$tmp/tools"; mkdir -p "$tools"; export AO_VCFT_ENGINES_PATH="$tools" TOOL_LOG="$work/tools.log"
cat > "$tools/apptainer" <<'T'
#!/bin/sh
echo "apptainer $*" >> "$TOOL_LOG"
[ -e "$TOOL_LOG.fail" ] && { echo half > "$2"; echo "FATAL: no space left on device" >&2; exit 255; }
{ echo SIF; cat "${3#oci-archive:}"; } > "$2"
T
cat > "$tools/enroot" <<'T'
#!/bin/sh
echo "enroot $*" >> "$TOOL_LOG"
# it takes its container away with docker: this call's docker is Podman
docker --version > /dev/null 2>&1; command -v docker >> "$TOOL_LOG"
echo SQSH > "$3"
T
printf '#!/bin/sh\nexit 0\n' > "$tools/podman"
chmod 755 "$tools"/*
img=docker.io/library/ubuntu:24.04
"$bin" pull image --source "$img" > "$work/pull.txt" 2>&1

"$bin" convert image --target "$img" --archive "$work/u.sif" --dry-run true > "$work/dry.txt" 2>&1
grep -q "build $work/u.sif oci-archive:" "$work/dry.txt"
test ! -e "$work/u.sif"; test ! -e "$TOOL_LOG"
"$bin" convert image --target "$img" --archive "$work/u.sif" --output json > "$work/sif.json" 2> "$work/sif.txt"
test "$(jq -r '"\(.format) \(.file)"' "$work/sif.json")" = "sif $work/u.sif"
test "$(jq -r .bytes "$work/sif.json")" = "$(stat -c %s "$work/u.sif")"
grep -q "^oci-archive $img " "$work/u.sif"
test ! -e "$work/u.sif.oci.tar"
before="$(sha256sum < "$work/u.sif")"
rc=0; "$bin" convert image --target "$img" --archive "$work/u.sif" > "$work/twice.txt" 2>&1 || rc=$?
test "$rc" = 1; grep -q 'already there' "$work/twice.txt"; test "$(sha256sum < "$work/u.sif")" = "$before"

touch "$TOOL_LOG.fail"
rc=0; "$bin" convert image --target "$img" --archive "$work/f.sif" > "$work/fail.txt" 2>&1 || rc=$?
rm "$TOOL_LOG.fail"
test "$rc" = 1; grep -q 'no space left on device' "$work/fail.txt"
test ! -e "$work/f.sif"; test ! -e "$work/f.sif.oci.tar"

"$bin" convert image --target "$img" --format enroot --archive "$work/u.sqsh" > "$work/enroot.txt" 2>&1
grep -qx "enroot import --output $work/u.sqsh podman://$img" "$TOOL_LOG"
grep -qx "$work/u.sqsh.path/docker" "$TOOL_LOG"
test "$(cat "$work/u.sqsh")" = SQSH; test ! -e "$work/u.sqsh.path"

rc=0; "$bin" convert image --target "$img" --format incus > "$work/format.txt" 2>&1 || rc=$?
test "$rc" != 0; grep -q 'sif · enroot' "$work/format.txt"
rc=0; "$bin" convert image --target docker.io/library/none:1 --archive "$work/n.sif" > "$work/none.txt" 2>&1 || rc=$?
test "$rc" = 1; test ! -e "$work/n.sif"
