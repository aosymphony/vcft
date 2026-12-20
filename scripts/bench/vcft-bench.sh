#!/usr/bin/env bash
# vcft-bench.sh — THE VCFT BENCHMARK: how fast containers start, pull, pack densely and answer an
# exec on this host, with the container engine vcft manages (rootless podman), in a container store
# of the run's own. The card specs/bench/vcft.yaml drives it step by step; an operator can run it
# directly.
#
#   vcft-bench.sh [--out DIR] [--run-id ID] [--smoke] [--scenarios start,pull,density,exec]
#                 [--image REF] [--arti-image REF] [--store DIR] [--repeat N] [--pulls N]
#                 [--density N] [--execs N] [--name NAME [--results DIR] [--release REL] [--config LABEL]]
#   vcft-bench.sh … --dry-run      every command, nothing runs (the card's dry run: the plan)
#   vcft-bench.sh … --preflight    the read-only checks: the engine, the image, the space, leftovers
#   vcft-bench.sh … --quiet        the benchmark lock taken (a smoke run only waits until it is free)
#   vcft-bench.sh … --measure      the scenarios: the store made, every phase timed, removed again
#   vcft-bench.sh … --record --name NAME   the run's summary recorded as benchmark NAME (report.py)
#   vcft-bench.sh … --check        the thresholds of the run's summary
#   vcft-bench.sh … --release      the lock given back; anything of the run still there removed
#   vcft-bench.sh … --cleanup      only the removal (the run id from <out>/runid)
#   vcft-bench.sh --self-test      vcft-bench-test.sh's checks (a stand-in podman; no container runs)
#   vcft-bench.sh --store          where the bench store is here, and why (nothing runs)
#
# THE STORE OF THE RUN: every container and image of the run lives in a container store of its own
# (podman --root <store>/bench-<run id>-store --runroot $XDG_RUNTIME_DIR/aobench-<run id>-run): the
# account's own images and containers are never touched. The image is copied in from the account's
# store when it is there (podman save → an oci-archive of the run), else pulled once — untimed.
#
# THE SCENARIOS (--scenarios, BENCH_VCFT_SCENARIOS, default start,pull,density,exec):
#   start    a container started and gone (`podman run --rm IMAGE true`) --repeat times with the
#            image in the store (warm), and --repeat times with the image removed first (cold:
#            its load from the run's oci-archive — BENCH_VCFT_COLD_FROM archive — or its pull from
#            arti or upstream — arti | upstream — timed with the start)
#   pull     the image pulled --pulls times from upstream (--image) and, when it is given, through
#            arti (--arti-image, the node's read token from BENCH_VCFT_ARTI_TOKEN_FILE: a login of
#            the run, the token on podman's stdin only), removed between the pulls
#   density  --density containers started at once (`podman run -d … sleep`): the time until every
#            one runs, the slowest, the memory each holds (podman stats), then all removed (timed)
#   exec     `podman exec C true` --execs times into one running container
#
# THE METRICS (the phase documents raw/vcft-<phase>.json → report.py; the record's `metrics`):
#   vcft.start.warm.p50|p95|mean ms   the warm start's latency    vcft.start.cold.p50|p95 ms   the cold start's
#   vcft.pull.upstream MB/s           the image's bytes over the median pull; .p50 ms, .bytes
#   vcft.pull.arti MB/s               the same through arti; .p50 ms
#   vcft.density s                    every container running (the phase's wall time); .containers,
#                                     .failed count, .start.max s, .rss.mean bytes
#   vcft.density.remove s             every container of the density phase removed
#   vcft.exec.p50|p95 ms              an exec's latency
#
# THE THRESHOLDS (gated metrics; a smoke run reports them, never fails on them):
#   BENCH_MAX_MS_VCFT_START_WARM (1000)  vcft.start.warm.p50 ≤    BENCH_MAX_S_VCFT_DENSITY (120)  vcft.density ≤
#   BENCH_MAX_MS_VCFT_EXEC (500)         vcft.exec.p50 ≤          vcft.density.failed ≤ 0
#   BENCH_MIN_MBPS_VCFT_PULL_ARTI (10)   vcft.pull.arti ≥ (only when the arti pull ran)
# Each is a setting of vcft's configuration (group bench: vcft.bench.thresholds.*,
# $AO_HOME/config/vcft/bench.env); THE VARIANTS (vcft.bench.variants.*: vcft-smoke, vcft-full)
# set several knobs at once.
#
# WHAT IT MAKES AND REMOVES (every name carries the run id): <store>/bench-<run id>-store (the
# container store), $XDG_RUNTIME_DIR/aobench-<run id>-run, <out>/bench-<run id>-work (the archive,
# the login), the containers aobench-<run id>-*. The cleanup trap removes exactly these on every
# way out (the store through `podman unshare`, its files belong to the account's sub-ids).
#
# THE WATCHDOG, THE LOCK, THE RECORD: the frame's (op/bnch scripts/nodes phase.sh): a phase still
# running BENCH_VCFT_LIMIT seconds after its start (1800; smoke 300) is stopped and recorded as hung
# (exit 4); a recorded run holds the estate's benchmark lock; the record goes into the bench store
# (vcft/), registered as the run's result of kind metric.
#
# THE FRAMEWORK: lib.sh, phase.sh, report.py and remote-facts.sh of the family bnch (BENCH_LIB, else
# $AO_HOME/bnch/scripts/nodes, else ../../../bnch/scripts/nodes from this script — the fleet's op/bnch
# beside the checkout and the installed subtree alike).
#
# Every knob also comes from the card's variables (the environment): BENCH_VCFT_SCENARIOS,
# BENCH_VCFT_IMAGE, BENCH_VCFT_ARTI_IMAGE, BENCH_VCFT_ARTI_TOKEN_FILE, BENCH_VCFT_ARTI_USER,
# BENCH_VCFT_ARTI_TLS_VERIFY, BENCH_VCFT_COLD_FROM, BENCH_VCFT_STORE, BENCH_VCFT_REPEAT,
# BENCH_VCFT_PULLS, BENCH_VCFT_DENSITY, BENCH_VCFT_EXECS, BENCH_VCFT_LIMIT, BENCH_VCFT_ENGINE,
# BENCH_SMOKE, BENCH_RESULTS, BENCH_RELEASE, BENCH_CONFIG; a flag wins.
#
# Exit: 0 every threshold met · 1 a threshold missed · 2 a phase failed · 3 a prerequisite missing ·
# 4 a phase hung · 75 the benchmark lock is held by another run.
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$HERE/../.." && pwd)"
_lib() {
  local d
  for d in "${BENCH_LIB:-}" "${AO_HOME:+$AO_HOME/bnch/scripts/nodes}" "$REPO_ROOT/../bnch/scripts/nodes" \
           "${AO_HOME:-/appl/ao}/bnch/scripts/nodes"; do
    [ -n "$d" ] && [ -f "$d/lib.sh" ] && [ -f "$d/phase.sh" ] && [ -f "$d/report.py" ] && { (cd "$d" && pwd); return 0; }
  done
  return 1
}
if [ "${1:-}" = --self-test ]; then exec bash "$HERE/vcft-bench-test.sh"; fi
BENCH_LIB="$(_lib)" || { printf 'MISSING: the benchmark framework (lib.sh, phase.sh, report.py) — set BENCH_LIB, or install the family bnch with its node scripts (aoex install --family bnch; aoex install --family bnch --category host --component bench)\n' >&2; exit 3; }
export BENCH_CATALOGUES="${BENCH_CATALOGUES:-$REPO_ROOT/specs/configs/settings.yaml}"
. "$BENCH_LIB/lib.sh"
. "$BENCH_LIB/phase.sh"
if declare -F bench_variant_for >/dev/null; then bench_variant_for vcft; fi
usage() { sed -n '2,79p' "$0" | sed 's/^# \{0,1\}//'; }
if [ "${1:-}" = --store ]; then bench_store; printf '%s\t%s\n' "$BENCH_STORE" "$BENCH_STORE_KIND"; exit 0; fi

