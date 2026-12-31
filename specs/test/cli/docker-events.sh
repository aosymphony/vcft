#!/usr/bin/env bash
# kinds: integration
# tests: watch events, list events
# A DOCKER ENGINE'S OWN EVENTS, FOLLOWED AS THEY HAPPEN — against the
# stand-in Docker engine, whose stream is a file the case appends to. A
# container that started and ended with exit 137 between two moments, which
# two lists would not show, is recorded and is UNEXPECTED; one stopped
# through vcft ended as asked. The stream is cut and something happens
# meanwhile: it is asked for again from the last event on, nothing is
# missed and nothing is recorded twice. An engine that is gone is LOST.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
sock="$tmp/docker.sock"; log="$work/api.log"; e="docker://lab"
: > "$log.events"
python3 "$here/fixtures/docker-stand-in.py" "$sock" "$log" & engine=$!
trap 'kill "$engine" 2>/dev/null || true' EXIT
until [ -S "$sock" ]; do kill -0 "$engine"; sleep 0.05; done
export AO_VCFT_EVENTS_POLL=1
printf '#!/usr/bin/env bash\necho '"'"'{"delivered":[],"ok":true}'"'"'\n' > "$work/notifier"
chmod +x "$work/notifier"
export AO_NOTIFY_BIN="$work/notifier"
( umask 077; printf 'URL=unix://%s\n' "$sock" > "$work/docker.env" )
"$bin" add platform --platform "$e" --name lab --credentials "$work/docker.env" > /dev/null 2>&1
ev() { # ev <name> <action> [more attributes]
    local t; t=$(date +%s%N)
    printf '{"Type":"container","Action":"%s","Actor":{"ID":"id-%s","Attributes":{"image":"nginx:1.27","name":"%s"%s}},"scope":"local","time":%s,"timeNano":%s}\n' "$2" "$1" "$1" "${3:-}" "${t%?????????}" "$t" >> "$log.events"
}
heard() { until [ "$(grep -c '^GET /events' "$log")" -ge "$1" ]; do kill -0 "$watch"; sleep 0.05; done; }

"$bin" watch events --engine "$e" --duration 8s --output json > "$work/watch.json" 2> "$work/watch.err" & watch=$!
heard 1
grep -q "following the engine's events for 8 s" "$work/watch.err" || sleep 1
ev job start
ev job die ',"exitCode":"137"'
ev job 'exec_create: sh -c true'
"$bin" stop container --container "$e/web" > /dev/null 2>&1
ev web die ',"exitCode":"143"'
: > "$log.cut"
until [ -e "$log.was-cut" ]; do sleep 0.02; done
ev db 'health_status: unhealthy'
ev old destroy
heard 2
grep -q '^GET /events?.*&since=' "$log"
wait "$watch"
test "$(jq -r '"\(.ok)|\(.target)|\(.events)|\(.unexpected)|\(.lost)"' "$work/watch.json")" = "true|$e|5|2|false"
"$bin" list events --output json > "$work/events.json" 2> /dev/null
of() { jq -r --arg t "$e/$1" '[.events[] | select(.source == "engine" and .target == $t)] | map("\(.outcome)|\(.detail)") | sort | join(";")' "$work/events.json"; }
test "$(of job)" = 'event|start;unexpected|died: exit 137 — not asked through vcft'
test "$(of web)" = 'event|died: exit 143 — asked through vcft'
test "$(of db)" = 'unexpected|health_status: unhealthy'
test "$(of old)" = 'event|remove'

# the engine is gone
"$bin" watch events --engine "$e" --duration 60s --output json > "$work/lost.json" 2> /dev/null & watch=$!
heard 3
: > "$log.down"
rc=0; wait "$watch" || rc=$?
test "$rc" = 1
test "$(jq -r '"\(.ok)|\(.lost)"' "$work/lost.json")" = 'false|true'
echo "docker-events: ok"
