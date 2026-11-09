# ao-csmg — container management

**The customer's containers — OCI containers and pods, system containers, sandboxed and HPC containers, Wasm modules — and the images and registries they come from.** csmg is THE client per container engine: wlen and prot use its providers. A container here is never the archive container of a package (that is ctnr).

> **product · application · member of vmcs · container** · surfaces: **CLI** (`aoex csmg`) · **REST** (`aoex csmg serve`, `/api/v1/csmg`) · **GUI** (group Estate operations)

- A member of the suite [ao-vmcs](../ao-vmcs/README.md), which holds the hosts under management and the combined estate view.

## Where it stands

- Phase P0, the skeleton: the command, its catalogues, its REST API and its GUI windows; it manages nothing yet.
- 4 of 79 commands are built; every other one answers `CSMG1001E` "not built yet (phase Pn …)" and exits 2.
- `aoex csmg info` lists every command with its phase; [`docs/md/commands.md`](docs/md/commands.md) is the same table.

## The command

```
aoex csmg container list|show|create|run|start|stop|restart|kill|pause|unpause|delete|logs|exec|attach|stats|top|update|checkpoint|restore|status
aoex csmg pod list|show|create|start|stop|delete
aoex csmg stack list|show|apply|down|delete
aoex csmg image list|show|pull|build|tag|push|copy|delete|prune|sign|verify|scan|sbom|convert
aoex csmg registry list|show|add|update|remove|catalog|tags
aoex csmg network list|show|create|delete
aoex csmg volume list|show|create|delete|export|import
aoex csmg runtime list|show|register|unregister
aoex csmg engine list|show|check|probe
aoex csmg snapshot list|create|revert|delete
aoex csmg stats
aoex csmg info
aoex csmg docs
aoex csmg config
aoex csmg check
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
scripts/aoex.sh csmg generate specs-cli     # specs/run/cli/cli.yaml from the command table
scripts/aoex.sh csmg generate man           # cli/man
```

- The command table is `lib/core/src/surface.rs`; after a change regenerate the spec, the man pages and the atomic cards (`ao-ao/scripts/build/gen-atomic-cards.py`, `gen-wf-scripts.py`).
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
- [`docs/md/plans.md`](docs/md/plans.md)
- [`docs/md/schedules.md`](docs/md/schedules.md)
- [`docs/md/results.md`](docs/md/results.md)
- [`docs/md/scripts.md`](docs/md/scripts.md)
- [`docs/md/gap-analysis.md`](docs/md/gap-analysis.md)
- [`docs/md/why-we-win.md`](docs/md/why-we-win.md)
