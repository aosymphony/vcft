#!/usr/bin/env bash
# verify start.sh — standalone shell form of ../../../specs/run/wf/atomic/verify.start.yaml.
# May this failover container, pod or stack start on this node now —
# the gate's answer, by hand
# 1 step(s).
# Optional (--flag, or environment variable): --workflow, --workload,
# --container, --pod, --stack, --output, --time-limit, --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
CONTAINER="${CONTAINER:-}"
POD="${POD:-}"
STACK="${STACK:-}"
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
    --output) OUTPUT="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: start"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex vcft verify start --container "${CONTAINER}" --pod "${POD}" --stack "${STACK}" --output "${OUTPUT}"

log "verify start complete."
