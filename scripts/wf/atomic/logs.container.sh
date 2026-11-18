#!/usr/bin/env bash
# logs container.sh — standalone shell form of ../../../specs/run/wf/atomic/logs.container.yaml.
# A container's log (--follow: as it comes)
# 1 step(s).
# Required (export as environment variables): TARGET
# Optional (--flag, or environment variable): --workflow, --workload,
# --follow, --output, --tail, --time-limit, --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

: "${TARGET:?required — set the TARGET environment variable}"

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
FOLLOW="${FOLLOW:-false}"
OUTPUT="${OUTPUT:-text}"
TAIL="${TAIL:-200}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --follow) FOLLOW="$2"; shift 2 ;;
    --output) OUTPUT="$2"; shift 2 ;;
    --tail) TAIL="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: container"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex csmg logs container --follow "${FOLLOW}" --output "${OUTPUT}" --tail "${TAIL}" --target "${TARGET}"

log "logs container complete."
