#!/usr/bin/env bash
# kinds: integration
# needs: the Windows lab (op/disc specs/test/cli/fixtures/live/windows-lab/make.sh: Windows Server 2025 with Containers, Hyper-V and the Docker Engine, the image nanoserver:ltsc2025 loaded) named by AO_WIN_LAB
# LIVE, against real Windows containers: the Windows lab's Docker Engine
# (Windows Server 2025, the static Docker Engine, its engine on the
# loopback forward 127.0.0.1:32375). The docker client vcft calls is the
# lab's own docker.exe, run on the lab over WinRM by the lab's docker
# stand-in (no docker client on this host): every argv vcft builds runs as
# it is, the engine address the forward's. The engine verified and probed
# (windows, its default isolation); a process-isolated nanoserver container
# run from its image, listed with its isolation, shown, a command run in it
# (exec container), its output read, restarted, stopped; a Hyper-V-isolated
# one (the container's own ?isolation=hyperv) runs in a utility VM of its
# own (nested Hyper-V). Every container the case runs is removed by exact
# name. SKIP (77) without AO_WIN_LAB or when the lab's up.sh finds none.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
lab="${AO_WIN_LAB:-}"
[ -n "$lab" ] && [ -x "$lab/up.sh" ] && [ -x "$lab/docker" ] || { echo "SKIP: no Windows lab — AO_WIN_LAB names the directory make.sh wrote"; exit 77; }
rc=0; "$lab/up.sh" || rc=$?
[ "$rc" = 0 ] || exit "$rc"
mkdir -p "$tmp/bin"; ln -sf "$lab/docker" "$tmp/bin/docker"; export PATH="$tmp/bin:$PATH"
unset STUB_DIR
e="windows://127.0.0.1:32375"
img="mcr.microsoft.com/windows/nanoserver:ltsc2025"
p="vcft-win-$$-p"; h="vcft-win-$$-h"
cleanup() { docker rm -f "$p" "$h" > /dev/null 2>&1 || true; }
trap cleanup EXIT

"$bin" verify engine --engine "$e" > "$work/verify.txt" 2>&1
grep -q "$e reached" "$work/verify.txt"
grep -q 'Docker Engine windows/amd64' "$work/verify.txt"
"$bin" probe engine --engine "$e" --output json > "$work/probe.json" 2> /dev/null
test "$(jq -r '.engines[0].provider' "$work/probe.json")" = windows-containers

"$bin" start container --container "$e/$p?image=$img&isolation=process&command=ping+-t+localhost" --output json > "$work/start.json" 2> /dev/null
test "$(jq -r '"\(.state_before)|\(.state)"' "$work/start.json")" = 'absent|running'
"$bin" list containers --platform "$e" --output json > "$work/list.json" 2> /dev/null
jq -e --arg n "$p" '[.containers[]? // .[]? | select(.name == $n) | .status] | .[0] | endswith("(process isolation)")' "$work/list.json" > /dev/null
"$bin" show container --container "$e/$p" --output json > "$work/show.json" 2> /dev/null
test "$(jq -r '"\(.image)|\(.labels.isolation)"' "$work/show.json")" = "$img|process"
"$bin" exec container --container "$e/$p" --command 'echo ao-%COMPUTERNAME%' > "$work/exec.txt" 2> /dev/null
grep -q '^ao-' "$work/exec.txt"
"$bin" logs container --container "$e/$p" --tail 3 > "$work/logs.txt" 2> /dev/null
grep -q 'Reply from' "$work/logs.txt"
"$bin" restart container --container "$e/$p" > "$work/restart.txt" 2>&1
grep -q 'running → running' "$work/restart.txt"
"$bin" stop container --container "$e/$p" > "$work/stop.txt" 2>&1
grep -q 'running → exited' "$work/stop.txt"

# Hyper-V isolation: the container's own ?isolation=, a utility VM of its own
"$bin" start container --container "$e/$h?image=$img&isolation=hyperv&command=ping+-t+localhost" --output json > "$work/start-h.json" 2> /dev/null
test "$(jq -r '.state' "$work/start-h.json")" = running
"$bin" list containers --platform "$e" --output json > "$work/list-h.json" 2> /dev/null
jq -e --arg n "$h" '[.containers[]? // .[]? | select(.name == $n) | .status] | .[0] | endswith("(hyperv isolation)")' "$work/list-h.json" > /dev/null
echo "windows-containers-live: ok"
