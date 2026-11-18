#!/usr/bin/env bash
# create pod.sh — standalone shell form of ../../../specs/run/wf/atomic/create.pod.yaml.
# Create a pod
# 1 step(s).
# Required (export as environment variables): TARGET
# Optional (--flag, or environment variable): --workflow, --workload,
# --dry-run, --label, --output, --publish, --time-limit, --memory-
# limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

: "${TARGET:?required — set the TARGET environment variable}"

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
DRY_RUN="${DRY_RUN:-false}"
LABEL="${LABEL:-}"
OUTPUT="${OUTPUT:-text}"
PUBLISH="${PUBLISH:-}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --dry-run) DRY_RUN="$2"; shift 2 ;;
    --label) LABEL="$2"; shift 2 ;;
    --output) OUTPUT="$2"; shift 2 ;;
    --publish) PUBLISH="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: pod"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex vcft create pod --dry-run "${DRY_RUN}" --label "${LABEL}" --output "${OUTPUT}" --publish "${PUBLISH}" --target "${TARGET}"

log "create pod complete."
