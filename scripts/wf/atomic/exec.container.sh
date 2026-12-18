#!/usr/bin/env bash
# exec container.sh — standalone shell form of ../../../specs/run/wf/atomic/exec.container.yaml.
# Run a command inside a container — a shell by default (an audited
# session)
# 1 step(s).
# Required (export as environment variables): CONTAINER
# Optional (--flag, or environment variable): --workflow, --workload,
# --command, --tty, --time-limit, --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

: "${CONTAINER:?required — set the CONTAINER environment variable}"

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
COMMAND="${COMMAND:-}"
TTY="${TTY:-}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --command) COMMAND="$2"; shift 2 ;;
    --tty) TTY="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: container"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex vcft exec container --container "${CONTAINER}" --command "${COMMAND}" --tty "${TTY}"

log "exec container complete."
