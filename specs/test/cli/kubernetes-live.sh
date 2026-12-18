#!/usr/bin/env bash
# kinds: integration
# needs: a Kubernetes cluster — AO_VCFT_KUBE_LIVE=1, AO_VCFT_KUBE_TARGET (the platform's URI) and AO_VCFT_KUBE_CREDENTIALS (its credentials file, mode 0600); for the changes also AO_VCFT_KUBE_NAMESPACE, a namespace of the test's own (specs/test/cli/fixtures/kubernetes-workloads.yaml applied)
# LIVE, against a real cluster's API. READ ONLY unless a namespace of the
# test's own is named: the cluster added as a platform, verified (reached, every right asked,
# the missing grants named), its containers, pods and workloads listed, a
# container shown, its status and its log read. With AO_VCFT_KUBE_NAMESPACE
# (the fixture's workloads in it: the Deployment web with the containers
# app and side, the StatefulSet db, the bare pod bare) also the changes: a
# command and a terminal session executed in a container (the websocket),
# the Deployment restarted (dry run first: nothing changed), scaled up and
# back, a pod deleted and replaced by its workload; a bare pod's restart
# and a DaemonSet's scale refused. Skips (77) without AO_VCFT_KUBE_LIVE=1.
# Nothing outside that namespace is ever changed.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
[ "${AO_VCFT_KUBE_LIVE:-}" = 1 ] || { echo "SKIP: live — set AO_VCFT_KUBE_LIVE=1, AO_VCFT_KUBE_TARGET and AO_VCFT_KUBE_CREDENTIALS"; exit 77; }
k="${AO_VCFT_KUBE_TARGET:?the platform URI}"; k="${k%/}"
cred="${AO_VCFT_KUBE_CREDENTIALS:?the credentials file}"
ns="${AO_VCFT_KUBE_NAMESPACE:-}"
command -v curl > /dev/null && command -v openssl > /dev/null && command -v jq > /dev/null || { echo "SKIP: curl, openssl and jq are needed"; exit 77; }
unset AO_VCFT_PODMAN_BINARY STUB_DIR
# the commands run as under the workload engine (no wlen in a case's estate)
export WLEN_FAST=1
step() { echo "== $*"; }

step "add platform: the cluster with its credentials (kept in vcft's store, 0600)"
install -m 600 "$cred" "$work/given.env"
"$bin" add platform --platform "$k" --name live --credentials "$work/given.env" > "$work/add.txt" 2>&1
grep -q "platform $k registered as live (Kubernetes" "$work/add.txt"
"$bin" list platforms --output json > "$work/platforms.json" 2> /dev/null
jq -e --arg k "$k" '.platforms[] | select(.uri == $k) | .provider == "kubernetes" and .type == "orchestrator" and .state == "configured" and .credentials == true' "$work/platforms.json" > /dev/null

step "verify platform: reached, the rights asked"
vrc=0; "$bin" verify platform --platform "$k" --output json > "$work/verify.json" 2> "$work/verify.err" || vrc=$?
jq -e '.reached == true and (.version | startswith("v")) and (.rights | length) == 18 and .type == "orchestrator"' "$work/verify.json" > /dev/null
jq -r '"   \(.distribution) \(.version), by \(.auth); levels: \(.levels | join(", ") | if . == "" then "none" else . end); \(.missing) right(s) missing; \(.nodes // "?") node(s), \(.namespaces // "?") namespace(s), \(.containers // "?") container(s)"' "$work/verify.json"
# every missing right names its grant, and is said as a warning
test "$(jq '[.rights[] | select(.allowed | not) | select(.grant == "")] | length' "$work/verify.json")" = 0
test "$(grep -c VCFT1091W "$work/verify.err" || true)" = "$(jq .missing "$work/verify.json")"
grep -q VCFT1090S "$work/verify.err"
! grep -qi 'bearer\|eyJ' "$work/verify.json" "$work/verify.err" || exit 1
if ! jq -e '.levels | index("read") != null' "$work/verify.json" > /dev/null; then
    # credentials without the read level: verify says so (exit 1), a list names the refusal, nothing is made up
    test "$vrc" = 1 && jq -e '.ok == false' "$work/verify.json" > /dev/null
    "$bin" list pods --engine "$k" --output json > "$work/pods.json" 2> "$work/pods.err"
    jq -e '(.pods | length) == 0 and (.unreached | length) == 1 and (.unreached[0].reason | contains("HTTP 403"))' "$work/pods.json" > /dev/null
    grep -q 'VCFT1047W' "$work/pods.err"
    echo "READ ONLY: the credentials lack the read level — the cluster is reached, $(jq .missing "$work/verify.json") missing grant(s) named, the pods refused (HTTP 403); nothing was changed"
    exit 0
fi
test "$vrc" = 0 && jq -e '.ok == true' "$work/verify.json" > /dev/null

