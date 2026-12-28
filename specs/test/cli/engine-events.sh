#!/usr/bin/env bash
# tests: watch events, list events
# AN ENGINE'S OWN EVENTS, FOLLOWED AND RECORDED — against the stand-in
# engine, whose event stream is a file the case appends to. A container
# that starts and one removed are events; one that ends with exit 137 and
# that nobody stopped through vcft is UNEXPECTED, and so is one killed for
# memory and a health check that turned unhealthy; one that ends with exit
# 0 ended by itself; one that vcft stopped ended as asked; what the engine
# does for itself (exec, cleanup, a volume's events) is not recorded. All
# of it stands in vcft's own record with its source. The watch ends when
# its time is over; an engine whose stream ends before is LOST (exit 1).
# What is unexpected or lost is told through the notifier (a stand-in
# here), keyed by its container's correlated event; what vcft asked for is
# not. list events --correlated shows the troubles, one per container. An
# engine that is not registered, and a duration that is none, are refused.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
e="podman:///user"
container web running
container job running
container db running
ev() { # ev <name> <status> [more JSON members]
    printf '{"ID":"id-%s","Image":"docker.io/library/ubuntu:24.04","Name":"%s","Status":"%s","time":%s,"Type":"container","Attributes":{}%s}\n' "$1" "$1" "$2" "$(date +%s)" "${3:-}" >> "$STUB_DIR/events"
}

# the notifier of this case (never the node's own): it keeps what it is given and answers as ntfr does
cat > "$work/notifier" <<NOTIFIER
#!/usr/bin/env bash
printf '%s\n' "\$*" >> "$work/notices"
echo '{"delivered":[{"channel":"ops","kind":"webhook","ok":true,"detail":""}],"ok":true}'
NOTIFIER
chmod +x "$work/notifier"
export AO_NOTIFY_BIN="$work/notifier"

"$bin" watch events --duration 9s --output json > "$work/watch.json" 2> "$work/watch.err" &
watch=$!
sleep 1
ev web start
ev web exec
ev web exec_died ',"ContainerExitCode":0'
printf '{"Name":"vol1","Status":"create","Type":"volume","time":1}\n' >> "$STUB_DIR/events"
ev web died ',"ContainerExitCode":137'
ev web cleanup
ev job died ',"ContainerExitCode":0'
ev db oom
ev db health_status ',"HealthStatus":"unhealthy"'
ev db health_status ',"HealthStatus":"healthy"'
# one that vcft itself stops: the engine says it ended, then vcft writes its own event
"$bin" stop container --container "$e/db" > /dev/null 2>&1
ev db died ',"ContainerExitCode":143'
ev job remove
wait "$watch"
test "$(jq -r '"\(.ok)|\(.target)|\(.events)|\(.unexpected)|\(.notified)|\(.lost)"' "$work/watch.json")" = "true|$e|7|3|3|false"
# what was unexpected was told, each once, by its container; what vcft asked for and what ended by itself were not
test "$(grep -c -- '--event vcft.engine.container-unexpected --severity critical' "$work/notices")" = 3
grep -q -- "--title container web ended or failed unexpectedly .*--label engine=$e --label container=web --field event=died .*--dedup-key vcft.correlated:trouble:$e/web@[0-9TZ]*\$" "$work/notices"
test "$(grep -c -- '--label container=db ' "$work/notices")" = 2
! grep -q -- '--label container=job' "$work/notices" || exit 1
! grep -q -- '--label container=db .*--field event=died' "$work/notices" || exit 1
grep -q "following the engine's events for 9 s" "$work/watch.err"
grep -q 'UNEXPECTED — died: exit 137 — not asked through vcft' "$work/watch.err"