# ---- the knobs: the card's variables, then the flags -------------------------------------------
SCENARIOS="${BENCH_VCFT_SCENARIOS:-start,pull,density,exec}"
IMAGE="${BENCH_VCFT_IMAGE:-docker.io/library/alpine:3.20}"; ARTI_IMAGE="${BENCH_VCFT_ARTI_IMAGE:-}"
ARTI_TOKEN_FILE="${BENCH_VCFT_ARTI_TOKEN_FILE:-${AO_HOME:-/app/aoadm}/config/arti/read-token}"
ARTI_USER="${BENCH_VCFT_ARTI_USER:-token}"; ARTI_TLS="${BENCH_VCFT_ARTI_TLS_VERIFY:-false}"
COLD_FROM="${BENCH_VCFT_COLD_FROM:-archive}"; STORE_BASE="${BENCH_VCFT_STORE:-}"
REPEAT="${BENCH_VCFT_REPEAT:-20}"; PULLS="${BENCH_VCFT_PULLS:-3}"; DENSITY="${BENCH_VCFT_DENSITY:-50}"; EXECS="${BENCH_VCFT_EXECS:-20}"
LIMIT="${BENCH_VCFT_LIMIT:-1800}"; ENGINE="${BENCH_VCFT_ENGINE:-podman}"
MAX_WARM="${BENCH_MAX_MS_VCFT_START_WARM:-1000}"; MAX_EXEC="${BENCH_MAX_MS_VCFT_EXEC:-500}"
MAX_DENSITY_S="${BENCH_MAX_S_VCFT_DENSITY:-120}"; MIN_ARTI="${BENCH_MIN_MBPS_VCFT_PULL_ARTI:-10}"
LOCK_WAIT="${BENCH_LOCK_WAIT:-3600}"; QUIET_FLAG="${BENCH_QUIET_FLAG:-}"
SMOKE=0; [ "${BENCH_SMOKE:-false}" = true ] && SMOKE=1
MODE=all; NAME=""; RESULTS="${BENCH_RESULTS:-}"; RELEASE="${BENCH_RELEASE:-}"; CONFIG="${BENCH_CONFIG:-}"
parse_common "$@"
set -- ${REST[@]+"${REST[@]}"}
while [ $# -gt 0 ]; do
  case "$1" in
    --measure|--check|--record|--quiet|--release|--cleanup) MODE="${1#--}"; shift; continue ;;
    --smoke) SMOKE=1; shift; continue ;;
  esac
  [ $# -ge 2 ] || die "unknown or incomplete flag: $1"
  case "$1" in
    --scenarios) SCENARIOS="$2" ;; --image) IMAGE="$2" ;; --arti-image) ARTI_IMAGE="$2" ;; --store) STORE_BASE="$2" ;;
    --repeat) REPEAT="$2" ;; --pulls) PULLS="$2" ;; --density) DENSITY="$2" ;; --execs) EXECS="$2" ;;
    --cold-from) COLD_FROM="$2" ;; --limit) LIMIT="$2" ;;
    --name) NAME="$2" ;; --results) RESULTS="$2" ;; --release) RELEASE="$2" ;; --config) CONFIG="$2" ;;
    *) die "unknown flag: $1" ;;
  esac
  shift 2
