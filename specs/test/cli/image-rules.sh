#!/usr/bin/env bash
# THE IMAGE RULES: with none, every image starts and no registry is asked.
# With a rule, an image without a signature of its key is refused (in the open
# edition: warned of) — by run, start, restart, a pod and a stack;
# signed (sign image), it is verified and starts, also when the registry is
# gone. Another key, a rule without a key, a wrong key file and a rules file
# that cannot be read do the same. The registry is a stand-in
# (fixtures/registry-stand-in.py).
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
mkdir "$work/reg"
python3 "$here/fixtures/registry-stand-in.py" "$work/reg" &
reg=$!
trap 'kill "$reg" 2>/dev/null || true' EXIT
for _ in $(seq 100); do [ -e "$work/reg/port" ] && break; sleep 0.1; done
r="127.0.0.1:$(cat "$work/reg/port")/team"
# what the tag names there: an index with the image's digest
printf '{"manifests":[{"digest":"%s"}]}' "$digest" > "$work/reg/manifests.team_web.1"
for n in "$work/k" "$work/other"; do
    openssl genpkey -algorithm EC -pkeyopt ec_paramgen_curve:P-256 -out "$n.pem" 2> /dev/null
    openssl pkey -in "$n.pem" -pubout -out "$n.pub"
    chmod 600 "$n.pem"
done

# no rule: nothing is asked of the registry
rc=0; "$bin" run container --container web --image "$r/web:1" > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0
test ! -e "$work/reg/asked"
rc=0; "$bin" list image-rules > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0; grep -q 'no image rules: every image starts' "$work/o.txt"
rc=0; "$bin" stop container --container web > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0

# a rule: refused before the engine is asked to start
rc=0; "$bin" create image-rule --image "$r" --key "$work/k.pub" --dry-run true > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0; grep -q 'DRY RUN' "$work/o.txt"
rc=0; "$bin" list image-rules > "$work/o.txt" 2>&1 || rc=$?
grep -q 'no image rules' "$work/o.txt"
rc=0; "$bin" create image-rule --image "$r" --key "$work/k.pub" > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0
# THE EDITION: the enterprise edition refuses (no=1), the open one warns and starts
no=1; if grep -q 'this open source build warns' "$work/o.txt"; then no=0; fi
test "$no" = "${IMAGE_RULES_REFUSE:-$no}"
rc=0; "$bin" list image-rules --output json > "$work/o.txt" 2>&1 || rc=$?
jq -e '.rules | length == 1 and .[0].unsigned == "refuse" and (.[0].keys[0] | length == 16)' <<<"$(grep -v VCFT "$work/o.txt")" > /dev/null
: > "$STUB_DIR/calls"
rc=0; "$bin" start container --container web > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = "$no"; grep -q 'it is not signed (image rule' "$work/o.txt"
rc=0; "$bin" restart container --container web > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = "$no"
rc=0; "$bin" run container --container web2 --image "$r/web:1" > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = "$no"; grep -q 'it is not signed' "$work/o.txt"
if [ "$no" = 1 ] && grep -E '^(start|restart|create)\|' <<<"$(calls)"; then echo 'a refused image was started' >&2; exit 1; fi
test "$no" = 0 || test "$(cstate web)" = exited
rc=0; "$bin" list events > "$work/o.txt" 2>&1 || rc=$?
grep -qE '(refused|warned) .*it is not signed' "$work/o.txt"
# a stack of it
printf 'services:\n  app:\n    image: %s/web:1\n' "$r" > "$work/compose.yaml"
rc=0; "$bin" apply stack --source "$work/compose.yaml" --name shop > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = "$no"; grep -q 'it is not signed' "$work/o.txt"
# a pod with a container of it
rc=0; "$bin" create pod --pod p1 > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0
rc=0; "$bin" create container --container member --image "$r/web:1" --pod p1 > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0
rc=0; "$bin" start pod --pod p1 > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = "$no"; grep -q 'it is not signed' "$work/o.txt"
# an image of another source starts as before
rc=0; "$bin" run container --container free --image docker.io/library/ubuntu:24.04 > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0
rc=0; "$bin" stop container --container web > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0

