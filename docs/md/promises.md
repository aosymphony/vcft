---
kind: analysis
topic: promises
area: common
---

# AO Container Management — the promise ledger

Every value, proposition and maxim of the vcft manifesto, set against the code of vcft and the families it serves.

| no | promise | state | evidence | the work that keeps it |
|---|---|---|---|---|
| V1 | One way across engines over one tool per runtime | **partly kept** | one command table for every engine, the engine named by its endpoint URI (`lib/core/src/surface.rs`); the engines of [providers.md](providers.md) are built — containers are created on Podman only, the others are listed, powered and entered | gap-analysis C4–C8 |
| V2 | The image proven over the image pulled | **kept** | pulls are verified by their digest (`cli/src/image.rs`); signatures and scans are checked before a start (`cli/src/checks.rs`, `scan.rs`): the closed source build refuses, the open one warns | — |
| V3 | One client per engine over a client in every family | **partly kept** | vcft has the Podman client (`lib/podman`); wlen and prot still drive podman themselves (`wlen/lib/core/src/isolate.rs`) | wlen and prot moved onto vcft-podman |
| V4 | The container recorded over the container that was just started | **partly kept** | every change and every console session is an event (`cli/src/events.rs`, `$AO_DATA/vcft/events.jsonl`); no asset record | gap-analysis C18; the asim ingest (not built) |
| 1 | A container is a workload like any other: started, stopped, inspected, restored and retired as an activity of AO | **partly kept** | the lifecycle is built on Podman (`cli/src/container.rs`), snapshots and their revert (`cli/src/snapshot.rs`); backup and restore of containers, volumes and pods through prot (`backup container`, `restore container`, `verify backup`; `cli/src/backup.rs`) | gap-analysis C14 (system containers have no snapshot) |
| 1.1 | Every action has its parameters written down, its rights checked and its run kept | **kept** | every command has a generated atomic card with all its parameters (`specs/run/wf/atomic/*.yaml`); one permission per operation (`cli/src/rights.rs`); every change is an event | — |
| 2 | Every kind of container is managed in the same words | **partly kept** | one command table for every kind, no `--kind`, the URI scheme names the engine (`lib/core/src/surface.rs`, module doc); system, sandboxed, HPC and Wasm containers are listed, powered and entered, not created | gap-analysis C1, C5, C7, C8 |
| 2.1 | OCI, system, sandboxed, HPC and Wasm differ in their runtimes, not in how they are managed | **partly kept** | the containers of a sandboxed, HPC or Wasm runtime are managed through their engine (providers.md); the runtime-class commands (`list runtimes`, `show runtime`, `add runtime`, `remove runtime`) are built for a host's Podman (`cli/src/runtimes.rs`); a system, HPC or Wasm container is not created | gap-analysis C5–C8 |
| 3 | vcft is the one client of each container engine | **partly kept** | the clients of the engines in providers.md are in vcft (`lib/podman`, `cli/src/engines.rs`); OpenVZ / Virtuozzo is declared only; wlen and prot still drive podman themselves (promise 3.1) | gap-analysis C4 |
| 3.1 | wlen and prot reach an engine through vcft's providers, not through their own | **not yet kept** | no family depends on vcft; wlen runs podman itself (`wlen/lib/core/src/isolate.rs`) | the vcft providers, then wlen and prot switched to them |
| 4 | An image is known before it runs: where it came from, who signed it, what is in it | **kept** | where an image came from and its digest are verified and recorded at the pull (`cli/src/image.rs`); `sign image`, `verify image`, `scan image`, `show sbom` (`cli/src/checks.rs`, `scan.rs`) | — |
| 4.1 | Signing, scanning and the bill of materials are meant to be gates, not reports read afterwards | **kept** | image rules (`create image-rule`) check a signature and a scan before a container starts: the closed source build refuses, the open one warns (`cli/src/checks.rs`) | — |
| 5 | A registry is part of the estate and is managed with it | **kept** | the registries are kept in the estate store (`registries.yaml` in its `vcft/` directory) and managed by `add registry`, `update registry`, `remove registry`, `list registries`, `show registry`, `list repositories`, `list tags` (`cli/src/registries.rs`) | — |
| 6 | Every container has one owner | **kept** | every container is listed with its owner (`list containers`: the label ao.owner, else the customer's) | — |
| 6.1 | AO's own workloads are shown with their owner and are not changed from vcft | **kept** | a container labelled ao.owner is listed with its owner and refused to every other caller (`cli/src/ops.rs: not_owned`, VCFT1028E; test `ops_stub.rs: an_ao_workload_is_refused_and_a_dry_run_changes_nothing`) | — |
| 6.2 | Batch HPC jobs are wlen's. The archive containers inside a package are pkct's | **kept** | vcft's table holds no batch-job and no archive command (`lib/core/src/surface.rs: COMMANDS`); wlen runs the batch work and pkct holds the archive containers | — |
| 7 | Every command of the table is built; one that were not would say so, with its phase, and exit — never pretend to have done something | **kept** | `lib/core/src/lib.rs: fn refuse_unbuilt`; test `cli/tests/cli.rs: info_lists_every_command_with_its_phase` | — |
| M1 | A container started by hand is a server nobody owns | **partly kept** | a container made by vcft is an event with who made it; a container started by hand on the engine is listed, not owned | gap-analysis C16, C18 |
| M2 | The image nobody can trace is trusted by everybody who runs it | **kept** | a pull is verified by its digest and recorded; signatures (`sign image`, `verify image`), scans (`scan image`) and the bill of materials (`show sbom`) are kept per image; keyless signatures are not read | — |

kept 10 · partly kept 8 · not yet kept 1
