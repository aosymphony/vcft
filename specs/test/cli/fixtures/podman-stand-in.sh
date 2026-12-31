#!/bin/bash
# A STAND-IN FOR podman — the container engine of the CLI scenarios
# (specs/test/cli: the setting vcft.podman.binary / AO_VCFT_PODMAN_BINARY names
# it). No engine is asked: every call is appended to $STUB_DIR/calls (one
# line, the words joined by |), and the engine's objects are files there:
#   c.<name>    a container — its state word; l.<name> its labels (k=v
#               lines); img.<name> its image; w.<name> the words that made it;
#               id.<name> its id, where the case names one (else id-<name>)
#   i.<key>     an image — its digest (key = the reference with / : @ as _);
#               n.<key> its name; il.<key> its labels
#   diff.<name> what it wrote into its own layer (podman diff's JSON)
#   v.<name>    a volume — its labels; vd.<name> its data (what import put)
#   net.<name>  a network — its subnet; netc.<name> the containers on it (a line each)
#   p.<name>    a pod — its state word
# $STUB_DIR/unreachable makes every call fail as a socket that is not
# there; $STUB_DIR/rootful makes the engine rootful; $STUB_DIR/index-digest
# is the digest the registry's index names for linux/amd64;
# $STUB_DIR/pull-digest the digest a pull lands (a registry that lies);
# $STUB_DIR/push-refused makes a push fail as a registry that refuses it.
# THE EVENT STREAM (`events`): the lines of $STUB_DIR/events as they are
# appended, until the caller ends it; $STUB_DIR/events-lost ends the stream
# as an engine whose socket went away.
# FAULTS, for the failure cases: $STUB_DIR/fail.<podman command> makes that
# command fail with the file's text as the engine's error (a file
# fail.<command>@<name> only when the call names that object);
# $STUB_DIR/slow holds the seconds every call waits before it answers.
# THE HOST'S ROOTFUL ENGINE: a call through its socket (--remote --url …)
# is answered from $STUB_DIR/system where that directory is there.
D="${STUB_DIR:?}"
case " $* " in *" --url "*) [ -d "$D/system" ] && D="$D/system" ;; esac
printf '%s\n' "$(IFS='|'; echo "$*")" >> "$D/calls"
if [ -e "$D/unreachable" ]; then
  echo "Cannot connect to Podman. Please verify your connection to the Linux system using \`podman system connection list\`, or try \`podman machine init\` and \`podman machine start\` to manage a new Linux VM" >&2
  echo "Error: unable to connect to Podman socket: dial unix /run/podman/podman.sock: connect: no such file or directory" >&2
  exit 125
