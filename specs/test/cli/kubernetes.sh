#!/usr/bin/env bash
# A Kubernetes cluster as a container platform, against a stand-in API that
# answers what a real cluster answered (fixtures/kubernetes-stand-in.py over
# lib/kube/tests/fixtures) and keeps every request: the cluster verified
# (every right asked; a reader's missing grants named, exit 0 while it
# reads), added as a platform with its credentials and listed with the
# engines; its containers, pods and
# workloads listed; a container shown, its status and its log read; a
# workload restarted (the rollout restart's patch), scaled (the scale's
# patch), given another image and returned to a former revision, and a pod deleted — each previewed by a dry run that asks and
# changes nothing; a bare pod's restart, a DaemonSet's scale and an
# engine's verb refused; credentials others may read refused.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
command -v python3 > /dev/null && command -v curl > /dev/null || { echo "SKIP: python3 and curl are needed"; exit 77; }
unset AO_VCFT_PODMAN_BINARY
api="$tmp/kube"; mkdir -p "$api"
python3 "$here/fixtures/kubernetes-stand-in.py" "$root/lib/kube/tests/fixtures" "$api" &
api_pid=$!
trap 'kill "$api_pid" 2> /dev/null || true' EXIT
for _ in $(seq 100); do [ -s "$api/port" ] && break; sleep 0.1; done
port="$(cat "$api/port")"
k="kubernetes://127.0.0.1:$port"; n="$k/vcft-test"; pod="web-d7d9dff85-k8cfm"
# the platform is added with its credentials: kept in vcft's store, 0600
cred="$AO_HOME/config/vcft/credentials/kubernetes_127.0.0.1_$port.env"
(umask 077; printf 'URL=http://127.0.0.1:%s\nTOKEN=stand-in-token\n' "$port" > "$work/cluster.env")
rc=0; "$bin" add platform --platform "$k/vcft-test" --credentials "$work/cluster.env" > "$work/add-ns.txt" 2>&1 || rc=$?
test "$rc" = 1
"$bin" add platform --platform "$k" --name cluster --credentials "$work/cluster.env" > "$work/add.txt" 2>&1
grep -q "VCFT1073S.*platform $k registered as cluster (Kubernetes (OpenShift, OKD, K3s)) — credentials stored (keys TOKEN, URL)" "$work/add.txt"
test "$(stat -c %a "$cred")" = 600
! grep -q 'stand-in-token' "$work/add.txt" || exit 1
"$bin" list platforms --output json > "$work/platforms.json" 2> /dev/null
test "$(jq -c '.platforms[0] | [.name, .provider, .type, .state, .credentials]' "$work/platforms.json")" = '["cluster","kubernetes","orchestrator","configured",true]'
test "$(jq -c '.providers[] | select(.id == "kubernetes") | [.built, .type, (.keys | index("KUBECONFIG") != null)]' "$work/platforms.json")" = '[true,"orchestrator",true]'
# the requests that change the cluster, so far
changes() { grep -v '^GET \|selfsubjectaccessreviews' "$api/calls" 2> /dev/null || true; }

"$bin" verify platform --platform "$k" > "$work/verify.txt" 2>&1
grep -q "VCFT1090S.*platform $k reached: Kubernetes v1.37.0, by token, for the cluster; the levels its credentials hold: read, operate, console" "$work/verify.txt"
grep -q '^console  create pods/exec *the cluster  yes ' "$work/verify.txt"
test "$(grep -c selfsubjectaccessreviews "$api/calls")" = 18
! grep -q 'stand-in-token' "$work/verify.txt" || exit 1
# a reader: reached (exit 0), every missing grant named
touch "$api/reader"
"$bin" verify engine --engine "$k" --output json > "$work/verify-reader.json" 2> "$work/verify-reader.err"
test "$(jq -c '[.ok, .levels, .missing, .type]' "$work/verify-reader.json")" = '[true,["read"],8,"orchestrator"]'
test "$(grep -c VCFT1091W "$work/verify-reader.err")" = 8
grep -q 'may not delete pods in the cluster — `delete pod` will be refused; the missing grant: apiGroups: \[""\], resources: \["pods"\], verbs: \["delete"\]' "$work/verify-reader.err"
rc=0; "$bin" restart workload --workload "$n/deployment/web" > "$work/restart-reader.txt" 2>&1 || rc=$?
test "$rc" = 1
grep -q 'VCFT1018E.*the credentials lack the right (HTTP 403)' "$work/restart-reader.txt"
rm "$api/reader"; : > "$api/calls"

