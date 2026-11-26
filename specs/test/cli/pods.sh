#!/usr/bin/env bash
# A pod is created, listed, shown, started, stopped, restarted and deleted;
# a running pod is deleted only with --force; a pod that is not there is
# refused by each act.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
e="podman:///user"
"$bin" create pod --target "$e/pod/pod1" --publish 8080:80 --label env=test > "$work/create.txt" 2>&1
grep -q 'pod podman:///user/pod/pod1 created' "$work/create.txt"
grep -qx 'pod|create|--name|pod1|--publish|8080:80|--label|env=test' <<<"$(calls)"
rc=0; "$bin" create pod --target pod1 > "$work/twice.txt" 2>&1 || rc=$?
test "$rc" != 0

"$bin" list pods > "$work/list.txt" 2>&1
grep -Eq '^pod1 +podman:///user +Created ' "$work/list.txt"
"$bin" show pod --target pod1 > "$work/show.txt" 2>&1
grep -q '^pod1 — podman:///user/pod/pod1' "$work/show.txt"
grep -qx 'state: Created' "$work/show.txt"
rc=0; "$bin" show pod --target nosuch > "$work/show-none.txt" 2>&1 || rc=$?
test "$rc" = 1

"$bin" start pod --target pod1 > "$work/start.txt" 2>&1
grep -q 'podman:///user/pod/pod1: created → running' "$work/start.txt"
test "$(cat "$STUB_DIR/p.pod1")" = running
"$bin" restart pod --target pod1 > "$work/restart.txt" 2>&1
grep -qx 'pod|restart|pod1' <<<"$(calls)"
rc=0; "$bin" delete pod --target pod1 > "$work/delete-running.txt" 2>&1 || rc=$?
test "$rc" = 1
grep -q 'the pod is running — stop it first, or --force' "$work/delete-running.txt"
"$bin" stop pod --target pod1 > "$work/stop.txt" 2>&1
grep -q 'running → exited' "$work/stop.txt"
test "$(cat "$STUB_DIR/p.pod1")" = exited
"$bin" list pods --output json > "$work/list.json" 2> /dev/null
test "$(jq -r '.pods[0] | "\(.name)|\(.status)"' "$work/list.json")" = 'pod1|Exited'
"$bin" delete pod --target pod1 > "$work/delete.txt" 2>&1
test ! -e "$STUB_DIR/p.pod1"

"$bin" create pod --target pod2 > /dev/null 2>&1
"$bin" start pod --target pod2 > /dev/null 2>&1
"$bin" delete pod --target pod2 --force true > "$work/delete-force.txt" 2>&1
grep -qx 'pod|rm|--force|--time|0|pod2' <<<"$(calls)"
test ! -e "$STUB_DIR/p.pod2"
rc=0; "$bin" start pod --target nosuch > "$work/start-none.txt" 2>&1 || rc=$?
test "$rc" != 0
rc=0; "$bin" stop pod --target nosuch > "$work/stop-none.txt" 2>&1 || rc=$?
test "$rc" != 0
rc=0; "$bin" restart pod --target nosuch > "$work/restart-none.txt" 2>&1 || rc=$?
test "$rc" != 0