done
[ "$PREFLIGHT" = 1 ] && [ "$MODE" = all ] && MODE=preflight
NODES_CSV=local; ADDRS_CSV=127.0.0.1   # the containers run on this host
if [ "$SMOKE" = 1 ]; then REPEAT=3; PULLS=1; DENSITY=5; EXECS=3; LIMIT="${BENCH_VCFT_LIMIT_SMOKE:-300}"; fi
IFS=, read -r -a SCEN <<<"$SCENARIOS"
for s in "${SCEN[@]}"; do [[ "$s" =~ ^(start|pull|density|exec)$ ]] || die "unknown scenario: $s (start, pull, density, exec)"; done
has() { [[ ",$SCENARIOS," == *",$1,"* ]]; }
[[ "$COLD_FROM" =~ ^(archive|arti|upstream)$ ]] || die "--cold-from archive | arti | upstream"
[ "$COLD_FROM" != arti ] || [ -n "$ARTI_IMAGE" ] || die "--cold-from arti needs --arti-image (the image's reference through arti)"
[[ "$ARTI_TLS" =~ ^(true|false)$ ]] || die "BENCH_VCFT_ARTI_TLS_VERIFY: true | false"
for v in REPEAT PULLS DENSITY EXECS LIMIT LOCK_WAIT MAX_WARM MAX_EXEC MAX_DENSITY_S; do
  [[ "${!v}" =~ ^[0-9]+$ ]] || die "$v must be a whole number: ${!v}"