# in vcft's own record, each with its source
"$bin" list events --output json > "$work/events.json" 2> /dev/null
of() { jq -r --arg t "$e/$1" --arg s "$2" '[.events[] | select(.source == "engine" and .target == $t and .event == $s)] | map("\(.outcome)|\(.detail)") | join(";")' "$work/events.json"; }
test "$(of web start)" = 'event|start'
test "$(of web died)" = 'unexpected|died: exit 137 — not asked through vcft'
test "$(of job died)" = 'event|died: exit 0 — ended by itself'
test "$(of db oom)" = 'unexpected|oom: killed for memory'
test "$(of db health_status)" = 'unexpected|health_status: unhealthy'
test "$(of db died)" = 'event|died: exit 143 — asked through vcft'
test "$(of job remove)" = 'event|remove'
test "$(jq -r '[.events[] | select(.source == "engine" and (.event == "exec" or .event == "exec_died" or .event == "cleanup"))] | length' "$work/events.json")" = 0
test "$(jq -r '[.events[] | select(.source == "engine")] | map(.exit) | map(select(. != null)) | sort | map(tostring) | join(",")' "$work/events.json")" = '0,137,143'
# vcft's own stop is there beside them, without a source
test "$(jq -r '[.events[] | select(.command == "stop container" and .source == null)] | length' "$work/events.json")" = 1
"$bin" list events > "$work/events.txt" 2> /dev/null
# the troubles alone, one correlated event of a container: db's two, web's one, none of job
"$bin" list events --correlated true --output json > "$work/correlated.json" 2> /dev/null
test "$(jq -r '[.correlated[] | "\(.id | split("@")[0])=\(.count)=\(.state)"] | sort | join(" ")' "$work/correlated.json")" = "trouble:$e/db=2=open trouble:$e/web=1=open"
"$bin" list events --correlated true --container "$e/web" --output json 2> /dev/null | jq -e '.correlated | length == 1' > /dev/null
test "$(grep -o -- "--dedup-key vcft.correlated:trouble:$e/db@.*" "$work/notices" | sort -u | wc -l)" = 1
grep -Eq '^AT +USER +SOURCE +COMMAND +TARGET +OUTCOME +DETAIL' "$work/events.txt"
grep -Eq ' engine +watch events +podman:///user/web +unexpected ' "$work/events.txt"
grep -Eq ' vcft +stop container +podman:///user/db +ok' "$work/events.txt"
grep -q 'events|--format|json|--filter|type=container' "$STUB_DIR/calls"

# the engine goes away while it is followed: lost, exit 1, and recorded
: > "$STUB_DIR/events"
"$bin" watch events --engine "$e" --duration 30s --output json > "$work/lost.json" 2> "$work/lost.err" &
watch=$!
sleep 1
ev web start
sleep 1
touch "$STUB_DIR/events-lost"
rc=0; wait "$watch" || rc=$?
test "$rc" = 1
test "$(jq -r '"\(.ok)|\(.events)|\(.notified)|\(.lost)"' "$work/lost.json")" = 'false|1|1|true'
grep -q -- "--event vcft.engine.lost --severity critical --title engine $e lost .*--dedup-key vcft.correlated:trouble:$e@[0-9TZ]*\$" "$work/notices"
grep -q "the engine's event stream ended after .* s: the engine is not reached — unable to connect to Podman socket" "$work/lost.err"
test "$("$bin" list events --engine "$e" --output json 2> /dev/null | jq -r '[.events[] | select(.outcome == "lost" and .target == "podman:///user")] | length')" = 1
rm "$STUB_DIR/events-lost"

# refused before anything is followed
n="$(grep -c '^events|' "$STUB_DIR/calls")"
rc=0; "$bin" watch events --duration soon > "$work/bad.txt" 2>&1 || rc=$?
test "$rc" = 1; grep -q 'a number and its unit' "$work/bad.txt"
rc=0; "$bin" watch events --engine docker://h1 --duration 5s > "$work/docker.txt" 2>&1 || rc=$?
test "$rc" != 0
test "$(grep -c '^events|' "$STUB_DIR/calls")" = "$n"
echo "engine-events: ok"
