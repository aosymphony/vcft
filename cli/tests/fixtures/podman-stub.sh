#!/bin/bash
# A STAND-IN FOR podman (vcft's CLI tests): every call is appended to
# $STUB_DIR/calls (one line, the words joined by |); a container is
# $STUB_DIR/c.<name> holding its state word, its labels in
# $STUB_DIR/l.<name> (k=v lines); an image is $STUB_DIR/i.<n> holding its
# digest (n = the reference with / and : as _). $STUB_DIR/unreachable makes
# every call fail as a socket that is not there; $STUB_DIR/rootful makes
# the engine rootful; $STUB_DIR/index-digest is the digest the registry's
# index names for linux/amd64; $STUB_DIR/pull-digest the digest a pull
# lands (a registry that lies); $STUB_DIR/attach-exit the exit code of an
# attach.
D="${STUB_DIR:?}"
printf '%s\n' "$(IFS='|'; echo "$*")" >> "$D/calls"
if [ -e "$D/unreachable" ]; then
  echo "Cannot connect to Podman. Please verify your connection to the Linux system using \`podman system connection list\`, or try \`podman machine init\` and \`podman machine start\` to manage a new Linux VM" >&2
  echo "Error: unable to connect to Podman socket: dial unix /run/podman/podman.sock: connect: no such file or directory" >&2
  exit 125
