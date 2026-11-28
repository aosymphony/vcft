#!/usr/bin/env bash
# vcft-bench-test.sh — vcft-bench.sh on this host with a stand-in podman (fixtures/stand-in-podman.sh:
# images and containers as files in the run's store); no container runs, no node.
#
#   the usage, bash -n, bad arguments (exit 2); the dry run (every command, nothing written; the arti
#   login's token never on a command line); a run in the card's steps (preflight, quiet with the flag
#   file, measure, record into a bench store of its own, check, release): the record's metrics,
#   gates and environment, nothing of the run left; density failures gated; a refused arti login; a
#   hung exec (the watchdog stops it, exit 4, recorded HUNG); the quiet step refused while another
#   benchmark holds the flag (exit 75); an interrupted measure (TERM: the stream stopped).
# Exit 0 when every check held.
set -uo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
B="$HERE/vcft-bench.sh"
T="$(mktemp -d "${TMPDIR:-/tmp}/vcft-bench-test-XXXXXX")"
trap 'rm -rf "$T"' EXIT
fails=0; n=0
ok() { n=$((n + 1)); }
bad() { n=$((n + 1)); fails=$((fails + 1)); printf 'FAIL: %s\n' "$*" >&2; }
check() { local what="$1"; shift; if "$@"; then ok; else bad "$what"; fi; }
export STANDIN_LOG="$T/podman.log" STANDIN_PIDS="$T/standin.pids" STANDIN_HOME="$T" STANDIN_ACCOUNT_HAS=1 BENCH_VCFT_ENGINE="$HERE/fixtures/stand-in-podman.sh"
export AO_DATA="$T/data" AO_HOME="$T/home" XDG_RUNTIME_DIR="$T/xdg"
export BENCH_VCFT_REPEAT=3 BENCH_VCFT_PULLS=2 BENCH_VCFT_DENSITY=4 BENCH_VCFT_EXECS=3 BENCH_RELEASE=v0.0.1 BENCH_WATCH_POLL=1
export BENCH_VCFT_ARTI_IMAGE=127.0.0.1:17490/bench/library/alpine:3.20 BENCH_VCFT_ARTI_TOKEN_FILE="$T/read-token"
unset BENCH_SMOKE BENCH_LOCK_HELPER BENCH_QUIET_FLAG AO_BENCH_STORE AO_RESULTS BENCH_VARIANT BENCH_VCFT_SCENARIOS
mkdir -p "$AO_DATA" "$AO_HOME" "$XDG_RUNTIME_DIR"; printf 'arti-secret-token-123\n' >"$T/read-token"; chmod 600 "$T/read-token"
left() { find "$1" "$XDG_RUNTIME_DIR" -maxdepth 2 \( -name 'bench-*-*' -o -name 'aobench-*' \) 2>/dev/null | grep -v '/raw' | head -3; }
jq_() { python3 -I -c "import json,sys; d=json.load(open(sys.argv[1])); m={x['name']:x for x in d.get('metrics',[])}; print(eval(sys.argv[2]))" "$@"; }
# the stand-ins THIS test started that still sleep: the PIDs in $STANDIN_PIDS, alive, still `sleep`,
# with this test's own STANDIN_PIDS in their environment (a test run in parallel has its own)
sleeping() {
  local p e
  for p in $(cat "$STANDIN_PIDS" 2>/dev/null); do
    [ "$(cat "/proc/$p/comm" 2>/dev/null)" = sleep ] || continue
    e="$(tr '\0' '\n' <"/proc/$p/environ" 2>/dev/null)"
    grep -qxF "STANDIN_PIDS=$STANDIN_PIDS" <<<"$e" && echo "$p"
  done
  return 0
}

