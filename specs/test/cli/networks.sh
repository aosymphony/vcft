#!/usr/bin/env bash
# A network is created with its subnet (internal or not), listed, shown and
# deleted; a name taken twice and a network that is not there are refused.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
e="podman:///user"
"$bin" create network --network "$e/network/net1" --subnet 10.89.7.0/24 --internal true > "$work/create.txt" 2>&1
grep -q 'network podman:///user/network/net1 created: 10.89.7.0/24' "$work/create.txt"
grep -qx 'network|create|--subnet|10.89.7.0/24|--internal|net1' <<<"$(calls)"
"$bin" create network --network net2 > "$work/create2.txt" 2>&1
rc=0; "$bin" create network --network net1 > "$work/twice.txt" 2>&1 || rc=$?
test "$rc" != 0

"$bin" list networks > "$work/list.txt" 2>&1
grep -Eq '^net1 +podman:///user +bridge +10.89.7.0/24' "$work/list.txt"
"$bin" list networks --output json > "$work/list.json" 2> /dev/null
test "$(jq -r '[.networks[].name] | sort | join(",")' "$work/list.json")" = 'net1,net2'
"$bin" show network --network net1 > "$work/show.txt" 2>&1
grep -q '^net1 — podman:///user/network/net1' "$work/show.txt"
grep -qx 'subnet: 10.89.7.0/24' "$work/show.txt"
grep -q '^internal: true' "$work/show.txt"
"$bin" show network --network net2 > "$work/show2.txt" 2>&1
grep -q '^internal: false' "$work/show2.txt"
rc=0; "$bin" show network --network nosuch > "$work/show-none.txt" 2>&1 || rc=$?
test "$rc" = 1

"$bin" delete network --network net1 --dry-run true > "$work/dry.txt" 2>&1
grep -q 'DRY RUN' "$work/dry.txt"
test -e "$STUB_DIR/net.net1"
"$bin" delete network --network net1 > "$work/delete.txt" 2>&1
grep -q 'network podman:///user/network/net1 deleted' "$work/delete.txt"
test ! -e "$STUB_DIR/net.net1"
rc=0; "$bin" delete network --network net1 > "$work/delete-none.txt" 2>&1 || rc=$?
test "$rc" = 1

# --force takes the containers off the network: they stay
"$bin" create network --network busy > /dev/null 2>&1
container app running; echo app > "$STUB_DIR/netc.busy"
rc=0; "$bin" delete network --network busy > "$work/busy.txt" 2>&1 || rc=$?
test "$rc" = 1; grep -q 'containers are on it (app)' "$work/busy.txt"
"$bin" delete network --network busy --force true > "$work/busy-gone.txt" 2>&1
test ! -e "$STUB_DIR/net.busy"; test "$(cstate app)" = running
grep -qx 'network|disconnect|--force|busy|app' <<<"$(calls)"
