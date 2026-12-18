#!/usr/bin/env bash
# create container.sh — standalone shell form of ../../../specs/run/wf/atomic/create.container.yaml.
# Create a container from an image, without starting it
# 1 step(s).
# Required (export as environment variables): CONTAINER, IMAGE
# Optional (--flag, or environment variable): --workflow, --workload,
# --command, --args, --tty, --runtime, --cpus, --memory, --volume,
# --network, --publish, --env, --container-secret, --label,
# --container-restart, --health-cmd, --health-interval, --health-
# retries, --pod, --container-user, --workdir, --container-hostname,
# --dns-server, --dns-search, --cpu-pin, --cpu-weight, --container-
# memory-reserve, --swap, --pids-limit, --container-read-only,
# --container-device, --gpu, --cap-add, --cap-drop, --security-opt,
# --log-driver, --log-opt, --stop-signal, --stop-timeout, --dry-run,
# --output, --time-limit, --memory-limit
# Generated from the wfen workflow by ao/gen-wf-scripts.py — edit the yaml.

set -euo pipefail

: "${CONTAINER:?required — set the CONTAINER environment variable}"
: "${IMAGE:?required — set the IMAGE environment variable}"

WORKFLOW="${WORKFLOW:-wfen}"
WORKLOAD="${WORKLOAD:-wlen}"
COMMAND="${COMMAND:-}"
ARGS="${ARGS:-}"
TTY="${TTY:-true}"
RUNTIME="${RUNTIME:-}"
CPUS="${CPUS:-1}"
MEMORY="${MEMORY:-1GiB}"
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
POD="${POD:-}"
CONTAINER_USER="${CONTAINER_USER:-}"
WORKDIR="${WORKDIR:-}"
CONTAINER_HOSTNAME="${CONTAINER_HOSTNAME:-}"
DNS_SERVER="${DNS_SERVER:-}"
DNS_SEARCH="${DNS_SEARCH:-}"
CPU_PIN="${CPU_PIN:-}"
CPU_WEIGHT="${CPU_WEIGHT:-}"
CONTAINER_MEMORY_RESERVE="${CONTAINER_MEMORY_RESERVE:-}"
SWAP="${SWAP:-}"
PIDS_LIMIT="${PIDS_LIMIT:-}"
CONTAINER_READ_ONLY="${CONTAINER_READ_ONLY:-}"
CONTAINER_DEVICE="${CONTAINER_DEVICE:-}"
GPU="${GPU:-}"
CAP_ADD="${CAP_ADD:-}"
CAP_DROP="${CAP_DROP:-}"
SECURITY_OPT="${SECURITY_OPT:-}"
LOG_DRIVER="${LOG_DRIVER:-}"
LOG_OPT="${LOG_OPT:-}"
STOP_SIGNAL="${STOP_SIGNAL:-}"
STOP_TIMEOUT="${STOP_TIMEOUT:-}"
DRY_RUN="${DRY_RUN:-false}"
OUTPUT="${OUTPUT:-text}"
TIME_LIMIT="${TIME_LIMIT:-}"
MEMORY_LIMIT="${MEMORY_LIMIT:-}"

while [ $# -gt 0 ]; do
  case "$1" in
    --workflow) WORKFLOW="$2"; shift 2 ;;
    --workload) WORKLOAD="$2"; shift 2 ;;
    --command) COMMAND="$2"; shift 2 ;;
    --args) ARGS="$2"; shift 2 ;;
    --tty) TTY="$2"; shift 2 ;;
    --runtime) RUNTIME="$2"; shift 2 ;;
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
    --pod) POD="$2"; shift 2 ;;
    --container-user) CONTAINER_USER="$2"; shift 2 ;;
    --workdir) WORKDIR="$2"; shift 2 ;;
    --container-hostname) CONTAINER_HOSTNAME="$2"; shift 2 ;;
    --dns-server) DNS_SERVER="$2"; shift 2 ;;
    --dns-search) DNS_SEARCH="$2"; shift 2 ;;
    --cpu-pin) CPU_PIN="$2"; shift 2 ;;
    --cpu-weight) CPU_WEIGHT="$2"; shift 2 ;;
    --container-memory-reserve) CONTAINER_MEMORY_RESERVE="$2"; shift 2 ;;
    --swap) SWAP="$2"; shift 2 ;;
    --pids-limit) PIDS_LIMIT="$2"; shift 2 ;;
    --container-read-only) CONTAINER_READ_ONLY="$2"; shift 2 ;;
    --container-device) CONTAINER_DEVICE="$2"; shift 2 ;;
    --gpu) GPU="$2"; shift 2 ;;
    --cap-add) CAP_ADD="$2"; shift 2 ;;
    --cap-drop) CAP_DROP="$2"; shift 2 ;;
    --security-opt) SECURITY_OPT="$2"; shift 2 ;;
    --log-driver) LOG_DRIVER="$2"; shift 2 ;;
    --log-opt) LOG_OPT="$2"; shift 2 ;;
    --stop-signal) STOP_SIGNAL="$2"; shift 2 ;;
    --stop-timeout) STOP_TIMEOUT="$2"; shift 2 ;;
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
${TIME_LIMIT:+timeout ${TIME_LIMIT}} aoex vcft create container --container "${CONTAINER}" --image "${IMAGE}" --command "${COMMAND}" --args "${ARGS}" --tty "${TTY}" --runtime "${RUNTIME}" --cpus "${CPUS}" --memory "${MEMORY}" --volume "${VOLUME}" --network "${NETWORK}" --publish "${PUBLISH}" --env "${ENV}" --secret "${CONTAINER_SECRET}" --label "${LABEL}" --restart "${CONTAINER_RESTART}" --health-cmd "${HEALTH_CMD}" --health-interval "${HEALTH_INTERVAL}" --health-retries "${HEALTH_RETRIES}" --pod "${POD}" --user "${CONTAINER_USER}" --workdir "${WORKDIR}" --hostname "${CONTAINER_HOSTNAME}" --dns "${DNS_SERVER}" --dns-search "${DNS_SEARCH}" --cpu-pin "${CPU_PIN}" --cpu-weight "${CPU_WEIGHT}" --memory-reserve "${CONTAINER_MEMORY_RESERVE}" --swap "${SWAP}" --pids-limit "${PIDS_LIMIT}" --read-only "${CONTAINER_READ_ONLY}" --device "${CONTAINER_DEVICE}" --gpu "${GPU}" --cap-add "${CAP_ADD}" --cap-drop "${CAP_DROP}" --security-opt "${SECURITY_OPT}" --log-driver "${LOG_DRIVER}" --log-opt "${LOG_OPT}" --stop-signal "${STOP_SIGNAL}" --stop-timeout "${STOP_TIMEOUT}" --dry-run "${DRY_RUN}" --output "${OUTPUT}"

log "create container complete."
