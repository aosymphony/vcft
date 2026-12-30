#!/usr/bin/env bash
# kinds: functional
# needs: aoex usrm on PATH (the accounts of the case's own estate)
# A VIEWER LOOKS, NEVER EXECS (user 2026-12-03, the permission read and
# view-sessions): an account with the role viewer reads a container — show,
# status, logs, top, stats — and is refused its files, exec,
# attach and every power act with exit 3, before the engine is asked (the
# stand-in records no exec); the operator's exec goes through.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
command -v aoex > /dev/null || { echo "SKIP: aoex (aoex usrm) is not on PATH"; exit 77; }
# the estate enforces the access check (AO_ACCESS_CLI=enforce, as an estate's config/ao/access.env sets it)
export AO_USERS_FILE="$tmp/ao/users.toml" AO_ACCESS_CLI=enforce
mkdir -p "$tmp/ao"
unset AO_SESSION
aoex usrm define login-policy --factors 1 > /dev/null
printf 'Admin-pass-1\n' | aoex usrm add local-account --user admin --password-stdin true > /dev/null
admin=$(printf 'Admin-pass-1\n' | aoex usrm login --user admin --password-stdin true --print-token true 2> /dev/null | sed -n 's/^export AO_SESSION=//p')
printf 'Viewer-pass-1\n' | AO_SESSION="$admin" aoex usrm add local-account --user vera --account-role viewer --password-stdin true > /dev/null
printf 'Operator-pass-1\n' | AO_SESSION="$admin" aoex usrm add local-account --user olga --account-role operator --password-stdin true > /dev/null
vera=$(printf 'Viewer-pass-1\n' | aoex usrm login --user vera --password-stdin true --print-token true 2> /dev/null | sed -n 's/^export AO_SESSION=//p')
olga=$(printf 'Operator-pass-1\n' | aoex usrm login --user olga --password-stdin true --print-token true 2> /dev/null | sed -n 's/^export AO_SESSION=//p')
test -n "$vera" && test -n "$olga"
e="podman:///user"
container web running
mkdir -p "$STUB_DIR/fs.web/etc"; echo 'ID=alpine' > "$STUB_DIR/fs.web/etc/os-release"

# what a viewer reads
for c in "show container" "status container" "logs container" "top container" "stats container"; do
    AO_SESSION="$vera" "$bin" $c --container "$e/web" > "$work/read.txt" 2>&1 || { echo "viewer-access.sh: a viewer could not $c" >&2; cat "$work/read.txt" >&2; exit 1; }
done
# what a viewer never does: look into its files, exec, attach, a power act — exit 3, the engine not asked
for c in "list files --path /etc" "show file --path /etc/os-release" "exec container --command id" "attach container" "stop container" "kill container"; do
    rc=0; AO_SESSION="$vera" "$bin" $c --container "$e/web" > "$work/refused.txt" 2>&1 || rc=$?
    test "$rc" = 3 || { echo "viewer-access.sh: a viewer's $c ended $rc" >&2; cat "$work/refused.txt" >&2; exit 1; }
    grep -q 'operate' "$work/refused.txt"
done
if grep -Eq '^(cp|exec|attach|stop|kill)' <<<"$(calls)"; then echo "viewer-access.sh: the engine was asked for a viewer's act" >&2; exit 1; fi
test "$(cstate web)" = running
# the operator looks into its files and execs
AO_SESSION="$olga" "$bin" list files --container "$e/web" --path /etc > "$work/files.txt" 2>&1
grep -q 'os-release' "$work/files.txt"
AO_SESSION="$olga" "$bin" show file --container "$e/web" --path /etc/os-release > "$work/file.txt" 2>&1
grep -qx 'ID=alpine' "$work/file.txt"
AO_SESSION="$olga" "$bin" exec container --container "$e/web" --command id > "$work/exec.txt" 2>&1
grep -q 'exec-output' "$work/exec.txt"
echo "viewer-access: ok"
