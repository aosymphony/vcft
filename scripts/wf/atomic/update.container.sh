#!/usr/bin/env bash
# update container.sh — standalone shell form of ../../../specs/run/wf/atomic/update.container.yaml.
# Change a container: its image, limits, ports, mounts, networks,
# variables, health check
# 1 step(s).
# Required (export as environment variables): CONTAINER
# Optional (--flag, or environment variable): --workflow, --workload,
# --image-next, --pull, --cpus, --memory, --volume, --network,
# --publish, --env, --container-secret, --label, --container-restart,
# --health-cmd, --health-interval, --health-retries, --timeout, --dry-
# run, --output, --time-limit, --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

: "${CONTAINER:?required — set the CONTAINER environment variable}"

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
IMAGE_NEXT="${IMAGE_NEXT:-}"
PULL="${PULL:-false}"
CPUS="${CPUS:-}"
MEMORY="${MEMORY:-}"
VOLUME="${VOLUME:-}"
NETWORK="${NETWORK:-}"
PUBLISH="${PUBLISH:-}"
ENV="${ENV:-}"
CONTAINER_SECRET="${CONTAINER_SECRET:-}"
LABEL="${LABEL:-}"
CONTAINER_RESTART="${CONTAINER_RESTART:-}"
HEALTH_CMD="${HEALTH_CMD:-}"
HEALTH_INTERVAL="${HEALTH_INTERVAL:-}"
HEALTH_RETRIES="${HEALTH_RETRIES:-}"
TIMEOUT="${TIMEOUT:-2m}"
DRY_RUN="${DRY_RUN:-false}"
OUTPUT="${OUTPUT:-text}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --image-next) IMAGE_NEXT="$2"; shift 2 ;;
    --pull) PULL="$2"; shift 2 ;;
    --cpus) CPUS="$2"; shift 2 ;;
    --memory) MEMORY="$2"; shift 2 ;;
    --volume) VOLUME="$2"; shift 2 ;;
    --network) NETWORK="$2"; shift 2 ;;
    --publish) PUBLISH="$2"; shift 2 ;;
    --env) ENV="$2"; shift 2 ;;
    --container-secret) CONTAINER_SECRET="$2"; shift 2 ;;
    --label) LABEL="$2"; shift 2 ;;
    --container-restart) CONTAINER_RESTART="$2"; shift 2 ;;
    --health-cmd) HEALTH_CMD="$2"; shift 2 ;;
    --health-interval) HEALTH_INTERVAL="$2"; shift 2 ;;
    --health-retries) HEALTH_RETRIES="$2"; shift 2 ;;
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

log "Step 1/1: container"
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex vcft update container --container "${CONTAINER}" --image "${IMAGE_NEXT}" --pull "${PULL}" --cpus "${CPUS}" --memory "${MEMORY}" --volume "${VOLUME}" --network "${NETWORK}" --publish "${PUBLISH}" --env "${ENV}" --secret "${CONTAINER_SECRET}" --label "${LABEL}" --restart "${CONTAINER_RESTART}" --health-cmd "${HEALTH_CMD}" --health-interval "${HEALTH_INTERVAL}" --health-retries "${HEALTH_RETRIES}" --timeout "${TIMEOUT}" --dry-run "${DRY_RUN}" --output "${OUTPUT}"

log "update container complete."
