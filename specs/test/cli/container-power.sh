#!/usr/bin/env bash
# The containers of an engine are listed, shown and their state said; start,
# stop, restart, pause, resume and kill container change the state with the
# call Podman takes; update container sets a limit; logs, top and stats read
# the container; a dry run names the call and changes nothing; an act the
# state does not allow is refused; an AO workload's container is left to its
# owner; every change is an event.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
e="podman:///user"
container web running
container db exited
container wl running ao.owner=wlen

"$bin" list containers > "$work/list.txt" 2>&1
# the table: NODE ENGINE CONTAINER IMAGE DIGEST STATE UPTIME PORTS CPU MEM POD/WORKLOAD CLASS OWNER LABELS
grep -Eq '^NODE +ENGINE +CONTAINER +IMAGE +DIGEST +STATE +UPTIME +PORTS +CPU +MEM +POD/WORKLOAD +CLASS +OWNER +LABELS$' "$work/list.txt"
grep -Eq '^[^ ]+ +user +web +library/ubuntu:24.04 +- +running ' "$work/list.txt"
grep -Eq '^[^ ]+ +user +db +library/ubuntu:24.04 +- +exited ' "$work/list.txt"
grep -Eq '^[^ ]+ +user +wl .* wlen +ao.owner=wlen$' "$work/list.txt"
"$bin" list containers --output json > "$work/list.json" 2> /dev/null
test "$(jq -r '[.containers[].name] | sort | join(",")' "$work/list.json")" = 'db,web,wl'
"$bin" list containers --label ao.owner=wlen --output json > "$work/labelled.json" 2> /dev/null
test "$(jq -r '[.containers[].name] | join(",")' "$work/labelled.json")" = wl

"$bin" show container --container "$e/web" > "$work/show.txt" 2>&1
grep -q '^web — podman:///user/web' "$work/show.txt"
grep -qx 'state: running' "$work/show.txt"
grep -q '^command: /bin/bash' "$work/show.txt"
rc=0; "$bin" show container --container "$e/nosuch" > "$work/show-none.txt" 2>&1 || rc=$?
test "$rc" != 0
"$bin" status container --container "$e/db" > "$work/status.txt" 2>&1
grep -q 'podman:///user/db: exited' "$work/status.txt"

"$bin" start container --container "$e/db" --dry-run true > "$work/dry.txt" 2>&1
grep -q 'DRY RUN: nothing changed' "$work/dry.txt"
test "$(cstate db)" = exited
if grep -qx 'start|db' <<<"$(calls)"; then echo "container-power.sh:34: this must not have happened" >&2; exit 1; fi
"$bin" start container --container "$e/db" > "$work/start.txt" 2>&1
grep -q 'podman:///user/db: exited → running' "$work/start.txt"
test "$(cstate db)" = running
"$bin" start container --container "$e/db" > "$work/start2.txt" 2>&1
grep -q 'nothing to do' "$work/start2.txt"
test "$(calls | grep -cx 'start|db')" = 1

"$bin" pause container --container "$e/db" > "$work/pause.txt" 2>&1
grep -q 'running → paused' "$work/pause.txt"
test "$(cstate db)" = paused
rc=0; "$bin" restart container --container "$e/db" > "$work/restart-paused.txt" 2>&1 || rc=$?
"$bin" resume container --container "$e/db" > "$work/unpause.txt" 2>&1
grep -q 'paused → running' "$work/unpause.txt"
test "$(cstate db)" = running
rc=0; "$bin" resume container --container "$e/db" > "$work/unpause2.txt" 2>&1 || rc=$?
test "$(calls | grep -cx 'unpause|db')" = 1

"$bin" restart container --container "$e/db" --timeout 2 > "$work/restart.txt" 2>&1
grep -qx 'restart|--time|2|db' <<<"$(calls)"
"$bin" stop container --container "$e/db" --timeout 3 > "$work/stop.txt" 2>&1
grep -q 'running → exited' "$work/stop.txt"
grep -qx 'stop|--time|3|db' <<<"$(calls)"
rc=0; "$bin" pause container --container "$e/db" > "$work/pause-exited.txt" 2>&1 || rc=$?
test "$rc" != 0
test "$(cstate db)" = exited
"$bin" kill container --container "$e/web" --signal TERM > "$work/kill.txt" 2>&1
grep -q 'running → exited — SIGTERM' "$work/kill.txt"
grep -qx 'kill|--signal|TERM|web' <<<"$(calls)"
rc=0; "$bin" kill container --container "$e/web" > "$work/kill-exited.txt" 2>&1 || rc=$?
test "$rc" != 0

"$bin" start container --container "$e/web" > /dev/null 2>&1
"$bin" update container --container "$e/web" --memory 2GiB > "$work/update.txt" 2>&1
grep -q '1 GiB → 2GiB memory' "$work/update.txt"
grep -qx 'update|--memory|2g|web' <<<"$(calls)"
rc=0; "$bin" update container --container "$e/web" --memory 2 > "$work/update-bad.txt" 2>&1 || rc=$?
test "$rc" != 0
"$bin" update container --container "$e/web" > "$work/update-none.txt" 2>&1
grep -q 'nothing to change' "$work/update-none.txt"
test "$(calls | grep -c '^update|')" = 1

"$bin" logs container --container "$e/web" --tail 5 > "$work/logs.txt" 2>&1
grep -qx 'line two' "$work/logs.txt"
grep -qx 'logs|--tail|5|web' <<<"$(calls)"
"$bin" top container --container "$e/web" > "$work/top.txt" 2>&1
grep -Eq '^root +1 +0 .* /bin/bash$' "$work/top.txt"
"$bin" stats container --container "$e/web" > "$work/stats.txt" 2>&1
grep -q 'podman:///user/web: CPU 1%, memory 1MB / 1GB' "$work/stats.txt"

# an AO workload's container is its owner's
rc=0; "$bin" stop container --container "$e/wl" > "$work/owned.txt" 2>&1 || rc=$?
test "$rc" != 0
grep -q 'wlen' "$work/owned.txt"
test "$(cstate wl)" = running

"$bin" list events --container "$e/db" --output json > "$work/events.json" 2> /dev/null
for c in 'start container' 'pause container' 'resume container' 'restart container' 'stop container'; do
    jq -e --arg c "$c" '.events[] | select(.command == $c and .outcome == "ok")' "$work/events.json" > /dev/null
done
"$bin" list events --limit 2 > "$work/events.txt" 2>&1
grep -q 'list events: 2 event(s)' "$work/events.txt"

# repeated events as one row: the same command on the same container twice more
"$bin" start container --container "$e/db" > /dev/null 2>&1
"$bin" stop container --container "$e/db" > /dev/null 2>&1
"$bin" list events --container "$e/db" --dedup true --output json > "$work/dedup.json" 2> /dev/null
all="$("$bin" list events --container "$e/db" --output json 2> /dev/null | jq '[.events[] | select(.command == "stop container" and .outcome == "ok")] | length')"
test "$all" -ge 2
jq -e --argjson n "$all" '[.events[] | select(.command == "stop container" and .outcome == "ok")] | length == 1 and .[0].count == $n and .[0].first_seen <= .[0].last_seen and .[0].last_seen == .[0].at' "$work/dedup.json" > /dev/null
"$bin" list events --container "$e/db" --dedup true > "$work/dedup.txt" 2>&1
grep -Eq '^LAST +FIRST +COUNT +USER +SOURCE +COMMAND +TARGET +OUTCOME +DETAIL$' "$work/dedup.txt"
