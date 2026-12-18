#!/usr/bin/env bash
# kinds: integration
# needs: a FreeBSD host reached by ssh with a configured jail — AO_VCFT_JAIL_LIVE=1, AO_VCFT_JAIL_TARGET (jail://<[user@]host>), AO_VCFT_JAIL_SSH_CONFIG, AO_VCFT_JAIL_NAME (fixtures/live/bsd-lab.sh up)
# LIVE, against a REAL FreeBSD host (the lab VM of fixtures/live/bsd-lab.sh:
# FreeBSD's official VM image, one jail configured from its own base
# system): the engine verified (its release), the jail listed stopped from
# its configuration (jail -e), started (jail -c) — running with a jid, its
# hostname and path —, a command run in it (jexec), its console log read,
# restarted (jail -rc, a new jid), stopped (jail -r) and listed stopped
# again. The host is reached by the ssh config the lab wrote: an `ssh` first
# on PATH adds `-F <that config>` (ssh reads ~/.ssh/config from the account's
# home, never from $HOME); nothing but the named jail is changed. Skips (77)
# without AO_VCFT_JAIL_LIVE=1 or when the host does not answer.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
[ "${AO_VCFT_JAIL_LIVE:-}" = 1 ] || { echo "SKIP: live — set AO_VCFT_JAIL_LIVE=1 with a FreeBSD lab (fixtures/live/bsd-lab.sh up)"; exit 77; }
[ -n "${AO_VCFT_JAIL_TARGET:-}" ] && [ -s "${AO_VCFT_JAIL_SSH_CONFIG:-/nonexistent}" ] && [ -n "${AO_VCFT_JAIL_NAME:-}" ] || { echo "SKIP: AO_VCFT_JAIL_TARGET, AO_VCFT_JAIL_SSH_CONFIG and AO_VCFT_JAIL_NAME must name the lab"; exit 77; }
unset AO_VCFT_PODMAN_BINARY STUB_DIR
real_ssh="$(command -v ssh)" || { echo "SKIP: ssh is not installed"; exit 77; }
mkdir -p "$work/bin"
printf '#!/bin/sh\nexec %s -F %s "$@"\n' "$real_ssh" "$AO_VCFT_JAIL_SSH_CONFIG" > "$work/bin/ssh" && chmod 755 "$work/bin/ssh"
export PATH="$work/bin:$(dirname "$bin"):$PATH"   # the case's ssh, then the built binaries (wlen runs the card)
host="${AO_VCFT_JAIL_TARGET#jail://}"
e="$AO_VCFT_JAIL_TARGET"; j="$AO_VCFT_JAIL_NAME"; t="$e/$j"
# the engine verified first: a host that does not answer is no test (its reason in verify.txt)
"$bin" verify engine --engine "$e" > "$work/verify.txt" 2>&1 || { echo "SKIP: the FreeBSD host $host does not answer: $(aoex util show file --file "$work/verify.txt" --tail 1)"; exit 77; }
# the named jail stopped before and after, by the command itself (stopping a stopped jail is no call)
cleanup() { "$bin" stop container --container "$t" > /dev/null 2>&1 || true; }
trap cleanup EXIT
cleanup

grep -Eq 'FreeBSD [0-9]+\.[0-9]+-RELEASE[^,]*, jails' "$work/verify.txt"
"$bin" list containers --platform "$e" --output json > "$work/list1.json" 2> /dev/null
test "$(jq -r --arg j "$j" '[.containers[] | select(.name == $j)][0].state' "$work/list1.json")" = stopped
"$bin" start container --container "$t" > "$work/start.txt" 2>&1
grep -q 'stopped → running' "$work/start.txt"
"$bin" list containers --platform "$e" --output json > "$work/list2.json" 2> /dev/null
jid1="$(jq -r --arg j "$j" '[.containers[] | select(.name == $j)][0].id' "$work/list2.json")"
test "$(jq -r --arg j "$j" '[.containers[] | select(.name == $j)][0].state' "$work/list2.json")" = running
[ -n "$jid1" ] && [ "$jid1" != null ]
test "$(jq -r --arg j "$j" '[.containers[] | select(.name == $j)][0].labels.hostname' "$work/list2.json")" = "$j"
# a command in the jail: its own hostname and userland
"$bin" exec container --container "$t" --command 'hostname; freebsd-version -u' --tty false > "$work/exec.txt" 2>&1
grep -qx "$j" "$work/exec.txt"
grep -Eq '^[0-9]+\.[0-9]+-RELEASE' "$work/exec.txt"
"$bin" logs container --container "$t" --tail 50 > "$work/logs.txt" 2>&1
test -s "$work/logs.txt"
"$bin" restart container --container "$t" > "$work/restart.txt" 2>&1
"$bin" list containers --platform "$e" --output json > "$work/list3.json" 2> /dev/null
jid2="$(jq -r --arg j "$j" '[.containers[] | select(.name == $j)][0].id' "$work/list3.json")"
test "$(jq -r --arg j "$j" '[.containers[] | select(.name == $j)][0].state' "$work/list3.json")" = running
if [ "$jid2" = "$jid1" ]; then echo "jail-live.sh: the restart kept jid $jid1 — no new jail was made" >&2; exit 1; fi
"$bin" stop container --container "$t" > "$work/stop.txt" 2>&1
grep -q 'running → stopped' "$work/stop.txt"
"$bin" list containers --platform "$e" --output json > "$work/list4.json" 2> /dev/null
test "$(jq -r --arg j "$j" '[.containers[] | select(.name == $j)][0].state' "$work/list4.json")" = stopped
"$bin" status container --container "$t" --output json > "$work/status4.json" 2> /dev/null
aoex util assert --file "$work/status4.json" --path running --eq false
