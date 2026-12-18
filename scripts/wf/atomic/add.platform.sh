#!/usr/bin/env bash
# add platform.sh — standalone shell form of ../../../specs/run/wf/atomic/add.platform.yaml.
# Put a container engine under management: register it, with its
# credentials
# 1 step(s).
# Required (export as environment variables): PLATFORM
# Optional (--flag, or environment variable): --workflow, --workload,
# --name, --platform-credentials, --label, --container-class, --reach,
# --dry-run, --output, --time-limit, --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

: "${PLATFORM:?required — set the PLATFORM environment variable}"

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
NAME="${NAME:-}"
PLATFORM_CREDENTIALS="${PLATFORM_CREDENTIALS:-}"
LABEL="${LABEL:-}"
CONTAINER_CLASS="${CONTAINER_CLASS:-}"
REACH="${REACH:-}"
DRY_RUN="${DRY_RUN:-false}"
OUTPUT="${OUTPUT:-text}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --name) NAME="$2"; shift 2 ;;
    --platform-credentials) PLATFORM_CREDENTIALS="$2"; shift 2 ;;
    --label) LABEL="$2"; shift 2 ;;
    --container-class) CONTAINER_CLASS="$2"; shift 2 ;;
    --reach) REACH="$2"; shift 2 ;;
    --dry-run) DRY_RUN="$2"; shift 2 ;;
    --output) OUTPUT="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: platform"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex vcft add platform --platform "${PLATFORM}" --name "${NAME}" --credentials "${PLATFORM_CREDENTIALS}" --label "${LABEL}" --class "${CONTAINER_CLASS}" --reach "${REACH}" --dry-run "${DRY_RUN}" --output "${OUTPUT}"

log "add platform complete."