# ---- the usage, the syntax, bad arguments ---------------------------------------------------------
check "bash -n" bash -n "$B"
check "bash -n vcft-lat.sh" bash -n "$HERE/vcft-lat.sh"
out="$(bash "$B" --help 2>&1)"; check "--help names the scenarios" grep -q 'THE SCENARIOS' <<<"$out"
for a in "--scenarios boot" "--cold-from tape" "--density 0" "--repeat 0" "--record" "--image Bad!" "--execs x"; do
  rc=0; bash "$B" --dry-run $a --out "$T/x" >/dev/null 2>&1 || rc=$?
  check "bad arguments ($a) exit 2" test "$rc" = 2
done
rc=0; BENCH_VCFT_ARTI_IMAGE= bash "$B" --dry-run --cold-from arti --out "$T/x" >/dev/null 2>&1 || rc=$?
check "--cold-from arti without --arti-image exits 2" test "$rc" = 2

# ---- the dry run: every command, nothing written ----------------------------------------------------
rc=0; plan="$(bash "$B" --dry-run --name vcft --out "$T/dry" 2>/dev/null)" || rc=$?
check "the dry run exits 0" test "$rc" = 0
check "the dry run writes nothing" test ! -e "$T/dry"
for want in "vcft-lat.sh start-warm 3 docker.io/library/alpine:3.20" "vcft-lat.sh start-cold 3" "oci-archive:$T/dry/bench-" \
            "vcft-lat.sh pull 2 docker.io/library/alpine:3.20" "vcft-lat.sh pull 2 127.0.0.1:17490/bench/library/alpine:3.20" \
            "vcft-lat.sh run1 1 aobench-" "vcft-lat.sh exec 3 aobench-" "--password-stdin 127.0.0.1:17490 < $T/read-token" \
            "--gate vcft.start.warm.p50=max:1000" "--gate vcft.density.failed=max:0" "--gate vcft.pull.arti=min:10" "watchdog" \
            "--root $T/dry/bench-"; do
  check "the plan has: $want" grep -qF -- "$want" <<<"$plan"
done
check "the plan: four density streams" test "$(grep -c 'vcft-lat.sh run1 1' <<<"$plan")" = 4
check "the plan: the token itself never" test -z "$(grep -F 'arti-secret-token' <<<"$plan")"

# ---- a run in the card's steps ------------------------------------------------------------------------
O="$T/run1/bench"; S="$T/store"; mkdir -p "$S"
export AO_BENCH_STORE="$S" BENCH_QUIET_FLAG="$T/bench-running" BENCH_LOCK_HELPER=none
bash "$B" --preflight --out "$O" >"$T/pre.out" 2>&1; check "preflight exits 0 ($(tail -2 "$T/pre.out" | tr '\n' ' '))" test $? = 0
bash "$B" --quiet --out "$O" >"$T/quiet.out" 2>&1; check "quiet exits 0" test $? = 0
check "quiet: the flag is this run's" grep -q "vcft benchmark $(cat "$O/runid")" "$BENCH_QUIET_FLAG"
rc=0; bash "$B" --measure --out "$O" >"$T/measure.out" 2>&1 || rc=$?
check "measure exits 0 ($(tail -3 "$T/measure.out" | tr '\n' ' '))" test "$rc" = 0
check "status.tsv: vcft 0" grep -qx $'vcft\t0' "$O/status.tsv"
check "nothing of the run is left: $(left "$O")" test -z "$(left "$O")"
for ph in start.warm start.cold pull.upstream pull.arti density density.remove exec; do
  check "the phase $ph has its document" test -s "$O/raw/vcft-$ph.json"
