#!/usr/bin/env bash
# apply stack.sh — standalone shell form of ../../../specs/run/wf/atomic/apply.stack.yaml.
# Bring a stack up, or change it, from its compose file, quadlet
# directory or kube YAML
# 1 step(s).
# Required (export as environment variables): SOURCE
# Optional (--flag, or environment variable): --workflow, --workload,
# --container-engine, --stack-name, --pull, --timeout, --dry-run,
# --output, --time-limit, --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

: "${SOURCE:?required — set the SOURCE environment variable}"

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
CONTAINER_ENGINE="${CONTAINER_ENGINE:-}"
STACK_NAME="${STACK_NAME:-}"
PULL="${PULL:-false}"
TIMEOUT="${TIMEOUT:-2m}"
DRY_RUN="${DRY_RUN:-false}"
OUTPUT="${OUTPUT:-text}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --container-engine) CONTAINER_ENGINE="$2"; shift 2 ;;
    --stack-name) STACK_NAME="$2"; shift 2 ;;
    --pull) PULL="$2"; shift 2 ;;
    --timeout) TIMEOUT="$2"; shift 2 ;;
    --dry-run) DRY_RUN="$2"; shift 2 ;;
    --output) OUTPUT="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: stack"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex vcft apply stack --source "${SOURCE}" --engine "${CONTAINER_ENGINE}" --name "${STACK_NAME}" --pull "${PULL}" --timeout "${TIMEOUT}" --dry-run "${DRY_RUN}" --output "${OUTPUT}"

log "apply stack complete."
