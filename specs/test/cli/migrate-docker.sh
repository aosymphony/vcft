#!/usr/bin/env bash
# kinds: integration
# tests: migrate container
# A container moved between two Docker engines, over their APIs, against two
# stand-in engines: refused with every reason named and nothing changed (its
# volume without --copy-storage, a taken port, a volume there already, its own
# layer); a dry run changes nothing; the move brings the image, the network
# with its alias, the volume with its content and the settings, starts it
# there and only then gives it its restart policy, and removes it here; a
# container that ends there, or a setting the other engine loses, takes back
# all of it and leaves it running here; one that cannot be taken back is not
# started here beside the other.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
umask 077
pids=()
trap 'kill "${pids[@]}" 2> /dev/null || true' EXIT
for e in one two; do
    mkdir -p "$tmp/$e"; mkfifo "$tmp/$e/ready"
    echo '{"id":"'$e'","containers":{},"volumes":{},"networks":{},"images":{}}' > "$tmp/$e/state.json"
    python3 "$here/fixtures/docker-move-stand-in.py" "$tmp/$e.sock" "$tmp/$e" > "$tmp/$e/ready" & pids+=($!)
    read -r _ < "$tmp/$e/ready"
    echo "URL=unix://$tmp/$e.sock" > "$work/$e.env"
    "$bin" add platform --platform "docker://$e" --name "$e" --credentials "$work/$e.env" > /dev/null 2>&1
done
# the engine one has web, running, with a volume and a network; the engine two has nothing
seed() {
    jq -n '{id:"one", images:{"nginx:1.27":"sha256:aa"}, networks:{front:{Name:"front",Driver:"bridge",Options:{},Labels:{},IPAM:{Config:[{Subnet:"10.7.0.0/24"}]}}},
        volumes:{data:{Name:"data",Driver:"local",Options:null,Labels:{},content:"rows of the shop"}},
        containers:{web:{Id:"0123456789abcdef", Name:"/web", Image:"sha256:aa", State:{Status:"running",Running:true,ExitCode:0},
            Config:{Hostname:"0123456789ab", Image:"nginx:1.27", Env:["PASSWORD=s3cret-value"], Labels:{tier:"web"}},
            HostConfig:{NetworkMode:"front", RestartPolicy:{Name:"always",MaximumRetryCount:0}, Memory:1048576, Binds:["data:/data"], PortBindings:{"80/tcp":[{HostIp:"",HostPort:"8080"}]}},
            NetworkSettings:{Networks:{front:{Aliases:["www","0123456789ab"]}}}, Mounts:[{Type:"volume",Name:"data",Destination:"/data"}]}}}' > "$tmp/one/state.json"
    echo '{"id":"two","images":{},"networks":{},"volumes":{},"containers":{}}' > "$tmp/two/state.json"
    for f in calls fail loses dies; do : > "$tmp/one/$f"; : > "$tmp/two/$f"; done
}
edit() { jq "$2" "$tmp/$1/state.json" > "$work/edited.json"; cp "$work/edited.json" "$tmp/$1/state.json"; }
one() { jq -r "$1" "$tmp/one/state.json"; }
two() { jq -r "$1" "$tmp/two/state.json"; }
move() { "$bin" migrate container --container docker://one/web --host host:two "$@" > "$work/m.txt" 2>&1; }
refused() { local rc=0; move "$@" || rc=$?; test "$rc" = 1; }
nothing_changed() { test "$(cat "$tmp/one/calls" "$tmp/two/calls" | grep -vc '^GET ' || true)" = 0; }
runs_here_as_before() {
    test "$(one '.containers.web | "\(.State.Running)|\(.HostConfig.RestartPolicy.Name)"')" = 'true|always'
    test "$(two '[.containers, .volumes, .networks] | map(length) | add')" = 0
}

# every reason at once, nothing changed
seed
edit one '.containers.web.wrote = ["/etc/own.conf"]'
edit two '.volumes.data = {Name:"data",Driver:"local",content:"theirs"} | .containers.proxy = {Id:"ff", State:{Status:"running",Running:true}, Config:{Image:"p"}, HostConfig:{PortBindings:{"80/tcp":[{HostPort:"8080"}]}}, Mounts:[]}'
refused
for w in 'copy-storage true' 'its own layer' '/etc/own.conf' 'volume data is there already' '8080/tcp is taken there by proxy'; do grep -q -- "$w" "$work/m.txt"; done
nothing_changed
test "$(two .volumes.data.content)" = theirs

# a dry run
seed
move --copy-storage true --dry-run true
grep -q 'nothing was changed' "$work/m.txt"
nothing_changed

# the move
seed
move --copy-storage true
test "$(one '.containers | length')" = 0
test "$(one .volumes.data.content)" = 'rows of the shop'
test "$(two .volumes.data.content)" = 'rows of the shop'
test "$(two '.containers.web | "\(.State.Running)|\(.HostConfig.RestartPolicy.Name)|\(.HostConfig.Memory)|\(.NetworkSettings.Networks.front.Aliases | join(","))|\(.Image)"')" = 'true|always|1048576|www|sha256:aa'
test "$(two '.networks.front.IPAM.Config[0].Subnet')" = 10.7.0.0/24
test "$(two .containers.web.Config.Hostname)" != 0123456789ab
grep -q 'POST /containers/web/stop' "$tmp/one/calls"
# its restart policy comes only when it runs there
line() { grep -n -m1 "POST /containers/web/$1" "$tmp/two/calls" | cut -d: -f1; }
test "$(line start)" -lt "$(line update)"
# no value of it is said or kept
test "$(grep -c s3cret-value "$work/m.txt" || true)" = 0
test -z "$(ls -A "$AO_DATA/vcft/moves")"

# it ends at once there: all of it is taken back, it runs here again
seed
echo yes > "$tmp/two/dies"
refused --copy-storage true
grep -q 'exit code 7' "$work/m.txt"
grep -q 'it runs here again' "$work/m.txt"
runs_here_as_before

# a setting the other engine does not take: it never stopped here
seed
echo Memory > "$tmp/two/loses"
refused --copy-storage true
grep -q 'HostConfig.Memory' "$work/m.txt"
runs_here_as_before
test "$(grep -c '/stop' "$tmp/one/calls" || true)" = 0

# the content does not arrive
seed
echo 'PUT /archive' > "$tmp/two/fail"
refused --copy-storage true
grep -q 'the volume data' "$work/m.txt"
runs_here_as_before

# what was made there is not taken back: it is not started here beside it
seed
echo yes > "$tmp/two/dies"
echo 'DELETE /containers' > "$tmp/two/fail"
refused --copy-storage true
grep -q 'delete it there before it is started here' "$work/m.txt"
test "$(one .containers.web.State.Running)" = false

# the engine it is on already, under another name
seed
edit two '.id = "one"'
refused --copy-storage true
grep -q 'the engine it is on already' "$work/m.txt"
nothing_changed
echo "migrate-docker: ok"
