#!/usr/bin/env bash
# create snapshot.sh — standalone shell form of ../../../specs/run/wf/atomic/create.snapshot.yaml.
# Take a snapshot of a container: its filesystem as an image (commit)
# or its whole state (checkpoint, CRIU)
# 1 step(s).
# Required (export as environment variables): CONTAINER, NAME
# Optional (--flag, or environment variable): --workflow, --workload,
# --snapshot-kind, --leave-running, --retention, --dry-run, --output,
# --time-limit, --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

: "${CONTAINER:?required — set the CONTAINER environment variable}"
: "${NAME:?required — set the NAME environment variable}"

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
SNAPSHOT_KIND="${SNAPSHOT_KIND:-commit}"
LEAVE_RUNNING="${LEAVE_RUNNING:-true}"
RETENTION="${RETENTION:-}"
DRY_RUN="${DRY_RUN:-false}"
OUTPUT="${OUTPUT:-text}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --snapshot-kind) SNAPSHOT_KIND="$2"; shift 2 ;;
    --leave-running) LEAVE_RUNNING="$2"; shift 2 ;;
    --retention) RETENTION="$2"; shift 2 ;;
    --dry-run) DRY_RUN="$2"; shift 2 ;;
    --output) OUTPUT="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: snapshot"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex vcft create snapshot --container "${CONTAINER}" --name "${NAME}" --snapshot-kind "${SNAPSHOT_KIND}" --leave-running "${LEAVE_RUNNING}" --retention "${RETENTION}" --dry-run "${DRY_RUN}" --output "${OUTPUT}"

log "create snapshot complete."
