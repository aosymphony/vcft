#!/usr/bin/env bash
# kinds: integration
# tests: create container, run container, delete container
# A CONTAINER IN A RESOURCE POOL OF THE SUITE (its label pool=<name>; the
# real `aoex vift` beside the stand-in engine): its share is taken before
# anything is pulled or made and held when the container is there; one
# without --cpus and --memory takes the command's defaults; one above
# the pool's limit is refused by the suite's sentence, nothing pulled and
# nothing made; a dry run holds nothing; another organisation's account
# gets a pool that is not there; four creates at the same moment for a pool
# with room for two: two are made; a delete gives the share back; a suite
# of an older release holds no pool: no pool named is made, one named is
# refused. Skips
# where no aoex-vift is built.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
# no account plane of the machine is asked: the caller is AO_USER
export PATH="$here/fixtures:/usr/bin:/bin"
vift="${AOEX_VIFT_BIN:-}"
for c in "$(dirname "$bin")/aoex-vift" "$root/../vift/target/debug/aoex-vift"; do [ -n "$vift" ] || { [ -x "$c" ] && vift="$c"; }; done
[ -n "$vift" ] || { echo "SKIP: no aoex-vift is built"; exit 77; }
# … and none is found: the access check looks for aoex-usrm beside the
# program too (the gate's directory holds every family), and the account it
# names there — the machine's, in an estate without accounts — is the caller
# before AO_USER. So both programs run as copies in a directory of the case.
mkdir -p "$tmp/bin"; cp "$bin" "$vift" "$tmp/bin/"
bin="$tmp/bin/$(basename "$bin")"; vift="$tmp/bin/$(basename "$vift")"
unset AO_PLUGIN_DIR
printf 'tester=nokuma\ncarl=brandt\n' > "$work/organisations.env"
export AO_WF_STEP=1 WLEN_JOB_ID=1 USER=tester AO_USERS_FILE="$tmp/no-accounts.toml" AOEX_VIFT_BIN="$vift" AO_VIFT_POOLS_ORGANISATIONS="$work/organisations.env" AO_VIFT_POOLS_ESTATE_ACCOUNTS=operator AO_VIFT_AOEX=/bin/false AO_USER=tester
pool() { AO_USER=operator "$vift" show pool --name web --output json 2> /dev/null | jq -r "$1"; }
e="podman:///user"
img="docker.io/library/ubuntu:24.04"
AO_USER=operator "$vift" create pool --name web --organisation nokuma --cpus 4 --memory 2GiB --containers 3 > /dev/null 2>&1

# a dry run asks nothing and holds nothing
"$bin" create container --container "$e/p1" --image "$img" --cpus 1.5 --memory 512MiB --label pool=web --dry-run true > /dev/null 2>&1
test "$(pool '.shares | length')" = 0

# without --cpus and --memory: the command's defaults (1 CPU, 1GiB) are its share
"$bin" create container --container "$e/p0" --image "$img" --label pool=web > "$work/default.txt" 2>&1
test "$(pool '.shares[0] | "\(.workload)|\(.cpus)|\(.memory_mib)|\(.state)"')" = "$e/p0|1|1024|held"
"$bin" delete container --container "$e/p0" > /dev/null 2>&1
test "$(pool '.shares | length')" = 0

# made: its share is held; a part of a CPU counts as a whole one
"$bin" create container --container "$e/p1" --image "$img" --cpus 1.5 --memory 512MiB --label pool=web > "$work/p1.txt" 2>&1
test "$(cstate p1)" = created
test "$(pool '.shares[0] | "\(.workload)|\(.kind)|\(.cpus)|\(.memory_mib)|\(.state)"')" = "$e/p1|container|2|512|held"

# above the limit: the suite's sentence, and nothing is made
rc=0; "$bin" run container --container "$e/p2" --image "$img" --cpus 3 --memory 512MiB --label pool=web > "$work/p2.txt" 2>&1 || rc=$?
test "$rc" = 1; grep -q 'the pool web would hold 5 vCPUs of 4' "$work/p2.txt"
test ! -e "$STUB_DIR/c.p2"; test "$(pool '.shares | length')" = 1

# another organisation's account: a pool that is not there
rc=0; AO_USER=carl "$bin" create container --container "$e/p3" --image "$img" --cpus 1 --memory 256MiB --label pool=web > "$work/p3.txt" 2>&1 || rc=$?
test "$rc" = 1; grep -q 'no pool web' "$work/p3.txt"; test ! -e "$STUB_DIR/c.p3"

# four at the same moment, room for two more vCPUs: two are made
for i in 1 2 3 4; do ( "$bin" create container --container "$e/q$i" --image "$img" --cpus 1 --memory 256MiB --label pool=web > "$work/q$i.txt" 2>&1 || true ) & done; wait
n=0; for i in 1 2 3 4; do [ -e "$STUB_DIR/c.q$i" ] && n=$((n + 1)); done
test "$n" = 2; test "$(pool '.shares | length')" = 3; test "$(pool '.held.cpus')" = 4
test "$(grep -l 'gets no share' "$work"/q?.txt | wc -l)" = 2

# deleted: the share is back
"$bin" delete container --container "$e/p1" > /dev/null 2>&1
test "$(pool '.shares | length')" = 2; test "$(pool '.held.cpus')" = 2

# a suite of an older release (it does not know `reserve share`: a usage error): a container without a pool is made as before, one that names a pool is refused
printf '#!/bin/sh\necho "error: unrecognized subcommand" >&2\nexit 2\n' > "$work/old-vift"; chmod +x "$work/old-vift"
AOEX_VIFT_BIN="$work/old-vift" "$bin" create container --container "$e/old1" --image "$img" > "$work/old1.txt" 2>&1 || { cat "$work/old1.txt"; exit 1; }
test "$(cstate old1)" = created
rc=0; AOEX_VIFT_BIN="$work/old-vift" "$bin" create container --container "$e/old2" --image "$img" --label pool=web > "$work/old2.txt" 2>&1 || rc=$?
test "$rc" = 1; grep -q 'the pool web cannot be asked' "$work/old2.txt"; test ! -e "$STUB_DIR/c.old2"
AOEX_VIFT_BIN="$work/old-vift" "$bin" delete container --container "$e/old1" > "$work/old3.txt" 2>&1 || { cat "$work/old3.txt"; exit 1; }
echo "resource-pools: ok"
