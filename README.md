# ao-csmg — container management

**The customer's containers — OCI containers and pods, system containers, sandboxed and HPC containers, Wasm modules — and the images and registries they come from.** csmg is THE client per container engine: wlen and prot use its providers. A container here is never the archive container of a package (that is ctnr).

> **product · application · member of vmcs · container** · surfaces: **CLI** (`aoex csmg`) · **REST** (`aoex csmg serve`, `/api/v1/csmg`) · **GUI** (group Estate operations)

- A member of the suite [ao-vmcs](../vmcs/README.md), which holds the hosts under management and the combined estate view.

## Where it stands

- The first live slice is built on Podman (`lib/podman`): containers, images (pull verified by digest, build, commit, load, save, the base-image catalogue), volumes, networks, pods, snapshots (commit; CRIU checkpoint on a rootful engine), the engine registry and csmg's events.
- 65 of 94 commands are built; every other one answers `CSMG1001E` "not built yet (phase Pn …)" and exits 2.
- `aoex csmg info` lists every command with its phase; [`docs/md/commands.md`](docs/md/commands.md) is the same table.
- The GUI has the Containers, Images, Volumes, Networks, Pods and Events views, the container console and the image wizard.

## The command

- Verb first, the object after it; the other order (`aoex csmg container start`) is the same command.

```
aoex csmg list containers|pods|images|base-images|volumes|networks|engines|snapshots|events
aoex csmg show container|pod|image|volume|network|engine|snapshot
aoex csmg create container|pod|image|volume|network|snapshot
aoex csmg run container
aoex csmg start|stop|restart container|pod
aoex csmg kill|pause|unpause|logs|exec|attach|top|status|update|commit container
aoex csmg stats container|engine
aoex csmg delete container|pod|image|volume|network|snapshot
aoex csmg revert snapshot
aoex csmg pull|build|tag|push|load|save image
aoex csmg prune images
aoex csmg export|import volume
aoex csmg add|remove|verify|probe engine
aoex csmg backup|restore container|volume|pod        # P4: cards calling prot
aoex csmg info | docs | config | check
aoex csmg policy set|get
aoex csmg serve
```

## The editions

- Community: Podman, Docker, containerd, CRI-O (read), runc/crun/youki, LXC, Incus, LXD, systemd-nspawn, Apptainer, wasmtime; images (build, pull, push, copy), OCI registries, stacks (compose, quadlet, kube).
- Enterprise (`csmg.enterprise`): sandbox-runtime governance (Kata, gVisor, firecracker-containerd), signing enforcement and attestation, scanning gates and SBOM reporting, vendor registry APIs (Harbor, Quay, Artifactory projects, robots, replication), OpenVZ/Virtuozzo, Enroot, Sarus, Shifter.
- The licences: [`LICENSE`](LICENSE).

## Build and test

```sh
cargo build
cargo test
AO_CSMG_LIVE=1 CONTAINERS_STORAGE_CONF=… CONTAINERS_CONF=… cargo test -p aoex-csmg --test podman_real   # the real podman, in a store of its own
scripts/aoex.sh csmg generate specs-cli     # specs/run/cli/cli.yaml from the command table
scripts/aoex.sh csmg generate man           # cli/man
```

- The command table is `lib/core/src/surface.rs`, the Podman provider `lib/podman`, the operations `cli/src`; after a change regenerate the spec, the man pages and the atomic cards (`ao/scripts/build/gen-atomic-cards.py`, `gen-wf-scripts.py`).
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
- [`docs/md/images.md`](docs/md/images.md)
- [`docs/md/snapshots.md`](docs/md/snapshots.md)
- [`docs/md/console.md`](docs/md/console.md)
- [`docs/md/backups.md`](docs/md/backups.md)
- [`docs/md/plans.md`](docs/md/plans.md)
- [`docs/md/schedules.md`](docs/md/schedules.md)
- [`docs/md/results.md`](docs/md/results.md)
- [`docs/md/scripts.md`](docs/md/scripts.md)
- [`docs/md/gap-analysis.md`](docs/md/gap-analysis.md)
- [`docs/md/why-we-win.md`](docs/md/why-we-win.md)