done
[[ "$MIN_ARTI" =~ ^[0-9]+(\.[0-9]+)?$ ]] || die "MIN_ARTI must be a number: $MIN_ARTI"
[ "$REPEAT" -ge 1 ] && [ "$PULLS" -ge 1 ] && [ "$EXECS" -ge 1 ] || die "--repeat, --pulls, --execs: at least 1"
[ "$DENSITY" -ge 1 ] && [ "$DENSITY" -le 2000 ] || die "--density 1 … 2000"
[[ "$IMAGE" =~ ^[a-z0-9][a-z0-9._:/@-]+$ ]] || die "--image: an image reference (docker.io/library/alpine:3.20)"
[ -z "$ARTI_IMAGE" ] || [[ "$ARTI_IMAGE" =~ ^[a-z0-9][a-z0-9._:/@-]+$ ]] || die "--arti-image: an image reference (127.0.0.1:7490/<repo>/<image>:<tag>)"
[ -z "$NAME" ] || [[ "$NAME" =~ ^[a-z0-9][a-z0-9-]{0,40}$ ]] || die "--name: lowercase letters, digits, '-'"
[ "$MODE" != record ] || [ -n "$NAME" ] || die "--record needs --name NAME"
if [ -z "$RUNID" ] && [ -n "$OUT" ] && [ -s "$OUT/runid" ]; then RUNID="$(cat "$OUT/runid")"; fi
setup_common vcft
[ "$DRY" = 1 ] || [ -s "$OUT/runid" ] || printf '%s\n' "$RUNID" >"$OUT/runid"
HOSTNODE="$(hostname -s 2>/dev/null || echo local)"

# ---- the run's objects, every one named by the run id -------------------------------------------
STORE="${STORE_BASE:-$OUT}/bench-$RUNID-store"
RUNROOT="${XDG_RUNTIME_DIR:-/tmp}/aobench-$RUNID-run"
WORK="$OUT/bench-$RUNID-work"; ARCHIVE="$WORK/image.tar"; AUTH="$WORK/auth.json"
LAT="$HERE/vcft-lat.sh"
export VCFT_ROOT="$STORE" VCFT_RUNROOT="$RUNROOT" VCFT_ENGINE="$ENGINE"
pm() { "$ENGINE" --root "$STORE" --runroot "$RUNROOT" --storage-driver overlay "$@"; }
pmr() { if [ "$DRY" = 1 ]; then plan "$ENGINE --root $STORE --runroot $RUNROOT $(q "$@")"; else pm "$@"; fi; }
CNAME="aobench-$RUNID"

_rm_named() {
  case "$1" in */bench-"$RUNID"-*|*/aobench-"$RUNID"-*) ;; *) warn "not removed (not a name of this run): $1"; return 0 ;; esac
  [ -e "$1" ] || return 0
  if [ "$DRY" = 1 ]; then plan "rm -rf $(q "$1")"; return 0; fi
  "$ENGINE" unshare rm -rf --one-file-system "$1" 2>/dev/null || rm -rf --one-file-system "$1" 2>/dev/null \
    || warn "could not remove $1 — remove it by hand: podman unshare rm -rf $(q "$1")"
}
cleanup() {
  local c
  if [ "$DRY" = 1 ]; then plan "cleanup: podman rm -f -t0 the run's containers ($CNAME-*); rm -rf $STORE $RUNROOT $WORK"; return 0; fi
  phase_stop_jobs
  if [ -d "$STORE" ]; then
    for c in $(pm ps -a --format '{{.Names}}' 2>/dev/null | grep "^$CNAME-" || true); do pm rm -f -t0 "$c" >/dev/null 2>&1 || warn "container $c not removed"; done
  fi
  _rm_named "$STORE"; _rm_named "$RUNROOT"; _rm_named "$WORK"
  return 0
}

