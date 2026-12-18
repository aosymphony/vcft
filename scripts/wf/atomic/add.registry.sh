#!/usr/bin/env bash
# add registry.sh — standalone shell form of ../../../specs/run/wf/atomic/add.registry.yaml.
# Add a registry with its connection (credentials by reference)
# 1 step(s).
# Required (export as environment variables): REGISTRY
# Optional (--flag, or environment variable): --workflow, --workload,
# --name, --credentials, --dry-run, --output, --time-limit, --memory-
# limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

: "${REGISTRY:?required — set the REGISTRY environment variable}"

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
NAME="${NAME:-}"
CREDENTIALS="${CREDENTIALS:-}"
DRY_RUN="${DRY_RUN:-false}"
OUTPUT="${OUTPUT:-text}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --name) NAME="$2"; shift 2 ;;
    --credentials) CREDENTIALS="$2"; shift 2 ;;
    --dry-run) DRY_RUN="$2"; shift 2 ;;
    --output) OUTPUT="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: registry"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex vcft add registry --registry "${REGISTRY}" --name "${NAME}" --credentials "${CREDENTIALS}" --dry-run "${DRY_RUN}" --output "${OUTPUT}"

log "add registry complete."
