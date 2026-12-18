#!/usr/bin/env bash
# rollback workload.sh — standalone shell form of ../../../specs/run/wf/atomic/rollback.workload.yaml.
# Return a workload to a former revision
# 1 step(s).
# Required (export as environment variables): WORKLOAD_OBJECT
# Optional (--flag, or environment variable): --workflow, --workload,
# --workload-revision, --timeout, --dry-run, --output, --time-limit,
# --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

: "${WORKLOAD_OBJECT:?required — set the WORKLOAD_OBJECT environment variable}"

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
WORKLOAD_REVISION="${WORKLOAD_REVISION:-}"
TIMEOUT="${TIMEOUT:-2m}"
DRY_RUN="${DRY_RUN:-false}"
OUTPUT="${OUTPUT:-text}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --workload-revision) WORKLOAD_REVISION="$2"; shift 2 ;;
    --timeout) TIMEOUT="$2"; shift 2 ;;
    --dry-run) DRY_RUN="$2"; shift 2 ;;
    --output) OUTPUT="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: workload"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex vcft rollback workload --workload "${WORKLOAD_OBJECT}" --revision "${WORKLOAD_REVISION}" --timeout "${TIMEOUT}" --dry-run "${DRY_RUN}" --output "${OUTPUT}"

log "rollback workload complete."
