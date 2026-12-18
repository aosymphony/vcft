#!/usr/bin/env bash
# What a new container is like beyond its image, limits, mounts and ports:
# create container passes its user, working directory, host name, DNS, CPU
# pinning and weight, memory reservation, swap, process limit, devices and
# GPU, capabilities, read-only root, security options, logging and stop
# signal and timeout to the engine as podman takes them; what would make a
# privileged container by another name, or is no such setting, is refused by
# name, nothing made.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
e="podman:///user"
img="docker.io/library/ubuntu:24.04"
refused() { # <why> <arguments…>
    local why="$1" rc=0; shift
    "$bin" "$@" > "$work/refused.txt" 2>&1 || rc=$?
    test "$rc" != 0
    grep -q -- "$why" "$work/refused.txt" || { cat "$work/refused.txt"; exit 1; }
}

"$bin" create container --container "$e/app" --image "$img" --memory 1GiB --user 1000:1000 --workdir /srv/app --hostname app-01 \
    --dns 192.0.2.53 --dns-search example.net --cpu-pin 0-1 --cpu-weight high --memory-reserve 512MiB --swap 2GiB --pids-limit 256 \
    --read-only on --device /dev/fuse --gpu 0 --cap-drop all --cap-add net_bind_service --security-opt no-new-privileges \
    --log-driver journald --log-opt tag=app --stop-signal int --stop-timeout 30s > "$work/o.txt" 2>&1 || { cat "$work/o.txt"; exit 1; }
line="$(grep '^create|' <<<"$(calls)")"
for x in '|--user|1000:1000|' '|--workdir|/srv/app|' '|--hostname|app-01|' '|--dns|192.0.2.53|' '|--dns-search|example.net|' '|--cpuset-cpus|0-1|' '|--cpu-shares|2048|' '|--memory-reservation|512m|' '|--memory-swap|2g|' '|--pids-limit|256|' '|--read-only=true|' '|--device|/dev/fuse|' '|--device|nvidia.com/gpu=0|' '|--cap-drop|ALL|' '|--cap-add|NET_BIND_SERVICE|' '|--security-opt|no-new-privileges|' '|--log-driver|journald|' '|--log-opt|tag=app|' '|--stop-signal|SIGINT|' '|--stop-timeout|30|'; do
    grep -qF -- "$x" <<<"$line" || { echo "missing: $x"; echo "$line"; exit 1; }
done

# a privileged container by another name, or no such setting: refused, nothing made
refused 'privileged container by another name' create container --container "$e/x" --image "$img" --cap-add all
refused 'privileged one by another name' create container --container "$e/x" --image "$img" --security-opt seccomp=unconfined
refused 'privileged container by another name' create container --container "$e/x" --image "$img" --security-opt label=disable
refused 'a device of the host' create container --container "$e/x" --image "$img" --device /etc/shadow
refused 'a Linux capability' create container --container "$e/x" --image "$img" --cap-add superuser
refused 'an absolute path' create container --container "$e/x" --image "$img" --workdir srv
refused 'a name server' create container --container "$e/x" --image "$img" --dns ns1
refused 'low, normal, high' create container --container "$e/x" --image "$img" --cpu-weight 1
refused 'a signal' create container --container "$e/x" --image "$img" --stop-signal STOP
test ! -e "$STUB_DIR/c.x"
