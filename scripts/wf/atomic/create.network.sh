#!/usr/bin/env bash
# create network.sh — standalone shell form of ../../../specs/run/wf/atomic/create.network.yaml.
# Create a network
# 1 step(s).
# Required (export as environment variables): NETWORK
# Optional (--flag, or environment variable): --workflow, --workload,
# --subnet, --internal, --label, --dry-run, --output, --time-limit,
# --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

: "${NETWORK:?required — set the NETWORK environment variable}"

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
SUBNET="${SUBNET:-}"
INTERNAL="${INTERNAL:-false}"
LABEL="${LABEL:-}"
DRY_RUN="${DRY_RUN:-false}"
OUTPUT="${OUTPUT:-text}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --subnet) SUBNET="$2"; shift 2 ;;
    --internal) INTERNAL="$2"; shift 2 ;;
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

log "Step 1/1: network"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex vcft create network --network "${NETWORK}" --subnet "${SUBNET}" --internal "${INTERNAL}" --label "${LABEL}" --dry-run "${DRY_RUN}" --output "${OUTPUT}"

log "create network complete."
