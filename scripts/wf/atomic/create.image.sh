#!/usr/bin/env bash
# create image.sh — standalone shell form of ../../../specs/run/wf/atomic/create.image.yaml.
# Create an image: from the base-image catalogue, a registry, a
# Containerfile, a container or an archive
# 1 step(s).
# Required (export as environment variables): SOURCE
# Optional (--flag, or environment variable): --workflow, --workload,
# --build-arg, --digest, --dry-run, --file, --label, --output,
# --target, --time-limit, --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

: "${SOURCE:?required — set the SOURCE environment variable}"

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
BUILD_ARG="${BUILD_ARG:-}"
DIGEST="${DIGEST:-}"
DRY_RUN="${DRY_RUN:-false}"
FILE="${FILE:-}"
LABEL="${LABEL:-}"
OUTPUT="${OUTPUT:-text}"
TARGET="${TARGET:-}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --build-arg) BUILD_ARG="$2"; shift 2 ;;
    --digest) DIGEST="$2"; shift 2 ;;
    --dry-run) DRY_RUN="$2"; shift 2 ;;
    --file) FILE="$2"; shift 2 ;;
    --label) LABEL="$2"; shift 2 ;;
    --output) OUTPUT="$2"; shift 2 ;;
    --target) TARGET="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: image"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex vcft create image --build-arg "${BUILD_ARG}" --digest "${DIGEST}" --dry-run "${DRY_RUN}" --file "${FILE}" --label "${LABEL}" --output "${OUTPUT}" --source "${SOURCE}" --target "${TARGET}"

log "create image complete."
