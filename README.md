# vcft — FT Container virtualisation

**The customer's containers — OCI containers and pods, system containers, sandboxed and HPC containers, Wasm modules — and the images and registries they come from.** vcft is THE client per container engine: wlen and prot use its providers. A container here is never the archive container of a package (that is pkct).

> **product · application · member of vift · container** · surfaces: **CLI** (`aoex vcft`) · **REST** (`aoex vcft serve`, `/api/v1/vcft`) · **GUI** (group Estate operations)

- A member of the suite [vift](../vift/README.md), which holds the hosts under management and the combined estate view.
- Included in every product and suite installation: AO uses it itself — the providers run their containers through it.

## Where it stands

- The first live slice is built on Podman (`lib/podman`): containers, images (pull verified by digest, build, commit, load, save, the base-image catalogue), volumes, networks, pods, snapshots (commit; CRIU checkpoint on a rootful engine), the engine registry and vcft's events.
- Platforms: `add|verify|remove platform` puts a container engine under management with its credentials (0600, written by vcft); Docker Engine (`lib/docker`: the Engine API over a unix socket, TCP with TLS or ssh) and Proxmox LXC (`lib/proxmox`: the Proxmox VE API) list their containers, start, stop and restart them and open a session in them; every other engine of the provider table is offered with its phase.
- The engines beside Podman have their clients in `lib/engines`: containerd (and its CRI), CRI-O, Incus, LXD, LXC, systemd-nspawn, Apptainer, Enroot, podman-hpc, Charliecloud, Sarus and wasmtime — containers listed, started, stopped and restarted where the engine has the act, their logs read, the audited session opened; OpenVZ / Virtuozzo is declared and answers why ([`docs/md/providers.md`](docs/md/providers.md)).
- 131 of 135 commands are built; the four runtime-class commands answer `VCFT1001E` "not built yet (phase Pn …)" and exit 2.
- `aoex vcft info` lists every command and whether it is built; [`docs/md/commands.md`](docs/md/commands.md) is the same table.
- The GUI has the Containers, Stacks, Images, Volumes, Networks, Pods and Events views, the container console and the image wizard.

## The command

- Action first, the object after it; the other order (`aoex vcft container start`) is the same command.

```
aoex vcft list containers|pods|images|base-images|volumes|networks|platforms|engines|snapshots|events
aoex vcft show container|pod|image|volume|network|engine|snapshot
aoex vcft create container|pod|image|volume|network|snapshot
aoex vcft run container
aoex vcft start|stop|restart container|pod
aoex vcft kill|pause|unpause|logs|exec|attach|top|status|update|commit container
aoex vcft stats container|engine
aoex vcft delete container|pod|image|volume|network|snapshot
aoex vcft revert snapshot
aoex vcft pull|build|tag|push|load|save image
aoex vcft prune images
aoex vcft export|import volume
aoex vcft add|verify|remove platform                # an engine under management, with its credentials
aoex vcft add|remove|verify|probe engine
aoex vcft backup|restore container|volume|pod        # through prot; verify backup tests one
aoex vcft info | docs | config | check
aoex vcft set|get policy
aoex vcft serve
```

## Open source and closed source

- Open source: Podman, Docker, Kubernetes (OpenShift, OKD, K3s — a cluster as a container platform), containerd, CRI-O (read), runc/crun/youki, LXC, Incus, LXD, systemd-nspawn, Apptainer, wasmtime; images (build, pull, push, copy), OCI registries, stacks (compose, quadlet, kube).
- Closed source (`vcft.enterprise`): sandbox-runtime governance (Kata, gVisor, firecracker-containerd), signing enforcement and attestation, scanning gates and SBOM reporting, vendor registry APIs (Harbor, Quay, Artifactory projects, robots, replication), OpenVZ/Virtuozzo, Enroot, Sarus, Shifter.
- The licences: [`LICENSE`](LICENSE).

## Build and test

```sh
cargo build
cargo test
AO_VCFT_LIVE=1 CONTAINERS_STORAGE_CONF=… CONTAINERS_CONF=… cargo test -p aoex-vcft --test podman_real   # the real podman, in a store of its own
AO_VCFT_LIVE_ENGINES=<engine-dirs> cargo test -p aoex-vcft --test engines_real   # the real engines beside Podman: the directories of nerdctl, crictl, apptainer, wasmtime
scripts/aoex.sh vcft generate specs-cli     # specs/run/cli/cli.yaml from the command table
scripts/aoex.sh vcft generate man           # cli/man
```

- The command table is `lib/core/src/surface.rs`, the Podman provider `lib/podman`, the other engines' clients `lib/engines`, the operations `cli/src`; after a change regenerate the spec, the man pages and the atomic cards (`ao/scripts/build/gen-atomic-cards.py`, `gen-wf-scripts.py`).
- Local co-development builds against the sibling checkouts through a gitignored `.cargo/config.toml` `[patch]`.

## Documents

- [`docs/md/master.md`](docs/md/master.md)
- [`docs/md/architecture.md`](docs/md/architecture.md)
- [`docs/md/processing.md`](docs/md/processing.md)
- [`docs/md/assets.md`](docs/md/assets.md)
- [`docs/md/commands.md`](docs/md/commands.md)
- [`docs/md/configs.md`](docs/md/configs.md)
- [`docs/md/policies.md`](docs/md/policies.md)
- [`docs/md/providers.md`](docs/md/providers.md)
- [`docs/md/container-types.md`](docs/md/container-types.md)
- [`docs/md/images.md`](docs/md/images.md)
- [`docs/md/image-rules.md`](docs/md/image-rules.md)
- [`docs/md/image-scans.md`](docs/md/image-scans.md)
- [`docs/md/migration.md`](docs/md/migration.md)
- [`docs/md/snapshots.md`](docs/md/snapshots.md)
- [`docs/md/console.md`](docs/md/console.md)
- [`docs/md/backups.md`](docs/md/backups.md)
- [`docs/md/plans.md`](docs/md/plans.md)
- [`docs/md/schedules.md`](docs/md/schedules.md)
- [`docs/md/results.md`](docs/md/results.md)
- [`docs/md/scripts.md`](docs/md/scripts.md)
- [`docs/md/gap-analysis.md`](docs/md/gap-analysis.md)
- [`docs/md/container-parameters.md`](docs/md/container-parameters.md)
- [`docs/md/why-we-win.md`](docs/md/why-we-win.md)
