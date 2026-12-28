#!/usr/bin/env bash
# tests: watch events, list events
# AN ENGINE BESIDE PODMAN, FOLLOWED BY ITS LISTS — against the stand-in
# Docker engine: its containers are listed again and again, and what changed
# between two lists is an event. A container that ended with exit 137 that
# nobody stopped through vcft is UNEXPECTED and told through the notifier (a
# stand-in here); one stopped through vcft ended as asked; one that ended
# with exit 0 ended by itself; one that turned unhealthy is unexpected; one
# that is new and one that is gone are events. An engine that does not
# answer three times in a row is LOST (exit 1). An engine that is not
# registered is refused.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
sock="$tmp/docker.sock"; log="$work/api.log"; e="docker://lab"
python3 "$here/fixtures/docker-stand-in.py" "$sock" "$log" & engine=$!
trap 'kill "$engine" 2>/dev/null || true' EXIT
for _ in $(seq 50); do [ -S "$sock" ] && break; sleep 0.1; done
export AO_VCFT_EVENTS_POLL=1
cat > "$work/notifier" <<NOTIFIER
#!/usr/bin/env bash
printf '%s\n' "\$*" >> "$work/notices"
echo '{"delivered":[{"channel":"ops","kind":"webhook","ok":true,"detail":""}],"ok":true}'
NOTIFIER
chmod +x "$work/notifier"
export AO_NOTIFY_BIN="$work/notifier"

rc=0; "$bin" watch events --engine "$e" --duration 1s > "$work/none.txt" 2>&1 || rc=$?
test "$rc" = 1; grep -q 'no registered platform' "$work/none.txt"
( umask 077; printf 'URL=unix://%s\n' "$sock" > "$work/docker.env" )
"$bin" add platform --platform "$e" --name lab --credentials "$work/docker.env" > /dev/null 2>&1

give() { printf '%s' "$1" > "$log.new"; mv "$log.new" "$log.list"; }
give '{"web":["running","Up 2 hours"],"job":["running","Up 1 minute"],"db":["running","Up 2 hours (healthy)"],"api":["running","Up 2 hours"],"old":["exited","Exited (0) 3 days ago"]}'
"$bin" watch events --engine "$e" --duration 6s --output json > "$work/watch.json" 2> "$work/watch.err" & watch=$!
for _ in $(seq 100); do grep -q 'following 5 container' "$work/watch.err" 2>/dev/null && break; sleep 0.1; done
grep -q 'listed every 1 s for 6 s' "$work/watch.err"
"$bin" stop container --container "$e/web" > /dev/null 2>&1
give '{"web":["exited","Exited (143) 1 second ago"],"job":["exited","Exited (0) 1 second ago"],"db":["running","Up 2 hours (unhealthy)"],"api":["exited","Exited (137) 1 second ago"],"new":["created","Created"]}'
wait "$watch"
test "$(jq -r '"\(.ok)|\(.target)|\(.events)|\(.unexpected)|\(.notified)|\(.lost)"' "$work/watch.json")" = "true|$e|6|2|2|false"
"$bin" list events --output json > "$work/events.json" 2> /dev/null
of() { jq -r --arg t "$e/$1" --arg s "$2" '[.events[] | select(.source == "engine" and .target == $t and .event == $s)] | map("\(.outcome)|\(.detail)") | join(";")' "$work/events.json"; }
test "$(of api died)" = 'unexpected|died: exit 137 — not asked through vcft'
test "$(of web died)" = 'event|died: exit 143 — asked through vcft'
test "$(of job died)" = 'event|died: exit 0 — ended by itself'
test "$(of db health_status)" = 'unexpected|health_status: unhealthy'
test "$(of new create)" = 'event|create'
test "$(of old remove)" = 'event|remove'
test "$(grep -c -- '--event vcft.engine.container-unexpected --severity critical' "$work/notices")" = 2
! grep -q -- '--label container=web' "$work/notices" || exit 1

# the engine stops answering: lost
"$bin" watch events --engine "$e" --duration 60s --output json > "$work/lost.json" 2> "$work/lost.err" & watch=$!
for _ in $(seq 100); do grep -q 'following 5 container' "$work/lost.err" 2>/dev/null && break; sleep 0.1; done
: > "$log.down"
rc=0; wait "$watch" || rc=$?
test "$rc" = 1
test "$(jq -r '"\(.ok)|\(.lost)|\(.notified)"' "$work/lost.json")" = 'false|true|1'
grep -q -- "--event vcft.engine.lost --severity critical --title engine $e lost" "$work/notices"
echo "engine-lists: ok"
