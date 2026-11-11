---
kind: manifesto
area: common
---

# The AO Container Management Manifesto

*Containers, managed like everything else.*

`csmg` is a product of the suite vmcs: the customer's containers — OCI containers and pods, system containers, sandboxed and HPC containers, Wasm modules — and the images and registries they come from; the one client per container engine the other families use. It answers to the AO manifesto and to the product creed. Doing its work, we have come to value:

- **One way across engines** over one tool per runtime
- **The image proven** over the image pulled
- **One client per engine** over a client in every family
- **The container recorded** over the container that was just started

*What we value less is not thrown away; it serves. But appearances multiply without end, and only two things are infinite: the universe and human stupidity. The work is finite. Where the endless meets the finite, the finite decides.*

**Substance decides; appearance serves.**

## Propositions

- **1** A container is a workload like any other: started, stopped, inspected, restored and retired as an activity of AO.
  - **1.1** Every action has its parameters written down, its rights checked and its run kept.
- **2** Every kind of container is managed in the same words.
  - **2.1** OCI, system, sandboxed, HPC and Wasm differ in their runtimes, not in how they are managed.
- **3** csmg is the one client of each container engine.
  - **3.1** wlen and prot reach an engine through csmg's providers, not through their own.
- **4** An image is known before it runs: where it came from, who signed it, what is in it.
  - **4.1** Signing, scanning and the bill of materials are meant to be gates, not reports read afterwards.
- **5** A registry is part of the estate and is managed with it.
- **6** Every container has one owner.
  - **6.1** AO's own workloads are shown with their owner and are not changed from csmg.
  - **6.2** Batch HPC jobs are wlen's. The archive containers inside a package are ctnr's.
- **7** A command not yet built says so, with its phase, and exits; it never pretends to have done something.

## Maxims

1. *A container started by hand is a server nobody owns.*
2. *The image nobody can trace is trusted by everybody who runs it.*
