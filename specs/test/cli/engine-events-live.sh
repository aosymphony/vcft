#!/usr/bin/env bash
# kinds: integration
# tests: watch events, list events
# needs: podman — a rootless engine with a store of the case's own (CONTAINERS_STORAGE_CONF, CONTAINERS_CONF) that holds or reaches docker.io/library/alpine, and AO_VCFT_LIVE=1
# LIVE, against the real podman's event stream: while `watch events`
# follows the engine, a container is run and stopped through vcft (its end
# is an event, asked through vcft), started again and killed by podman
# itself, from outside vcft (its end is UNEXPECTED, exit 137, and told
# through the notifier — a stand-in), and a second
# one is run by podman alone and ends by itself (exit 0: an event). The
# watch ends when its time is over; what it heard stands in vcft's record
# with its source. Everything the case made is removed by exact name.
# Skips (77) without AO_VCFT_LIVE=1, without podman, or when
# CONTAINERS_STORAGE_CONF and CONTAINERS_CONF do not name a store of the
# test's own: the user's own containers are never touched. An engine lost
# while followed is the stand-in's case (engine-events).
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
[ "${AO_VCFT_LIVE:-}" = 1 ] || { echo "SKIP: live — set AO_VCFT_LIVE=1 on a host with podman and a store of the test's own"; exit 77; }
command -v podman > /dev/null || { echo "SKIP: podman is not installed"; exit 77; }
[ -n "${CONTAINERS_STORAGE_CONF:-}" ] && [ -n "${CONTAINERS_CONF:-}" ] || { echo "SKIP: CONTAINERS_STORAGE_CONF and CONTAINERS_CONF must name a store of the test's own"; exit 77; }
unset AO_VCFT_PODMAN_BINARY STUB_DIR
export AO_VCFT_PODMAN_TIMEOUT=300
image="${AO_VCFT_LIVE_IMAGE:-docker.io/library/alpine:latest}"
ctr="vcft-cli-ev-$$"; job="$ctr-job"; e="podman:///user"; t="$e/$ctr"
cleanup() {
    podman rm --force --time 0 "$ctr" "$job" > /dev/null 2>&1 || true
}
trap cleanup EXIT
"$bin" pull image --source "$image" > /dev/null 2>&1

# the notifier of this case (never the node's own): it keeps what it is given and answers as ntfr does
cat > "$work/notifier" <<NOTIFIER
#!/usr/bin/env bash
printf '%s\n' "\$*" >> "$work/notices"
echo '{"delivered":[{"channel":"ops","kind":"webhook","ok":true,"detail":""}],"ok":true}'
NOTIFIER
chmod +x "$work/notifier"
export AO_NOTIFY_BIN="$work/notifier"

"$bin" watch events --duration 40s --output json > "$work/watch.json" 2> "$work/watch.err" &
watch=$!
sleep 2
"$bin" run container --container "$t" --image "$image" --output json > "$work/run.json" 2> /dev/null
test "$(jq -r '.state' "$work/run.json")" = running
# stopped through vcft: asked
"$bin" stop container --container "$t" --timeout 1 > "$work/stop.txt" 2>&1
sleep 5
# started again, then killed from outside vcft
"$bin" start container --container "$t" > "$work/start.txt" 2>&1
sleep 1
podman kill "$ctr" > /dev/null
# one that vcft never knew: run by podman itself, ends by itself
podman run --name "$job" "$image" true
podman rm "$job" > /dev/null
wait "$watch"

test "$(jq -r '"\(.ok)|\(.target)|\(.lost)|\(.unexpected)"' "$work/watch.json")" = "true|$e|false|1"
# the kill was told, the stop asked through vcft and the job that ended by itself were not
test "$(jq -r '.notified' "$work/watch.json")" = 1
test "$(wc -l < "$work/notices")" = 1
grep -q -- "--event vcft.engine.container-unexpected --severity critical .*--label container=$ctr " "$work/notices"
"$bin" list events --output json > "$work/events.json" 2> /dev/null
of() { jq -r --arg t "$e/$1" --arg s "$2" '[.events[] | select(.source == "engine" and .target == $t and .event == $s)] | map("\(.outcome)|\(.detail)") | sort | join(";")' "$work/events.json"; }
test "$(jq -r --arg t "$t" '[.events[] | select(.source == "engine" and .target == $t and .event == "start")] | length' "$work/events.json")" = 2
died="$(of "$ctr" died)"
case "$died" in
    'event|died: exit '*' — asked through vcft;unexpected|died: exit 137 — not asked through vcft') ;;
    *) echo "the container's two ends: $died" >&2; exit 1 ;;
esac
test "$(of "$job" died)" = 'event|died: exit 0 — ended by itself'
test "$(of "$job" remove)" = 'event|remove'
grep -q "UNEXPECTED — died: exit 137 — not asked through vcft" "$work/watch.err"
# nothing of the engine's own housekeeping
test "$(jq -r '[.events[] | select(.source == "engine" and (.event == "init" or .event == "cleanup" or .event == "kill"))] | length' "$work/events.json")" = 0
cleanup
if podman container exists "$ctr"; then echo "engine-events-live.sh: the container is still there" >&2; exit 1; fi
echo "engine-events-live: ok"
