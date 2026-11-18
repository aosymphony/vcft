#!/usr/bin/env bash
# create network.sh — standalone shell form of ../../../specs/run/wf/atomic/create.network.yaml.
# Create a network
# 1 step(s).
# Required (export as environment variables): TARGET
# Optional (--flag, or environment variable): --workflow, --workload,
# --dry-run, --internal, --label, --output, --subnet, --time-limit,
# --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

: "${TARGET:?required — set the TARGET environment variable}"

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
DRY_RUN="${DRY_RUN:-false}"
INTERNAL="${INTERNAL:-false}"
LABEL="${LABEL:-}"
OUTPUT="${OUTPUT:-text}"
SUBNET="${SUBNET:-}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --dry-run) DRY_RUN="$2"; shift 2 ;;
    --internal) INTERNAL="$2"; shift 2 ;;
    --label) LABEL="$2"; shift 2 ;;
    --output) OUTPUT="$2"; shift 2 ;;
    --subnet) SUBNET="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: network"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex vcft create network --dry-run "${DRY_RUN}" --internal "${INTERNAL}" --label "${LABEL}" --output "${OUTPUT}" --subnet "${SUBNET}" --target "${TARGET}"

log "create network complete."
