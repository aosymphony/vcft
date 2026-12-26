---
kind: positioning
---

# VCFT — Why We Win

*Container management: OCI containers and pods, system containers, sandboxed and HPC containers, Wasm modules, images and registries. The positioning; the gap analysis says for each claim what is built and what is not.*

*Companion to [gap-analysis.md](./gap-analysis.md).*

- *Consumers: sales, sales engineering, partners, product management.*

## The claims

- OCI, system, sandboxed, HPC containers and Wasm modules under one command — the scheme of the URI is the kind.
- Image trust as a policy that always holds: allowed registries, signatures, the severity a scan may find.
- AO's own containers are visible and protected, never hidden and never touched by a customer grant.

## Where it stands

- 131 of 135 commands are built (`aoex vcft info`); the runtime-class commands are not built.
- Containers are created on Podman; the other engines of [providers.md](providers.md) list, power and enter their containers.
- Image trust: image rules, signatures, scans and the bill of materials ([image-rules.md](image-rules.md), [image-scans.md](image-scans.md)).
- AO's own workloads are listed with their owner and refused to every other caller ([promises.md](promises.md) 6.1).
