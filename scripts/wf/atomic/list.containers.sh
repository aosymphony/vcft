#!/usr/bin/env bash
# list containers.sh — standalone shell form of ../../../specs/run/wf/atomic/list.containers.yaml.
# List the containers of the estate in one table: node, engine,
# container, image and digest, state, uptime, ports, CPU and memory,
# pod or workload, class, owner, labels
# 1 step(s).
# Optional (--flag, or environment variable): --workflow, --workload,
# --target, --label, --node-filter, --container-class-filter,
# --engine-filter, --state-filter, --owner-filter, --output, --time-
# limit, --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
TARGET="${TARGET:-}"
LABEL="${LABEL:-}"
NODE_FILTER="${NODE_FILTER:-}"
CONTAINER_CLASS_FILTER="${CONTAINER_CLASS_FILTER:-}"
ENGINE_FILTER="${ENGINE_FILTER:-}"
STATE_FILTER="${STATE_FILTER:-}"
OWNER_FILTER="${OWNER_FILTER:-}"
OUTPUT="${OUTPUT:-text}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --target) TARGET="$2"; shift 2 ;;
    --label) LABEL="$2"; shift 2 ;;
    --node-filter) NODE_FILTER="$2"; shift 2 ;;
    --container-class-filter) CONTAINER_CLASS_FILTER="$2"; shift 2 ;;
    --engine-filter) ENGINE_FILTER="$2"; shift 2 ;;
    --state-filter) STATE_FILTER="$2"; shift 2 ;;
    --owner-filter) OWNER_FILTER="$2"; shift 2 ;;
    --output) OUTPUT="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: containers"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex vcft list containers --target "${TARGET}" --label "${LABEL}" --node "${NODE_FILTER}" --class "${CONTAINER_CLASS_FILTER}" --engine "${ENGINE_FILTER}" --state "${STATE_FILTER}" --owner "${OWNER_FILTER}" --output "${OUTPUT}"

log "list containers complete."
