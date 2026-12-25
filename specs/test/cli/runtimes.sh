#!/usr/bin/env bash
# The runtime classes of this host's Podman engine: a class is added as a
# drop-in of vcft's own, listed, shown with its checks and removed; a class
# Podman or another file names is not vcft's to remove, a binary that is
# none and a name that is no file name are refused, a dry run writes nothing.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
unset XDG_CONFIG_HOME
e="podman:///user"
conf="$HOME/.config/containers"
drop="$conf/containers.conf.d/50-vcft-runtime-sandbox.conf"
mkdir -p "$conf"
printf '#!/bin/sh\necho "runsc version stand-in"\n' > "$work/runsc"; chmod +x "$work/runsc"
printf '[engine.runtimes]\nhand = ["%s"] # by hand\ngone = ["/nowhere/gone"]\n' "$work/runsc" > "$conf/containers.conf"

# a dry run names the file and writes nothing
"$bin" add runtime --engine "$e" --name sandbox --binary "$work/runsc" --dry-run true > "$work/dry.txt" 2>&1
grep -q "would write $drop" "$work/dry.txt"
test ! -e "$drop"
# what is no runtime is refused, and nothing is written
for a in "--name sandbox --binary /nowhere/runsc" "--name ../x --binary $work/runsc" "--name sandbox --binary runsc" "--name hand --binary $work/runsc"; do
    rc=0; "$bin" add runtime --engine "$e" $a > "$work/refused.txt" 2>&1 || rc=$?
    test "$rc" != 0 || { echo "accepted: $a"; exit 1; }
done
test ! -d "$conf/containers.conf.d"

"$bin" add runtime --engine "$e" --name sandbox --binary "$work/runsc" > "$work/add.txt" 2>&1
grep -qx "sandbox = \[\"$work/runsc\"\]" "$drop"

"$bin" list runtimes --engine "$e" --output json > "$work/list.json" 2> /dev/null
test "$(jq -r '.runtimes[] | select(.name=="sandbox") | "\(.added) \(.usable) \(.isolation)"' "$work/list.json")" = 'true true a user-space kernel (gVisor)'
test "$(jq -r '.runtimes[] | select(.name=="hand") | "\(.added) \(.source)"' "$work/list.json")" = "false $conf/containers.conf"
test "$(jq -r '.runtimes[] | select(.name=="gone") | .usable' "$work/list.json")" = false

"$bin" show runtime --engine "$e" --name sandbox --output json > "$work/show.json" 2> /dev/null
test "$(jq -r '[.checks[].ok] | all' "$work/show.json")" = true
test "$(jq -r .version "$work/show.json")" = 'runsc version stand-in'
"$bin" show runtime --engine "$e" --name gone > "$work/gone.txt" 2>&1
grep -q 'binary     FAILED' "$work/gone.txt"
rc=0; "$bin" show runtime --engine "$e" --name nosuch > "$work/none.txt" 2>&1 || rc=$?
test "$rc" = 1

# another file's class is not vcft's to remove
rc=0; "$bin" remove runtime --engine "$e" --name hand > "$work/hand.txt" 2>&1 || rc=$?
test "$rc" != 0
grep -q 'names it, not vcft' "$work/hand.txt"
"$bin" remove runtime --engine "$e" --name sandbox --dry-run true > "$work/rm-dry.txt" 2>&1
grep -q "would delete $drop" "$work/rm-dry.txt"
test -e "$drop"
"$bin" remove runtime --engine "$e" --name sandbox > "$work/rm.txt" 2>&1
test ! -e "$drop"
rc=0; "$bin" remove runtime --engine "$e" --name sandbox > "$work/rm2.txt" 2>&1 || rc=$?
test "$rc" != 0

# another host's engine keeps its classes on that host
rc=0; "$bin" list runtimes --engine podman://root@other.example > "$work/other.txt" 2>&1 || rc=$?
test "$rc" != 0
