#!/usr/bin/env bash
# The platforms — the container engines under management: list platforms
# offers every provider with its type, built or with its phase; add platform
# registers a Docker engine with its credentials (a dry run writes nothing;
# the file 0600 in a directory 0700; a file others may read, an unknown key
# and a container's URI are refused; no value is ever said); verify platform
# reads the engine's version and counts; the platform's containers and
# images join the lists; start, stop, logs and exec container are the
# engine's own calls; a command not offered there is VCFT1077E; a second add
# with credentials replaces them; remove platform forgets them. The engine
# is a stand-in Docker Engine API on a unix socket
# (fixtures/docker-stand-in.py).
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
sock="$tmp/docker.sock"
python3 "$here/fixtures/docker-stand-in.py" "$sock" "$work/api.log" &
engine=$!
trap 'kill "$engine" 2>/dev/null || true' EXIT
for _ in $(seq 50); do [ -S "$sock" ] && break; sleep 0.1; done
test -S "$sock"

"$bin" list platforms --output json > "$work/none.json" 2> /dev/null
test "$(jq -r '.count' "$work/none.json")" = 0
test "$(jq -r '.providers[] | select(.id == "docker") | "\(.built)|\(.type)"' "$work/none.json")" = 'true|oci'
test "$(jq -r '.providers[] | select(.id == "proxmox-lxc") | "\(.built)|\(.type_title)"' "$work/none.json")" = 'true|System containers'
test "$(jq -r '.providers[] | select(.id == "openvz") | "\(.built)|\(.phase)"' "$work/none.json")" = 'false|P3'
test "$(jq -r '[.types[].key] | join(",")' "$work/none.json")" = 'oci,orchestrator,system,hpc,sandboxed,wasm,non-linux'
"$bin" list platforms > "$work/none.txt" 2>&1
grep -Eq 'OpenVZ / Virtuozzo +not built \(phase P3\)' "$work/none.txt"

umask 077
printf 'URL=unix://%s\n' "$sock" > "$work/docker.env"
"$bin" add platform --platform docker://lab --name lab --credentials "$work/docker.env" --dry-run true > "$work/dry.txt" 2>&1
grep -q 'DRY RUN' "$work/dry.txt"
test ! -e "$AO_HOME/config/vcft/credentials"
"$bin" add platform --platform docker://lab --name lab --credentials "$work/docker.env" --output json > "$work/add.json" 2> /dev/null
test "$(jq -r '"\(.added)|\(.platform.state)|\(.platform.transport)|\(.keys | join(","))"' "$work/add.json")" = 'true|configured|unix|URL'
test "$(stat -c %a "$AO_HOME/config/vcft/credentials")" = 700
test "$(stat -c %a "$AO_HOME/config/vcft/credentials/docker_lab.env")" = 600
# refused: registered already (no credentials given), a file others may read, an unknown key, a container's URI
rc=0; "$bin" add platform --platform docker://lab > "$work/twice.txt" 2>&1 || rc=$?
test "$rc" = 1
printf 'TOKEN_ID=ao@pve!c\nTOKEN=s3cr3t-value\n' > "$work/open.env"; chmod 644 "$work/open.env"
rc=0; "$bin" add platform --platform proxmox://pve1 --credentials "$work/open.env" > "$work/open.txt" 2>&1 || rc=$?
test "$rc" = 1
grep -q 'chmod 600' "$work/open.txt"
chmod 600 "$work/open.env"; echo 'API_KEY=x' >> "$work/open.env"
rc=0; "$bin" add platform --platform proxmox://pve1 --credentials "$work/open.env" > "$work/key.txt" 2>&1 || rc=$?
test "$rc" = 1
grep -q 'API_KEY' "$work/key.txt"
! grep -q 's3cr3t-value' "$work/key.txt" || exit 1
rc=0; "$bin" add platform --platform docker://lab/web --credentials "$work/docker.env" > "$work/noplatform.txt" 2>&1 || rc=$?
test "$rc" = 1

