#!/usr/bin/env bash
# scale workload.sh — standalone shell form of ../../../specs/run/wf/atomic/scale.workload.yaml.
# Scale a Deployment, a StatefulSet, a Docker Swarm's service or a
# Nomad job's group to a number of replicas
# 1 step(s).
# Required (export as environment variables): WORKLOAD_OBJECT,
# REPLICAS
# Optional (--flag, or environment variable): --workflow, --workload,
# --dry-run, --output, --time-limit, --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

: "${WORKLOAD_OBJECT:?required — set the WORKLOAD_OBJECT environment variable}"
: "${REPLICAS:?required — set the REPLICAS environment variable}"

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
DRY_RUN="${DRY_RUN:-false}"
OUTPUT="${OUTPUT:-text}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --dry-run) DRY_RUN="$2"; shift 2 ;;
    --output) OUTPUT="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: workload"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex vcft scale workload --workload "${WORKLOAD_OBJECT}" --replicas "${REPLICAS}" --dry-run "${DRY_RUN}" --output "${OUTPUT}"

log "scale workload complete."
