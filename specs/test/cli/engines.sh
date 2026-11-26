#!/usr/bin/env bash
# The engine registry and what an engine answers: with none registered the
# default engine is listed; add engine and remove engine change the
# registry (a second add, a provider not built and an unknown engine are
# named); show, probe and verify engine read the engine's own answer; stats
# engine lists the running containers; an engine that does not answer is
# named with its reason, never left out.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
container web running
"$bin" list engines --output json > "$work/default.json" 2> /dev/null
test "$(jq -r '.engines[0] | "\(.uri)|\(.registered)|\(.state)"' "$work/default.json")" = 'podman:///user|false|running'

"$bin" add engine --target podman://h1 --name h1 --label env=test > "$work/add.txt" 2>&1
test -f "$AO_HOME/config/vcft/engines.yaml"
rc=0; "$bin" add engine --target podman://h1 > "$work/twice.txt" 2>&1 || rc=$?
test "$rc" = 1
"$bin" add engine --target openvz://h2 --output json > "$work/docker.json" 2> /dev/null
test "$(jq -r '.built' "$work/docker.json")" = false
"$bin" list engines --output json > "$work/list.json" 2> /dev/null
test "$(jq -r '[.engines[].name] | sort | join(",")' "$work/list.json")" = 'h1,h2'
grep -q 'ssh://h1/run/podman/podman.sock' <<<"$(jq -r '.engines[] | select(.name == "h1") | .connection' "$work/list.json")"
"$bin" list engines > "$work/list.txt" 2>&1
grep -Eq '^h1 +podman +running ' "$work/list.txt"

"$bin" show engine --target podman://h1 > "$work/show.txt" 2>&1
grep -q '^h1 — podman://h1 (Podman)' "$work/show.txt"
grep -q 'Podman 5.8.2 (rootless), linux amd64 on stubhost' "$work/show.txt"
grep -q 'store: /stub/root (overlay)' "$work/show.txt"
"$bin" show engine > "$work/show-default.txt" 2>&1
grep -q 'podman:///user' "$work/show-default.txt"

"$bin" probe engine > "$work/probe.txt" 2>&1
grep -Eq '^podman://h1 +running +Podman 5.8.2, rootless' "$work/probe.txt"
"$bin" probe engine --target podman://h1 --output json > "$work/probe.json" 2> /dev/null
grep -q '"running"' "$work/probe.json"
"$bin" verify engine --target podman://h1 > "$work/verify.txt" 2>&1
grep -q 'podman://h1 reached' "$work/verify.txt"
# a provider without a client: said, exit 2
rc=0; "$bin" verify engine --target openvz://h2 > "$work/docker.txt" 2>&1 || rc=$?
test "$rc" = 2
grep -q 'VCFT1015E' "$work/docker.txt"

"$bin" stats engine --target podman://h1 > "$work/stats.txt" 2>&1
grep -q '1 running container(s)' "$work/stats.txt"
grep -Eq ' +1% +1MB / 1GB ' "$work/stats.txt"

# the engine does not answer: named with its reason by probe and verify, still listed
touch "$STUB_DIR/unreachable"
"$bin" probe engine --target podman://h1 > "$work/dead.txt" 2>&1
grep -Eq '^podman://h1 +(stopped|unreachable|unknown) ' "$work/dead.txt"
rc=0; "$bin" verify engine --target podman://h1 > "$work/dead-verify.txt" 2>&1 || rc=$?
test "$rc" = 1
grep -q 'unable to connect to Podman socket' "$work/dead-verify.txt"
"$bin" list engines > "$work/dead-list.txt" 2>&1
grep -Eq '^h1 +podman +(stopped|unreachable|unknown) ' "$work/dead-list.txt"
rc=0; "$bin" list containers > "$work/dead-containers.txt" 2>&1 || rc=$?
grep -q 'not reached' "$work/dead-containers.txt"
rm "$STUB_DIR/unreachable"

"$bin" remove engine --target podman://h1 > "$work/remove.txt" 2>&1
"$bin" list engines --output json > "$work/after.json" 2> /dev/null
test "$(jq -r '[.engines[].name] | join(",")' "$work/after.json")" = h2
rc=0; "$bin" remove engine --target podman://h1 > "$work/remove2.txt" 2>&1 || rc=$?
test "$rc" = 1
