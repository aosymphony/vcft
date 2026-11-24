#!/usr/bin/env bash
# Shared head for the vcft scenario cases: the checkout's aoex-vcft (built on
# demand), an estate of the case's own (AO_HOME, AO_DATA, HOME under
# CASE_TMP) and a STAND-IN container engine: fixtures/podman-stand-in.sh is
# the podman vcft calls (the setting vcft.podman.binary), its containers,
# images, pods, volumes and networks are files under $STUB_DIR. No engine is
# asked, no registry reached, the estate's engine registry and events are
# never read.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(cd "$here/../../.." && pwd)"
bin="${AO_VCFT_BIN:-}"
if [ -z "$bin" ]; then
    log="${TMPDIR:-/tmp}/vcft-build.$$"
    (cd "$root" && cargo build -q -p aoex-vcft 2> "$log") || { cat "$log" >&2; exit 1; }
    rm -f "$log"
    for c in ${CARGO_TARGET_DIR:+"$CARGO_TARGET_DIR/debug/aoex-vcft"} "$root/target/debug/aoex-vcft"; do
        [ -x "$c" ] && { bin="$c"; break; }
    done
    [ -n "$bin" ] || { echo "common.sh: aoex-vcft not built" >&2; exit 1; }
fi
tmp="${CASE_TMP:-$(mktemp -d)}"
export AO_DATA="$tmp/ao-data" AO_HOME="$tmp/ao-home" HOME="$tmp/user"
export AO_SESSION_FILE="$tmp/no-session" AO_USERS_FILE="$tmp/no-accounts.toml" AO_ROLES_FILE="$tmp/no-roles.yaml"
export STUB_DIR="$tmp/engine" AO_VCFT_PODMAN="$here/fixtures/podman-stand-in.sh" AO_VCFT_PODMAN_TIMEOUT=20
unset AO_SESSION AO_DRY_RUN AO_VCFT_ENGINE AO_VCFT_ENGINES AO_VCFT_EVENTS AO_CFGS_CATALOGUE_ROOT
work="$tmp/work"
mkdir -p "$AO_DATA" "$AO_HOME" "$HOME" "$STUB_DIR" "$work"
cd "$tmp"
# the digest the stand-in registry's index names for linux/amd64
digest="sha256:77eb101c607d6e3d4f5ad0c8a02c2136c689b98aba1f359e6502ba517e5c57ec"
printf '%s' "$digest" > "$STUB_DIR/index-digest"
# calls: what vcft asked of the engine so far
calls() { cat "$STUB_DIR/calls" 2>/dev/null || true; }
# container <name> <state> [label=value…]: a container on the stand-in
container() {
    local n="$1" s="$2"; shift 2
    echo "$s" > "$STUB_DIR/c.$n"; echo "docker.io/library/ubuntu:24.04" > "$STUB_DIR/img.$n"
    : > "$STUB_DIR/l.$n"; for l in "$@"; do echo "$l" >> "$STUB_DIR/l.$n"; done
}
# cstate <name>: the container's state on the stand-in
cstate() { cat "$STUB_DIR/c.$1"; }
