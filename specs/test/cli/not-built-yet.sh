#!/usr/bin/env bash
# The commands of the phase P2 that are not built yet say so and
# do nothing: exit 2, the message VCFT1001E with the phase, no call to the
# engine. This pins the refusal, not the commands — the test plan
# (specs/test/plan.yaml) excludes them until they are built.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
container web running
refused() {
    test "$rc" = 2
    grep -q "VCFT1001E .* not built yet (phase P2" "$work/o.txt"
    grep -q 'nothing was done' "$work/o.txt"
}
# P2: runtime classes, image conversion
rc=0; "$bin" list runtimes > "$work/o.txt" 2>&1 || rc=$?; refused
rc=0; "$bin" show runtime --name crun > "$work/o.txt" 2>&1 || rc=$?; refused
rc=0; "$bin" register runtime --name kata > "$work/o.txt" 2>&1 || rc=$?; refused
rc=0; "$bin" unregister runtime --name kata > "$work/o.txt" 2>&1 || rc=$?; refused
rc=0; "$bin" convert image --target localhost/a:1 --format docker > "$work/o.txt" 2>&1 || rc=$?; refused
# nothing was asked of the engine, the container is as it was
test "$(calls | wc -l)" = 0
test "$(cstate web)" = running
"$bin" info > "$work/info.txt" 2>&1
grep -Eq '^ +convert image +P2 ' "$work/info.txt"