fi
while [ $# -gt 0 ]; do case "$1" in --remote) shift ;; --url) shift 2 ;; *) break ;; esac; done
key() { echo "$1" | tr '/:@' '___'; }
labels_json() { local f="$D/l.$1" first=1; printf '{'; [ -f "$f" ] && while IFS='=' read -r k v; do [ $first = 1 ] || printf ','; first=0; printf '"%s":"%s"' "$k" "$v"; done < "$f"; printf '}'; }
nosuch() { echo "Error: no such container \"$1\"" >&2; exit 125; }
rootless=true; [ -e "$D/rootful" ] && rootless=false
case "$1" in
  info) echo "{\"host\":{\"arch\":\"amd64\",\"os\":\"linux\",\"hostname\":\"stubhost\",\"cgroupVersion\":\"v2\",\"cgroupControllers\":[\"memory\",\"pids\"],\"security\":{\"rootless\":$rootless},\"ociRuntime\":{\"name\":\"crun\",\"version\":\"crun 1.27 +CRIU\"},\"cpus\":8,\"memTotal\":17179869184,\"memFree\":8589934592},\"store\":{\"graphRoot\":\"/stub/root\",\"runRoot\":\"/stub/run\",\"graphDriverName\":\"overlay\",\"containerStore\":{\"number\":0},\"imageStore\":{\"number\":0}},\"version\":{\"Version\":\"5.8.2\",\"APIVersion\":\"5.8.2\"}}" ;;
  ps)
    printf '['; first=1
    for f in "$D"/c.*; do [ -e "$f" ] || continue; n="${f##*/c.}"; [ $first = 1 ] || printf ','; first=0
      printf '{"Id":"id-%s","Names":["%s"],"Image":"%s","ImageID":"img","State":"%s","Status":"x","Created":1795003000,"StartedAt":1795003001,"ExitCode":0,"Labels":%s,"IsInfra":false,"Mounts":[],"Networks":[],"Ports":null,"PodName":""}' "$n" "$n" "$(cat "$D/img.$n" 2>/dev/null)" "$(cat "$f")" "$(labels_json "$n")"
    done; echo ']' ;;
  container)
    case "$2" in
      exists) [ -e "$D/c.$3" ] || exit 1 ;;
      inspect) # one container, or several by name or id
        shift 2; printf '['; first=1
        for a in "$@"; do set -- x x "${a#id-}"; [ -e "$D/c.$3" ] || nosuch "$3"; s="$(cat "$D/c.$3")"; r=false; [ "$s" = running ] && r=true; p=false; [ "$s" = paused ] && p=true
        [ $first = 1 ] || printf ','; first=0
        printf '{"Id":"id-%s","Name":"%s","ImageName":"%s","Image":"img","State":{"Status":"%s","Running":%s,"Paused":%s,"ExitCode":0,"StartedAt":"2026-11-18T10:00:00Z","FinishedAt":"0001-01-01T00:00:00Z"},"Config":{"Cmd":["/bin/bash"],"Tty":true,"Env":["PATH=/bin"],"Labels":%s},"HostConfig":{"Memory":1073741824,"NanoCpus":0},"Mounts":[],"NetworkSettings":{"Networks":{"podman":{"IPAddress":"10.88.0.2"}}}}' "$3" "$3" "$(cat "$D/img.$3" 2>/dev/null)" "$s" $r $p "$(labels_json "$3")"; done; echo ']' ;;
      clone) [ -e "$D/c.$3" ] || nosuch "$3"; echo created > "$D/c.$4"; echo "$5" > "$D/img.$4"; cp "$D/l.$3" "$D/l.$4" 2>/dev/null; echo "id-$4" ;;
      checkpoint) if [ "$rootless" = true ]; then echo "Error: checkpointing a container requires root" >&2; exit 125; fi; touch "$4" ;;
      *) echo "Error: stub: container $2" >&2; exit 125 ;;
    esac ;;
  create)
    shift; name=""; img=""
    while [ $# -gt 0 ]; do case "$1" in
      --name) name="$2"; shift 2 ;;
      --label) echo "$2" >> "$D/l.pending"; shift 2 ;;
      --interactive|--tty) shift ;;
      --*) shift 2 ;;
      *) img="$1"; break ;;
    esac; done
    echo created > "$D/c.$name"; echo "$img" > "$D/img.$name"; [ -f "$D/l.pending" ] && mv "$D/l.pending" "$D/l.$name"; echo "id-$name" ;;
  start) [ -e "$D/c.$2" ] || nosuch "$2"; echo running > "$D/c.$2"; echo "$2" ;;
  stop) n="${@: -1}"; [ -e "$D/c.$n" ] || nosuch "$n"; echo exited > "$D/c.$n"; echo "$n" ;;
  restart) n="${@: -1}"; echo running > "$D/c.$n"; echo "$n" ;;
  kill) n="${@: -1}"; echo exited > "$D/c.$n"; echo "$n" ;;
  pause) echo paused > "$D/c.$2"; echo "$2" ;;
  unpause) echo running > "$D/c.$2"; echo "$2" ;;
  rm) n="${@: -1}"; [ -e "$D/c.$n" ] || nosuch "$n"; rm -f "$D/c.$n" "$D/l.$n" "$D/img.$n"; echo "$n" ;;
  rename) mv "$D/c.$2" "$D/c.$3"; mv "$D/img.$2" "$D/img.$3" 2>/dev/null; mv "$D/l.$2" "$D/l.$3" 2>/dev/null; true ;;
  update) echo "id" ;;
  commit) n="${@: -2:1}"; img="${@: -1}"; k="$(key "$img")"; echo "sha256:$(printf '%064d' 7)" > "$D/i.$k"; echo "$img" > "$D/n.$k"; : > "$D/il.$k"
    shift; while [ $# -gt 2 ]; do [ "$1" = --change ] && { echo "${2#LABEL }" >> "$D/il.$k"; shift 2; continue; }; shift; done; echo "commitid" ;;
  tag) [ -e "$D/i.$(key "$2")" ] || { echo "Error: $2: image not known" >&2; exit 125; }; cp "$D/i.$(key "$2")" "$D/i.$(key "$3")" ;;
  rmi) n="${@: -1}"; rm -f "$D/i.$(key "$n")" ;;
  image)
    case "$2" in
      exists) [ -e "$D/i.$(key "$3")" ] || exit 1 ;;
      inspect) f="$D/i.$(key "$3")"; [ -e "$f" ] || { echo "Error: $3: image not known" >&2; exit 125; }
        printf '[{"Id":"imgid-%s","Digest":"%s","RepoTags":["%s"],"RepoDigests":["%s"],"Architecture":"amd64","Os":"linux","Size":1000,"Labels":{}}]\n' "$(key "$3")" "$(cat "$f")" "$3" "${3%@*}@$(cat "$f")" ;;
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
  logs) echo "line one"; echo "line two" ;;
  top) printf 'USER PID PPID %%CPU ELAPSED TTY TIME COMMAND\nroot 1 0 0.000 1s pts/0 0s /bin/bash\n' ;;
  stats) printf '[{"id":"x","name":"%s","cpu_percent":"1%%","mem_usage":"1MB / 1GB","mem_percent":"0.1%%","net_io":"0B / 0B","block_io":"0B / 0B","pids":"1"}]\n' "${@: -1}" ;;
  volume|network|pod) echo '[]' ;;
  exec) echo "exec-output" ;;
  # attach ends with the main process's exit code, or 125 where podman
  # itself fails: $STUB_DIR/attach-exit holds it (none: 0)
  attach) rc="$(cat "$D/attach-exit" 2>/dev/null || echo 0)"; [ "$rc" = 0 ] || echo "Error: attaching to container $2: stub exit $rc" >&2; exit "$rc" ;;
  *) echo "Error: stub: $1" >&2; exit 125 ;;
esac
