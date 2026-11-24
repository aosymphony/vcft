#!/usr/bin/env bash
# The family's own commands answer without an engine: info names the
# commands built and not built, config the settings, check that commands,
# messages and settings agree, docs the documents and one of them; list
# base-images names the catalogue's images and which the engine holds.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
"$bin" info > "$work/info.txt" 2>&1
grep -q 'vcft — ' "$work/info.txt"
grep -Eq '^[0-9]+ of [0-9]+ command\(s\) built' "$work/info.txt"
grep -Eq '^ +list containers +built ' "$work/info.txt"
"$bin" info --output json > "$work/info.json" 2> /dev/null
jq -e . "$work/info.json" > /dev/null

"$bin" config > "$work/config.txt" 2>&1
grep -q 'vcft.podman.binary' "$work/config.txt"
"$bin" config --output json > "$work/config.json" 2> /dev/null
test "$(jq -r '.family' "$work/config.json")" = vcft
test "$(jq -r '.settings[] | select(.key == "vcft.podman.binary") | .from' "$work/config.json")" = environment

"$bin" check > "$work/check.txt" 2>&1
grep -Eq 'vcft: [0-9]+ command\(s\), [0-9]+ message\(s\) and [0-9]+ setting\(s\) agree' "$work/check.txt"
grep -qx ok "$work/check.txt"

"$bin" docs > "$work/docs.txt" 2>&1
grep -Eq '^commands +' "$work/docs.txt"
"$bin" docs --name commands > "$work/doc.txt" 2> /dev/null
grep -q '^# ' "$work/doc.txt"
rc=0; "$bin" docs --name no-such-document > "$work/nodoc.txt" 2>&1 || rc=$?
test "$rc" != 0

"$bin" list base-images > "$work/base.txt" 2>&1
grep -Eq '^ubuntu-24.04 +docker.io/library/ubuntu:24.04 ' "$work/base.txt"
grep -q ', 0 on podman:///user' "$work/base.txt"
printf '%s' "$digest" > "$STUB_DIR/i.docker.io_library_ubuntu_24.04"
"$bin" list base-images --output json > "$work/base.json" 2> /dev/null
test "$(jq -r '[.. | objects | select(.reference? == "docker.io/library/ubuntu:24.04") | .held] | first' "$work/base.json")" = true
