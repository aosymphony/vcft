#!/usr/bin/env bash
# tests: add registry, update registry, remove registry, list registries, show registry, list repositories, list tags, copy image
# REGISTRIES AS CONNECTIONS, against two stand-in registries
# (fixtures/registry-stand-in.py): a registry is asked before it is kept (an
# address nothing answers at is refused), listed and shown with how it wants
# to be asked; its catalogue and a repository's tags are read page by page,
# up to --limit; a registry that wants a login refuses without one and
# answers with the engine's own login (its auth file); a login given instead
# of a reference is refused and never echoed. An image is copied from one
# registry to the other (skopeo, here a stand-in): a dry run, the copy
# verified by its digest, an image that is not there and a copy the target
# refuses. A registry's name, its removal, and every refusal of a wrong
# address.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
export AO_VCFT_IMAGES_SKOPEO="$here/fixtures/skopeo-stand-in.sh"
pids=""
trap 'kill $pids 2>/dev/null || true' EXIT
for n in a b; do
    mkdir "$work/reg-$n"
    python3 "$here/fixtures/registry-stand-in.py" "$work/reg-$n" &
    pids="$pids $!"
done
for _ in $(seq 100); do [ -e "$work/reg-a/port" ] && [ -e "$work/reg-b/port" ] && break; sleep 0.1; done
ha="127.0.0.1:$(cat "$work/reg-a/port")"; hb="127.0.0.1:$(cat "$work/reg-b/port")"
A="oci://$ha"; B="oci://$hb"
# what registry a holds: three repositories, one with three tags
for f in team_web.1 team_web.2 team_web.latest team_api.1 base_os.9; do printf '{"schemaVersion":2,"name":"%s"}' "$f" > "$work/reg-a/manifests.$f"; done
no() { local want="$1"; shift; local rc=0; "$bin" "$@" > "$work/no.txt" 2>&1 || rc=$?; test "$rc" != 0 || { echo "not refused: $*" >&2; exit 1; }; grep -q -- "$want" "$work/no.txt" || { echo "refusal of $* lacks: $want" >&2; cat "$work/no.txt" >&2; exit 1; }; }

# ── add, list, show ──────────────────────────────────────────────────────
"$bin" list registries --output json > "$work/none.json" 2> /dev/null
test "$(jq -r '.registries | length' "$work/none.json")" = 0
"$bin" add registry --registry "$A" --name rega --dry-run true > "$work/dry.txt" 2>&1
grep -q 'DRY RUN' "$work/dry.txt"
test ! -e "$AO_HOME/config/vcft/registries.yaml"
"$bin" add registry --registry "$A" --name rega --output json > "$work/add.json" 2> /dev/null
test "$(jq -r '"\(.ok)|\(.registry.name)|\(.registry.credentials)|\(.now.reached)|\(.now.kind)|\(.now.auth)|\(.now.tls)"' "$work/add.json")" = 'true|rega|null|true|distribution|none|false'
"$bin" add registry --registry "$B" > "$work/add-b.txt" 2>&1
"$bin" list registries > "$work/list.txt" 2>&1
grep -Eq "^rega +$A +the engine's login " "$work/list.txt"
grep -Eq "^${hb/:/-} +$B " "$work/list.txt"
"$bin" show registry --registry "$A" --output json > "$work/show.json" 2> /dev/null
test "$(jq -r '"\(.registered)|\(.name)|\(.now.reached)|\(.now.api)|\(.now.signed_in)|\(.now.url)"' "$work/show.json")" = "true|rega|true|registry/2.0|true|http://$ha"
# nothing answers there: not kept
no 'failed' add registry --registry oci://127.0.0.1:9 --name dead
test "$("$bin" list registries --output json 2> /dev/null | jq -r '.registries | length')" = 2
no 'the name rega is' add registry --registry oci://127.0.0.1:9 --name rega
no 'a registry is its host alone' add registry --registry "$A/team/web"
no 'starts with oci://' add registry --registry "$ha"
no 'starts with oci://' show registry --registry "docker://$ha"

# ── the catalogue and the tags, page by page ─────────────────────────────
"$bin" list repositories --registry "$A" --output json > "$work/repos.json" 2> /dev/null
test "$(jq -r '"\([.repositories[].name] | join(","))|\(.more)|\(.repositories[0].uri)"' "$work/repos.json")" = "base/os,team/api,team/web|false|$A/base/os"
test "$(grep -c '_catalog' "$work/reg-a/asked")" = 2
"$bin" list repositories --registry "$A" --limit 2 --output json > "$work/repos2.json" 2> /dev/null
test "$(jq -r '"\(.repositories | length)|\(.more)"' "$work/repos2.json")" = '2|true'
"$bin" list tags --repository "$A/team/web" > "$work/tags.txt" 2>&1
grep -q 'list tags: .*3 tag(s)' "$work/tags.txt"
grep -Eq "^latest +$A/team/web:latest" "$work/tags.txt"
no 'repository name not known' list tags --repository "$A/team/nosuch"
no "the tags are a repository's" list tags --repository "$A"
no "the tags are a repository's" list tags --repository "$A/team/web:1"
no 'a number above 0' list tags --repository "$A/team/web" --limit none
# a registry that keeps its catalogue to itself: its refusal, and what to ask instead
: > "$work/reg-a/no-catalog"
no 'may keep its catalogue to itself' list repositories --registry "$A"
rm "$work/reg-a/no-catalog"