"$bin" list engines > "$work/engines.txt" 2>&1
grep -Eq "^cluster +kubernetes +running +$k +Kubernetes v1.37.0" "$work/engines.txt"
"$bin" probe engine --engine "$k" > "$work/probe.txt" 2>&1
grep -q "engine $k (kubernetes): running" "$work/probe.txt"
"$bin" show engine --engine "$k" > "$work/show-engine.txt" 2>&1
grep -q '^state: running Kubernetes v1.37.0' "$work/show-engine.txt"

"$bin" list containers > "$work/containers.txt" 2>&1
grep -q '6 container(s) on 1 engine(s)' "$work/containers.txt"
grep -Eq "^vcft-k8s-control-plane +cluster +$pod/app +library/alpine:3.20 +- +running +- +8080/TCP .* deployment/web " "$work/containers.txt"
"$bin" list pods --engine "$n" --output json > "$work/pods.json" 2> /dev/null
test "$(jq -r '[.pods[] | select(.workload == "deployment/web")] | length' "$work/pods.json")" = 2
"$bin" list workloads > "$work/workloads.txt" 2>&1
grep -q '4 workload(s) on 1 platform(s)' "$work/workloads.txt"
grep -Eq '^vcft-test +deployment +web +2/2 ' "$work/workloads.txt"
grep -Eq '^kube-system +daemonset +kube-proxy +1/1 ' "$work/workloads.txt"
"$bin" list workloads --platform "$n" --output json > "$work/workloads.json" 2> /dev/null
test "$(jq -r '[.workloads[] | "\(.kind)/\(.name)"] | join(" ")' "$work/workloads.json")" = 'deployment/web statefulset/db'
rc=0; "$bin" list workloads --platform podman:///user > "$work/workloads-podman.txt" 2>&1 || rc=$?
test "$rc" = 1

"$bin" show container --container "$n/$pod/app" > "$work/show.txt" 2>&1
grep -qx "app — $n/$pod/app" "$work/show.txt"
grep -qx 'workload: deployment/web' "$work/show.txt"
"$bin" status container --container "$n/$pod/side" > "$work/status.txt" 2>&1
grep -q "$n/$pod/side: running" "$work/status.txt"
"$bin" show pod --pod "$n/pod/bare" > "$work/show-pod.txt" 2>&1
grep -qx 'workload: none (a bare pod)' "$work/show-pod.txt"
"$bin" logs container --container "$n/$pod/app" --tail 3 > "$work/logs.txt" 2> /dev/null
test "$(grep -c '^web line ' "$work/logs.txt")" = 3
grep -q "GET /api/v1/namespaces/vcft-test/pods/$pod/log?container=app&tailLines=3 " "$api/calls"
rc=0; "$bin" show container --container "$n/nosuch" > "$work/none.txt" 2>&1 || rc=$?
test "$rc" = 1
grep -q 'VCFT1045E.*no pod vcft-test/nosuch' "$work/none.txt"
test -z "$(changes)"

# restart: the dry run asks and changes nothing, the run is the rollout restart's patch
"$bin" restart workload --workload "$n/deployment/web" --dry-run true > "$work/restart-dry.txt" 2>&1
grep -q "would call: PATCH http://127.0.0.1:$port/apis/apps/v1/namespaces/vcft-test/deployments/web {\"spec\":{\"template\":{\"metadata\":{\"annotations\":{\"kubectl.kubernetes.io/restartedAt\":" "$work/restart-dry.txt"
test -z "$(changes)"
"$bin" restart workload --workload "$n/deployment/web" > "$work/restart.txt" 2>&1
grep -q "$n/deployment/web: 2/2 ready → restarting — rollout restart at " "$work/restart.txt"
grep -q '^PATCH /apis/apps/v1/namespaces/vcft-test/deployments/web {"spec":{"template":{"metadata":{"annotations":{"kubectl.kubernetes.io/restartedAt":"20' <<<"$(changes)"
# a container's restart is its workload's; a bare pod has none
"$bin" restart container --container "$n/$pod/app" > "$work/restart-ctr.txt" 2>&1
grep -q "$n/deployment/web: 2/2 ready → restarting" "$work/restart-ctr.txt"
test "$(changes | wc -l)" = 2
rc=0; "$bin" restart workload --workload "$n/pod/bare" > "$work/restart-bare.txt" 2>&1 || rc=$?
test "$rc" = 1
grep -q 'VCFT1029E.*it is a bare pod' "$work/restart-bare.txt"

