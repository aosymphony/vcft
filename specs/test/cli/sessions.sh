#!/usr/bin/env bash
# A session into a container is opened and closed by name and recorded: exec
# container runs a command and returns its exit code, attach container joins
# the main process; a container that is not running has no session.
. "$(dirname "${BASH_SOURCE[0]}")/common.sh"
e="podman:///user"
container web running
container db exited

"$bin" exec container --container "$e/web" --command "echo hi" > "$work/exec.txt" 2>&1
grep -qx 'exec-output' "$work/exec.txt"
grep -Eq 'session [0-9TZ-]+ to podman:///user/web opened by ' "$work/exec.txt"
grep -Eq 'session [0-9TZ-]+ to podman:///user/web closed after .*: exit 0' "$work/exec.txt"
grep -qx 'exec|web|sh|-c|echo hi' <<<"$(calls)"
# the command's exit code is the call's
printf '7' > "$STUB_DIR/exec-exit"
rc=0; "$bin" exec container --container "$e/web" --command "exit 7" > "$work/exec7.txt" 2>&1 || rc=$?
test "$rc" = 7
grep -q 'exit 7' "$work/exec7.txt"
rm "$STUB_DIR/exec-exit"
rc=0; "$bin" exec container --container "$e/db" --command true > "$work/exec-exited.txt" 2>&1 || rc=$?
test "$rc" = 1
grep -q 'a session needs it running' "$work/exec-exited.txt"

"$bin" attach container --container "$e/web" > "$work/attach.txt" 2>&1
grep -qx 'attached to web' "$work/attach.txt"
grep -q 'closed after .*: exit 0' "$work/attach.txt"
grep -qx 'attach|web' <<<"$(calls)"
rc=0; "$bin" attach container --container "$e/db" > "$work/attach-exited.txt" 2>&1 || rc=$?
test "$rc" = 1
grep -q 'attach needs it running' "$work/attach-exited.txt"

"$bin" list events --container "$e/web" --output json > "$work/events.json" 2> /dev/null
test "$(jq -r '[.events[] | select(.command == "exec container" and .outcome == "opened")] | length' "$work/events.json")" = 2
jq -e '.events[] | select(.command == "attach container" and .session != null)' "$work/events.json" > /dev/null
