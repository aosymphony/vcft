#!/usr/bin/env bash
# backup container.sh — standalone shell form of ../../../specs/run/wf/atomic/backup.container.yaml.
# Back up a container: its definition, its image by digest and its
# volumes
# 1 step(s).
# Required (export as environment variables): SOURCE
# Optional (--flag, or environment variable): --workflow, --workload,
# --target, --consistency, --dry-run, --output, --time-limit,
# --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

: "${SOURCE:?required — set the SOURCE environment variable}"

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
TARGET="${TARGET:-}"
CONSISTENCY="${CONSISTENCY:-auto}"
DRY_RUN="${DRY_RUN:-false}"
OUTPUT="${OUTPUT:-text}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --target) TARGET="$2"; shift 2 ;;
    --consistency) CONSISTENCY="$2"; shift 2 ;;
    --dry-run) DRY_RUN="$2"; shift 2 ;;
    --output) OUTPUT="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: container"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex vcft backup container --source "${SOURCE}" --target "${TARGET}" --consistency "${CONSISTENCY}" --dry-run "${DRY_RUN}" --output "${OUTPUT}"

log "backup container complete."
