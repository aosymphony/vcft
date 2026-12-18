#!/usr/bin/env bash
# migrate container.sh — standalone shell form of ../../../specs/run/wf/atomic/migrate.container.yaml.
# Move a container to another host: made there from its definition,
# stopped here, started there
# 1 step(s).
# Required (export as environment variables): CONTAINER, HOST
# Optional (--flag, or environment variable): --workflow, --workload,
# --copy-storage, --discard-changes, --timeout, --dry-run, --output,
# --time-limit, --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

: "${CONTAINER:?required — set the CONTAINER environment variable}"
: "${HOST:?required — set the HOST environment variable}"

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
COPY_STORAGE="${COPY_STORAGE:-false}"
DISCARD_CHANGES="${DISCARD_CHANGES:-false}"
TIMEOUT="${TIMEOUT:-2m}"
DRY_RUN="${DRY_RUN:-false}"
OUTPUT="${OUTPUT:-text}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --copy-storage) COPY_STORAGE="$2"; shift 2 ;;
    --discard-changes) DISCARD_CHANGES="$2"; shift 2 ;;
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

log "Step 1/1: container"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex vcft migrate container --container "${CONTAINER}" --host "${HOST}" --copy-storage "${COPY_STORAGE}" --discard-changes "${DISCARD_CHANGES}" --timeout "${TIMEOUT}" --dry-run "${DRY_RUN}" --output "${OUTPUT}"

log "migrate container complete."
