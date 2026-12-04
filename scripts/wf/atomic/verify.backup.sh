#!/usr/bin/env bash
# verify backup.sh — standalone shell form of ../../../specs/run/wf/atomic/verify.backup.yaml.
# Test a backup: restore it without a network, start it, check it and
# take it away
# 1 step(s).
# Required (export as environment variables): TARGET
# Optional (--flag, or environment variable): --workflow, --workload,
# --source, --package-id, --restore-check, --dry-run, --output,
# --time-limit, --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

: "${TARGET:?required — set the TARGET environment variable}"

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
SOURCE="${SOURCE:-}"
PACKAGE_ID="${PACKAGE_ID:-}"
RESTORE_CHECK="${RESTORE_CHECK:-}"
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
    --restore-check) RESTORE_CHECK="$2"; shift 2 ;;
    --dry-run) DRY_RUN="$2"; shift 2 ;;
    --output) OUTPUT="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: backup"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex vcft verify backup --target "${TARGET}" --source "${SOURCE}" --package-id "${PACKAGE_ID}" --restore-check "${RESTORE_CHECK}" --dry-run "${DRY_RUN}" --output "${OUTPUT}"

log "verify backup complete."
