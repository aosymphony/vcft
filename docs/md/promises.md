---
kind: analysis
topic: promises
area: common
---

# AO Container Management — the promise ledger

Every value, proposition and maxim of the vcft manifesto, set against the code of ao-vcft and the families it serves.

| no | promise | state | evidence | the work that keeps it |
|---|---|---|---|---|
| V1 | One way across engines over one tool per runtime | **partly kept** | one command table for every engine, the engine named by its endpoint URI (`lib/core/src/surface.rs`); Podman built (`lib/podman`), the other engines declared (`lib/core/src/providers.rs`) | gap-analysis C4 (P1–P2) |
| V2 | The image proven over the image pulled | **kept** | pulls are verified by their digest (`cli/src/image.rs`); signatures and scans are checked before a start (`cli/src/checks.rs`, `scan.rs`): the enterprise edition refuses, the open one warns | — |
| V3 | One client per engine over a client in every family | **partly kept** | ao-vcft has the Podman client (`lib/podman`); ao-wlen and prot still drive podman themselves (`wlen/lib/core/src/isolate.rs`) | wlen and prot moved onto vcft-podman |
| V4 | The container recorded over the container that was just started | **partly kept** | every change and every console session is an event (`cli/src/events.rs`, `$AO_DATA/vcft/events.jsonl`); no asset record yet | gap-analysis C18; the asim ingest (P4) |
| 1 | A container is a workload like any other: started, stopped, inspected, restored and retired as an activity of AO | **partly kept** | the lifecycle is built on Podman (`cli/src/container.rs`), snapshots and their revert (`cli/src/snapshot.rs`); restore through prot is P4 | gap-analysis C14, backups.md (P4) |
| 1.1 | Every action has its parameters written down, its rights checked and its run kept | **kept** | every command has a generated atomic card with all its parameters (`specs/run/wf/atomic/*.yaml`); one permission per operation (`cli/src/rights.rs`); every change is an event | — |
| 2 | Every kind of container is managed in the same words | **partly kept** | one command table for every kind, no `--kind`, the URI scheme names the engine (`lib/core/src/surface.rs`, module doc); nothing executes | gap-analysis C1, C5, C7, C8 |
| 2.1 | OCI, system, sandboxed, HPC and Wasm differ in their runtimes, not in how they are managed | **partly kept** | runtimes as registered runtime classes in the same table (`RUNTIME_SUBS`); no runtime is reached | gap-analysis C5–C8 (P2–P4) |
| 3 | vcft is the one client of each container engine | **partly kept** | the Podman client is in ao-vcft (`lib/podman`); the other engines are declared | gap-analysis C4 (P1–P2) |
| 3.1 | wlen and prot reach an engine through vcft's providers, not through their own | **not yet kept** | no family depends on ao-vcft; ao-wlen runs podman itself (`wlen/lib/core/src/isolate.rs`) | the vcft providers, then wlen and prot switched to them |
| 4 | An image is known before it runs: where it came from, who signed it, what is in it | **partly kept** | where an image came from and its digest are verified and recorded at the pull (`cli/src/image.rs`); signatures and the bill of materials are P4 | gap-analysis C11, C12 (P4) |
| 4.1 | Signing, scanning and the bill of materials are meant to be gates, not reports read afterwards | **not yet kept** | no gate exists | gap-analysis C11, C12 (P4): signing and severity gates before `run` |
| 5 | A registry is part of the estate and is managed with it | **not yet kept** | `registry` commands are phase 1 (`REGISTRY_SUBS`) | gap-analysis C10 (P1) |
| 6 | Every container has one owner | **kept** | every container is listed with its owner (`list containers`: the label ao.owner, else the customer's) | — |
| 6.1 | AO's own workloads are shown with their owner and are not changed from vcft | **kept** | a container labelled ao.owner is listed with its owner and refused to every other caller (`cli/src/ops.rs: not_owned`, VCFT1028E; test `ops_stub.rs: an_ao_workload_is_refused_and_a_dry_run_changes_nothing`) | — |
| 6.2 | Batch HPC jobs are wlen's. The archive containers inside a package are ctnr's | **kept** | vcft's table holds no batch-job and no archive command (`lib/core/src/surface.rs: COMMANDS`); ao-wlen runs the batch work and ao-ctnr holds the archive containers | — |
| 7 | A command not yet built says so, with its phase, and exits; it never pretends to have done something | **kept** | `lib/core/src/lib.rs: fn refuse_unbuilt`; test `cli/tests/cli.rs: a_command_not_built_yet_is_refused_with_its_message` | — |
| M1 | A container started by hand is a server nobody owns | **partly kept** | a container made by vcft is an event with who made it; a container started by hand on the engine is listed, not owned | gap-analysis C16, C18 |
| M2 | The image nobody can trace is trusted by everybody who runs it | **not yet kept** | no provenance, signature or SBOM is kept | gap-analysis C11, C12 (P4) |

kept 5 · partly kept 9 · not yet kept 5
