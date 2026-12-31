#!/usr/bin/env bash
# The images of an engine: built from a Containerfile (build image, and
# create image from a directory, a reference and a container), listed,
# shown, given a second name, saved to an archive and loaded back, pushed
# under another name (a registry that refuses is named), pruned and deleted;
# an image that is not there and a directory without a Containerfile are
# refused.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
e="podman:///user"
container web running
mkdir -p "$work/ctx" "$work/empty"
printf 'FROM docker.io/library/ubuntu:24.04\nRUN true\n' > "$work/ctx/Containerfile"

rc=0; "$bin" build image --source "$work/empty" --image localhost/built:0 > "$work/nofile.txt" 2>&1 || rc=$?
test "$rc" = 1
grep -q 'Containerfile: not found' "$work/nofile.txt"
if grep -q '^build|' <<<"$(calls)"; then echo "images.sh:17: this must not have happened" >&2; exit 1; fi
"$bin" build image --source "$work/ctx" --image localhost/built:1 --label team=a --build-arg V=1 > "$work/build.txt" 2>&1
grep -q 'localhost/built:1 built on podman:///user' "$work/build.txt"
grep -qx "build|--quiet|--tag|localhost/built:1|--build-arg|V=1|--label|team=a|$work/ctx" <<<"$(calls)"
grep -qx 'team=a' "$STUB_DIR/il.localhost_built_1"

# create image: its source says how — a directory is built, a reference pulled, a container committed
"$bin" create image --source "$work/ctx" --image localhost/built:2 > "$work/create-dir.txt" 2>&1
grep -q 'localhost/built:2 built on' "$work/create-dir.txt"
"$bin" create image --source docker.io/library/ubuntu:24.04 > "$work/create-ref.txt" 2>&1
grep -q "docker.io/library/ubuntu:24.04 on podman:///user: $digest (verified: index)" "$work/create-ref.txt"
"$bin" create image --source container:web --image localhost/from-web:1 > "$work/create-ctr.txt" 2>&1
grep -q 'podman:///user/web: committed as localhost/from-web:1' "$work/create-ctr.txt"

"$bin" list images --output json > "$work/list.json" 2> /dev/null
for n in localhost/built:1 localhost/built:2 localhost/from-web:1; do
    jq -e --arg n "$n" '.images[] | select(.names | index($n))' "$work/list.json" > /dev/null
done
"$bin" show image --image "$e/image/localhost/built:1" > "$work/show.txt" 2>&1
grep -q '^localhost/built:1 — podman:///user/image/localhost/built:1' "$work/show.txt"
grep -q '^digest: sha256:' "$work/show.txt"
"$bin" show image --image localhost/built:1 --output json > "$work/show.json" 2> /dev/null
jq -e . "$work/show.json" > /dev/null
rc=0; "$bin" show image --image localhost/nosuch:1 > "$work/show-none.txt" 2>&1 || rc=$?
test "$rc" = 1
grep -q 'no image localhost/nosuch:1' "$work/show-none.txt"

"$bin" tag image --image localhost/built:1 --name localhost/built:stable > "$work/tag.txt" 2>&1
grep -q 'localhost/built:1 also named localhost/built:stable' "$work/tag.txt"
cmp "$STUB_DIR/i.localhost_built_1" "$STUB_DIR/i.localhost_built_stable"
rc=0; "$bin" tag image --image localhost/nosuch:1 --name localhost/x:1 > "$work/tag-none.txt" 2>&1 || rc=$?
test "$rc" != 0

"$bin" save image --image localhost/built:1 --archive "$work/built.tar" > "$work/save.txt" 2>&1
test -s "$work/built.tar"
"$bin" delete image --image localhost/built:1 > "$work/delete.txt" 2>&1
grep -q 'image podman:///user/image/localhost/built:1 deleted' "$work/delete.txt"
test ! -e "$STUB_DIR/i.localhost_built_1"
rc=0; "$bin" delete image --image localhost/built:1 > "$work/delete-none.txt" 2>&1 || rc=$?
test "$rc" = 1
"$bin" load image --source "$work/built.tar" > "$work/load.txt" 2>&1
grep -q 'loaded into podman:///user: localhost/built:1' "$work/load.txt"
cmp "$STUB_DIR/i.localhost_built_1" "$STUB_DIR/i.localhost_built_stable"
rc=0; "$bin" load image --source "$work/nosuch.tar" > "$work/load-none.txt" 2>&1 || rc=$?
test "$rc" = 1
grep -q 'no such file here' "$work/load-none.txt"
rc=0; "$bin" save image --image localhost/nosuch:1 --archive "$work/none.tar" > "$work/save-none.txt" 2>&1 || rc=$?
test "$rc" != 0
test ! -e "$work/none.tar"

"$bin" push image --image localhost/built:1 --name registry.example.org/team/built:1 > "$work/push.txt" 2>&1
grep -q 'localhost/built:1 pushed to registry.example.org/team/built:1' "$work/push.txt"
grep -qx 'docker://registry.example.org/team/built:1' "$STUB_DIR/pushed"
touch "$STUB_DIR/push-refused"
rc=0; "$bin" push image --image localhost/built:1 --name registry.example.org/team/built:2 > "$work/push-refused.txt" 2>&1 || rc=$?
test "$rc" != 0
grep -q 'unauthorized' "$work/push-refused.txt"
rm "$STUB_DIR/push-refused"

"$bin" prune images > "$work/prune.txt" 2>&1
grep -q 'image(s) pruned on podman:///user' "$work/prune.txt"
grep -qx 'image|prune|--force|--filter|label!=ao.vcft.snapshot|--filter|label!=ao.csmg.snapshot' <<<"$(calls)"
"$bin" prune images --all true --dry-run true > "$work/prune-dry.txt" 2>&1
grep -q 'DRY RUN' "$work/prune-dry.txt"
if grep -q 'image|prune|.*|--all' <<<"$(calls)"; then echo 'the dry run pruned' >&2; exit 1; fi

# --all deletes every unused image but those a way back needs, and none by force
for n in localhost/vcft-previous/web:latest docker.io/library/old:1; do k="$(printf '%s' "$n" | tr '/:' '__')"; echo "sha256:$(printf '%064d' 5)" > "$STUB_DIR/i.$k"; echo "$n" > "$STUB_DIR/n.$k"; done
"$bin" prune images --all true --dry-run true > "$work/prune-all-dry.txt" 2>&1
grep -q 'rmi docker.io/library/old:1' "$work/prune-all-dry.txt"
if grep -q 'vcft-previous' "$work/prune-all-dry.txt"; then echo 'a rollback would lose its image' >&2; exit 1; fi
"$bin" prune images --all true --output json > "$work/prune-all.json" 2> /dev/null
jq -e '.ok and (.pruned | index("docker.io/library/old:1") != null)' "$work/prune-all.json" > /dev/null
"$bin" list images --output json > "$work/kept-images.json" 2> /dev/null
grep -q 'localhost/vcft-previous/web:latest' "$work/kept-images.json"
