#!/usr/bin/env bash
# A STAND-IN FOR `aoex prot` (the variable AOEX_AO_BIN names it): a backup is a
# copy of its source under the chain, numbered; a restore copies it back.
set -euo pipefail
[ "$1" = prot ] || { echo "Error: stub: $1" >&2; exit 2; }
shift
verb="$1"; shift
while [ $# -gt 0 ]; do case "$1" in --source) src="$2"; shift 2 ;; --target) dst="$2"; shift 2 ;; --package-id) id="$2"; shift 2 ;; *) shift ;; esac; done
case "$verb" in
  backup) [ ! -e "${STUB_DIR:-/none}/prot-fails" ] || { echo 'Error: no space left on the chain' >&2; exit 1; }
    n=1; while [ -e "$dst/$n" ]; do n=$((n + 1)); done; mkdir -p "$dst"; cp -r "$src" "$dst/$n" ;;
  recovery) [ -d "$src" ] || { echo "Error: chain root not found: $src" >&2; exit 1; }
    printf '['; n=1; while [ -e "$src/$n" ]; do [ $n = 1 ] || printf ','; printf '{"package_id":"%s","kind":"full","created_at":"2026-12-04T20:0%s:00Z"}' $n $n; n=$((n + 1)); done; echo ']' ;;
  restore) cp -r "$src/$id/." "$dst/" ;;
esac
