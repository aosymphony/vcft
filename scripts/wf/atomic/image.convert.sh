#!/usr/bin/env bash
# image convert.sh — standalone shell form of ../../../specs/run/wf/atomic/image.convert.yaml.
# Convert an image: OCI to SIF (Apptainer), to an Enroot squashfs, to
# an Incus image
# 1 step(s).
# Required (export as environment variables): SOURCE, TARGET
# Optional (--flag, or environment variable): --workflow, --workload,
# --output, --time-limit, --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

: "${SOURCE:?required — set the SOURCE environment variable}"
: "${TARGET:?required — set the TARGET environment variable}"

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
OUTPUT="${OUTPUT:-text}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --output) OUTPUT="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: convert"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex csmg image convert --output "${OUTPUT}" --source "${SOURCE}" --target "${TARGET}"

log "image convert complete."
