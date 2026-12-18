#!/usr/bin/env bash
# update workload.sh — standalone shell form of ../../../specs/run/wf/atomic/update.workload.yaml.
# Give a workload another image — the rolling update
# 1 step(s).
# Required (export as environment variables): WORKLOAD_OBJECT
# Optional (--flag, or environment variable): --workflow, --workload,
# --image-next, --timeout, --dry-run, --output, --time-limit,
# --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

: "${WORKLOAD_OBJECT:?required — set the WORKLOAD_OBJECT environment variable}"

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
IMAGE_NEXT="${IMAGE_NEXT:-}"
TIMEOUT="${TIMEOUT:-2m}"
DRY_RUN="${DRY_RUN:-false}"
OUTPUT="${OUTPUT:-text}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --image-next) IMAGE_NEXT="$2"; shift 2 ;;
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
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex vcft update workload --workload "${WORKLOAD_OBJECT}" --image "${IMAGE_NEXT}" --timeout "${TIMEOUT}" --dry-run "${DRY_RUN}" --output "${OUTPUT}"

log "update workload complete."
