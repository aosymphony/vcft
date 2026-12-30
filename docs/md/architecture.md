---
kind: architecture
---

# vcft architecture

## AO FT Container virtualisation — the place in the suite, the crates, the objects, the boundaries

*Consumers: engineers, architects, technical reviewers*

## The place in the suite

- The suite vift holds what its members share: the hosts under management, the model and the endpoint URIs, the combined estate view, the cross-member commands.
- vvft holds the VM platform clients, VM templates, VM disk images, VM snapshots and standalone microVMs.
- vcft holds the OCI, system container, HPC and Wasm engine clients, the runtime classes, images, registries, signing, scanning and stacks.
- The suite installs its members (`DEP_FAMILIES`) and calls their commands.
- A platform that serves both members: Proxmox LXC uses vvft's transport and login (`vvft-remote`); vcft's Incus client is its own, for the containers, and vvft's is its own, for the virtual machines.

## The crates

| Crate | Path | What |
|---|---|---|
| `vcft-lib-core` | `lib/core` | the command table (`surface.rs`: every command, action first, its help, flags and phase; the released forms renamed), the providers (`providers.rs`) and the commands every VIFT family shares — `info`, `docs`, `config`, `check` and the catalogued answer of a command not built yet |
| `vcft-podman` | `lib/podman` | the Podman provider: the engine reached through `podman` (rootless, rootful, remote), its containers, pods, images, volumes, networks, statistics and checkpoints read from its JSON answers; the calls a change makes, built apart so a dry run shows them; the base-image catalogue |
| `vcft-wire` | `lib/wire` | the wire to an engine's API: a byte stream to it (a unix socket, TCP, TLS, ssh), HTTP/1.1 over that stream with streamed bodies and the upgrade to a raw stream, a websocket client |
| `vcft-docker` | `lib/docker` | the Docker Engine provider: the Engine API — version, containers, images, the power acts, the log, exec (a command, or a shell in a terminal); Docker Swarm: services, tasks, nodes, stacks |
| `vcft-proxmox` | `lib/proxmox` | the Proxmox LXC provider: a Proxmox VE cluster's containers over its API with vvft's transport and login (`vvft-remote`) — list, state, the power tasks, the console (termproxy) |
| `vcft-kube` | `lib/kube` | the Kubernetes provider (Kubernetes, OpenShift / OKD, K3s): namespaces, pods, workloads, the log, the exec terminal, the rights the credentials hold |
| `vcft-nomad` | `lib/nomad` | the Nomad provider over the cluster's HTTP API: nodes, jobs, the tasks of the allocations, the changes of a job |
| `vcft-engines` | `lib/engines` | the engines beside Podman and Docker, one module each: containerd and the CRI, Incus, LXD, LXC, systemd-nspawn, Apptainer, Enroot, podman-hpc, Charliecloud, Sarus, wasmtime |
| `vcft-types` | `lib/types` | the sandboxed, WebAssembly, HPC and non-Linux engines: gVisor, Kata Containers, Firecracker, WasmEdge, Spin, Shifter, FreeBSD jails, Solaris / illumos zones, Windows containers |
| `vcft-images` | `lib/images` | registries asked, signatures read, written and checked, the scanner's answer judged |
| `aoex-vcft` | `cli` | the command, a library and its binary: the clap tree built from the table, the two syntax orders (clap `command_spec::syntax_order`), the access check (`rights.rs`), the engine registry, vcft's events, the operations; `serve` through clap `command_spec::rest` |

- The table is the one definition: the man pages (`cli/man`), the CLI spec (`specs/run/cli/cli.yaml`) and the atomic cards (`specs/run/wf/atomic`) are generated from it.
- The library is the command with its socket (`ext`): the open binary runs it with nothing registered; the closed source superset binary (cl/vcft) registers the refusal of a start by an image rule and `show sbom`.
- `vcft-lib-core` carries the same engine as `vift-lib-core`; vcft builds with its own copy, not with `vift-lib-core`.

## The engine registry and the events

- The engines vcft manages are registered by their endpoint URI (`add engine`, `remove engine`) as rows of kind `container` of the estate inventory's platform registry (family estm, `estm/platforms.yaml`, read and written through `estm-lib` — vcft keeps no registry of its own), each with a short name, labels and its engine type.
- A list with no `--engine` reads every registered engine; with none registered, the caller's own Podman (`podman:///user`).
- An engine not registered is still reached when a command names it (ad hoc), named after its URI.
- vcft's events are the append-only record of what it changed, refused or failed, and of every console session: `$AO_DATA/vcft/events.jsonl` (`vcft.events.file`), read by `list events`; a dry run records nothing.
- What happens at a Podman engine without vcft is written there too while `watch events` follows its event stream (`podman events --format json --filter type=container`), marked `source: engine`: a container's end is `unexpected` unless vcft itself was ending the container, or it ended by itself with exit 0; one killed for memory and a health check turned unhealthy are `unexpected`; the stream's end before its time is the engine `lost`.
- What is `unexpected` or `lost` is a notice to ntfr (`vcft.engine.container-unexpected`, `vcft.engine.lost`, critical, one per container or engine and kind): vcft routes nothing itself.
- An event's `user` is who asked: the account the access check named, else the account the call's session names (`AO_SESSION`, as the GUI daemon, the API and the workflow engine hand it down; asked of usrm), else the run's user (`AO_USER`), else the OS user.
- A container labelled `ao.owner` belongs to an AO family (wlen's tasks, prot's drills): it is listed with its owner and changed by its owner only (`VCFT1028E`).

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

