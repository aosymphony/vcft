#!/usr/bin/env bash
# vcft-lat.sh — ONE STREAM of the vcft benchmark (vcft-bench.sh runs it as a phase's job): an
# operation repeated N times against the run's own container store, each one timed; prints the
# figures as KEY=VALUE lines (n, failed, p50_ms, p95_ms, mean_ms, max_ms, min_ms; pull: bytes).
#
#   vcft-lat.sh start-warm N IMAGE              `podman run --rm IMAGE true`, the image in the store
#   vcft-lat.sh start-cold N IMAGE SOURCE       the image removed first (untimed), then timed: its
#                                               load from SOURCE (oci-archive:FILE) or its pull
#                                               (a registry reference) and `podman run --rm … true`
#   vcft-lat.sh pull N REFERENCE                the image removed first (untimed), then `podman pull`
#   vcft-lat.sh exec N CONTAINER                `podman exec CONTAINER true`
#   vcft-lat.sh run1 NAME IMAGE                 one container started (`podman run -d … sleep`): its time
#
# The store: VCFT_ROOT, VCFT_RUNROOT (podman --root/--runroot: the run's own, never the account's);
# VCFT_AUTHFILE (a registry login of the run), VCFT_TLS_VERIFY (true|false); VCFT_ENGINE (podman).
set -uo pipefail
mode="${1:?mode}"; n="${2:?count}"; shift 2
pm() {
  local a=(--root "$VCFT_ROOT" --runroot "$VCFT_RUNROOT" --storage-driver overlay)
  "${VCFT_ENGINE:-podman}" "${a[@]}" "$@"
}
reg() { local a=(); [ -n "${VCFT_AUTHFILE:-}" ] && a+=(--authfile "$VCFT_AUTHFILE"); a+=(--tls-verify="${VCFT_TLS_VERIFY:-true}"); printf '%s\n' "${a[@]}"; }
ms_since() { echo $(( ($(date +%s%N) - $1) / 1000000 )); }
T=(); failed=0
for i in $(seq 1 "$n"); do
  case "$mode" in
    start-warm)
      t=$(date +%s%N); pm run --rm "$1" true >/dev/null || { failed=$((failed + 1)); continue; }; T+=("$(ms_since "$t")") ;;
    start-cold)
      pm rmi -f "$1" >/dev/null 2>&1
      t=$(date +%s%N)
      if [[ "$2" == oci-archive:* ]]; then
        pm load -q -i "${2#oci-archive:}" >/dev/null && pm run --rm "$1" true >/dev/null || { failed=$((failed + 1)); continue; }
      else
        mapfile -t R < <(reg)
        pm run --rm --pull always "${R[@]}" "$2" true >/dev/null || { failed=$((failed + 1)); continue; }
      fi
      T+=("$(ms_since "$t")") ;;
    pull)
      pm rmi -f "$1" >/dev/null 2>&1; mapfile -t R < <(reg)
      t=$(date +%s%N); pm pull -q "${R[@]}" "$1" >/dev/null || { failed=$((failed + 1)); continue; }; T+=("$(ms_since "$t")")
      echo "bytes=$(pm image inspect --format '{{.Size}}' "$1" 2>/dev/null | head -1)" ;;
    exec)
      t=$(date +%s%N); pm exec "$1" true >/dev/null || { failed=$((failed + 1)); continue; }; T+=("$(ms_since "$t")") ;;
    run1)
      t=$(date +%s%N); pm run -d --name "$1" "$2" sleep 86400 >/dev/null || { failed=1; break; }; T+=("$(ms_since "$t")"); break ;;
    *) echo "vcft-lat.sh: unknown mode $mode" >&2; exit 2 ;;
  esac
done
echo "n=${#T[@]}"; echo "failed=$failed"
if [ "${#T[@]}" -gt 0 ]; then
  printf '%s\n' "${T[@]}" | sort -n | awk '{ v[NR] = $1; s += $1 } END {
    p50 = v[int((NR + 1) / 2)]; i95 = int(NR * 0.95 + 0.999); if (i95 < 1) i95 = 1; if (i95 > NR) i95 = NR
    printf "p50_ms=%d\np95_ms=%d\nmean_ms=%.1f\nmin_ms=%d\nmax_ms=%d\n", p50, v[i95], s / NR, v[1], v[NR] }'
fi
[ "$failed" = 0 ]
