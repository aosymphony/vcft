#!/usr/bin/env bash
# A STAND-IN skopeo for the registries scenario: `copy … docker://<source>
# docker://<target>` reads the source's manifest from its registry and puts
# it into the target's (plain HTTP, the stand-in registries), with the login
# of --authfile where one is given; every call is a line of $STUB_DIR/skopeo.calls.
# $STUB_DIR/skopeo-refused makes a copy fail as a registry that refuses it.
set -euo pipefail
echo "$*" >> "$STUB_DIR/skopeo.calls"
[ "$1" = copy ] || { echo "skopeo stand-in: only copy" >&2; exit 2; }
shift
auth=""; refs=()
while [ $# -gt 0 ]; do
  case "$1" in
    --authfile) auth="$2"; shift 2 ;;
    docker://*) refs+=("${1#docker://}"); shift ;;
    *) shift ;;
  esac
done
# as skopeo: without --authfile the engine's own auth file
auth="${auth:-${REGISTRY_AUTH_FILE:-}}"
[ ! -e "$STUB_DIR/skopeo-refused" ] || { echo 'time="x" level=fatal msg="writing manifest: denied: requested access to the resource is denied"' >&2; exit 1; }
url() { local r="$1" host repo ref; host="${r%%/*}"; repo="${r#*/}"; ref="${repo##*:}"; repo="${repo%:*}"; echo "http://$host/v2/$repo/manifests/$ref"; }
login() { [ -n "$auth" ] || return 0; python3 -c 'import json,sys,base64; a=json.load(open(sys.argv[1]))["auths"].get(sys.argv[2]); print(base64.b64decode(a["auth"]).decode() if a else "")' "$auth" "${1%%/*}"; }
get=(curl -sf); l="$(login "${refs[0]}")"; [ -z "$l" ] || get+=(-u "$l")
put=(curl -sf -X PUT --data-binary @-); l="$(login "${refs[1]}")"; [ -z "$l" ] || put+=(-u "$l")
"${get[@]}" "$(url "${refs[0]}")" | "${put[@]}" "$(url "${refs[1]}")" > /dev/null
