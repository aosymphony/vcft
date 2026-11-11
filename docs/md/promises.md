---
kind: analysis
topic: promises
area: common
---

# AO Container Management — the promise ledger

Every value, proposition and maxim of the csmg manifesto, set against the code of ao-csmg and the families it serves.

| no | promise | state | evidence | the work that keeps it |
|---|---|---|---|---|
| V1 | One way across engines over one tool per runtime | **partly kept** | one command table for every engine, the engine named by its endpoint URI (`lib/core/src/surface.rs: ENGINE`); no engine provider is built | gap-analysis C1, C4 (P1–P2) |
| V2 | The image proven over the image pulled | **not yet kept** | `image sign`, `verify`, `scan`, `sbom` are in `IMAGE_SUBS` but not built | gap-analysis C11, C12 (P4) |
| V3 | One client per engine over a client in every family | **not yet kept** | ao-csmg has no engine client; ao-wlen drives podman itself (`ao-wlen/lib/core/src/isolate.rs`) | the csmg engine providers (C4), then wlen and prot moved onto them |
| V4 | The container recorded over the container that was just started | **not yet kept** | `container run` and `create` are phase 1 (`CONTAINER_SUBS`); no container is recorded | gap-analysis C1, C18 (P1) |
| 1 | A container is a workload like any other: started, stopped, inspected, restored and retired as an activity of AO | **not yet kept** | the verbs are phase 1–2 in `CONTAINER_SUBS`; none executes | gap-analysis C1, C14 |
| 1.1 | Every action has its parameters written down, its rights checked and its run kept | **partly kept** | every command has a generated atomic card with all its parameters (`specs/run/wf/atomic/*.yaml`), run by wfen and placed by wlen; rights per operation are not built and no container action runs | gap-analysis C15 (P1) |
| 2 | Every kind of container is managed in the same words | **partly kept** | one command table for every kind, no `--kind`, the URI scheme names the engine (`lib/core/src/surface.rs`, module doc); nothing executes | gap-analysis C1, C5, C7, C8 |
| 2.1 | OCI, system, sandboxed, HPC and Wasm differ in their runtimes, not in how they are managed | **partly kept** | runtimes as registered runtime classes in the same table (`RUNTIME_SUBS`); no runtime is reached | gap-analysis C5–C8 (P2–P4) |
| 3 | csmg is the one client of each container engine | **not yet kept** | no client in ao-csmg | gap-analysis C4 (P1–P2) |
| 3.1 | wlen and prot reach an engine through csmg's providers, not through their own | **not yet kept** | no family depends on ao-csmg; ao-wlen runs podman itself (`ao-wlen/lib/core/src/isolate.rs`) | the csmg providers, then wlen and prot switched to them |
| 4 | An image is known before it runs: where it came from, who signed it, what is in it | **not yet kept** | the image verbs are not built | gap-analysis C9 (P1), C11, C12 (P4) |
| 4.1 | Signing, scanning and the bill of materials are meant to be gates, not reports read afterwards | **not yet kept** | no gate exists | gap-analysis C11, C12 (P4): signing and severity gates before `run` |
| 5 | A registry is part of the estate and is managed with it | **not yet kept** | `registry` verbs are phase 1 (`REGISTRY_SUBS`) | gap-analysis C10 (P1) |
| 6 | Every container has one owner | **not yet kept** | no container is listed, so none shows an owner | gap-analysis C16 (P1) |
| 6.1 | AO's own workloads are shown with their owner and are not changed from csmg | **not yet kept** | no listing exists | gap-analysis C16 (P1): AO's own containers read-only with their owner |
| 6.2 | Batch HPC jobs are wlen's. The archive containers inside a package are ctnr's | **kept** | csmg's table holds no batch-job and no archive verb (`lib/core/src/surface.rs: COMMANDS`); ao-wlen runs the batch work and ao-ctnr holds the archive containers | — |
| 7 | A command not yet built says so, with its phase, and exits; it never pretends to have done something | **kept** | `lib/core/src/lib.rs: fn refuse_unbuilt`; test `cli/tests/cli.rs: a_command_not_built_yet_is_refused_with_its_message` | — |
| M1 | A container started by hand is a server nobody owns | **not yet kept** | no container is recorded or owned | gap-analysis C1, C16 (P1) |
| M2 | The image nobody can trace is trusted by everybody who runs it | **not yet kept** | no provenance, signature or SBOM is kept | gap-analysis C11, C12 (P4) |

kept 2 · partly kept 4 · not yet kept 13