done
check "the run's own store: every podman call names --root" test -z "$(grep -v -e '^--root ' -e '^save ' -e '^image exists' -e '^--version' -e '^info$' -e '^unshare' -e '^login' "$STANDIN_LOG")"
check "the arti login: on stdin, the run's authfile" grep -q -- "login --authfile $O/bench-.*-work/auth.json --tls-verify=false -u token --password-stdin 127.0.0.1:17490" "$STANDIN_LOG"
check "the token never on a command line" test -z "$(grep -F 'arti-secret-token' "$STANDIN_LOG")"
bash "$B" --record --name vcft --out "$O" >"$T/record.out" 2>&1; check "record exits 0 ($(tail -2 "$T/record.out" | tr '\n' ' '))" test $? = 0
f="$(ls "$S"/vcft/*.json 2>/dev/null | head -1)"
check "the record is in the bench store" test -n "$f"
if [ -n "$f" ]; then
  check "the record: kind bench, name vcft, family vcft, release" test "$(jq_ "$f" '(d["kind"],d["name"],d["family"],d["release"])')" = "('bench', 'vcft', 'vcft', 'v0.0.1')"
  check "vcft.start.warm.p50: ms, gated max 1000, met" test "$(jq_ "$f" '(m["vcft.start.warm.p50"]["unit"],m["vcft.start.warm.p50"]["threshold"],m["vcft.start.warm.p50"]["direction"],m["vcft.start.warm.p50"]["pass"])')" = "('ms', 1000.0, 'max', True)"
  check "vcft.start.cold.p50 and .p95 there" test "$(jq_ "$f" '(m["vcft.start.cold.p50"]["value"] is not None, m["vcft.start.cold.p95"]["unit"])')" = "(True, 'ms')"
  check "vcft.pull.upstream: MB/s, bytes" test "$(jq_ "$f" '(m["vcft.pull.upstream"]["unit"], m["vcft.pull.upstream"]["value"]>0, m["vcft.pull.upstream.bytes"]["value"])')" = "('MB/s', True, 8090000)"
  check "vcft.pull.arti: MB/s, gated min 10" test "$(jq_ "$f" '(m["vcft.pull.arti"]["unit"], m["vcft.pull.arti"]["direction"], m["vcft.pull.arti"]["threshold"])')" = "('MB/s', 'min', 10.0)"
  check "vcft.density: 4 containers, 0 failed, rss" test "$(jq_ "$f" '(m["vcft.density.containers"]["value"], m["vcft.density.failed"]["value"], m["vcft.density.failed"]["pass"], m["vcft.density.rss.mean"]["value"])')" = "(4, 0, True, 1500000)"
  check "vcft.density: s, gated max 120; .remove s" test "$(jq_ "$f" '(m["vcft.density"]["unit"], m["vcft.density"]["threshold"], m["vcft.density.remove"]["unit"])')" = "('s', 120.0, 's')"
  check "vcft.exec.p50: ms, gated max 500" test "$(jq_ "$f" '(m["vcft.exec.p50"]["unit"], m["vcft.exec.p50"]["threshold"])')" = "('ms', 500.0)"
  check "no GB/s metric (no phase moved bytes)" test "$(jq_ "$f" '[n for n in m if m[n]["unit"]=="GB/s"]')" = "[]"
  check "the environment: engine, image, arti, store driver" test "$(jq_ "$f" '(d["environment"]["vcft.engine"],d["environment"]["vcft.arti_image"],d["environment"]["vcft.storage_driver"],d["environment"]["vcft.image.bytes"])')" = "('podman version 0.0.0-standin', '127.0.0.1:17490/bench/library/alpine:3.20', 'overlay', 8090000)"
  check "the verdict passes" test "$(jq_ "$f" 'd["verdict"]["vcft"]["pass"]')" = True
fi
bash "$B" --check --out "$O" >"$T/check.out" 2>&1; check "check exits 0" test $? = 0
bash "$B" --release --out "$O" >"$T/release.out" 2>&1; check "release exits 0" test $? = 0
check "release: the flag is gone" test ! -e "$BENCH_QUIET_FLAG"

# ---- density failures: gated -------------------------------------------------------------------------------
O="$T/run2/bench"
STANDIN_FAIL_DENSITY=2 BENCH_VCFT_SCENARIOS=density bash "$B" --measure --out "$O" >"$T/m2.out" 2>&1
BENCH_VCFT_SCENARIOS=density bash "$B" --record --name vcft --results "$T/res2" --out "$O" >"$T/r2.out" 2>&1
check "density: 2 of 4 failed, the gate missed" test "$(jq_ "$O/summary.json" '(m["vcft.density.containers"]["value"], m["vcft.density.failed"]["value"], m["vcft.density.failed"]["pass"])')" = "(2, 2, False)"
rc=0; bash "$B" --check --out "$O" >"$T/c2.out" 2>&1 || rc=$?
check "density failures: check exits 1" test "$rc" = 1
check "density failures: nothing of the run is left: $(left "$O")" test -z "$(left "$O")"

