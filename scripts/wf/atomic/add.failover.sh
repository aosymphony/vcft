#!/usr/bin/env bash
# add failover.sh — standalone shell form of ../../../specs/run/wf/atomic/add.failover.yaml.
# Start a container, pod or stack on another host when its host fails
# — from its definition, never twice
# 1 step(s).
# Optional (--flag, or environment variable): --workflow, --workload,
# --container, --pod, --stack, --priority, --ready, --ready-within,
# --address, --starts-empty, --dry-run, --output, --time-limit,
# --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
CONTAINER="${CONTAINER:-}"
POD="${POD:-}"
STACK="${STACK:-}"
PRIORITY="${PRIORITY:-0}"
READY="${READY:-}"
READY_WITHIN="${READY_WITHIN:-10m}"
ADDRESS="${ADDRESS:-host}"
STARTS_EMPTY="${STARTS_EMPTY:-false}"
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
    --priority) PRIORITY="$2"; shift 2 ;;
    --ready) READY="$2"; shift 2 ;;
    --ready-within) READY_WITHIN="$2"; shift 2 ;;
    --address) ADDRESS="$2"; shift 2 ;;
    --starts-empty) STARTS_EMPTY="$2"; shift 2 ;;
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
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex vcft add failover --container "${CONTAINER}" --pod "${POD}" --stack "${STACK}" --priority "${PRIORITY}" --ready "${READY}" --ready-within "${READY_WITHIN}" --address "${ADDRESS}" --starts-empty "${STARTS_EMPTY}" --dry-run "${DRY_RUN}" --output "${OUTPUT}"

log "add failover complete."
