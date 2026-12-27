---
kind: overview
---

# VCFT master

## AO FT Container virtualisation — Container management: OCI containers and pods, system containers, sandboxed and HPC containers, Wasm modules, images and registries.

*Consumers: product management, sales engineering, operators, engineers new to vcft*

## What it is

- vcft manages the customer's containers: OCI containers and pods (Podman, Docker, containerd, CRI-O), system containers (LXC, Incus, LXD, systemd-nspawn, OpenVZ/Virtuozzo), sandboxed runtimes (Kata, gVisor, firecracker-containerd), HPC container images and instances (Apptainer, Enroot, Charliecloud, Sarus, Shifter) and Wasm modules (wasmtime, WasmEdge, Spin; Wasmer is not built), containers of other operating systems (FreeBSD jails, Solaris / illumos zones, Windows containers) and the orchestrators Kubernetes, Docker Swarm and Nomad as platforms.
- It manages the images and registries they come from: build, pull, push, copy, sign, verify, scan, SBOM.
- It is meant to be the one client per container engine; today wlen (AO's own task isolation) and prot (restore drills) still drive Podman themselves ([`promises.md`](promises.md) 3.1).
- It is a member of the suite vift, which holds the hosts under management and the combined estate view.
- It is included in every product and suite installation: AO uses it itself — the providers run their containers through it.
- A container here is always an OCI, system, sandboxed or HPC container; the archive containers inside a package are pkct's.
- AO's own workloads (wlen's tasks, prot's drills) are listed read-only with their owner; batch HPC jobs are wlen's.

| classification | product · application · member of vift · container |
|---|---|
| command | `aoex vcft` (binary `aoex-vcft`) |
| messages | `VCFT<NNNN><severity>` (`specs/msgs/messages.yaml`) |
| REST API | `aoex vcft serve` — `/api/v1/vcft` |
| GUI | the family's windows in the group Estate operations: Containers, Images, Volumes, Networks, Pods, Events, the console |
| suite | vift (VM and container management) |

## Where it stands

- The whole lifecycle is built on Podman: containers (the whole lifecycle, logs, exec, top, stats, update to another image and rollback, commit), stacks, images (pull verified by digest, build, tag, push, load, save, prune, the base-image catalogue, `create image` from five sources), volumes, networks, pods, snapshots (commit; checkpoint on a rootful engine), the engine registry and vcft's events.
- The GUI has vcft's Containers, Stacks, Images, Volumes, Networks, Pods and Events views, the container console (a terminal, the log, the power acts, full screen) and the image wizard.
- [`image-rules.md`](image-rules.md) — which images must be signed before a container starts from them.
- [`image-scans.md`](image-scans.md) — the known vulnerabilities of an image, and a limit.
- The commands are action first (`aoex vcft start container`); the other order is the same command.
- A command not built answers `VCFT1001E` "not built yet (phase Pn …)" and exits 2; it never pretends to have done something; an engine whose provider is not built answers `VCFT1015E`.
- `aoex vcft info` lists every command and whether it is built.

| State | What | Commands |
|---|---|---|
| built | the lifecycle on Podman; the platforms and engines of [`providers.md`](providers.md); updates with the way back, stacks; images, registries, copy and convert; runtime classes of a host's Podman; image rules, signatures, scans and the bill of materials; backups through prot | 135 |

## Open source and closed source

- Open source: Podman, Docker, Kubernetes (OpenShift, OKD, K3s — a cluster as a container platform), Docker Swarm, Nomad, containerd, CRI-O, runc/crun/youki, LXC, Incus, LXD, systemd-nspawn, Proxmox LXC, Apptainer, Enroot, podman-hpc, Charliecloud, Sarus, Shifter, gVisor, Kata Containers, Firecracker, wasmtime, WasmEdge, Spin, FreeBSD jails, Solaris / illumos zones, Windows containers — each as far as [`container-types.md`](container-types.md) says it is proven; images (build, pull, push, copy, convert, sign, verify, scan), OCI registries, stacks (compose, quadlet, kube); an image rule not met is a warning.
- Closed source (`vcft.enterprise`): the refusal of a start by an image rule (signature, scan), the bill of materials (`show sbom`), container failover (Enterprise, [`failover.md`](failover.md)).
- Not built, meant for the closed source build: sandbox-runtime governance (Kata, gVisor, firecracker-containerd), attestation, vendor registry APIs (Harbor, Quay, Artifactory projects, robots, replication), OpenVZ/Virtuozzo.

## The documents

- [`architecture.md`](architecture.md) — the place in the suite, the crates, the objects, the boundaries.
- [`processing.md`](processing.md) — how a command is processed, step by step.
- [`assets.md`](assets.md) — what is managed and what is read and written.
- [`commands.md`](commands.md) — every command and whether it is built.
- [`container-parameters.md`](container-parameters.md) — the parameters of a container against Docker, Podman and Proxmox LXC.
- [`configs.md`](configs.md) — the settings and the files.
- [`policies.md`](policies.md) — the parameter policies — sizes, image trust.
- [`providers.md`](providers.md) — the platforms and engines, their reach and whether their client is built; the base-image catalogue.
- [`container-types.md`](container-types.md) — the container types engine by engine: list, power, console, logs, how far each is proven, how it is reached.
- [`images.md`](images.md) — where an image comes from, the pull verified by digest, the image wizard.
- [`migration.md`](migration.md) — a container or a pod moved to another host.
- [`failover.md`](failover.md) — containers started on another node when theirs fails (Enterprise).
- [`estate.md`](estate.md) — one registry and one container table over several nodes.
- [`snapshots.md`](snapshots.md) — a container's points in time: commit and checkpoint.
- [`console.md`](console.md) — the container console in the GUI: terminal, log, power, full screen, the audit.
- [`backups.md`](backups.md) — backup and restore of containers, volumes and pods: through prot, and the restore test.
- [`plans.md`](plans.md) — the plans and projects the commands stand in.
- [`schedules.md`](schedules.md) — when the commands run.
- [`results.md`](results.md) — what a run leaves behind.
- [`scripts.md`](scripts.md) — the shell entry point.
- [`gap-analysis.md`](gap-analysis.md) — the comparison with the competitors.
- [`why-we-win.md`](why-we-win.md) — the positioning.

## Diagrams

- The picture is a view of the generated LikeC4 model (`aoex diag`), never a drawing; the architecture page carries the family's other views.

![vcft: context — the families it requires and runs, its engines and its supporting products](../diagrams/likec4/fam_vcft.svg)