# ---- the image into the run's store (untimed) -----------------------------------------------------
seed_image() {
  run_local mkdir -p "$STORE" "$WORK"
  if [ "$DRY" = 1 ]; then
    plan "$ENGINE save --format oci-archive -o $ARCHIVE $IMAGE   # from the account's store when it holds it, else $ENGINE --root $STORE pull $IMAGE first"
    pmr load -q -i "$ARCHIVE"; return 0
  fi
  chmod 700 "$WORK"
  if "$ENGINE" image exists "$IMAGE" 2>/dev/null; then
    "$ENGINE" save -q --format oci-archive -o "$ARCHIVE" "$IMAGE" || die "the image $IMAGE could not be saved from the account's store"
  else
    pm pull -q "$IMAGE" >/dev/null || missing "the image $IMAGE cannot be pulled ($ENGINE pull $IMAGE)"
    pm save -q --format oci-archive -o "$ARCHIVE" "$IMAGE" || die "the image $IMAGE could not be saved"
  fi
  pm load -q -i "$ARCHIVE" >/dev/null || die "the image could not be loaded into the run's store"
  tunable image.bytes "$(pm image inspect --format '{{.Size}}' "$IMAGE" 2>/dev/null | head -1)"
  tunable image.id "$(pm image inspect --format '{{.Id}}' "$IMAGE" 2>/dev/null | head -1 | cut -c1-12)"
}
arti_login() {   # the run's own login to arti: the token from its file on podman's stdin, never an argument
  [ -n "$ARTI_IMAGE" ] || return 0
  local reg="${ARTI_IMAGE%%/*}"
  if [ "$DRY" = 1 ]; then plan "$ENGINE login --authfile $AUTH --tls-verify=$ARTI_TLS -u $ARTI_USER --password-stdin $reg < $ARTI_TOKEN_FILE   # the run's login (the token never on a command line)"; return 0; fi
  [ -r "$ARTI_TOKEN_FILE" ] || missing "arti's read token $ARTI_TOKEN_FILE is not readable for $(id -un) (BENCH_VCFT_ARTI_TOKEN_FILE; fleet/nodes/install/arti-node.sh token)"
  ( umask 077; sed -n 1p "$ARTI_TOKEN_FILE" | "$ENGINE" login --authfile "$AUTH" --tls-verify="$ARTI_TLS" -u "$ARTI_USER" --password-stdin "$reg" >/dev/null ) \
    || die "the login to arti ($reg) with the read token of $ARTI_TOKEN_FILE was refused"
}

