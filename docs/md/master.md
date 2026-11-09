---
kind: overview
---

# CSMG master

## AO container management — Container management: OCI containers and pods, system containers, sandboxed and HPC containers, Wasm modules, images and registries.

*Consumers: product management, sales engineering, operators, engineers new to csmg*

## What it is

- csmg manages the customer's containers: OCI containers and pods (Podman, Docker, containerd, CRI-O), system containers (LXC, Incus, LXD, systemd-nspawn, OpenVZ/Virtuozzo), sandboxed runtimes (Kata, gVisor, firecracker-containerd), HPC container images and instances (Apptainer, Enroot, Charliecloud, Sarus, Shifter) and Wasm modules (wasmtime, WasmEdge, Wasmer, runwasi).
- It manages the images and registries they come from: build, pull, push, copy, sign, verify, scan, SBOM.
- It is THE client per container engine: wlen (AO's own task isolation) and prot (restore drills) use its providers instead of a client of their own.
- It is a member of the suite vmcs, which holds the hosts under management and the combined estate view.
- A container here is always an OCI, system, sandboxed or HPC container; the archive containers inside a package are ctnr's.
- AO's own workloads (wlen's tasks, prot's drills) are listed read-only with their owner; batch HPC jobs are wlen's.

| classification | product · application · member of vmcs · container |
|---|---|
| command | `aoex csmg` (binary `aoex-csmg`) |
| messages | `CSMG<NNNN><severity>` (`specs/msgs/messages.yaml`) |
| REST API | `aoex csmg serve` — `/api/v1/csmg` |
| GUI | the family's windows in the group Estate operations |
| suite | vmcs (VM and container management) |

## Where it stands

- csmg is in phase P0, the skeleton: the command, its catalogues, its REST API and its GUI exist; it manages nothing yet.
- A command of a later phase answers `CSMG1001E` "not built yet (phase Pn …)" and exits 2; it never pretends to have done something.
- `aoex csmg info` lists every command with its phase.

| Phase | What it brings | Commands |
|---|---|---|
| P0 | the skeleton — built | 4 |
| P1 | the first live slice | 55 |
| P2 | the open breadth | 16 |
| P4 | the integration | 4 |

## The editions

- Community: Podman, Docker, containerd, CRI-O (read), runc/crun/youki, LXC, Incus, LXD, systemd-nspawn, Apptainer, wasmtime; images (build, pull, push, copy), OCI registries, stacks (compose, quadlet, kube).
- Enterprise (`csmg.enterprise`): sandbox-runtime governance (Kata, gVisor, firecracker-containerd), signing enforcement and attestation, scanning gates and SBOM reporting, vendor registry APIs (Harbor, Quay, Artifactory projects, robots, replication), OpenVZ/Virtuozzo, Enroot, Sarus, Shifter.

## The documents

- [`architecture.md`](architecture.md) — the place in the suite, the crates, the objects, the boundaries.
- [`processing.md`](processing.md) — how a command is processed, step by step.
- [`assets.md`](assets.md) — what is managed and what is read and written.
- [`commands.md`](commands.md) — every command with its phase.
- [`configs.md`](configs.md) — the settings and the files.
- [`policies.md`](policies.md) — the parameter policies — sizes, image trust.
- [`providers.md`](providers.md) — the platforms and engines, their reach and phase.
- [`plans.md`](plans.md) — the plans and projects the commands stand in.
- [`schedules.md`](schedules.md) — when the commands run.
- [`results.md`](results.md) — what a run leaves behind.
- [`scripts.md`](scripts.md) — the shell entry point.
- [`gap-analysis.md`](gap-analysis.md) — the comparison with the competitors.
- [`why-we-win.md`](why-we-win.md) — the positioning.
