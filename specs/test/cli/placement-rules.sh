#!/usr/bin/env bash
# kinds: integration
# tests: create container, run container
# THE SUITE'S PLACEMENT RULES WHERE A CONTAINER IS MADE — against the
# stand-in engine and a stand-in of the suite (its answer to `aoex vift list
# placement-rules`): a host a must rule forbids is refused by the rule's name
# before anything is made; a container the rule does not name is made; what
# a should rule would have otherwise is said and the container is made; rules
# that cannot be read are said and hold nothing up.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
export AO_NODE=n1 AOEX_VIFT_BIN="$work/aoex-vift"
# the stand-in of the suite: it holds no pool (a share asked for is none, given back is nothing) and answers its rules
rules() {
    { printf '#!/bin/sh\n'; printf '%s\n' 'case "$1 $2" in "reserve share") echo "{\"reserved\":false,\"pool\":\"\"}"; exit 0 ;; "release share"|"confirm share") exit 0 ;; "list placement-rules") ;; *) exit 9 ;; esac'
      printf "echo '%s'\n%s\nexit %s\n" "$1" "${3:-}" "${2:-0}"; } > "$AOEX_VIFT_BIN"
    chmod +x "$AOEX_VIFT_BIN"
}
e="podman:///user"
img="docker.io/library/ubuntu:24.04"

# off this host, must: refused by the rule's name, nothing made
rules '{"rules":[{"name":"keep-off","rule":"off","workloads":["web*"],"hosts":["n1"],"strength":"must"}]}'
rc=0; "$bin" create container --container "$e/web1" --image "$img" > "$work/must.txt" 2>&1 || rc=$?
test "$rc" = 1; grep -q 'the rule keep-off: it keeps off n1' "$work/must.txt" || { cat "$work/must.txt"; exit 1; }
test ! -e "$STUB_DIR/c.web1"
rc=0; "$bin" run container --container "$e/web2" --image "$img" > "$work/must2.txt" 2>&1 || rc=$?
test "$rc" = 1; test ! -e "$STUB_DIR/c.web2"

# a container the rule does not name is made
"$bin" create container --container "$e/db1" --image "$img" > "$work/other.txt" 2>&1 || { cat "$work/other.txt"; exit 1; }
test "$(cstate db1)" = created

# should: said, and made
rules '{"rules":[{"name":"rather-not","rule":"off","workloads":["web*"],"hosts":["n1"],"strength":"should"}]}'
"$bin" create container --container "$e/web1" --image "$img" > "$work/should.txt" 2>&1 || { cat "$work/should.txt"; exit 1; }
grep -q 'the rule rather-not.*a should rule: it is not held to it' "$work/should.txt" || { cat "$work/should.txt"; exit 1; }
test "$(cstate web1)" = created

# rules that cannot be read: said, the create goes on
rules '' 1 'echo "VIFT: the rules file is not read" >&2'
"$bin" create container --container "$e/web3" --image "$img" > "$work/unread.txt" 2>&1 || { cat "$work/unread.txt"; exit 1; }
grep -q 'the placement rules were not read' "$work/unread.txt" || { cat "$work/unread.txt"; exit 1; }
test "$(cstate web3)" = created
echo "placement-rules: ok"
