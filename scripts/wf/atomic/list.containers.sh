#!/usr/bin/env bash
# list containers.sh — standalone shell form of ../../../specs/run/wf/atomic/list.containers.yaml.
# List the containers of the registered engines, OCI and system ones
# together: state, image, ports, labels, owner
# 1 step(s).
# Optional (--flag, or environment variable): --workflow, --workload,
# --label, --output, --target, --time-limit, --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
LABEL="${LABEL:-}"
OUTPUT="${OUTPUT:-text}"
TARGET="${TARGET:-}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --label) LABEL="$2"; shift 2 ;;
    --output) OUTPUT="$2"; shift 2 ;;
    --target) TARGET="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: containers"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex csmg list containers --label "${LABEL}" --output "${OUTPUT}" --target "${TARGET}"

log "list containers complete."