# ── a registry that wants a login ────────────────────────────────────────
echo 'robot:s3cret-of-the-case' > "$work/reg-a/login"
no 'authentication required' list repositories --registry "$A"
"$bin" show registry --registry "$A" --output json > "$work/show-login.json" 2> /dev/null
test "$(jq -r '"\(.now.reached)|\(.now.auth)|\(.now.login)|\(.now.signed_in)"' "$work/show-login.json")" = 'true|basic|none|false'
# the engine's own login (its auth file) is the registry's where no reference is named
export REGISTRY_AUTH_FILE="$work/auth.json"
printf '{"auths":{"%s":{"auth":"%s"}}}' "$ha" "$(printf 'robot:s3cret-of-the-case' | base64 -w0)" > "$REGISTRY_AUTH_FILE"
"$bin" show registry --registry "$A" --output json > "$work/show-engine.json" 2> /dev/null
test "$(jq -r '"\(.now.auth)|\(.now.login)|\(.now.signed_in)"' "$work/show-engine.json")" = 'basic|engine|true'
"$bin" list tags --repository "$A/team/api" --output json > "$work/tags-login.json" 2> /dev/null
test "$(jq -r '[.tags[].tag] | join(",")' "$work/tags-login.json")" = 1
# a login given where a reference belongs: refused, not echoed, not kept
no 'a reference, never the login itself' update registry --registry "$A" --credentials 'robot:s3cret-of-the-case'
no 'nothing to change' update registry --registry "$A"
no 'no such registry is known' update registry --registry oci://127.0.0.1:9 --name x
"$bin" update registry --registry "$A" --name first > "$work/update.txt" 2>&1
grep -q 'changed: its name first' "$work/update.txt"

# ── copy image ───────────────────────────────────────────────────────────
"$bin" copy image --source "$A/team/web:1" --target "$B" --dry-run true > "$work/copy-dry.txt" 2>&1
grep -q "would run: .*skopeo-stand-in.sh copy --all --quiet --src-tls-verify=false --dest-tls-verify=false docker://$ha/team/web:1 docker://$hb/team/web:1" "$work/copy-dry.txt"
test ! -e "$STUB_DIR/skopeo.calls"
"$bin" copy image --source "$A/team/web:1" --target "$B" --output json > "$work/copy.json" 2> /dev/null
test "$(jq -r '"\(.ok)|\(.target)|\(.digest)"' "$work/copy.json")" = "true|$B/team/web:1|sha256:$(sha256sum < "$work/reg-a/manifests.team_web.1" | cut -d' ' -f1)"
cmp -s "$work/reg-a/manifests.team_web.1" "$work/reg-b/manifests.team_web.1"
"$bin" copy image --source "$A/team/web:2" --target "$B/mirror/web:stable" > "$work/copy2.txt" 2>&1
grep -q "copied to $B/mirror/web:stable .* both name sha256:" "$work/copy2.txt"
test "$("$bin" list repositories --registry "$B" --output json 2> /dev/null | jq -r '[.repositories[].name] | join(",")')" = 'mirror/web,team/web'
no 'no such image in its registry' copy image --source "$A/team/web:9" --target "$B"
no 'its repository and its tag or digest' copy image --source "$A/team/web" --target "$B"
no 'the same image' copy image --source "$A/team/web:1" --target "$A/team/web:1"
: > "$STUB_DIR/skopeo-refused"
no 'skopeo: .*denied' copy image --source "$A/team/api:1" --target "$B"
rm "$STUB_DIR/skopeo-refused"
test ! -e "$work/reg-b/manifests.team_api.1"
"$bin" list events --container "$B/team/web:1" --output json 2> /dev/null | jq -e '[.events[] | select(.command == "copy image" and .outcome == "ok" and (.digest | startswith("sha256:")))] | length == 1' > /dev/null

# ── remove ───────────────────────────────────────────────────────────────
"$bin" remove registry --registry "$B" --dry-run true > "$work/rm-dry.txt" 2>&1
test "$("$bin" list registries --output json 2> /dev/null | jq -r '.registries | length')" = 2
"$bin" remove registry --registry "$B" > "$work/rm.txt" 2>&1
grep -q 'removed from' "$work/rm.txt"
no 'no such registry is known' remove registry --registry "$B"
test "$("$bin" list registries --output json 2> /dev/null | jq -r '[.registries[].name] | join(",")')" = first
# removed, it is still asked: a registry need not be registered
"$bin" list tags --repository "$B/team/web" > "$work/tags-b.txt" 2>&1
# the login of the case is in no output and in no event
! grep -rqs 's3cret-of-the-case' "$work"/*.txt "$work"/*.json "$AO_DATA" "$AO_HOME" || { echo "the login is in an output" >&2; exit 1; }