"$bin" verify platform --platform docker://lab --output json > "$work/verify.json" 2> /dev/null
test "$(jq -r '"\(.reached)|\(.version)|\(.api_version)|\(.containers)|\(.images)|\(.transport)"' "$work/verify.json")" = 'true|27.3.1|1.47|2|1|unix'
"$bin" list platforms --output json > "$work/list.json" 2> /dev/null
test "$(jq -r '.platforms[0] | "\(.name)|\(.provider)|\(.credentials)|\(.type)"' "$work/list.json")" = 'lab|docker|true|oci'

# the platform's containers and images join the lists, beside the default engine's
"$bin" list containers --platform docker://lab --output json > "$work/containers.json" 2> /dev/null
test "$(jq -r '[.containers[] | "\(.uri)=\(.state)"] | join(",")' "$work/containers.json")" = 'docker://lab/web=running,docker://lab/job=exited'
"$bin" list images --engine docker://lab --output json > "$work/images.json" 2> /dev/null
test "$(jq -r '.images[0].names[0]' "$work/images.json")" = 'nginx:1.27'
"$bin" status container --container docker://lab/job --output json > "$work/status.json" 2> /dev/null
test "$(jq -r '.state' "$work/status.json")" = exited
"$bin" show container --container docker://lab/web --output json > "$work/show.json" 2> /dev/null
test "$(jq -r '.image' "$work/show.json")" = 'nginx:1.27'

# the power acts are the engine's calls; a dry run makes none
"$bin" start container --container docker://lab/job --dry-run true > "$work/start-dry.txt" 2>&1
grep -q 'would call: POST .*/containers/job/start' "$work/start-dry.txt"
! grep -q '^POST' "$work/api.log" || exit 1
"$bin" start container --container docker://lab/job > "$work/start.txt" 2>&1
grep -q 'exited → running' "$work/start.txt"
"$bin" stop container --container docker://lab/job --timeout 3 > "$work/stop.txt" 2>&1
grep -q 'running → exited' "$work/stop.txt"
grep -qx 'POST /containers/job/stop?t=3' "$work/api.log"
"$bin" restart container --container docker://lab/web > "$work/restart.txt" 2>&1
grep -q '^POST /containers/web/restart' "$work/api.log"
"$bin" start container --container docker://lab/web > "$work/noop.txt" 2>&1
grep -q 'nothing to do' "$work/noop.txt"

# the log (standard output and standard error apart) and a command inside
"$bin" logs container --container docker://lab/web --tail 5 > "$work/log.out" 2> "$work/log.err"
test "$(cat "$work/log.out")" = 'line one'
grep -q 'a warning' "$work/log.err"
"$bin" exec container --container docker://lab/web --command 'echo hello' --tty false > "$work/exec.out" 2> "$work/exec.err"
grep -q 'hello from web' "$work/exec.out"
grep -q 'VCFT1071I' "$work/exec.err"
grep -q '"outcome":"closed"' "$AO_DATA/vcft/events.jsonl"

# not there, not offered
rc=0; "$bin" show container --container docker://lab/nosuch > "$work/nosuch.txt" 2>&1 || rc=$?
test "$rc" = 1
grep -q 'VCFT1013E' "$work/nosuch.txt"
rc=0; "$bin" delete container --container docker://lab/web > "$work/delete.txt" 2>&1 || rc=$?
test "$rc" = 2
grep -q 'VCFT1077E' "$work/delete.txt"

# Edit: credentials given for a registered platform replace its own; removed: forgotten
printf 'URL=unix://%s\nINSECURE=false\n' "$sock" > "$work/docker2.env"
"$bin" add platform --platform docker://lab --credentials "$work/docker2.env" --output json > "$work/edit.json" 2> /dev/null
test "$(jq -r '"\(.replaced)|\(.platform.name)|\(.keys | join(","))"' "$work/edit.json")" = 'true|lab|INSECURE,URL'
"$bin" remove platform --platform docker://lab --output json > "$work/remove.json" 2> /dev/null
test "$(jq -r '.credentials_forgotten' "$work/remove.json")" = true
test ! -e "$AO_HOME/config/vcft/credentials/docker_lab.env"
rc=0; "$bin" verify platform --platform openvz://n1 > "$work/unbuilt.txt" 2>&1 || rc=$?
test "$rc" = 2
grep -q 'VCFT1015E' "$work/unbuilt.txt"
echo "platforms: ok"
