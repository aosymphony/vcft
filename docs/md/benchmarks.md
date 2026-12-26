---
kind: test
topic: benchmarks
---

# VCFT benchmark

*How fast containers start, pull, pack densely and answer an exec, measured over time on real hardware: the benchmark `vcft`, a card vcft contributes to the estate's benchmarks. What a benchmark is, the bench store and the Benchmarks window: op/bnch [`benchmarks.md`](../../../bnch/docs/md/benchmarks.md); the frame's scripts (`lib.sh`, `phase.sh`, `report.py`): op/bnch [`benchmark-scripts.md`](../../../bnch/docs/md/benchmark-scripts.md).*

## Contents

- [What it measures](#what-it-measures)
- [The store of the run](#the-store-of-the-run)
- [The card and its steps](#the-card-and-its-steps)
- [The parameters](#the-parameters)
- [The metrics](#the-metrics)
- [The thresholds](#the-thresholds)
- [What it makes and removes](#what-it-makes-and-removes)
- [The watchdog and the benchmark lock](#the-watchdog-and-the-benchmark-lock)
- [The record and the Benchmarks window](#the-record-and-the-benchmarks-window)
- [The smoke run and the tests](#the-smoke-run-and-the-tests)
- [How to run](#how-to-run)
- [A real run on the nodes](#a-real-run-on-the-nodes)

## What it measures

| Scenario | What runs | What is measured |
|---|---|---|
| `start` | `podman run --rm IMAGE true` `BENCH_VCFT_REPEAT` times with the image in the store (warm), then as often with the image removed first (cold: loaded from the run's oci-archive, or pulled from arti or upstream — `BENCH_VCFT_COLD_FROM` — inside the timed start) | each start's latency: p50, p95, mean, max (ms); the failures |
| `pull` | `podman pull` of the image `BENCH_VCFT_PULLS` times from upstream (`BENCH_VCFT_IMAGE`) and, when it is given, through arti (`BENCH_VCFT_ARTI_IMAGE`), removed between the pulls | MB/s (the image's bytes over the median pull), the pull's p50 and p95 (ms), the image's bytes, the failures |
| `density` | `BENCH_VCFT_DENSITY` containers started at once (`podman run -d … sleep`), then all removed | the time until every one runs (s), the slowest start (s), the failures, the memory each holds (podman stats); the removal's time (s) |
| `exec` | `podman exec C true` `BENCH_VCFT_EXECS` times into one running container | each exec's latency: p50, p95, mean, max (ms) |

- The default scenarios are all four; the pull through arti runs when `BENCH_VCFT_ARTI_IMAGE` names the image there.
- A latency is one call's wall time, measured around it by the stream (`scripts/bench/vcft-lat.sh`); the phase's own values are the figures over the repeats.
- A pull's MB/s is 10^6 bytes per second over the median pull; the image's bytes are podman's (`image inspect .Size`).

## The store of the run

- Every container and image of the run lives in a container store of its own: `podman --root <store>/bench-<run id>-store --runroot $XDG_RUNTIME_DIR/aobench-<run id>-run --storage-driver overlay` — the account's own images and containers are never touched (a cold start removes the image from the run's store, never from the account's).
- The image comes in untimed: saved from the account's store into the run's oci-archive when the account holds it (no network), else pulled once into the run's store.
- The pull through arti logs in to arti with the read token of `BENCH_VCFT_ARTI_TOKEN_FILE` (default `$AO_HOME/config/arti/read-token`, the node's token of `fleet/nodes/install/arti-node.sh token`): the file's first line goes to `podman login --password-stdin` into the run's own authfile (0600, in the run's work directory) — the token is never on a command line; the authfile goes with the cleanup.
- arti on the node's loopback speaks plain HTTP (`BENCH_VCFT_ARTI_TLS_VERIFY=false`); behind a TLS proxy set it `true`.

## The card and its steps

The card is `specs/bench/vcft.yaml`; its steps call `scripts/bench/vcft-bench.sh`, one mode each:

| Step | Mode | What | On a dry run |
|---|---|---|---|
| `preflight` | `--preflight` | the read-only checks: podman (rootless: the account's sub-ids), arti's token when the arti pull is asked, the free space (2 GiB), leftovers | `--dry-run --name vcft`: the whole plan into `$SCRATCH/plan.txt` |
| `quiet` | `--quiet` | the estate's benchmark lock taken; a smoke run only waits until it is free | nothing |
| `measure` | `--measure` | the run's store made and the image copied in, the scenarios timed under the watchdog, the store removed at the end | nothing |
| `record` | `--record --name vcft` | report.py's metrics document kept once in the bench store (`vcft/`), registered as the run's result of kind `metric`; after a failed measure too | nothing |
| `thresholds` | `--check` | fails when a gated metric missed its threshold, a phase failed or a phase hung | nothing |
| `release` | `--release` | the lock given back, anything of the run still there removed; on every way out | nothing |

- Every step declares `dry_run: forwards`; the run id is kept in `$SCRATCH/bench/runid`; the measure's exit goes to `status.tsv`.
- The frame is the family bnch's `lib.sh`, `phase.sh` and `report.py` (found as pkgm's and prot's are).
- Installed: `aoex install --family vcft --category host --component bench` (the component `bench`, not in the default install); the frame comes with the family bnch (`aoex install --family bnch` and its component `bench`: `aoex install --family bnch --category host --component bench`, which puts `scripts/nodes` in place).

## The parameters

| Parameter | Default | What |
|---|---|---|
| `BENCH_VCFT_SCENARIOS` | `start,pull,density,exec` | the scenarios |
| `BENCH_VCFT_IMAGE` | `docker.io/library/alpine:3.20` | the image every scenario runs |
| `BENCH_VCFT_ARTI_IMAGE` | none | the same image through arti (`127.0.0.1:7490/<repo>/library/alpine:3.20`) |
| `BENCH_VCFT_ARTI_TOKEN_FILE` | `$AO_HOME/config/arti/read-token` | arti's read token (its first line) |
| `BENCH_VCFT_ARTI_USER` | `token` | the login's user name |
| `BENCH_VCFT_ARTI_TLS_VERIFY` | `false` | TLS to arti |
| `BENCH_VCFT_COLD_FROM` | `archive` | where a cold start takes the image from: `archive` (the run's oci-archive, no network) · `arti` · `upstream` |
| `BENCH_VCFT_STORE` | the run's scratch | the directory of the run's container store |
| `BENCH_VCFT_REPEAT` | 20 | starts per mode |
| `BENCH_VCFT_PULLS` | 3 | pulls per source |
| `BENCH_VCFT_DENSITY` | 50 | containers started at once |
| `BENCH_VCFT_EXECS` | 20 | execs |
| `BENCH_VCFT_ENGINE` | `podman` | the container engine |
| `BENCH_VCFT_LIMIT` | 1800 | seconds a phase may run before the watchdog stops it (smoke: 300) |
| `BENCH_LOCK_WAIT`, `BENCH_QUIET_FLAG`, `BENCH_SMOKE`, `BENCH_VARIANT`, `BENCH_RESULTS`, `BENCH_RELEASE`, `BENCH_CONFIG` | | the frame's |

## The metrics

| Metric | Unit | What |
|---|---|---|
| `vcft.start.warm.p50`, `.p95`, `.mean`, `.max` | ms | the warm start |
| `vcft.start.warm.failed` | count | starts that failed |
| `vcft.start.cold.p50`, `.p95`, `.mean`, `.max`, `.failed` | ms, count | the cold start (the image's load or pull included) |
| `vcft.pull.upstream` | MB/s | the image's bytes over the median pull from upstream |
| `vcft.pull.upstream.p50`, `.p95`, `.bytes`, `.failed` | ms, bytes, count | |
| `vcft.pull.arti` | MB/s | the same through arti |
| `vcft.pull.arti.p50`, `.p95`, `.bytes`, `.failed` | ms, bytes, count | |
| `vcft.density` | s | every container of the density phase running |
| `vcft.density.containers`, `.failed` | count | started, failed |
| `vcft.density.start.max` | s | the slowest start |
| `vcft.density.rss.mean` | bytes | the memory each container holds once all run (podman stats) |
| `vcft.density.remove` | s | every density container removed |
| `vcft.exec.p50`, `.p95`, `.mean`, `.max`, `.failed` | ms, count | an exec |
| `<phase>.duration` | s | each phase's wall time (the repeats together) |

## The thresholds

| Parameter | Setting | Default | Gated metric |
|---|---|---|---|
| `BENCH_MAX_MS_VCFT_START_WARM` | `vcft.bench.thresholds.max-ms-start-warm` | 1000 | `vcft.start.warm.p50` ≤ |
| `BENCH_MAX_MS_VCFT_EXEC` | `vcft.bench.thresholds.max-ms-exec` | 500 | `vcft.exec.p50` ≤ |
| `BENCH_MAX_S_VCFT_DENSITY` | `vcft.bench.thresholds.max-s-density` | 120 | `vcft.density` ≤ |
| `BENCH_MIN_MBPS_VCFT_PULL_ARTI` | `vcft.bench.thresholds.min-mbps-pull-arti` | 10 | `vcft.pull.arti` ≥ (only when the arti pull ran) |
| — | — | 0 | `vcft.density.failed` ≤ |

- Each threshold is a setting of vcft's configuration (group bench, `$AO_HOME/config/vcft/bench.env`); THE VARIANTS (`vcft.bench.variants.*`): `vcft-smoke` (`BENCH_SMOKE=true`) and `vcft-full` (50 starts per mode, 5 pulls per source, 200 containers, 50 execs).
- The defaults are starting values; the first real run on the nodes sets them. A gated metric of a scenario that did not run is no gate; a smoke run never fails on a gate.

## What it makes and removes

| Object | Name |
|---|---|
| the container store | `<store>/bench-<run id>-store` (`BENCH_VCFT_STORE`, default the run's scratch) |
| podman's run root | `$XDG_RUNTIME_DIR/aobench-<run id>-run` |
| the archive and the login | `<out>/bench-<run id>-work` |
| the containers | `aobench-<run id>-d<k>`, `aobench-<run id>-exec` (in the run's store) |

- The cleanup trap removes the run's containers (`podman rm -f -t0`) and these directories on every way out — the store through `podman unshare rm -rf` (its files belong to the account's sub-ids); a removal checks the name first.

## The watchdog and the benchmark lock

- The frame's (`phase.sh`): every stream runs in its own session and reports its PID (`bench-vcft-pid`); a phase still running `BENCH_VCFT_LIMIT` seconds after its start is hung — stopped, recorded in `raw/vcft.hung`, exit 4, `HUNG` in the verdict.
- The quiet step takes the estate's benchmark lock (`vcft-bench-<run id>`), else the flag file; exit 75 when it is not had in time; a smoke run never takes it.

## The record and the Benchmarks window

- The record is report.py's metrics document (`kind: bench`, `name: vcft`, `family: vcft`) in `<bench store>/vcft/<date>-<run id>.json`; its `verdict.vcft` carries every gate.
- Its `environment` holds `vcft.engine` (podman's version), `vcft.image`, `vcft.image.bytes`, `vcft.image.id`, `vcft.arti_image`, `vcft.cold_from`, `vcft.repeat`, `vcft.pulls`, `vcft.density`, `vcft.execs`, `vcft.storage_driver`, `vcft.cgroup_manager`, `vcft.runtime` (of the run's store), `vcft.fs.store`; its `hosts.vcft.<host>` the host facts (the store's file system and disks).
- In the Benchmarks window the card stands under Runs ▸ Single ▸ Containers as **Containers (vcft)**, its target titled Containers.

## The smoke run and the tests

`BENCH_SMOKE=true`: 3 starts per mode, 1 pull per source, 5 containers, 3 execs, the watchdog at 300 s; the summary stays in `$SCRATCH/bench`, nothing is recorded, the gates are reported, not failed.

| Test | What |
|---|---|
| `scripts/bench/vcft-bench-test.sh` (`vcft-bench.sh --self-test`) | the script against a stand-in podman (`scripts/bench/fixtures/stand-in-podman.sh`): bad arguments, the dry run (the token never on a command line), a run in the card's steps with its record (every podman call names the run's store), density failures gated, a refused arti login, an unreadable token, a hung exec, the flag held, a TERM — 75 checks |
| op/ao `report.py self-test` | the families' phase documents (vcft's own MB/s and ms) |
| CLI scenario `vcft-benchmark` | the card listed, its plan, the self-tests, a smoke run through the workflow engine with real rootless podman (starts, density, execs; no network), a recorded run |

- The smoke run on the build host (rootless podman 6.1, the run's store on tmpfs, a throwaway arti `aoex arti serve` on the loopback with a local OCI repository and a read token in a 0600 file): warm start p50 186 ms, cold start (the archive's load and the start) p50 415 ms, pull from docker.io 3.6 MB/s, through arti 38 MB/s, 5 containers at once in 0.21 s (0.9 MB each), exec p50 142 ms; nothing of the run left, the account's store untouched.

## How to run

```bash
aoex bnch list --family vcft                                    # the card
aoex bnch run --benchmark vcft --family vcft                                 # the plan (the default): every command
aoex bnch run --benchmark vcft --family vcft --dry-run false --param BENCH_SMOKE=true   # the smoke run: the plumbing only, nothing recorded
aoex bnch run --benchmark vcft --family vcft --dry-run false --param BENCH_VCFT_ARTI_IMAGE=127.0.0.1:7490/containers/library/alpine:3.20
aoex bnch run --benchmark vcft --family vcft --dry-run false --variant vcft-full
aoex bnch history --benchmark vcft                                        # the runs across the releases
```

- The script the card runs is `scripts/bench/vcft-bench.sh`; for a developer it has `--self-test` (its self-tests, no container).

- Who may: `aoex bnch run` (the plan too — a dry run is checked as the run) needs the permission `benchmark`, the benchmarks' own right (the card's `permission: benchmark`); `list`, `history`, `compare` need `read` — bnch's [`benchmarks.md`](../../../bnch/docs/md/benchmarks.md#who-may).
- Exit: 0 every threshold met · 1 a threshold missed · 2 a phase failed · 3 a prerequisite missing · 4 a phase hung · 75 the benchmark lock is held by another run.

## A real run on the nodes

| Need | What |
|---|---|
| rootless podman | the estate's account (aoadm) with its sub-ids; the run makes its own store, the account's containers are not touched |
| the cards and scripts | `aoex install --family vcft --category host --component bench` and the family bnch with its node scripts (`aoex install --family bnch`, `aoex install --family bnch --category host --component bench`) on the node |
| arti | the node's arti on 127.0.0.1:7490 and its read token (`fleet/nodes/install/arti-node.sh token`) readable by the account; the image in an arti repository (a remote of docker.io caches it at the first pull) |
| the store | `BENCH_VCFT_STORE` on the storage to measure (local `/srv/local`, or CephFS) — the store's file system is in the record |
| the image | in the account's store (no network) or reachable upstream |

- The node steps: install the component, take a quiet window, run as aoadm `aoex bnch run --benchmark vcft --family vcft --dry-run false --param BENCH_VCFT_ARTI_IMAGE=127.0.0.1:7490/<repo>/library/alpine:3.20` on each node; compare the nodes in the window; set the thresholds from the first real run.
- Docker Hub limits anonymous pulls: the upstream pulls of a run (`BENCH_VCFT_PULLS`, 3) count against them; a node that pulls through arti's remote repository pulls upstream once.
