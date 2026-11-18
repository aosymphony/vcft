#!/usr/bin/env bash
# backup container.sh — standalone shell form of ../../../specs/run/wf/atomic/backup.container.yaml.
# Back up a container into a chain — a card whose steps call prot
# 1 step(s).
# Required (export as environment variables): TARGET
# Optional (--flag, or environment variable): --workflow, --workload,
# --chain, --dry-run, --snapshot-kind, --output, --time-limit,
# --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

: "${TARGET:?required — set the TARGET environment variable}"

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
CHAIN="${CHAIN:-}"
DRY_RUN="${DRY_RUN:-false}"
SNAPSHOT_KIND="${SNAPSHOT_KIND:-commit}"
OUTPUT="${OUTPUT:-text}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --chain) CHAIN="$2"; shift 2 ;;
    --dry-run) DRY_RUN="$2"; shift 2 ;;
    --snapshot-kind) SNAPSHOT_KIND="$2"; shift 2 ;;
    --output) OUTPUT="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: container"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex csmg backup container --chain "${CHAIN}" --dry-run "${DRY_RUN}" --kind "${SNAPSHOT_KIND}" --output "${OUTPUT}" --target "${TARGET}"

log "backup container complete."
