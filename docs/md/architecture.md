---
kind: architecture
---

# ao-csmg architecture

## AO container management — the place in the suite, the crates, the objects, the boundaries

*Consumers: engineers, architects, technical reviewers*

## The place in the suite

- The suite vmcs holds what its members share: the hosts under management, the model and the endpoint URIs, the clients of platforms that serve both members (Incus, Proxmox VE, OCI distribution), the combined estate view, the cross-member commands.
- vmmg holds the VM platform clients, VM templates, VM disk images, VM snapshots and standalone microVMs.
- csmg holds the OCI, system container, HPC and Wasm engine clients, the runtime classes, images, registries, signing, scanning and stacks.
- The members build with the suite's library crates (the `lib` plane); the suite installs its members (`DEP_FAMILIES`).
- A platform that serves both members (Incus, Proxmox VE) has its client in the suite, so that no member depends on a sibling.

## The crates

| Crate | Path | What |
|---|---|---|
| `csmg-lib-core` | `lib/core` | the command table (`surface.rs`: every command, verb first, its help, flags and phase; the released forms renamed), the providers (`providers.rs`) and the verbs every VMCS family shares — `info`, `docs`, `config`, `check` and the catalogued answer of a command not built yet |
| `csmg-podman` | `lib/podman` | the Podman provider: the engine reached through `podman` (rootless, rootful, remote), its containers, pods, images, volumes, networks, statistics and checkpoints read from its JSON answers; the calls a change makes, built apart so a dry run shows them; the base-image catalogue |
| `aoex-csmg` | `cli` | the command, a library and its binary: the clap tree built from the table, the two syntax orders (ao-clap `command_spec::syntax_order`), the access check (`rights.rs`), the engine registry, csmg's events, the operations; `serve` through ao-clap `command_spec::rest` |

- The table is the one definition: the man pages (`cli/man`), the CLI spec (`specs/run/cli/cli.yaml`) and the atomic cards (`specs/run/wf/atomic`) are generated from it.
- The library is the command with its socket (`ext`): the open binary runs it with nothing registered; the enterprise edition's superset binary (cl/csmg) registers the four eyes on prod.
- `csmg-lib-core` carries the same engine as `vmcs-lib-core`; csmg builds with `vmcs-lib-core` (a git dependency on ao-vmcs) once ao-vmcs is published, and its own copy of the engine goes.

## The engine registry and the events

- The engines csmg manages are registered by their endpoint URI (`add engine`, `remove engine`) in `$AO_HOME/config/csmg/engines.yaml` (`csmg.engines.file`), each with a short name and labels.
- A list with no `--target` reads every registered engine; with none registered, the caller's own Podman (`podman:///user`).
- An engine not registered is still reached when a command names it (ad hoc), named after its URI.
- csmg's events are the append-only record of what it changed, refused or failed, and of every console session: `$AO_DATA/csmg/events.jsonl` (`csmg.events.file`), read by `list events`; a dry run records nothing.
- A container labelled `ao.owner` belongs to an AO family (wlen's tasks, prot's drills): it is listed with its owner and changed by its owner only (`CSMG1028E`).

## The objects

| Object | Identity | What it carries |
|---|---|---|
| OCI container | `podman:///user/<name>`, `podman:///system/<name>`, `podman://h1/<name>`, `docker://h1/<name>`, `containerd://h1/<ns>/<id>`, `crio://node1/<id>` (read-only) | image, runtime, state, limits, mounts, ports, labels, owner |
| pod | `<engine-uri>/pod/<name>` (`podman:///user/pod/web`) | its containers and its network |
| system container | `incus://h2/<project>/<name>`, `lxc://h3/<name>`, `nspawn://h1/<machine>`, `openvz://h4/<ctid>`, `proxmox://pve1/node1/lxc/201` | the same `container` commands; the scheme is the kind |
| runtime class | `runtime:<engine-uri>#kata|gvisor|runc|crun|youki|wasmtime-shim` | registered in an engine; a container names it at create |
| HPC instance | `apptainer://h1/instance/<name>`, `enroot://h1/<name>` | long-running only; batch runs are wlen's |
| Wasm module | `wasm://h1/<runtime>/<name>` | wasmtime serve, WasmEdge, Wasmer, or OCI through runwasi |
| image | on an engine `<engine-uri>/image/<reference>`; in a registry `oci://registry/repo:tag@digest`; `sif://h1/path.sif` | digest, layers, labels, signatures, SBOM, scan result |
| snapshot | `<container-uri>` + its name | a commit image or a checkpoint archive (`snapshots.md`) |
| registry | `oci://registry.example` | Harbor, Quay, Docker Hub, GHCR, Artifactory, Nexus, Zot, distribution, ECR/ACR/GCR |
| stack | its compose file, quadlet directory or kube YAML on an engine | the containers it brings up |
| network, volume | `<engine-uri>/network/<name>`, `<engine-uri>/volume/<name>` | engine networks and volumes |

- An object command takes `--target <uri>`; the URI's scheme is the platform's or engine's kind, so no command has a `--kind`.
- A bare name (`web`) is the object on the default engine (`csmg.engine.default`).
- The commands are verb first (`start container`); the other order (`container start`) is the same command, normalized before the access check reads it.
- `--source` appears only where a command has a direction (a template from a VM, an image copy).

## One provider, several users

- The client of a provider lives in exactly one place: the member whose purpose is to drive it, or the suite when both members drive it.
- Other families contribute their own parts (prot restore targets and drill sandboxes, snap snapshots, disc discoverers, extr extraction, wlen task runtimes) and build with that client crate.
- Workloads that belong to AO itself are marked (`ao.owner=<family>`, `ao.run=<id>`), listed read-only with their owner, and out of reach of the grants on customer workloads.

## Rights

- Every operation is gated by one permission, the same on CLI, REST and GUI (`cli/src/rights.rs`, the access check's card).

| Operations | Permission |
|---|---|
| list, show, status, logs, top, stats, verify, probe, info, docs, config, check | read |
| start, stop, restart, kill, pause, unpause, exec, attach (the console) | operate (console until it exists) |
| create, run, update, delete, commit, revert, pull, build, tag, push, load, save, prune, export, import (containers, pods, images, volumes, networks, snapshots) | change |
| add engine, remove engine | configure |

- The scope of a grant is `ao:csmg:<object-kind>:<uri>`, so a grant can be narrowed to a host, an engine or a label.
- Destructive operations on workloads labelled env=prod need an approval by a second person (the enterprise edition's rule, registered in the socket `ext`).
- Append-only records (events, console sessions, runs) have no update and no delete.

## The boundaries

| Not in VMCS | Owner |
|---|---|
| VM and container backup, restore, recovery, archive, restore drills (csmg's backup and restore commands are cards calling prot, `backups.md`) | prot |
| storage-consistency snapshots held during a pack | snap |
| discovery sweeps of unknown estates | disc |
| the asset register (hosts, VMs, system containers, registries as assets) | uasm, written through iasm |
| cross-platform migration (V2V), container re-platforming | migr |
| running AO's own workloads, batch HPC jobs | wlen |
| guest patching and configuration | ilcm |
| health checks, triggers, SLA | moni |
| metrics, logs, dashboards | obsv |
| delivery of notices | ntfr |
| workflows and schedules | wfen |
| Kubernetes cluster management | nobody — Kubernetes is a provider only; a node's pods are read through CRI |
| archive containers inside packages | ctnr |
