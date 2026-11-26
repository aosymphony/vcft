#!/usr/bin/env bash
# list containers.sh — standalone shell form of ../../../specs/run/wf/atomic/list.containers.yaml.
# List the containers of the estate in one table: node, engine,
# container, image and digest, state, uptime, ports, CPU and memory,
# pod or workload, class, owner, labels
# 1 step(s).
# Optional (--flag, or environment variable): --workflow, --workload,
# --target, --label, --node, --class, --engine, --state, --owner,
# --output, --time-limit, --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
TARGET="${TARGET:-}"
LABEL="${LABEL:-}"
NODE="${NODE:-}"
CLASS="${CLASS:-}"
ENGINE="${ENGINE:-}"
STATE="${STATE:-}"
OWNER="${OWNER:-}"
OUTPUT="${OUTPUT:-text}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --target) TARGET="$2"; shift 2 ;;
    --label) LABEL="$2"; shift 2 ;;
    --node) NODE="$2"; shift 2 ;;
    --class) CLASS="$2"; shift 2 ;;
    --engine) ENGINE="$2"; shift 2 ;;
    --state) STATE="$2"; shift 2 ;;
    --owner) OWNER="$2"; shift 2 ;;
    --output) OUTPUT="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: containers"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex vcft list containers --target "${TARGET}" --label "${LABEL}" --node "${NODE}" --class "${CLASS}" --engine "${ENGINE}" --state "${STATE}" --owner "${OWNER}" --output "${OUTPUT}"

log "list containers complete."
