#!/usr/bin/env bash
# update pod.sh — standalone shell form of ../../../specs/run/wf/atomic/update.pod.yaml.
# Give a pod's containers a newer image
# 1 step(s).
# Required (export as environment variables): TARGET
# Optional (--flag, or environment variable): --workflow, --workload,
# --image-next, --pull, --timeout, --dry-run, --output, --time-limit,
# --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

: "${TARGET:?required — set the TARGET environment variable}"

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
IMAGE_NEXT="${IMAGE_NEXT:-}"
PULL="${PULL:-false}"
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
    --pull) PULL="$2"; shift 2 ;;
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

log "Step 1/1: pod"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex vcft update pod --target "${TARGET}" --image "${IMAGE_NEXT}" --pull "${PULL}" --timeout "${TIMEOUT}" --dry-run "${DRY_RUN}" --output "${OUTPUT}"

log "update pod complete."
