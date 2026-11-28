#!/usr/bin/env bash
# restore container.sh — standalone shell form of ../../../specs/run/wf/atomic/restore.container.yaml.
# Restore a container from a backup — a card whose steps call prot
# 1 step(s).
# Required (export as environment variables): TARGET
# Optional (--flag, or environment variable): --workflow, --workload,
# --source, --package-id, --dry-run, --output, --time-limit, --memory-
# limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

: "${TARGET:?required — set the TARGET environment variable}"

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
SOURCE="${SOURCE:-}"
PACKAGE_ID="${PACKAGE_ID:-}"
DRY_RUN="${DRY_RUN:-false}"
OUTPUT="${OUTPUT:-text}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --source) SOURCE="$2"; shift 2 ;;
    --package-id) PACKAGE_ID="$2"; shift 2 ;;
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
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex vcft restore container --target "${TARGET}" --source "${SOURCE}" --package-id "${PACKAGE_ID}" --dry-run "${DRY_RUN}" --output "${OUTPUT}"

log "restore container complete."
