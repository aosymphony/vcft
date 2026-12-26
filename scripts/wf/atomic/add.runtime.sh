#!/usr/bin/env bash
# add runtime.sh — standalone shell form of ../../../specs/run/wf/atomic/add.runtime.yaml.
# Add a runtime class to an engine
# 1 step(s).
# Required (export as environment variables): NAME, BINARY
# Optional (--flag, or environment variable): --workflow, --workload,
# --container-engine, --dry-run, --output, --time-limit, --memory-
# limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

: "${NAME:?required — set the NAME environment variable}"
: "${BINARY:?required — set the BINARY environment variable}"

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
CONTAINER_ENGINE="${CONTAINER_ENGINE:-}"
DRY_RUN="${DRY_RUN:-false}"
OUTPUT="${OUTPUT:-text}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --container-engine) CONTAINER_ENGINE="$2"; shift 2 ;;
    --dry-run) DRY_RUN="$2"; shift 2 ;;
    --output) OUTPUT="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: runtime"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex vcft add runtime --engine "${CONTAINER_ENGINE}" --name "${NAME}" --binary "${BINARY}" --dry-run "${DRY_RUN}" --output "${OUTPUT}"

log "add runtime complete."