fi
while [ $# -gt 0 ]; do case "$1" in --remote) shift ;; --url) shift 2 ;; *) break ;; esac; done
[ -f "$D/slow" ] && sleep "$(cat "$D/slow")"
[ -f "$D/fail.$1" ] && { echo "Error: $(cat "$D/fail.$1")" >&2; exit 125; }
for ff in "$D/fail.$1@"*; do
  [ -f "$ff" ] || continue
  for a in "$@"; do [ "$a" = "${ff##*@}" ] && { echo "Error: $(cat "$ff")" >&2; exit 125; }; done
done
repo() { echo "${1%@*}" | sed 's#:[^:/]*$##'; } # a reference without its tag and digest
key() { echo "$1" | tr '/:@' '___'; }
labels_json() { local f="$D/l.$1" first=1; printf '{'; [ -f "$f" ] && while IFS='=' read -r k v; do [ $first = 1 ] || printf ','; first=0; printf '"%s":"%s"' "$k" "$v"; done < "$f"; printf '}'; }
file_json() { local first=1 k v; printf '{'; [ -f "$1" ] && while IFS='=' read -r k v; do [ -n "$k" ] || continue; [ $first = 1 ] || printf ','; first=0; printf '"%s":"%s"' "$k" "$v"; done < "$1"; printf '}'; }
nosuch() { echo "Error: no such container \"$1\"" >&2; exit 125; }
# an image's id is imgid-<its key>; a container's words as podman keeps them
words_json() { [ -f "$D/w.$1" ] && jq -cRn '[inputs]' < "$D/w.$1" || echo null; }
rootless=true; [ -e "$D/rootful" ] && rootless=false
case "$1" in
  events)
    : >> "$D/events"; n=0
    while :; do
      [ -e "$D/events-lost" ] && { echo "Error: unable to connect to Podman socket: connection refused" >&2; exit 125; }
      total="$(wc -l < "$D/events")"
      [ "$total" -gt "$n" ] && { sed -n "$((n + 1)),${total}p" "$D/events"; n="$total"; }
      sleep 0.2
    done ;;
  info) echo "{\"host\":{\"arch\":\"amd64\",\"os\":\"linux\",\"hostname\":\"stubhost\",\"cgroupVersion\":\"v2\",\"cgroupControllers\":[\"memory\",\"pids\"],\"security\":{\"rootless\":$rootless},\"ociRuntime\":{\"name\":\"crun\",\"version\":\"crun 1.27 +CRIU\"},\"cpus\":8,\"memTotal\":17179869184,\"memFree\":8589934592},\"store\":{\"graphRoot\":\"/stub/root\",\"runRoot\":\"/stub/run\",\"graphDriverName\":\"overlay\",\"containerStore\":{\"number\":0},\"imageStore\":{\"number\":0}},\"version\":{\"Version\":\"5.8.2\",\"APIVersion\":\"5.8.2\"}}" ;;
  ps)
    case " $* " in *" --quiet "*) # the running containers that use a volume
      v="$(printf '%s\n' "$@" | sed -n 's/^volume=//p')"
      for f in "$D"/w.*; do n="${f##*/w.}"; [ "$(cat "$D/c.$n" 2>/dev/null)" = running ] && grep -qE -e "^(--volume=)?$v:" "$f" && echo "$n"; done; exit 0 ;; esac
    printf '['; first=1
    for f in "$D"/c.*; do [ -e "$f" ] || continue; n="${f##*/c.}"; [ $first = 1 ] || printf ','; first=0
      printf '{"Id":"id-%s","Names":["%s"],"Image":"%s","ImageID":"img","State":"%s","Status":"x","Created":1795003000,"StartedAt":1795003001,"ExitCode":0,"Labels":%s,"IsInfra":false,"Mounts":[],"Networks":[],"Ports":null,"PodName":""}' "$n" "$n" "$(cat "$D/img.$n" 2>/dev/null)" "$(cat "$f")" "$(labels_json "$n")"
    done; echo ']' ;;
  container)
    case "$2" in
      exists) [ -e "$D/c.$3" ] || exit 1 ;;
      inspect) # one container, or several by name or id (the list's limits: one call for them all)
        shift 2; printf '['; first=1
        for a in "$@"; do n="${a#id-}"; [ -e "$D/c.$n" ] || nosuch "$a"; s="$(cat "$D/c.$n")"; r=false; [ "$s" = running ] && r=true; p=false; [ "$s" = paused ] && p=true
          [ $first = 1 ] || printf ','; first=0
          printf '{"Id":"%s","Name":"%s","ImageName":"%s","Image":"%s","Pod":"%s","State":{"Status":"%s","Running":%s,"Paused":%s,"ExitCode":0,"StartedAt":"2026-11-18T10:00:00Z","FinishedAt":"0001-01-01T00:00:00Z"},"Config":{"Cmd":["/bin/bash"],"Tty":true,"Env":%s,"Labels":%s,"CreateCommand":%s},"HostConfig":{"Memory":1073741824,"NanoCpus":0},"Mounts":%s,"NetworkSettings":{"Networks":{"podman":{"IPAddress":"10.88.0.2"}}}}' "$(cat "$D/id.$n" 2>/dev/null || echo "id-$n")" "$n" "$(cat "$D/img.$n" 2>/dev/null)" "imgid-$(key "$(cat "$D/img.$n" 2>/dev/null)")" "$(sed -n 's/^--pod=\(podid-\)*/podid-/p' "$D/w.$n" 2>/dev/null)" "$s" $r $p "$( (echo PATH=/bin; cat "$D/e.$n" 2>/dev/null) | jq -cRn '[inputs]')" "$(labels_json "$n")" "$(words_json "$n")" "$(sed -nE 's/^(--volume=)?([a-z][a-z0-9_-]*):(\/[^:]*).*/{"Type":"volume","Name":"\2","Destination":"\3","RW":true}/p; s/^(--volume=)?(\/[^:]*):(\/[^:]*).*/{"Type":"bind","Source":"\2","Destination":"\3","RW":true}/p' "$D/w.$n" 2>/dev/null | jq -cs .)"
        done; echo ']' ;;
      clone) [ -e "$D/c.$3" ] || nosuch "$3"; echo created > "$D/c.$4"; echo "$5" > "$D/img.$4"; cp "$D/l.$3" "$D/l.$4" 2>/dev/null; echo "id-$4" ;;
      checkpoint) if [ "$rootless" = true ]; then echo "Error: checkpointing a container requires root" >&2; exit 125; fi; touch "$4" ;;
      *) echo "Error: stub: container $2" >&2; exit 125 ;;
    esac ;;
  create)
    printf '%s\n' podman "$@" | sed '/^--pod$/{N;s/\n/=/}' > "$D/w.pending"
    shift; name=""; img=""
    while [ $# -gt 0 ]; do case "$1" in
      --name) name="$2"; shift 2 ;;
      --label) echo "$2" >> "$D/l.pending"; shift 2 ;;
      --name=*) name="${1#*=}"; shift ;;
      --env-file=*) cp "${1#*=}" "$D/e.pending"; shift ;;
      --label=*) echo "${1#*=}" >> "$D/l.pending"; shift ;;
      --interactive|--tty|--*=*) shift ;;
      --*) shift 2 ;;
      *) img="$1"; break ;;
    esac; done
    [ -e "$D/c.$name" ] && { echo "Error: creating container storage: the container name \"$name\" is already in use" >&2; exit 125; }
    case "$img" in imgid-*) img="$(cat "$D/n.${img#imgid-}" 2> /dev/null || echo "$img")" ;; esac
    echo created > "$D/c.$name"; echo "$img" > "$D/img.$name"; mv "$D/w.pending" "$D/w.$name"; mv "$D/e.pending" "$D/e.$name" 2>/dev/null; [ -f "$D/l.pending" ] && mv "$D/l.pending" "$D/l.$name"; echo "id-$name" ;;
  run) # the scanner (Trivy): its database's update, its answer ($D/scan.json), a bill of materials
    cache="$(printf '%s\n' "$@" | sed -n 's#:/cache$##p')"
    case " $* " in
      *--download-db-only*) [ ! -e "$D/no-database" ] || { echo "Error: the database's registry does not answer" >&2; exit 1; }
        mkdir -p "$cache/db"; printf '{"Version":2,"UpdatedAt":"%s"}' "$(cat "$D/database-date" 2>/dev/null || date -u +%FT%TZ)" > "$cache/db/metadata.json" ;;
      *cyclonedx*) echo '{"bomFormat":"CycloneDX","metadata":{"component":{"name":"/image.tar"}},"components":[{"name":"musl"}]}' ;;
      *) cat "$D/scan.json" ;;
    esac ;;
  start) [ -e "$D/c.$2" ] || nosuch "$2"; echo running > "$D/c.$2"; echo "$2" ;;
  stop) n="${@: -1}"; [ -e "$D/c.$n" ] || nosuch "$n"; echo exited > "$D/c.$n"; echo "$n" ;;
  restart) n="${@: -1}"; echo running > "$D/c.$n"; echo "$n" ;;
  kill) n="${@: -1}"; echo exited > "$D/c.$n"; echo "$n" ;;
  pause) echo paused > "$D/c.$2"; echo "$2" ;;
  unpause) echo running > "$D/c.$2"; echo "$2" ;;
  rm) n="${@: -1}"; [ -e "$D/c.$n" ] || nosuch "$n"; rm -f "$D/c.$n" "$D/l.$n" "$D/img.$n" "$D/w.$n" "$D/e.$n"; echo "$n" ;;
  rename) mv "$D/c.$2" "$D/c.$3"; mv "$D/img.$2" "$D/img.$3" 2>/dev/null; mv "$D/l.$2" "$D/l.$3" 2>/dev/null; mv "$D/w.$2" "$D/w.$3" 2>/dev/null; mv "$D/e.$2" "$D/e.$3" 2>/dev/null; true ;;
  update) echo "id" ;;
  commit) n="${@: -2:1}"; img="${@: -1}"; k="$(key "$img")"; echo "sha256:$(printf '%064d' 7)" > "$D/i.$k"; echo "$img" > "$D/n.$k"; : > "$D/il.$k"
    shift; while [ $# -gt 2 ]; do [ "$1" = --change ] && { echo "${2#LABEL }" >> "$D/il.$k"; shift 2; continue; }; shift; done; echo "commitid" ;;
  tag) set -- "$1" "${2#imgid-}" "$3"; [ -e "$D/i.$(key "$2")" ] || { echo "Error: $2: image not known" >&2; exit 125; }; cp "$D/i.$(key "$2")" "$D/i.$(key "$3")"; echo "$3" > "$D/n.$(key "$3")" ;;
  rmi) n="${@: -1}"; n="${n#imgid-}"; [ -e "$D/i.$(key "$n")" ] || { echo "Error: $n: image not known" >&2; exit 1; }; rm -f "$D/i.$(key "$n")" "$D/n.$(key "$n")" "$D/il.$(key "$n")" ;;
  secret) [ "$2" = inspect ] && { [ -e "$D/s.$3" ] || exit 1; }; [ "$2" = create ] && : > "$D/s.${@: -2:1}"; [ "$2" = rm ] && rm -f "$D/s.$3"; true ;;
  image)
    set -- "$1" "$2" "${3#imgid-}" "${@:4}"
    case "$2" in
      exists) [ -e "$D/i.$(key "$3")" ] || exit 1 ;;
      inspect) f="$D/i.$(key "$3")"; [ -e "$f" ] || { echo "Error: $3: image not known" >&2; exit 125; }
        printf '[{"Id":"imgid-%s","Digest":"%s","RepoTags":["%s"],"RepoDigests":["%s"],"Architecture":"amd64","Os":"linux","Size":1000,"Labels":{}}]\n' "$(key "$3")" "$(cat "$f")" "$3" "$(repo "$(cat "$D/n.$(key "$3")" 2>/dev/null || echo "$3")")@$(cat "$f")" ;;
      prune) echo "pruned1" ;;
    esac ;;
  images) printf '['; first=1; for f in "$D"/i.*; do [ -e "$f" ] || continue; k="${f##*/i.}"; [ $first = 1 ] || printf ','; first=0
    nm="$k"; [ -f "$D/n.$k" ] && nm="$(cat "$D/n.$k")"; lb='{'; lf=1; [ -f "$D/il.$k" ] && while IFS='=' read -r a b; do [ $lf = 1 ] || lb="$lb,"; lf=0; lb="$lb\"$a\":\"$b\""; done < "$D/il.$k"; lb="$lb}"
    printf '{"Id":"%s","Names":["%s"],"Digest":"%s","Size":1000,"Created":1795003000,"Containers":0,"Labels":%s}' "$k" "$nm" "$(cat "$f")" "$lb"; done; echo ']' ;;
  manifest)
    [ -e "$D/index-digest" ] || { echo "Error: reading manifest $3 in docker.io/library/x: manifest unknown" >&2; exit 125; }
    printf '{"schemaVersion":2,"manifests":[{"digest":"%s","platform":{"architecture":"amd64","os":"linux"}},{"digest":"sha256:%064d","platform":{"architecture":"arm64","os":"linux"}}]}\n' "$(cat "$D/index-digest")" 1 ;;
  pull)
    ref="${@: -1}"; want="${ref##*@}"; got="$want"; [ -e "$D/pull-digest" ] && got="$(cat "$D/pull-digest")"
    echo "$got" > "$D/i.$(key "$ref")"; echo "imgid" ;;
  diff) n="${@: -1}"; [ -e "$D/c.$n" ] || nosuch "$n"; cat "$D/diff.$n" 2>/dev/null || echo '{}' ;;
  logs) echo "line one"; echo "line two" ;;
  top) printf 'USER PID PPID %%CPU ELAPSED TTY TIME COMMAND\nroot 1 0 0.000 1s pts/0 0s /bin/bash\n' ;;
  stats) # one container's, or (no name) every running one's
    if [ "${@: -1}" = json ]; then printf '['; first=1; for f in "$D"/c.*; do [ -e "$f" ] || continue; [ "$(cat "$f")" = running ] || continue; n="${f##*/c.}"; [ $first = 1 ] || printf ','; first=0
        printf '{"id":"id-%s","name":"%s","cpu_percent":"1%%","mem_usage":"1MB / 1GB","mem_percent":"0.1%%","net_io":"0B / 0B","block_io":"0B / 0B","pids":"1"}' "$n" "$n"; done; echo ']'
    else printf '[{"id":"x","name":"%s","cpu_percent":"1%%","mem_usage":"1MB / 1GB","mem_percent":"0.1%%","net_io":"0B / 0B","block_io":"0B / 0B","pids":"1"}]\n' "${@: -1}"; fi ;;
  volume)
    case "$2" in
      ls) printf '['; first=1; for f in "$D"/v.*; do [ -e "$f" ] || continue; n="${f##*/v.}"; [ $first = 1 ] || printf ','; first=0
        printf '{"Name":"%s","Driver":"local","Mountpoint":"/stub/root/volumes/%s/_data","CreatedAt":"2026-11-18T12:58:45.068221598+01:00","Labels":%s,"Scope":"local","Options":{},"MountCount":0}' "$n" "$n" "$(file_json "$f")"; done; echo ']' ;;
      inspect) [ -e "$D/v.$3" ] || { echo "Error: no such volume $3" >&2; exit 125; }
        printf '[{"Name":"%s","Driver":"local","Mountpoint":"/stub/root/volumes/%s/_data","CreatedAt":"2026-11-18T12:58:45.068221598+01:00","Labels":{},"Scope":"local","Options":{},"MountCount":0}]\n' "$3" "$3" ;;
      exists) [ -e "$D/v.$3" ] || exit 1 ;;
      create) shift 2; : > "$D/v.pending"; while [ $# -gt 1 ]; do [ "$1" = --label ] && { echo "$2" >> "$D/v.pending"; shift 2; continue; }; shift; done
        [ -e "$D/v.$1" ] && { rm -f "$D/v.pending"; echo "Error: volume with name $1 already exists: volume already exists" >&2; exit 125; }
        mv "$D/v.pending" "$D/v.$1"; echo "$1" ;;
      rm) n="${@: -1}"; [ -e "$D/v.$n" ] || { echo "Error: no such volume $n" >&2; exit 1; }
        # --force deletes the containers that use it, as podman does; without it they keep it
        for f in "$D"/w.*; do [ -f "$f" ] && grep -qE -e "^(--volume=)?$n:" "$f" || continue; c="${f##*/w.}"
          case " $* " in *" --force "*) rm -f "$D/c.$c" "$D/l.$c" "$D/img.$c" "$D/w.$c" "$D/e.$c" ;; *) echo "Error: volume $n is being used by the following container(s): $c: volume is being used" >&2; exit 2 ;; esac; done
        rm -f "$D/v.$n" "$D/vd.$n"; echo "$n" ;;
      export) n="${@: -1}"; [ -e "$D/v.$n" ] || { echo "Error: no such volume $n" >&2; exit 125; }
        if [ -e "$D/vd.$n" ]; then cp "$D/vd.$n" "$4"; else printf 'volume %s\n' "$n" > "$4"; fi ;;
      import) [ -e "$D/v.$3" ] || { echo "Error: no such volume $3" >&2; exit 125; }; [ -r "$4" ] || { echo "Error: open $4: no such file or directory" >&2; exit 125; }; cp "$4" "$D/vd.$3" ;;
      *) echo "Error: stub: volume $2" >&2; exit 125 ;;
    esac ;;
  network)
    net_json() { printf '{"name":"%s","id":"netid-%s","driver":"bridge","network_interface":"podman1","created":"2026-11-18T12:58:45.535006121+01:00","subnets":[{"subnet":"%s","gateway":"%s"}],"ipv6_enabled":false,"internal":%s,"dns_enabled":true,"labels":{},"containers":{%s}}' "$1" "$1" "$(sed -n 1p "$D/net.$1")" "$(sed -n 1p "$D/net.$1" | sed 's|0/[0-9]*$|1|')" "$(sed -n 2p "$D/net.$1")" "$(awk '{printf "%s\"id-%s\":{\"name\":\"%s\",\"interfaces\":{}}", (NR > 1 ? "," : ""), $1, $1}' "$D/netc.$1" 2>/dev/null)"; }
    case "$2" in
      ls) printf '['; first=1; for f in "$D"/net.*; do [ -e "$f" ] || continue; [ $first = 1 ] || printf ','; first=0; net_json "${f##*/net.}"; done; echo ']' ;;
      inspect) [ -e "$D/net.$3" ] || { echo "Error: unable to find network with name or ID $3: network not found" >&2; exit 125; }; printf '['; net_json "$3"; echo ']' ;;
      exists) [ -e "$D/net.$3" ] || exit 1 ;;
      disconnect) n="${@: -2:1}"; c="${@: -1}"; grep -vx "$c" "$D/netc.$n" > "$D/netc.left" 2>/dev/null; mv "$D/netc.left" "$D/netc.$n" ;;
      create) shift 2; subnet="10.89.0.0/24"; internal=false
        while [ $# -gt 1 ]; do case "$1" in --*=*) shift ;; --subnet) subnet="$2"; shift 2 ;; --internal) internal=true; shift ;; --label) shift 2 ;; *) shift ;; esac; done
        [ -e "$D/net.$1" ] && { echo "Error: network name $1 already used: network already exists" >&2; exit 125; }
        printf '%s\n%s\n' "$subnet" "$internal" > "$D/net.$1"; echo "$1" ;;
      rm) n="${@: -1}"; [ -e "$D/net.$n" ] || { echo "Error: unable to find network with name or ID $n: network not found" >&2; exit 1; }
        if [ -s "$D/netc.$n" ]; then case " $* " in *" --force "*) while read -r c; do rm -f "$D/c.$c"; done < "$D/netc.$n" ;; *) echo "Error: \"$n\" has associated containers with it: network is being used" >&2; exit 2 ;; esac; fi
        rm -f "$D/net.$n" "$D/netc.$n"; echo "$n" ;;
      *) echo "Error: stub: network $2" >&2; exit 125 ;;
    esac ;;
  pod)
    # the containers made with --pod=<name>
    members() { for f in "$D"/w.*; do [ -f "$f" ] && grep -qxE -e "--pod=(podid-)?$1" "$f" && { n="${f##*/w.}"; printf ',{"Id":"id-%s","Name":"%s","State":"%s"}' "$n" "$n" "$(cat "$D/c.$n")"; }; done; }
    pod_state() { case "$(cat "$D/p.$1")" in running) echo Running ;; exited) echo Exited ;; *) echo Created ;; esac; }
    case "$2" in
      ps) printf '['; first=1; for f in "$D"/p.*; do [ -e "$f" ] || continue; n="${f##*/p.}"; [ $first = 1 ] || printf ','; first=0
        printf '{"Cgroup":"user.slice","Containers":[{"Id":"infra-%s","Names":"%s-infra","Status":"%s","RestartCount":0}],"Created":"2026-11-18T12:58:46.005540284+01:00","Id":"podid-%s","InfraId":"infra-%s","Name":"%s","Namespace":"","Networks":[],"Status":"%s","Labels":{}}' "$n" "$n" "$(cat "$f")" "$n" "$n" "$n" "$(pod_state "$n")"; done; echo ']' ;;
      inspect) [ -e "$D/p.$3" ] || { echo "Error: no such pod $3" >&2; exit 125; }
        printf '[{"Id":"podid-%s","Name":"%s","Created":"2026-11-18T12:58:46.005540284+01:00","State":"%s","Hostname":"","Labels":{},"CreateInfra":true,"InfraContainerID":"infra-%s","CreateCommand":["podman","pod","create","--name","%s"],"SharedNamespaces":["ipc","net"],"NumContainers":1,"Containers":[{"Id":"infra-%s","Name":"%s-infra","State":"%s"}%s]}]\n' "$3" "$3" "$(pod_state "$3")" "$3" "$3" "$3" "$3" "$(cat "$D/p.$3")" "$(members "$3")" ;;
      exists) [ -e "$D/p.$3" ] || exit 1 ;;
      create) shift 2; n=""; while [ $# -gt 0 ]; do case "$1" in --name) n="$2"; shift 2 ;; --publish|--label) shift 2 ;; *) shift ;; esac; done
        [ -e "$D/p.$n" ] && { echo "Error: adding pod to state: name \"$n\" is in use: pod already exists" >&2; exit 125; }
        echo created > "$D/p.$n"; echo "podid-$n" ;;
      start|restart) [ -e "$D/p.$3" ] || { echo "Error: no such pod $3" >&2; exit 125; }; echo running > "$D/p.$3"; echo "$3" ;;
      stop) [ -e "$D/p.$3" ] || { echo "Error: no such pod $3" >&2; exit 125; }; echo exited > "$D/p.$3"; echo "$3" ;;
      rm) n="${@: -1}"; [ -e "$D/p.$n" ] || { echo "Error: no such pod $n" >&2; exit 1; }; rm -f "$D/p.$n"; echo "$n" ;;
      *) echo "Error: stub: pod $2" >&2; exit 125 ;;
    esac ;;
  build) # build --quiet --tag T [--file F] [--build-arg A] [--label L] CONTEXT
    shift; tag=""; file=""; : > "$D/il.pending"
    while [ $# -gt 1 ]; do case "$1" in --tag) tag="$2"; shift 2 ;; --file) file="$2"; shift 2 ;; --label) echo "$2" >> "$D/il.pending"; shift 2 ;; --build-arg) shift 2 ;; *) shift ;; esac; done
    f="${file:-$1/Containerfile}"; [ -r "$f" ] || f="$1/$file"
    [ -r "$f" ] || { rm -f "$D/il.pending"; echo "Error: no Containerfile or Dockerfile specified or found in context directory, $1" >&2; exit 125; }
    grep -q '^FROM ' "$f" || { rm -f "$D/il.pending"; echo "Error: no FROM statement found" >&2; exit 125; }
    k="$(key "$tag")"; echo "sha256:$(sha256sum "$f" | cut -d' ' -f1)" > "$D/i.$k"; echo "$tag" > "$D/n.$k"; mv "$D/il.pending" "$D/il.$k"; cat "$D/i.$k" ;;
  save) # save --format oci-archive --output A IMAGE
    img="${@: -1}"; k="$(key "$img")"; [ -e "$D/i.$k" ] || { echo "Error: $img: image not known" >&2; exit 125; }
    printf 'oci-archive %s %s\n' "$img" "$(cat "$D/i.$k")" > "$5" ;;
  load) # load --input A
    read -r kind img dg < "$3" || true; [ "$kind" = oci-archive ] || { echo "Error: payload does not match any of the supported image formats" >&2; exit 125; }
    k="$(key "$img")"; echo "$dg" > "$D/i.$k"; echo "$img" > "$D/n.$k"; : > "$D/il.$k"; echo "Loaded image: $img" ;;
  push) [ -e "$D/push-refused" ] && { echo "Error: writing blob: unauthorized: authentication required" >&2; exit 125; }
    [ -e "$D/i.$(key "$3")" ] || { echo "Error: $3: image not known" >&2; exit 125; }; echo "${4:-$3}" >> "$D/pushed" ;;
  untag) rm -f "$D/i.$(key "$3")" "$D/n.$(key "$3")" "$D/il.$(key "$3")" ;;
  attach) [ -e "$D/c.$2" ] || nosuch "$2"; echo "attached to $2" ;;
  exec) [ -e "$D/exec-exit" ] && exit "$(cat "$D/exec-exit")"; echo "exec-output" ;;
  # cp NAME:PATH - — a container's files copied out as a tar (its files: $D/fs.NAME/, made by the case)
  cp) n="${2%%:*}"; p="${2#*:}"; [ -e "$D/c.$n" ] || nosuch "$n"; echo "cp|$n|$p" >> "$D/calls"
    [ "$p" = "/." ] && { tar -C "$D/fs.$n" -cf - . ; exit 0; }
    [ -e "$D/fs.$n$p" ] || [ -L "$D/fs.$n$p" ] || { echo "Error: \"$p\" could not be found on container $n: no such file or directory" >&2; exit 125; }
    tar -C "$D/fs.$n$(dirname "$p")" -cf - "$(basename "$p")" ;;
  *) echo "Error: stub: $1" >&2; exit 125 ;;
esac