"$bin" scale workload --workload "$n/deployment/web" --replicas 5 --dry-run true > "$work/scale-dry.txt" 2>&1
grep -q 'would be scaled from 2 to 5 replica(s); nothing was changed' "$work/scale-dry.txt"
"$bin" scale workload --workload "$n/deployment/web" --replicas 5 > "$work/scale.txt" 2>&1
grep -q "$n/deployment/web: 2 replica(s) → 5 replica(s)" "$work/scale.txt"
grep -qx 'PATCH /apis/apps/v1/namespaces/vcft-test/deployments/web/scale {"spec":{"replicas":5}}' <<<"$(changes)"
rc=0; "$bin" scale workload --workload "$k/kube-system/daemonset/kube-proxy" --replicas 2 > "$work/scale-ds.txt" 2>&1 || rc=$?
test "$rc" = 1
grep -q 'has no replicas to scale' "$work/scale-ds.txt"
rc=0; "$bin" scale workload --workload "$n/deployment/web" > "$work/scale-none.txt" 2>&1 || rc=$?
test "$rc" != 0

# the rolling update to another image, and the way back to a former revision
l="$k/lane"; before="$(changes | wc -l)"
"$bin" update workload --workload "$l/deployment/web" --image app=docker.io/library/nginx:1.29 --dry-run true > "$work/update-dry.txt" 2>&1
grep -q 'would call: PATCH .*"image":"docker.io/library/nginx:1.29","name":"app"' "$work/update-dry.txt"
test "$(changes | wc -l)" = "$before"
"$bin" update workload --workload "$l/deployment/web" --image app=docker.io/library/nginx:1.29 > "$work/update.txt" 2>&1
grep -q 'app: docker.io/library/nginx:[^ ]* → docker.io/library/nginx:1.29' "$work/update.txt"
rc=0; "$bin" update workload --workload "$l/deployment/web" --image docker.io/library/nginx:1.29 > "$work/update-which.txt" 2>&1 || rc=$?
test "$rc" = 1
grep -q '<container>=<image> of this workload (app, side)' "$work/update-which.txt"
"$bin" rollback workload --workload "$l/deployment/web" > "$work/rollback.txt" 2>&1
grep -q '(revision 4)' "$work/rollback.txt"
"$bin" rollback workload --workload "$l/statefulset/db" > "$work/rollback-sts.txt" 2>&1
rc=0; "$bin" rollback workload --workload "$l/deployment/web" --revision 99 > "$work/rollback-none.txt" 2>&1 || rc=$?
test "$rc" = 1
test "$(changes | wc -l)" = $((before + 3))

"$bin" delete pod --pod "$n/pod/$pod" --dry-run true > "$work/delete-dry.txt" 2>&1
grep -q "would call: DELETE http://127.0.0.1:$port/api/v1/namespaces/vcft-test/pods/$pod" "$work/delete-dry.txt"
"$bin" delete pod --pod "$n/pod/$pod" > "$work/delete.txt" 2>&1
grep -q "$n/pod/$pod: Running → deleted — its deployment/web starts another in its place" "$work/delete.txt"
grep -q "^DELETE /api/v1/namespaces/vcft-test/pods/$pod " <<<"$(changes)"
test "$(changes | wc -l)" = 7

# an engine's verb a cluster has none of: refused, nothing asked
: > "$api/calls"
rc=0; "$bin" pause container --container "$n/$pod/app" > "$work/pause.txt" 2>&1 || rc=$?
test "$rc" = 1
grep -q 'VCFT1029E.*is not done on a Kubernetes platform' "$work/pause.txt"
test ! -s "$api/calls"
# every change is in the events
"$bin" list events --output json > "$work/events.json" 2> /dev/null
for c in "restart workload" "restart container" "scale workload" "update workload" "rollback workload" "delete pod" "add platform"; do
    jq -e --arg c "$c" '[.events[] | select(.command == $c and .outcome == "ok")] | length > 0' "$work/events.json" > /dev/null
done
# credentials others may read are refused
chmod 644 "$cred"
rc=0; "$bin" verify engine --engine "$k" > "$work/verify-open.txt" 2>&1 || rc=$?
test "$rc" = 1
grep -q 'may be read by others (mode 644) — chmod 600 it' "$work/verify-open.txt"
# removed: off the registry, its credentials forgotten
"$bin" remove platform --platform "$k" > "$work/remove.txt" 2>&1
grep -q "VCFT1075S.*platform $k taken off the registry, its credentials forgotten" "$work/remove.txt"
test ! -e "$cred"
