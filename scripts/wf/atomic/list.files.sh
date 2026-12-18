#!/usr/bin/env bash
# list files.sh — standalone shell form of ../../../specs/run/wf/atomic/list.files.yaml.
# List a directory of a container, read only: its entries' names,
# kinds, sizes, modes, owners and times
# 1 step(s).
# Required (export as environment variables): CONTAINER
# Optional (--flag, or environment variable): --workflow, --workload,
# --container-path, --output, --time-limit, --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

: "${CONTAINER:?required — set the CONTAINER environment variable}"

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
CONTAINER_PATH="${CONTAINER_PATH:-/}"
OUTPUT="${OUTPUT:-text}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --container-path) CONTAINER_PATH="$2"; shift 2 ;;
    --output) OUTPUT="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: files"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex vcft list files --container "${CONTAINER}" --path "${CONTAINER_PATH}" --output "${OUTPUT}"

log "list files complete."
