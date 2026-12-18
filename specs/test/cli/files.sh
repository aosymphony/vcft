#!/usr/bin/env bash
# kinds: functional
# A CONTAINER'S FILES, READ ONLY (the viewer's file browser, user 2026-12-03):
# list files names a directory's entries — kind, size, mode, owner, link —
# and show file prints a text file or copies any file out to a new file of
# this host (mode 0600); both copy out through the engine (cp <name>:<path> -),
# never exec; a directory is listed, not shown; a path outside the rules, a
# path the container lacks and an unknown container are refused.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
e="podman:///user"
container web running
fs="$STUB_DIR/fs.web"
mkdir -p "$fs/etc/apk" "$fs/var/log" "$fs/bin"
printf 'NAME="Alpine Linux"\nVERSION_ID=3.20.3\n' > "$fs/etc/os-release"
echo busybox > "$fs/etc/apk/world"
ln -s ../proc/mounts "$fs/etc/mtab"
printf '\x7fELF\x00\x01binary' > "$fs/bin/tool"

"$bin" list files --container "$e/web" --path /etc > "$work/etc.txt" 2>&1
grep -q '^podman:///user/web:/etc — 3 entries' "$work/etc.txt"
grep -Eq '^drwx.* +apk$' "$work/etc.txt"
grep -Eq '^-rw.* +38 B +.* os-release$' "$work/etc.txt"
grep -Eq '^lrwx.* mtab -> \.\./proc/mounts$' "$work/etc.txt"
"$bin" list files --container "$e/web" --output json > "$work/root.json" 2> /dev/null
test "$(jq -r '[.entries[].name] | join(",")' "$work/root.json")" = 'bin,etc,var'
test "$(jq -r '.complete' "$work/root.json")" = true
"$bin" show file --container "$e/web" --path /etc/os-release > "$work/os.txt" 2>&1
grep -qx 'VERSION_ID=3.20.3' "$work/os.txt"
"$bin" show file --container "$e/web" --path /etc/mtab > "$work/link.txt" 2>&1
grep -q 'is a link to ../proc/mounts' "$work/link.txt"
rc=0; "$bin" show file --container "$e/web" --path /bin/tool > "$work/bin.txt" 2>&1 || rc=$?
test "$rc" != 0; grep -q 'is not text — --file copies it out' "$work/bin.txt"
"$bin" show file --container "$e/web" --path /bin/tool --file "$work/tool.copy" > "$work/copy.txt" 2>&1
cmp -s "$fs/bin/tool" "$work/tool.copy"
test "$(stat -c %a "$work/tool.copy")" = 600
# under the dry run's latch nothing is written to this host
AO_DRY_RUN=1 "$bin" show file --container "$e/web" --path /bin/tool --file "$work/tool.dry" > "$work/dry.txt" 2>&1
grep -q 'DRY RUN: .* would be copied to' "$work/dry.txt"; test ! -e "$work/tool.dry"
rc=0; "$bin" show file --container "$e/web" --path /bin/tool --file "$work/tool.copy" > "$work/again.txt" 2>&1 || rc=$?
test "$rc" != 0; grep -q 'a new file of this host' "$work/again.txt"
rc=0; "$bin" show file --container "$e/web" --path /etc > "$work/dir.txt" 2>&1 || rc=$?
test "$rc" != 0; grep -q '/etc is a directory — `aoex vcft list files' "$work/dir.txt"
rc=0; "$bin" list files --container "$e/web" --path /etc/../root > "$work/dots.txt" 2>&1 || rc=$?
test "$rc" != 0; grep -q 'without \.\.' "$work/dots.txt"
rc=0; "$bin" list files --container "$e/web" --path /nonexistent > "$work/none.txt" 2>&1 || rc=$?
test "$rc" != 0; grep -q 'could not be found on container web' "$work/none.txt"
rc=0; "$bin" list files --container "$e/nosuch" > "$work/noctr.txt" 2>&1 || rc=$?
test "$rc" != 0
# NEVER EXEC: every call was a copy out
if grep -q '^exec' <<<"$(calls)"; then echo "files.sh: an exec was made" >&2; exit 1; fi
grep -q '^cp|web|/etc$' <<<"$(calls)"
echo "files: ok"
