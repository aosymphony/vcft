#!/usr/bin/env bash
# create container.sh — standalone shell form of ../../../specs/run/wf/atomic/create.container.yaml.
# Create a container from an image, without starting it
# 1 step(s).
# Required (export as environment variables): IMAGE, TARGET
# Optional (--flag, or environment variable): --workflow, --workload,
# --command, --cpus, --dry-run, --env, --label, --memory, --network,
# --output, --pod, --publish, --runtime, --tty, --volume, --time-
# limit, --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

: "${IMAGE:?required — set the IMAGE environment variable}"
: "${TARGET:?required — set the TARGET environment variable}"

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
COMMAND="${COMMAND:-}"
CPUS="${CPUS:-1}"
DRY_RUN="${DRY_RUN:-false}"
ENV="${ENV:-}"
LABEL="${LABEL:-}"
MEMORY="${MEMORY:-1G}"
NETWORK="${NETWORK:-}"
OUTPUT="${OUTPUT:-text}"
POD="${POD:-}"
PUBLISH="${PUBLISH:-}"
RUNTIME="${RUNTIME:-}"
TTY="${TTY:-true}"
VOLUME="${VOLUME:-}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --command) COMMAND="$2"; shift 2 ;;
    --cpus) CPUS="$2"; shift 2 ;;
    --dry-run) DRY_RUN="$2"; shift 2 ;;
    --env) ENV="$2"; shift 2 ;;
    --label) LABEL="$2"; shift 2 ;;
    --memory) MEMORY="$2"; shift 2 ;;
    --network) NETWORK="$2"; shift 2 ;;
    --output) OUTPUT="$2"; shift 2 ;;
    --pod) POD="$2"; shift 2 ;;
    --publish) PUBLISH="$2"; shift 2 ;;
    --runtime) RUNTIME="$2"; shift 2 ;;
    --tty) TTY="$2"; shift 2 ;;
    --volume) VOLUME="$2"; shift 2 ;;
    --time-limit) TIME_LIMIT="$2"; shift 2 ;;
    --memory-limit) MEMORY_LIMIT="$2"; shift 2 ;;
    -h | --help) grep "^# " "$0" | sed "s/^# //"; exit 0 ;;
    *) echo "unknown flag: $1" >&2; exit 2 ;;
  esac
done

log() { printf '[%s] %s\n' "$(date -u +%FT%TZ)" "$*" >&2; }

log "Step 1/1: container"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex vcft create container --command "${COMMAND}" --cpus "${CPUS}" --dry-run "${DRY_RUN}" --env "${ENV}" --image "${IMAGE}" --label "${LABEL}" --memory "${MEMORY}" --network "${NETWORK}" --output "${OUTPUT}" --pod "${POD}" --publish "${PUBLISH}" --runtime "${RUNTIME}" --target "${TARGET}" --tty "${TTY}" --volume "${VOLUME}"

log "create container complete."
