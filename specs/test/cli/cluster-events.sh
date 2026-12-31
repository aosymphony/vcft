#!/usr/bin/env bash
# kinds: integration
# tests: watch events, list events
# A CLUSTER THAT SAYS WHEN SOMETHING CHANGED — against the stand-in
# Kubernetes API: its containers are listed every ten minutes here, so what
# is recorded within seconds was told by the watch of its pods. A container
# that ended with exit 137 is UNEXPECTED.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
command -v python3 > /dev/null || { echo "SKIP: python3 is needed"; exit 77; }
api="$tmp/kube"; mkdir -p "$api"
python3 "$here/fixtures/kubernetes-stand-in.py" "$root/lib/kube/tests/fixtures" "$api" & srv=$!
trap 'kill "$srv" 2> /dev/null || true' EXIT
until [ -s "$api/port" ]; do kill -0 "$srv"; sleep 0.05; done
port="$(cat "$api/port")"; k="kubernetes://127.0.0.1:$port"
printf '#!/usr/bin/env bash\necho '"'"'{"delivered":[],"ok":true}'"'"'\n' > "$work/notifier"; chmod +x "$work/notifier"
export AO_NOTIFY_BIN="$work/notifier" AO_VCFT_EVENTS_POLL=600
(umask 077; printf 'URL=http://127.0.0.1:%s\nTOKEN=stand-in-token\n' "$port" > "$work/cluster.env")
"$bin" add platform --platform "$k" --name cluster --credentials "$work/cluster.env" > /dev/null 2>&1

"$bin" watch events --engine "$k" --duration 25s --output json > "$work/watch.json" 2> "$work/watch.err" & watch=$!
until grep -q '^GET /api/v1/pods?watch=true' "$api/calls"; do kill -0 "$watch"; sleep 0.05; done
grep -q 'listed every 600 s and when the cluster says that one changed for 25 s' "$work/watch.err"
jq -c '.items |= map(if .metadata.name == "bare" then .status.phase = "Failed" | .status.containerStatuses[0].state = {"terminated": {"exitCode": 137, "reason": "Error", "startedAt": "2026-11-25T21:52:22Z", "finishedAt": "2026-11-25T22:52:22Z"}} | .status.containerStatuses[0].ready = false else . end)' \
    "$root/lib/kube/tests/fixtures/pods.json" > "$api/pods.new"
mv "$api/pods.new" "$api/pods.json"
echo '{"type":"MODIFIED","object":{"kind":"Pod","metadata":{"name":"bare","namespace":"vcft-test"}}}' >> "$api/watch"
# the last list at the end of the duration would see it too: it must be there long before
told() { "$bin" list events --output json 2> /dev/null | jq -e --arg t "$k/vcft-test/bare/main" 'any(.events[]; .source == "engine" and .target == $t)' > /dev/null; }
since=$SECONDS; until told; do test $((SECONDS - since)) -lt 20; sleep 0.2; done
kill -0 "$watch"
wait "$watch"
test "$(jq -r '"\(.ok)|\(.events)|\(.unexpected)|\(.lost)"' "$work/watch.json")" = 'true|1|1|false'
"$bin" list events --output json > "$work/events.json" 2> /dev/null
test "$(jq -r --arg t "$k/vcft-test/bare/main" '[.events[] | select(.source == "engine" and .target == $t)] | map("\(.outcome)|\(.detail)") | join(";")' "$work/events.json")" = 'unexpected|died: exit 137 — not asked through vcft'
echo "cluster-events: ok"
