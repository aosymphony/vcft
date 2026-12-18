#!/usr/bin/env bash
# kinds: stress
# Many operations at once against one estate: 24 containers started in
# parallel, then snapshotted and stopped in parallel, while 8 engines are
# added to the registry at the same time — every container ends in the
# state asked for, every snapshot is there, every engine is registered (no
# lost update of the registry file), and the events file holds one whole
# JSON line per change. VCFT_STRESS_CONTAINERS and VCFT_STRESS_ENGINES
# change the load.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
n="${VCFT_STRESS_CONTAINERS:-24}"; engines="${VCFT_STRESS_ENGINES:-8}"
e="podman:///user"
for i in $(seq "$n"); do container "c$i" exited; done

pids=""
for i in $(seq "$n"); do
    "$bin" start container --container "$e/c$i" > "$work/start.$i" 2>&1 &
    pids="$pids $!"
done
for i in $(seq "$engines"); do
    "$bin" add engine --engine "podman://host$i" --name "host$i" > "$work/add.$i" 2>&1 &
    pids="$pids $!"
done
failed=0
# shellcheck disable=SC2086
for p in $pids; do wait "$p" || failed=$((failed + 1)); done
test "$failed" = 0
for i in $(seq "$n"); do
    grep -q 'exited → running' "$work/start.$i"
    test "$(cstate "c$i")" = running
done
for i in $(seq "$engines"); do test -s "$work/add.$i"; done
"$bin" list engines --output json > "$work/engines.json" 2> /dev/null
test "$(jq -r '.engines | length' "$work/engines.json")" = "$engines"
"$bin" list containers --platform "$e" --output json > "$work/containers.json" 2> /dev/null
test "$(jq -r '[.containers[] | select(.state == "running")] | length' "$work/containers.json")" = "$n"

pids=""
for i in $(seq "$n"); do
    if [ $((i % 2)) = 0 ]; then
        "$bin" create snapshot --container "$e/c$i" --name s1 > "$work/second.$i" 2>&1 &
    else
        "$bin" stop container --container "$e/c$i" --timeout 1 > "$work/second.$i" 2>&1 &
    fi
    pids="$pids $!"
done
failed=0
# shellcheck disable=SC2086
for p in $pids; do wait "$p" || failed=$((failed + 1)); done
test "$failed" = 0
for i in $(seq "$n"); do
    if [ $((i % 2)) = 0 ]; then
        grep -q 'snapshot s1 taken' "$work/second.$i"
        test -f "$STUB_DIR/i.localhost_vcft-snapshot_c${i}_s1"
        test "$(cstate "c$i")" = running
    else
        grep -q 'running → exited' "$work/second.$i"
        test "$(cstate "c$i")" = exited
    fi
done
# every registered engine is the same stand-in: each lists the same snapshots
"$bin" list snapshots --output json > "$work/snapshots.json" 2> /dev/null
test "$(jq -r '[.snapshots[] | "\(.name) \(.image)"] | unique | length' "$work/snapshots.json")" = "$((n / 2))"
# the events: every line whole, one per change
events="$AO_DATA/vcft/events.jsonl"
test "$(wc -l < "$events")" = "$(jq -c . "$events" | wc -l)"
test "$(jq -r 'select(.command == "start container" and .outcome == "ok") | .target' "$events" | sort -u | wc -l)" = "$n"
test "$(jq -r 'select(.command == "add engine" and .outcome == "ok") | .target' "$events" | sort -u | wc -l)" = "$engines"
test "$(jq -r 'select(.command == "create snapshot" and .outcome == "ok") | .target' "$events" | sort -u | wc -l)" = "$((n / 2))"
