#!/usr/bin/env bash
# create image-rule.sh — standalone shell form of ../../../specs/run/wf/atomic/create.image-rule.yaml.
# Create an image rule: what an image must have — a signature, a scan
# — before a container starts from it
# 1 step(s).
# Required (export as environment variables): TARGET
# Optional (--flag, or environment variable): --workflow, --workload,
# --key-ref, --unsigned-image, --vulnerable-image, --vulnerability-
# severity, --scan-age, --dry-run, --output, --time-limit, --memory-
# limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

: "${TARGET:?required — set the TARGET environment variable}"

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
KEY_REF="${KEY_REF:-}"
UNSIGNED_IMAGE="${UNSIGNED_IMAGE:-refuse}"
VULNERABLE_IMAGE="${VULNERABLE_IMAGE:-allow}"
VULNERABILITY_SEVERITY="${VULNERABILITY_SEVERITY:-critical}"
SCAN_AGE="${SCAN_AGE:-7d}"
DRY_RUN="${DRY_RUN:-false}"
OUTPUT="${OUTPUT:-text}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --key-ref) KEY_REF="$2"; shift 2 ;;
    --unsigned-image) UNSIGNED_IMAGE="$2"; shift 2 ;;
    --vulnerable-image) VULNERABLE_IMAGE="$2"; shift 2 ;;
    --vulnerability-severity) VULNERABILITY_SEVERITY="$2"; shift 2 ;;
    --scan-age) SCAN_AGE="$2"; shift 2 ;;
    --dry-run) DRY_RUN="$2"; shift 2 ;;
    --output) OUTPUT="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: image-rule"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex vcft create image-rule --target "${TARGET}" --key "${KEY_REF}" --unsigned "${UNSIGNED_IMAGE}" --vulnerable "${VULNERABLE_IMAGE}" --severity "${VULNERABILITY_SEVERITY}" --scan-age "${SCAN_AGE}" --dry-run "${DRY_RUN}" --output "${OUTPUT}"

log "create image-rule complete."
