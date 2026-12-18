#!/usr/bin/env bash
# show engine.sh — standalone shell form of ../../../specs/run/wf/atomic/show.engine.yaml.
# One engine: its provider, its connection, its version, rootful or
# rootless, its store
# 1 step(s).
# Optional (--flag, or environment variable): --workflow, --workload,
# --container-engine, --output, --time-limit, --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
CONTAINER_ENGINE="${CONTAINER_ENGINE:-}"
OUTPUT="${OUTPUT:-text}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --container-engine) CONTAINER_ENGINE="$2"; shift 2 ;;
    --output) OUTPUT="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: engine"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex vcft show engine --engine "${CONTAINER_ENGINE}" --output "${OUTPUT}"

log "show engine complete."
