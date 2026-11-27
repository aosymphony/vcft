---
kind: reference
---

# VCFT assets

## What vcft manages, and what it reads and writes

*Consumers: engineers, operators, sales engineering*

## What it manages

| Object | Identity | What it carries |
|---|---|---|
| OCI container | `podman:///user/<name>`, `podman://h1/<name>`, `docker://h1/<name>`, `containerd://h1/<ns>/<id>`, `crio://node1/<id>` (read-only) | image, runtime, state, limits, mounts, ports, labels, owner |
| pod | `<engine-uri>/pod/<name>` | its containers and its network |
| system container | `incus://h2/<project>/<name>`, `lxc://h3/<name>`, `nspawn://h1/<machine>`, `openvz://h4/<ctid>`, `proxmox://pve1/node1/lxc/201` | the same `container` commands; the scheme is the kind |
| runtime class | `runtime:<engine-uri>#kata|gvisor|runc|crun|youki|wasmtime-shim` | registered in an engine; a container names it at create |
| HPC instance | `apptainer://h1/instance/<name>`, `enroot://h1/<name>` | long-running only; batch runs are wlen's |
| Wasm module | `wasm://h1/<runtime>/<name>` | wasmtime serve, WasmEdge, Wasmer, or OCI through runwasi |
| image | `oci://registry/repo:tag@digest`, `sif://h1/path.sif` | layers, labels, signatures, SBOM, scan result |
| registry | `oci://registry.example` | Harbor, Quay, Docker Hub, GHCR, Artifactory, Nexus, Zot, distribution, ECR/ACR/GCR |
| stack | its compose file, quadlet directory or kube YAML on an engine | the containers it brings up |
| network, volume | `<engine-uri>/network/<name>`, `<engine-uri>/volume/<name>` | engine networks and volumes |

## Which of them are assets

- Hosts, VMs, system containers and registries are assets in uasm, written through icas on create and delete and reconciled by disc sweeps.
- OCI containers and pods are not assets: they are ephemeral; the image and the stack are recorded instead, the running containers are a live view.

## What it reads and writes

- Reads: its compiled catalogues (messages, settings, the command table, the base-image catalogue), its documents (`$AO_HOME/vcft/docs/md`, else the checkout's), its settings' environment files (`$AO_HOME/config/vcft/`), the engine registry (the estate inventory's, family invt: `<estate store>/invt/platforms.yaml`, else `$AO_DATA/invt/platforms.yaml`), the engines' objects live through their providers.
- Writes: the engines' objects it is asked to change (containers, pods, images, volumes, networks, snapshots), its events (`$AO_DATA/vcft/events.jsonl`), checkpoint archives and exports under `$AO_DATA/vcft/`, the engine registry, its messages (the family's message file under `$AO_DATA`), the parameter policies set by `aoex vcft set policy`, the REST server's run records.
- A container labelled `ao.owner` is listed with its owner and changed by its owner only.
