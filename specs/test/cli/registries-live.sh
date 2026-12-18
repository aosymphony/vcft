#!/usr/bin/env bash
# kinds: integration
# tests: add registry, show registry, list repositories, list tags, copy image, remove registry
# needs: podman with the image docker.io/library/registry:2, skopeo, quay.io reachable, and AO_VCFT_LIVE=1
# LIVE, against real registries: two registries (distribution, the image
# docker.io/library/registry:2) run as containers of the case's own on this
# host's loopback; a small public image (quay.io/podman/hello) is copied
# from quay.io into the first by the real skopeo — every platform of it, the
# copy done when the target names the source's digest — and from there into
# the second under another name; both are registered, shown (reached, plain
# HTTP on this host, no login), their catalogues and tags listed. The
# containers are removed by their names at the end. Skips (77) without
# AO_VCFT_LIVE=1, podman, skopeo, the registry image, or quay.io.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
[ "${AO_VCFT_LIVE:-}" = 1 ] || { echo "SKIP: live — set AO_VCFT_LIVE=1 on a host with podman, skopeo and the image docker.io/library/registry:2"; exit 77; }
command -v skopeo > /dev/null || { echo "SKIP: skopeo is not installed"; exit 77; }
command -v podman > /dev/null || { echo "SKIP: podman is not installed"; exit 77; }
# the registries are containers of the caller's own podman (the case's HOME is its own)
real_home="$(getent passwd "$(id -un)" | cut -d: -f6)"
pod() { env HOME="$real_home" podman "$@"; }
pod image exists docker.io/library/registry:2 || { echo "SKIP: the image docker.io/library/registry:2 is not in podman (podman pull it once)"; exit 77; }
src="oci://quay.io/podman/hello"
"$bin" list tags --repository "$src" --limit 5 > "$work/quay.txt" 2>&1 || { echo "SKIP: quay.io does not answer"; exit 77; }
unset AO_VCFT_IMAGES_SKOPEO
names="vcft-cli-reg-a-$$ vcft-cli-reg-b-$$"
cleanup() { for n in $names; do pod rm -f "$n" > /dev/null 2>&1 || true; done; }
trap cleanup EXIT
for n in $names; do pod run -d --name "$n" -p 127.0.0.1::5000 docker.io/library/registry:2 > /dev/null; done
port() { pod port "$1" 5000/tcp | sed 's/.*://'; }
ha="127.0.0.1:$(port "vcft-cli-reg-a-$$")"; hb="127.0.0.1:$(port "vcft-cli-reg-b-$$")"
A="oci://$ha"; B="oci://$hb"
# until both answer
for h in "$ha" "$hb"; do
    for _ in $(seq 50); do "$bin" show registry --registry "oci://$h" > /dev/null 2>&1 && break; sleep 0.2; done
done

"$bin" add registry --registry "$A" --name live-a --output json > "$work/add.json" 2> /dev/null
test "$(jq -r '"\(.ok)|\(.now.reached)|\(.now.kind)|\(.now.api)|\(.now.auth)|\(.now.tls)|\(.now.signed_in)"' "$work/add.json")" = 'true|true|distribution|registry/2.0|none|false|true'
"$bin" add registry --registry "$B" --name live-b > "$work/add-b.txt" 2>&1
test "$("$bin" list repositories --registry "$A" --output json 2> /dev/null | jq -r '.repositories | length')" = 0

# from the public registry into the first: the real skopeo, every platform
"$bin" copy image --source "$src:latest" --target "$A/mirror/hello:1" --output json > "$work/copy.json" 2> "$work/copy.err"
digest="$(jq -r .digest "$work/copy.json")"
test "$(jq -r '"\(.ok)|\(.target)"' "$work/copy.json")" = "true|$A/mirror/hello:1"
case "$digest" in sha256:????????????????????????????????????????????????????????????????) ;; *) echo "no digest: $digest" >&2; exit 1 ;; esac
# from the first into the second, the same repository and tag there
"$bin" copy image --source "$A/mirror/hello:1" --target "$B" --output json > "$work/copy2.json" 2> "$work/copy2.err"
test "$(jq -r '"\(.ok)|\(.target)|\(.digest)"' "$work/copy2.json")" = "true|$B/mirror/hello:1|$digest"
# by its digest, under a tag of its own
"$bin" copy image --source "$A/mirror/hello@$digest" --target "$B/mirror/hello:pinned" --output json > "$work/copy3.json" 2> "$work/copy3.err"
test "$(jq -r .digest "$work/copy3.json")" = "$digest"

test "$("$bin" list repositories --registry "$B" --output json 2> /dev/null | jq -r '[.repositories[].name] | join(",")')" = mirror/hello
test "$("$bin" list tags --repository "$B/mirror/hello" --output json 2> /dev/null | jq -r '[.tags[].tag] | sort | join(",")')" = '1,pinned'
rc=0; "$bin" copy image --source "$A/mirror/hello:nosuch" --target "$B" > "$work/none.txt" 2>&1 || rc=$?
test "$rc" != 0
grep -q 'no such image in its registry' "$work/none.txt"
rc=0; "$bin" list tags --repository "$B/mirror/nosuch" > "$work/norepo.txt" 2>&1 || rc=$?
test "$rc" != 0

"$bin" remove registry --registry "$A" > /dev/null 2>&1
"$bin" remove registry --registry "$B" > /dev/null 2>&1
test "$("$bin" list registries --output json 2> /dev/null | jq -r '.registries | length')" = 0
echo "registries-live: ok"
