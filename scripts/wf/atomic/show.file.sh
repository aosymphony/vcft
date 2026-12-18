#!/usr/bin/env bash
# show file.sh — standalone shell form of ../../../specs/run/wf/atomic/show.file.yaml.
# Show one file of a container, read only — or copy it out to a file
# of this host
# 1 step(s).
# Required (export as environment variables): CONTAINER,
# CONTAINER_PATH
# Optional (--flag, or environment variable): --workflow, --workload,
# --local-file, --output, --time-limit, --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

: "${CONTAINER:?required — set the CONTAINER environment variable}"
: "${CONTAINER_PATH:?required — set the CONTAINER_PATH environment variable}"

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
LOCAL_FILE="${LOCAL_FILE:-}"
OUTPUT="${OUTPUT:-text}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --local-file) LOCAL_FILE="$2"; shift 2 ;;
    --output) OUTPUT="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: file"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex vcft show file --container "${CONTAINER}" --path "${CONTAINER_PATH}" --file "${LOCAL_FILE}" --output "${OUTPUT}"

log "show file complete."