step "the registry: list, probe"
"$bin" list engines --output json > "$work/engines.json" 2> /dev/null
jq -e --arg k "$k" '.engines[] | select(.uri == $k) | .provider == "kubernetes" and .built == true and .state == "running"' "$work/engines.json" > /dev/null
rc=0; "$bin" add platform --platform "$k/some-namespace" > "$work/add-ns.txt" 2>&1 || rc=$?
test "$rc" = 1

step "list containers, pods, workloads (every registered engine: the cluster)"
"$bin" list containers --output json > "$work/containers.json" 2> /dev/null
"$bin" list pods --output json > "$work/pods.json" 2> /dev/null
"$bin" list workloads --output json > "$work/workloads.json" 2> /dev/null
jq -e '(.containers | length) > 0 and (.unreached | length) == 0' "$work/containers.json" > /dev/null
jq -e '(.pods | length) > 0' "$work/pods.json" > /dev/null
jq -e '(.workloads | length) > 0' "$work/workloads.json" > /dev/null
echo "   $(jq '.containers | length' "$work/containers.json") container(s) in $(jq '.pods | length' "$work/pods.json") pod(s), $(jq '.workloads | length' "$work/workloads.json") workload(s)"
# the containers of the pods are the list's containers, one row each
test "$(jq '[.pods[].containers | length] | add' "$work/pods.json")" = "$(jq '.containers | length' "$work/containers.json")"
jq -e --arg k "$k" 'all(.containers[]; (.uri | startswith($k + "/")) and .engine == $k and (.namespace | length) > 0)' "$work/containers.json" > /dev/null

step "show, status, logs of a running container"
c="$(jq -r '[.containers[] | select(.state == "running")][0].uri' "$work/containers.json")"
"$bin" show container --container "$c" --output json > "$work/show.json" 2> /dev/null
jq -e --arg c "$c" '.uri == $c and .running == true and (.image | length) > 0' "$work/show.json" > /dev/null
"$bin" status container --container "$c" > "$work/status.txt" 2>&1
grep -q "$c: running" "$work/status.txt"
"$bin" logs container --container "$c" --tail 5 > "$work/logs.txt" 2> "$work/logs.err"
test "$(wc -l < "$work/logs.txt")" -le 5
rc=0; "$bin" show container --container "$k/kube-system/no-such-pod-vcft" > "$work/none.txt" 2>&1 || rc=$?
test "$rc" = 1
grep -q 'VCFT1045E' "$work/none.txt"
# an engine's verb a cluster has none of is refused, nothing asked
rc=0; "$bin" pause container --container "$c" > "$work/pause.txt" 2>&1 || rc=$?
test "$rc" = 1
grep -q 'is not done on a Kubernetes platform' "$work/pause.txt"

if [ -z "$ns" ]; then
    echo "READ ONLY: no namespace of the test's own (AO_VCFT_KUBE_NAMESPACE) — nothing was changed"
    exit 0
fi
n="$k/$ns"
web_pods() { "$bin" list pods --engine "$n" --output json 2> /dev/null | jq -r '.pods[] | select(.workload == "deployment/web" and .status == "Running") | .name'; }
wait_ready() { # <replicas>: the Deployment web has that many ready, all updated
    for _ in $(seq 60); do
        "$bin" list workloads --platform "$n" --output json 2> /dev/null | jq -e --argjson r "$1" '.workloads[] | select(.name == "web") | .ready == $r and .updated == $r and .replicas == $r' > /dev/null && [ "$(web_pods | wc -l)" = "$1" ] && return 0
        sleep 1
    done
    return 1
}
wait_replaced() { # <old pods…>: none of them runs any more, the Deployment is whole again
    for _ in $(seq 90); do
        now=" $(web_pods | tr '\n' ' ') "; left=0
        for old in "$@"; do case "$now" in *" $old "*) left=1 ;; esac; done
        [ "$left" = 0 ] && wait_ready 2 && return 0
        sleep 1
    done
    return 1
}
wait_ready 2
p="$(web_pods | sed -n 1p)"

step "exec container: a command (its output, its error output, its exit code)"
rc=0; "$bin" exec container --container "$n/$p/app" --command 'echo out-$((6*7)); echo err >&2; exit 3' > "$work/exec.out" 2> "$work/exec.err" || rc=$?
test "$rc" = 3
grep -qx 'out-42' "$work/exec.out"
grep -qx 'err' "$work/exec.err"
grep -q 'VCFT1070I' "$work/exec.err" && grep -q 'VCFT1071I.*exit 3' "$work/exec.err"
_cap=$("$bin" exec container --container "$n/$p/side" --command 'hostname' 2> /dev/null); grep -qx "$p" <<<"$_cap"