# warn: it starts, and the warning is recorded
rc=0; "$bin" create image-rule --image "$r" --key "$work/k.pub" --unsigned warn > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0
rc=0; "$bin" start container --container web > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0; grep -q 'VCFT1096W' "$work/o.txt"
test "$(cstate web)" = running
rc=0; "$bin" list events > "$work/o.txt" 2>&1 || rc=$?
grep -q ' warned ' "$work/o.txt"
rc=0; "$bin" create image-rule --image "$r" --unsigned allow > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0
rc=0; "$bin" restart container --container web > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0
if grep -q VCFT1096W "$work/o.txt"; then echo 'allow warned' >&2; exit 1; fi
rc=0; "$bin" create image-rule --image "$r" --key "$work/k.pub" > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0

# signed: verified, and it starts
rc=0; "$bin" verify image --image "$r/web:1" > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 1; grep -q 'it is not signed' "$work/o.txt"
rc=0; "$bin" sign image --image "$r/web:1" --key "file:$work/k.pem" --dry-run true > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0; grep -q 'would be signed' "$work/o.txt"
rc=0; "$bin" verify image --image "$r/web:1" > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 1
rc=0; "$bin" sign image --image "$r/web:1" --key "file:$work/k.pem" > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0; grep -q VCFT1097I "$work/o.txt"
rc=0; "$bin" verify image --image "$r/web:1" > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0; grep -q 'signed with the key' "$work/o.txt"
rc=0; "$bin" verify image --image "$r/web:1" --key "$work/other.pub" > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 1; grep -q 'none of its signatures' "$work/o.txt"
rc=0; "$bin" stop container --container web > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0
rc=0; "$bin" start container --container web > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0; test "$(cstate web)" = running
# the registry gone: what was read before is checked again
kill "$reg"; wait "$reg" 2> /dev/null || true
rc=0; "$bin" restart container --container web > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0
rc=0; "$bin" create image-rule --image "$r" --key "$work/other.pub" > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0
rc=0; "$bin" restart container --container web > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = "$no"

# a key that is none, an action that is none, a rule that is not there
rc=0; "$bin" create image-rule --image quay.io --key "$work/k.pem" > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 1; grep -q 'PUBLIC KEY' "$work/o.txt"
rc=0; "$bin" create image-rule --image quay.io --unsigned maybe > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 1
rc=0; "$bin" delete image-rule --image quay.io > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 1
rc=0; "$bin" sign image --image docker.io/library/ubuntu:24.04 --key "$work/k.pem" > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 1
rc=0; "$bin" delete image-rule --image "$r" > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0
rc=0; "$bin" restart container --container web > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0
# the old names are aliases for one release: each runs as the new command and says it (VCFT1010W) — said by the
# call a person types, not by a step inside the workload engine (WLEN_JOB_ID set: the gate's step mode), where the
# outer call has said it; cli/tests/cli.rs asserts the line itself
said() { [ -n "${WLEN_JOB_ID:-}${WLEN_FAST:-}" ] || grep -q "$1" "$work/o.txt"; }
rc=0; "$bin" add image-rule --image quay.io/old-way --unsigned warn > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0; said 'VCFT1010W.*`aoex vcft add image-rule` is now `aoex vcft create image-rule`' 
rc=0; "$bin" list image-rules > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0; grep -q 'quay.io/old-way' "$work/o.txt"
rc=0; "$bin" remove image-rule --image quay.io/old-way > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0; said 'VCFT1010W.*`aoex vcft remove image-rule` is now `aoex vcft delete image-rule`' 
rc=0; "$bin" list image-rules > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = 0; ! grep -q 'quay.io/old-way' "$work/o.txt" || exit 1
# rules that cannot be read are not "no rules"
f="$(find "$AO_HOME" "$AO_DATA" -name image-rules.yaml)"
echo 'rules: [' > "$f"
rc=0; "$bin" restart container --container web > "$work/o.txt" 2>&1 || rc=$?
test "$rc" = "$no"; grep -q 'the image rules are not read' "$work/o.txt"