# ---- the scenarios -------------------------------------------------------------------------------
lat_metrics() {   # lat_metrics JOB: the latency figures of a stream as phase_record metric words
  local k
  for k in p50 p95 mean max; do printf 'metric:%s=%s:ms\n' "$k" "$(phase_value "$1" "${k}_ms")"; done
  printf 'metric:failed=%s:count\n' "$(phase_value "$1" failed)"
}
scenario_start() {
  local src m=()
  phase_job start-warm -- bash "$LAT" start-warm "$REPEAT" "$IMAGE"
  phase_run start.warm
  mapfile -t m < <(lat_metrics start-warm)
  phase_record start.warm start 1 "${m[@]}"
  phase_note; phase_stop_if_hung
  case "$COLD_FROM" in archive) src="oci-archive:$ARCHIVE" ;; arti) src="$ARTI_IMAGE" ;; upstream) src="$IMAGE" ;; esac
  if [ "$COLD_FROM" = arti ]; then
    phase_job start-cold VCFT_AUTHFILE="$AUTH" VCFT_TLS_VERIFY="$ARTI_TLS" -- bash "$LAT" start-cold "$REPEAT" "$ARTI_IMAGE" "$src"
  else
    phase_job start-cold -- bash "$LAT" start-cold "$REPEAT" "$IMAGE" "$src"
  fi
  phase_run start.cold
  mapfile -t m < <(lat_metrics start-cold)
  phase_record start.cold start 0 "${m[@]}"
  phase_note; phase_stop_if_hung
  # the image back in the store for the scenarios after this one
  [ "$DRY" = 1 ] || pm image exists "$IMAGE" || pm load -q -i "$ARCHIVE" >/dev/null || die "the image could not be loaded again"
}
pull_one() {   # pull_one SOURCE REFERENCE [KEY=VALUE…]
  local s="$1" ref="$2" b p; shift 2
  phase_job "pull-$s" "$@" -- bash "$LAT" pull "$PULLS" "$ref"
  phase_run "pull.$s"
  b="$(phase_value "pull-$s" bytes)"; p="$(phase_value "pull-$s" p50_ms)"
  local mbps=""; [ -n "$b" ] && [ -n "$p" ] && [ "$p" -gt 0 ] && mbps="$(awk -v b="$b" -v p="$p" 'BEGIN { printf "%.2f", b / 1e6 / (p / 1000) }')"
  phase_record "pull.$s" pull "$([ "$s" = arti ] && echo 1 || echo 0)" "metric:=$mbps:MB/s" "metric:p50=$p:ms" \
    "metric:p95=$(phase_value "pull-$s" p95_ms):ms" "metric:bytes=$b:bytes" "metric:failed=$(phase_value "pull-$s" failed):count"
  phase_note; phase_stop_if_hung
}
scenario_pull() {
  pull_one upstream "$IMAGE"
  if [ -n "$ARTI_IMAGE" ]; then
    pull_one arti "$ARTI_IMAGE" VCFT_AUTHFILE="$AUTH" VCFT_TLS_VERIFY="$ARTI_TLS"
  else
    say "pull: no --arti-image (BENCH_VCFT_ARTI_IMAGE) — the pull through arti is left out"
  fi
  [ "$DRY" = 1 ] || pm image exists "$IMAGE" || pm load -q -i "$ARCHIVE" >/dev/null || die "the image could not be loaded again"
}
scenario_density() {
  local i ok=0 slow=0 t rss n
  for i in $(seq 1 "$DENSITY"); do phase_job "density-$i" -- bash "$LAT" run1 1 "$CNAME-d$i" "$IMAGE"; done
  phase_run density
  if [ "$DRY" = 0 ]; then
    for i in $(seq 1 "$DENSITY"); do
      [ "$(phase_value "density-$i" n)" = 1 ] && ok=$((ok + 1))
      t="$(phase_value "density-$i" max_ms)"; [ -n "$t" ] && [ "$t" -gt "$slow" ] && slow="$t"
    done
    # the memory each container holds once all run (podman stats: the cgroup's usage)
    rss="$(pm stats --no-stream --format '{{.Name}} {{.MemUsage}}' 2>/dev/null | awk -v p="$CNAME-d" '
      index($1, p) == 1 { v = $2; u = v; gsub(/[0-9.]/, "", u); gsub(/[^0-9.]/, "", v)
        m = (u ~ /^k/ || u ~ /^K/) ? 1e3 : (u ~ /^M/) ? 1e6 : (u ~ /^G/) ? 1e9 : 1; s += v * m; c++ }
      END { if (c) printf "%d", s / c }')"
  fi
  phase_record density density 0 "metric:=$(awk -v a="$T0" -v b="$T1" 'BEGIN { printf "%.3f", b - a }'):s" \
    "metric:containers=$ok:count" "metric:failed=$((DENSITY - ok)):count" \
    "metric:start.max=$(awk -v s="$slow" 'BEGIN { printf "%.3f", s / 1000 }'):s" "metric:rss.mean=${rss:-}:bytes"
  phase_note; phase_stop_if_hung
  n="$(for i in $(seq 1 "$DENSITY"); do printf '%s ' "$CNAME-d$i"; done)"
  phase_job density-remove -- "$ENGINE" --root "$STORE" --runroot "$RUNROOT" --storage-driver overlay rm -f -t0 $n
  phase_run density.remove
  phase_record density.remove density 0 "metric:=$(awk -v a="$T0" -v b="$T1" 'BEGIN { printf "%.3f", b - a }'):s"
  phase_note; phase_stop_if_hung
}
scenario_exec() {
  local m=()
  pmr run -d --name "$CNAME-exec" "$IMAGE" sleep 86400 >/dev/null || { warn "the exec container did not start"; FAILED=1; return 0; }
  phase_job exec -- bash "$LAT" exec "$EXECS" "$CNAME-exec"
  phase_run exec
  mapfile -t m < <(lat_metrics exec)
  phase_record exec exec 1 "${m[@]}"
  phase_note; phase_stop_if_hung
  [ "$DRY" = 1 ] || pm rm -f -t0 "$CNAME-exec" >/dev/null 2>&1 || true
}