# ---- a refused arti login ----------------------------------------------------------------------------------
rc=0; STANDIN_LOGIN_REFUSE=1 BENCH_VCFT_SCENARIOS=pull bash "$B" --measure --out "$T/run3/bench" >"$T/m3.out" 2>&1 || rc=$?
check "a refused arti login: exit 2, said" test "$rc" = 2 -a -n "$(grep 'login to arti' "$T/m3.out")"
rc=0; BENCH_VCFT_ARTI_TOKEN_FILE="$T/none" bash "$B" --preflight --out "$T/run3b/bench" >"$T/p3.out" 2>&1 || rc=$?
check "an unreadable token: preflight exits 3" test "$rc" = 3

# ---- a hung exec: the watchdog -------------------------------------------------------------------------
O="$T/run4/bench"; t0=$SECONDS
rc=0; STANDIN_HANG=exec BENCH_VCFT_LIMIT=3 BENCH_VCFT_SCENARIOS=exec bash "$B" --measure --out "$O" >"$T/m4.out" 2>&1 || rc=$?
check "a hung exec: measure exits 4 ($rc)" test "$rc" = 4
check "a hung exec: stopped at its limit (took $((SECONDS - t0)) s)" test $((SECONDS - t0)) -lt 40
check "a hung exec: raw/vcft.hung names exec" grep -q $'^exec\t' "$O/raw/vcft.hung"
check "a hung exec: nothing of the run is left: $(left "$O")" test -z "$(left "$O")"
check "a hung exec: no stand-in still sleeping" test -z "$(sleeping)"
BENCH_VCFT_SCENARIOS=exec bash "$B" --record --name vcft --results "$T/res4" --out "$O" >"$T/r4.out" 2>&1
rc=0; bash "$B" --check --out "$O" >"$T/c4.out" 2>&1 || rc=$?
check "a hung exec: check exits 1, HUNG named" test "$rc" = 1 -a -n "$(grep 'HUNG  exec' "$T/c4.out")"

# ---- the quiet step while another benchmark holds the flag ------------------------------------------------------
echo "ceph48 rerun — no builds" >"$BENCH_QUIET_FLAG"
rc=0; BENCH_LOCK_WAIT=1 BENCH_QUIET_POLL=1 BENCH_SMOKE=true bash "$B" --quiet --out "$T/run5/bench" >"$T/q5.out" 2>&1 || rc=$?
check "the flag held: a smoke run's quiet exits 75" test "$rc" = 75
rm -f "$BENCH_QUIET_FLAG"; unset BENCH_QUIET_FLAG

# ---- an interrupted measure: TERM ----------------------------------------------------------------------------------
O="$T/run6/bench"
STANDIN_HANG=exec BENCH_VCFT_LIMIT=120 BENCH_VCFT_SCENARIOS=exec bash "$B" --measure --out "$O" >"$T/m6.out" 2>&1 &
mp=$!
for _ in $(seq 60); do grep -q bench-vcft-pid "$O"/raw/job-exec.err 2>/dev/null && break; sleep 0.5; done
sleep 1; kill -TERM "$mp" 2>/dev/null; rc=0; wait "$mp" || rc=$?
check "an interrupted measure: exit 143 ($rc)" test "$rc" = 143
check "an interrupted measure: nothing of the run is left: $(left "$O")" test -z "$(left "$O")"
sleep 1
check "an interrupted measure: the stream was stopped" test -z "$(sleeping)"

if [ "$fails" = 0 ]; then echo "vcft-bench-test: every check held ($n)"; exit 0; fi
echo "vcft-bench-test: $fails of $n checks failed" >&2
exit 1
