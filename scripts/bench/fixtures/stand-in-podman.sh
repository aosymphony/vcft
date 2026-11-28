#!/usr/bin/env bash
# stand-in-podman.sh — a stand-in `podman` for vcft-bench-test.sh: the subset the vcft benchmark
# calls, against a state directory inside --root (images, containers as files); nothing runs.
# Every call is logged to $STANDIN_LOG.
#   STANDIN_HANG=exec|run       that verb never ends (the watchdog's case)
#   STANDIN_FAIL_DENSITY=K      every K-th detached run fails
#   STANDIN_LOGIN_REFUSE=1      a login is refused
set -uo pipefail
# a hung verb: its PID goes to $STANDIN_PIDS (the test's own file) before the sleep takes it over (exec),
# so the test finds its own stand-ins — never another test's sleeping ones
hang() { [ -n "${STANDIN_PIDS:-}" ] && echo "$BASHPID" >>"$STANDIN_PIDS"; exec sleep 100000; }
printf '%s\n' "$*" >>"${STANDIN_LOG:-/dev/null}"
root=""; while [ $# -gt 0 ]; do
  case "$1" in --root) root="$2"; shift 2 ;; --runroot|--storage-driver) shift 2 ;; *) break ;; esac
done
S="${root:-${STANDIN_HOME:-/tmp}/default-store}/standin"; mkdir -p "$S/images" "$S/containers" 2>/dev/null
img() { printf '%s' "$1" | tr '/:@' '___'; }
cmd="${1:-}"; shift || true
case "$cmd" in
  --version) echo "podman version 0.0.0-standin" ;;
  info) case "$*" in *GraphDriverName*) echo overlay ;; *CgroupManager*) echo systemd ;; *OCIRuntime*) echo crun ;; *) echo "host: standin" ;; esac ;;
  image)
    sub="$1"; shift
    case "$sub" in
      exists) [ -e "$S/images/$(img "${!#}")" ] || [ -n "${STANDIN_ACCOUNT_HAS:-}" -a -z "$root" ] ;;
      inspect) case "$*" in *Size*) echo 8090000 ;; *) echo sha256standin0000 ;; esac ;;
    esac ;;
  save) out=""; while [ $# -gt 0 ]; do [ "$1" = -o ] && out="$2"; shift; done; echo standin-archive >"$out" ;;
  load) touch "$S/images/$(img "${STANDIN_IMAGE:-docker.io/library/alpine:3.20}")"; echo "Loaded image" ;;
  pull) sleep 0.05; touch "$S/images/$(img "${!#}")"; echo sha256standin ;;
  rmi) touch "$S/images/x"; rm -f "$S/images/$(img "${!#}")" ;;
  login) cat >/dev/null; [ "${STANDIN_LOGIN_REFUSE:-0}" = 1 ] && { echo "login refused" >&2; exit 1; }; a=""; while [ $# -gt 0 ]; do [ "$1" = --authfile ] && a="$2"; shift; done; [ -n "$a" ] && echo '{"auths":{}}' >"$a"; echo "Login Succeeded!" ;;
  run)
    [ "${STANDIN_HANG:-}" = run ] && hang
    name=""; det=0; args=("$@")
    while [ $# -gt 0 ]; do case "$1" in --name) name="$2"; shift 2 ;; -d) det=1; shift ;; --rm|-q) shift ;; --pull|--authfile) shift 2 ;; --tls-verify=*) shift ;; *) break ;; esac; done
    image="$1"
    [ -e "$S/images/$(img "$image")" ] || touch "$S/images/$(img "$image")"   # a pull, as podman would
    if [ "$det" = 1 ]; then
      k="${name##*-d}"; [ -n "${STANDIN_FAIL_DENSITY:-}" ] && [[ "$k" =~ ^[0-9]+$ ]] && [ $((k % STANDIN_FAIL_DENSITY)) = 0 ] && { echo "standin: cannot start $name" >&2; exit 125; }
      echo running >"$S/containers/$name"; echo "standin-id-$name"
    fi ;;
  exec) [ "${STANDIN_HANG:-}" = exec ] && hang; [ -e "$S/containers/$1" ] || { echo "no container $1" >&2; exit 125; } ;;
  ps) ls "$S/containers" 2>/dev/null ;;
  rm) while [ $# -gt 0 ]; do case "$1" in -f|-t0) ;; *) rm -f "$S/containers/$1" ;; esac; shift; done ;;
  stats) for c in $(ls "$S/containers" 2>/dev/null); do echo "$c 1.5MB / 269.5GB"; done ;;
  unshare) shift 0; "$@" ;;
  *) echo "stand-in podman: not this: $cmd" >&2; exit 2 ;;
esac