# ---- the read-only preflight ---------------------------------------------------------------------
existing_parent() { local d="$1"; while [ ! -d "$d" ] && [ "$d" != / ]; do d="$(dirname "$d")"; done; printf '%s\n' "$d"; }
preflight() {
  local d avail
  say "vcft preflight (read-only): scenarios $SCENARIOS, image $IMAGE$([ -n "$ARTI_IMAGE" ] && echo ", through arti $ARTI_IMAGE"), store in ${STORE_BASE:-$OUT}"
  command -v "$ENGINE" >/dev/null || missing "$ENGINE (dnf install -y podman)"
  plan "command -v $ENGINE; $ENGINE info (rootless: the account's sub-ids)"
  [ "$DRY" = 1 ] || "$ENGINE" info >/dev/null 2>&1 || missing "$ENGINE info fails for $(id -un) — rootless podman needs the account's sub-ids (/etc/subuid, /etc/subgid)"
  if [ -n "$ARTI_IMAGE" ] && [ "$DRY" = 0 ]; then
    [ -r "$ARTI_TOKEN_FILE" ] || missing "arti's read token $ARTI_TOKEN_FILE is not readable for $(id -un) (BENCH_VCFT_ARTI_TOKEN_FILE)"
  fi
  d="$(existing_parent "${STORE_BASE:-$OUT}")"
  if [ "$DRY" = 1 ]; then plan "df -B1 --output=avail $(q "$d")   # must hold 2 GiB (the store of the run)"; return 0; fi
  [ -w "$d" ] || die "$d is not writable for $(id -un) (the store of the run)"
  avail="$(df -B1 --output=avail "$d" | tail -1 | tr -d ' ')"
  [ "$avail" -ge $((2 * 1024 ** 3)) ] || die "$d has $((avail / 1024 ** 2)) MiB free; the store of the run needs 2 GiB"
  for d in "${STORE_BASE:-$OUT}"/bench-*-store "${XDG_RUNTIME_DIR:-/tmp}"/aobench-*-run; do [ -e "$d" ] && warn "a leftover of an earlier run (not touched): $d"; done
  return 0
}

environment() {
  local v
  v="$( [ "$DRY" = 1 ] || "$ENGINE" --version 2>/dev/null | head -1)"; tunable engine "${v:-$ENGINE}"
  tunable image "$IMAGE"; tunable arti_image "${ARTI_IMAGE:-none}"; tunable cold_from "$COLD_FROM"
  tunable repeat "$REPEAT"; tunable pulls "$PULLS"; tunable density "$DENSITY"; tunable execs "$EXECS"
  if [ "$DRY" = 0 ]; then
    run_local mkdir -p "$STORE"
    tunable storage_driver "$(pm info --format '{{.Store.GraphDriverName}}' 2>/dev/null || echo unknown)"
    tunable cgroup_manager "$(pm info --format '{{.Host.CgroupManager}}' 2>/dev/null || echo unknown)"
    tunable runtime "$(pm info --format '{{.Host.OCIRuntime.Name}}' 2>/dev/null || echo unknown)"
    tunable fs.store "$(stat -f -c %T "$(existing_parent "${STORE_BASE:-$OUT}")" 2>/dev/null || echo unknown)"
  fi
  FACTS_ARGS=("$(existing_parent "${STORE_BASE:-$OUT}")")
  facts
  [ "$DRY" = 1 ] || mv -f "$RAW/facts-vcft-local.txt" "$RAW/facts-vcft-$HOSTNODE.txt" 2>/dev/null || true
}

# ---- the record and the check (the frame) ----------------------------------------------------------
GATES=(--gate "vcft.start.warm.p50=max:$MAX_WARM" --gate "vcft.exec.p50=max:$MAX_EXEC"
       --gate "vcft.density=max:$MAX_DENSITY_S" --gate "vcft.density.failed=max:0" --gate "vcft.pull.arti=min:$MIN_ARTI")
