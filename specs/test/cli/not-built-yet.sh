#!/usr/bin/env bash
# The commands of the phases P1, P2 and P4 that are not built yet say so and
# do nothing: exit 2, the message VCFT1001E with the phase, no call to the
# engine. This pins the refusal, not the commands — the test plan
# (specs/test/plan.yaml) excludes them until they are built.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
e="podman:///user"
container web running
refused() {
    test "$rc" = 2
    grep -q "VCFT1001E .* not built yet (phase P[124]" "$work/o.txt"
    grep -q 'nothing was done' "$work/o.txt"
}
# P1: registries
rc=0; "$bin" list registries > "$work/o.txt" 2>&1 || rc=$?; refused
rc=0; "$bin" list repositories --target registry.example.org > "$work/o.txt" 2>&1 || rc=$?; refused
rc=0; "$bin" list tags --target registry.example.org/team/web > "$work/o.txt" 2>&1 || rc=$?; refused
rc=0; "$bin" show registry --target registry.example.org > "$work/o.txt" 2>&1 || rc=$?; refused
rc=0; "$bin" add registry --target registry.example.org > "$work/o.txt" 2>&1 || rc=$?; refused
rc=0; "$bin" update registry --target registry.example.org > "$work/o.txt" 2>&1 || rc=$?; refused
rc=0; "$bin" remove registry --target registry.example.org > "$work/o.txt" 2>&1 || rc=$?; refused
rc=0; "$bin" copy image --source localhost/a:1 --target registry.example.org/team/a:1 > "$work/o.txt" 2>&1 || rc=$?; refused
# P2: runtimes, stacks, image formats
rc=0; "$bin" list runtimes > "$work/o.txt" 2>&1 || rc=$?; refused
rc=0; "$bin" show runtime --name crun > "$work/o.txt" 2>&1 || rc=$?; refused
rc=0; "$bin" register runtime --name kata > "$work/o.txt" 2>&1 || rc=$?; refused
rc=0; "$bin" unregister runtime --name kata > "$work/o.txt" 2>&1 || rc=$?; refused
rc=0; "$bin" list stacks > "$work/o.txt" 2>&1 || rc=$?; refused
rc=0; "$bin" show stack --target "$e/stack/shop" > "$work/o.txt" 2>&1 || rc=$?; refused
rc=0; "$bin" apply stack --source "$work/compose.yaml" > "$work/o.txt" 2>&1 || rc=$?; refused
rc=0; "$bin" down stack --target "$e/stack/shop" > "$work/o.txt" 2>&1 || rc=$?; refused
rc=0; "$bin" delete stack --target "$e/stack/shop" > "$work/o.txt" 2>&1 || rc=$?; refused
rc=0; "$bin" convert image --target localhost/a:1 --format docker > "$work/o.txt" 2>&1 || rc=$?; refused
# P4: supply chain and protection
rc=0; "$bin" show sbom --target localhost/a:1 > "$work/o.txt" 2>&1 || rc=$?; refused
rc=0; "$bin" scan image --target localhost/a:1 > "$work/o.txt" 2>&1 || rc=$?; refused
rc=0; "$bin" sign image --target localhost/a:1 --key "$work/key" > "$work/o.txt" 2>&1 || rc=$?; refused
rc=0; "$bin" verify image --target localhost/a:1 --key "$work/key.pub" > "$work/o.txt" 2>&1 || rc=$?; refused
rc=0; "$bin" list backups > "$work/o.txt" 2>&1 || rc=$?; refused
rc=0; "$bin" backup container --target "$e/web" > "$work/o.txt" 2>&1 || rc=$?; refused
rc=0; "$bin" backup volume --target "$e/volume/data1" > "$work/o.txt" 2>&1 || rc=$?; refused
rc=0; "$bin" backup pod --target "$e/pod/pod1" > "$work/o.txt" 2>&1 || rc=$?; refused
rc=0; "$bin" restore container --target "$e/web" > "$work/o.txt" 2>&1 || rc=$?; refused
rc=0; "$bin" restore volume --target "$e/volume/data1" > "$work/o.txt" 2>&1 || rc=$?; refused
rc=0; "$bin" restore pod --target "$e/pod/pod1" > "$work/o.txt" 2>&1 || rc=$?; refused
# nothing was asked of the engine, the container is as it was
test "$(calls | wc -l)" = 0
test "$(cstate web)" = running
"$bin" info > "$work/info.txt" 2>&1
grep -Eq '^ +backup container +P4 ' "$work/info.txt"