- An object command names its object by its own word (`--container <uri>`, `--engine <uri>`, `--pod <uri>` …); the URI's scheme is the platform's or engine's kind, so no command has a `--kind`.
- A bare name (`web`) is the object on the default engine (`vcft.engine.default`).
- The commands are action first (`start container`); the other order (`container start`) is the same command, normalized before the access check reads it.
- `--source` appears only where a command has a direction (a template from a VM, an image copy).

## One provider, several users

- The rule: the client of a provider lives in the member whose purpose is to drive it, and other families build with it.
- Other families contribute their own parts (prot restore targets and drill sandboxes, snap snapshots, disc discoverers, extr extraction, wlen task runtimes); today they drive an engine with a client of their own ([promises.md](promises.md) 3.1).
- Workloads that belong to AO itself are marked (`ao.owner=<family>`, `ao.run=<id>`), listed read-only with their owner, and out of reach of the grants on customer workloads.

## Rights

- Every operation is gated by one permission, the same on CLI, REST and GUI (`cli/src/rights.rs`, the access check's card).

| Operations | Permission |
|---|---|
| list, show, status, logs, top, stats, verify, probe, info, docs, config, check | read |
| list files, show file (what is inside a container: its configuration, its secrets) | operate |
| start, stop, restart, kill, pause, unpause, exec, attach (the console) | operate (console until it exists) |
| create, run, update, delete, commit, revert, pull, build, tag, push, load, save, prune, export, import (containers, pods, images, volumes, networks, snapshots) | change |
| add engine, remove engine, add platform, remove platform, import platforms, add registry, update registry, remove registry, create image-rule, delete image-rule | configure |

- The scope of a grant is `ao:vcft:<object-kind>:<uri>`, so a grant can be narrowed to a host, an engine or a label.
- Destructive operations on workloads labelled env=prod need an approval by a second person only where an edition registers that rule in the socket `ext` (`four_eyes`); no edition registers one yet.
- Append-only records (events, console sessions, runs) have no update and no delete.

## The boundaries

| Not in VIFT | Owner |
|---|---|
| VM and container backup, restore, recovery, archive, restore drills (vcft's backup and restore commands call prot, `backups.md`) | prot |
| storage-consistency snapshots held during a pack | snap |
| discovery sweeps of unknown estates | disc |
| the asset register (hosts, VMs, system containers, registries as assets) | asum, written through asim |
| cross-platform migration (V2V), container re-platforming | migr |
| running AO's own workloads, batch HPC jobs | wlen |
| guest patching and configuration | iclm |
| health checks, triggers, SLA | moni |
| metrics, logs, dashboards | obsv |
| delivery of notices | ntfr |
| workflows and schedules | wfen |
| Kubernetes cluster management (installing, upgrading, scaling a cluster's nodes) | nobody — a cluster is a container platform vcft manages over its API: its pods, their containers and its workloads (`providers.md`) |
| archive containers inside packages | pkct |

## Diagrams

- Every picture is a view of the generated LikeC4 model (`aoex diag`), never a drawing: the context from `REPOS.toml`, `family-deps.yaml` and `supporting-products.yaml`, a card's steps from `specs/run/wf`.
- On the docs site a picture is live, and a card's steps are stepped through with Previous and Next under the picture; the Word and PDF twins print the same view.
- The same views joined with the estate disc discovered — the assets the family works on, by provider class — are the GUI's Diagrams window (`aoex diag refresh`).

<!-- diag:view fam_vcft -->
![vcft: context — the families it requires and runs, its engines and its supporting products](../diagrams/likec4/fam_vcft.svg)

![aoex vcft start container: the steps of the card (flow)](../diagrams/likec4/flow_vcft_start_container.svg)

![aoex vcft show container: the steps of the card (flow)](../diagrams/likec4/flow_vcft_show_container.svg)

- As a UML component: what it uses, what uses it, the daemons it ships.

<!-- diag:view uml_component_vcft -->
![UML: vcft — components](../diagrams/types/uml_component_vcft.svg)

- A card as BPMN (a directed acyclic graph, DAG: no path comes back).

<!-- diag:view bpmn_vcft_show_container -->
![BPMN: aoex vcft show container](../diagrams/types/bpmn_vcft_show_container.svg)