config_label() {
  printf '%s%s%s image=%s repeat=%s density=%s cold=%s%s' "$([ "$SMOKE" = 1 ] && echo 'smoke ')" "${BENCH_VARIANT:+variant=$BENCH_VARIANT }" \
    "$SCENARIOS" "$IMAGE" "$REPEAT" "$DENSITY" "$COLD_FROM" "$([ -n "$ARTI_IMAGE" ] && echo ' arti')"
}
record() {
  local v n
  PARAMS=()
  for v in BENCH_VCFT_SCENARIOS:SCENARIOS BENCH_VCFT_IMAGE:IMAGE BENCH_VCFT_ARTI_IMAGE:ARTI_IMAGE BENCH_VCFT_COLD_FROM:COLD_FROM \
           BENCH_VCFT_REPEAT:REPEAT BENCH_VCFT_PULLS:PULLS BENCH_VCFT_DENSITY:DENSITY BENCH_VCFT_EXECS:EXECS BENCH_VCFT_LIMIT:LIMIT \
           BENCH_MAX_MS_VCFT_START_WARM:MAX_WARM BENCH_MAX_MS_VCFT_EXEC:MAX_EXEC BENCH_MAX_S_VCFT_DENSITY:MAX_DENSITY_S \
           BENCH_MIN_MBPS_VCFT_PULL_ARTI:MIN_ARTI; do
    n="${v#*:}"; PARAMS+=(--param "${v%%:*}=${!n}")
  done
  PARAMS+=(--param "BENCH_SMOKE=$([ "$SMOKE" = 1 ] && echo true || echo false)")
  [ -n "${BENCH_VARIANT:-}" ] && PARAMS+=(--param "BENCH_VARIANT=$BENCH_VARIANT")
  KEEP=1; [ -n "$NAME" ] || { NAME=vcft; KEEP=0; }
  bench_record "$NAME" "${CONFIG:-$(config_label)}"
}

measure() {
  [ "$SMOKE" = 1 ] && say "SMOKE: the plumbing only — $REPEAT starts, $PULLS pull, $DENSITY containers, $EXECS execs; nothing is recorded, nothing gated"
  [ "$DRY" = 1 ] && printf '# vcft measure — run %s, scenarios %s, image %s, store %s\n' "$RUNID" "$SCENARIOS" "$IMAGE" "$STORE" >&3
  rm -f "$RAW/vcft.manifest" "$RAW/vcft.hung" "$RAW/tunables-vcft.txt" 2>/dev/null || true
  [ "$DRY" = 1 ] || printf 'vcft\t2\n' >"$OUT/status.tsv"
  arm_cleanup
  environment
  seed_image
  arti_login
  if has start; then scenario_start; fi
  if has pull; then scenario_pull; fi
  if has density; then scenario_density; fi
  if has exec; then scenario_exec; fi
  [ "$DRY" = 1 ] || printf 'vcft\t%s\n' "$([ "$FAILED" = 1 ] && echo 2 || echo 0)" >"$OUT/status.tsv"
  [ "$FAILED" = 0 ] || return 2
}

case "$MODE" in
  preflight) preflight; [ "$DRY" = 1 ] || say "vcft preflight OK"; exit 0 ;;
  quiet) bench_quiet "vcft benchmark"; exit 0 ;;
  release) bench_release; cleanup; exit 0 ;;
  cleanup) cleanup; exit 0 ;;
  record) record; exit $? ;;
  check) bench_check; exit $? ;;
  measure) rc=0; measure || rc=$?; exit "$rc" ;;
esac
[ "$DRY" = 1 ] && printf '# vcft benchmark — run %s: preflight, quiet, measure, record, check, release\n' "$RUNID" >&3
preflight
bench_quiet "vcft benchmark"
trap 'bench_release' EXIT
rc=0; ( measure ) || rc=$?
case "$rc" in 3|4|75) exit "$rc" ;; esac
record || exit 2
[ "$DRY" = 1 ] && { bench_check; exit 0; }
[ "$rc" = 0 ] || exit "$rc"
bench_check >/dev/null || exit 1
exit 0
