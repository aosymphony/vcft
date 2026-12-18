#!/usr/bin/env bash
# add engine.sh — standalone shell form of ../../../specs/run/wf/atomic/add.engine.yaml.
# Register an engine vcft manages, by its endpoint URI
# 1 step(s).
# Required (export as environment variables): CONTAINER_ENGINE
# Optional (--flag, or environment variable): --workflow, --workload,
# --name, --label, --dry-run, --output, --time-limit, --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

: "${CONTAINER_ENGINE:?required — set the CONTAINER_ENGINE environment variable}"

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
NAME="${NAME:-}"
LABEL="${LABEL:-}"
DRY_RUN="${DRY_RUN:-false}"
OUTPUT="${OUTPUT:-text}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --name) NAME="$2"; shift 2 ;;
    --label) LABEL="$2"; shift 2 ;;
    --dry-run) DRY_RUN="$2"; shift 2 ;;
    --output) OUTPUT="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: engine"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex vcft add engine --engine "${CONTAINER_ENGINE}" --name "${NAME}" --label "${LABEL}" --dry-run "${DRY_RUN}" --output "${OUTPUT}"

log "add engine complete."
