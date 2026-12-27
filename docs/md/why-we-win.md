---
kind: positioning
---

# VCFT — Why We Win

*Container management: OCI containers and pods, system containers, sandboxed and HPC containers, Wasm modules, images and registries. The positioning; the gap analysis says for each claim what is built and what is not.*

*Companion to [gap-analysis.md](./gap-analysis.md).*

- *Consumers: sales, sales engineering, partners, product management.*

## The claims

- OCI, system, sandboxed, HPC containers and Wasm modules under one command — the scheme of the URI is the kind.
- Image trust as a rule checked before every start: signatures and the severity a scan may find; the closed source build refuses the start, the open one warns.
- AO's own containers are visible and protected, never hidden and never touched by a customer grant.

## Where it stands

- Every command of the table is built (`aoex vcft info`).
- Containers are created on Podman; on the other engines of [providers.md](providers.md) containers are listed, powered and entered as far as the engine has the act.
- Image trust: image rules, signatures, scans and the bill of materials ([image-rules.md](image-rules.md), [image-scans.md](image-scans.md)).
- AO's own workloads are listed with their owner and refused to every other caller ([promises.md](promises.md) 6.1).