step "exec container --tty true: a terminal session (a shell, typed into)"
rc=0; printf 'echo typed-$((6*7)); tty; exit 5\n' | "$bin" exec container --container "$n/$p/app" --tty true > "$work/tty.out" 2> "$work/tty.err" || rc=$?
test "$rc" = 5
grep -q 'typed-42' "$work/tty.out"
grep -q '/dev/pts/' "$work/tty.out"
# the session's pid file is gone, no shell is left behind
"$bin" exec container --container "$n/$p/app" --command 'ls -A /tmp; ps -o args' > "$work/after.txt" 2> /dev/null
! grep -q 'vcft-session' "$work/after.txt" || exit 1
"$bin" list events --container "$n/$p/app" --output json 2> /dev/null | jq -e '[.events[] | select(.command == "exec container")] | length >= 4' > /dev/null

step "restart workload: dry run changes nothing, the run replaces the pods"
before="$(web_pods | sort | tr '\n' ' ')"
"$bin" restart workload --workload "$n/deployment/web" --dry-run true > "$work/restart-dry.txt" 2>&1
grep -q 'would call: PATCH .*/apis/apps/v1/namespaces/'"$ns"'/deployments/web .*restartedAt' "$work/restart-dry.txt"
grep -q 'nothing was changed' "$work/restart-dry.txt"
sleep 2; test "$(web_pods | sort | tr '\n' ' ')" = "$before"
"$bin" restart workload --workload "$n/deployment/web" --output json > "$work/restart.json" 2> /dev/null
jq -e '.ok == true and .state == "restarting" and (.restarted_at | length) > 0' "$work/restart.json" > /dev/null
# shellcheck disable=SC2086
wait_replaced $before || { echo "the pods $before were not replaced"; exit 1; }
after="$(web_pods | sort | tr '\n' ' ')"
echo "   pods $before→ $after"

step "restart container: the container's workload is restarted; a bare pod's is refused"
p="$(web_pods | sed -n 1p)"
"$bin" restart container --container "$n/$p/app" > "$work/restart-ctr.txt" 2>&1
grep -q "$n/deployment/web: 2/2 ready → restarting" "$work/restart-ctr.txt"
wait_replaced "$p"
rc=0; "$bin" restart container --container "$n/bare/main" > "$work/restart-bare.txt" 2>&1 || rc=$?
test "$rc" = 1
grep -q 'it is a bare pod' "$work/restart-bare.txt"

step "scale workload: 2 → 3 → 2; a DaemonSet refused"
"$bin" scale workload --workload "$n/deployment/web" --replicas 3 --dry-run true > "$work/scale-dry.txt" 2>&1
grep -q 'would be scaled from 2 to 3' "$work/scale-dry.txt"
"$bin" scale workload --workload "$n/deployment/web" --replicas 3 > "$work/scale.txt" 2>&1
grep -q "$n/deployment/web: 2 replica(s) → 3 replica(s)" "$work/scale.txt"
wait_ready 3
"$bin" scale workload --workload "$n/deployment/web" --replicas 2 > /dev/null 2>&1
wait_ready 2
"$bin" scale workload --workload "$n/statefulset/db" --replicas 1 > "$work/scale-sts.txt" 2>&1
rc=0; "$bin" scale workload --workload "$k/kube-system/daemonset/kube-proxy" --replicas 2 > "$work/scale-ds.txt" 2>&1 || rc=$?
test "$rc" = 1
grep -q 'has no replicas to scale' "$work/scale-ds.txt"
rc=0; "$bin" scale workload --workload "$n/deployment/web" --replicas many > "$work/scale-bad.txt" 2>&1 || rc=$?
test "$rc" = 1

step "delete pod: the workload starts another in its place"
p="$(web_pods | sed -n 1p)"
"$bin" delete pod --pod "$n/pod/$p" --dry-run true > "$work/delete-dry.txt" 2>&1
grep -q "would call: DELETE .*/api/v1/namespaces/$ns/pods/$p" "$work/delete-dry.txt"
"$bin" delete pod --pod "$n/pod/$p" > "$work/delete.txt" 2>&1
grep -q "$n/pod/$p: Running → deleted — its deployment/web starts another in its place" "$work/delete.txt"
for _ in $(seq 60); do grep -qx "$p" <<<"$(web_pods)" || break; sleep 1; done
! grep -qx "$p" <<<"$(web_pods)" || exit 1
wait_ready 2
rc=0; "$bin" delete pod --pod "$n/pod/no-such-pod" > "$work/delete-none.txt" 2>&1 || rc=$?
test "$rc" = 1

step "the events: every change recorded"
"$bin" list events --output json 2> /dev/null > "$work/events.json"
for cmd in "restart workload" "restart container" "scale workload" "delete pod" "exec container"; do
    jq -e --arg c "$cmd" '[.events[] | select(.command == $c)] | length > 0' "$work/events.json" > /dev/null || { echo "no event of $cmd"; exit 1; }
done
"$bin" remove platform --platform "$k" > /dev/null 2>&1
test -z "$(ls "$AO_HOME/config/vcft/credentials/" 2> /dev/null)"
echo "LIVE: read and changed in namespace $ns only"
