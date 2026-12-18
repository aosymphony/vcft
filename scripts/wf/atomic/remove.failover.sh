#!/usr/bin/env bash
# remove failover.sh — standalone shell form of ../../../specs/run/wf/atomic/remove.failover.yaml.
# Leave a container, pod or stack down when its host fails
# 1 step(s).
# Optional (--flag, or environment variable): --workflow, --workload,
# --container, --pod, --stack, --dry-run, --output, --time-limit,
# --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
CONTAINER="${CONTAINER:-}"
POD="${POD:-}"
STACK="${STACK:-}"
DRY_RUN="${DRY_RUN:-false}"
OUTPUT="${OUTPUT:-text}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --container) CONTAINER="$2"; shift 2 ;;
    --pod) POD="$2"; shift 2 ;;
    --stack) STACK="$2"; shift 2 ;;
    --dry-run) DRY_RUN="$2"; shift 2 ;;
    --output) OUTPUT="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: failover"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex vcft remove failover --container "${CONTAINER}" --pod "${POD}" --stack "${STACK}" --dry-run "${DRY_RUN}" --output "${OUTPUT}"

log "remove failover complete."
