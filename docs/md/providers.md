---
kind: reference
topic: providers
---

# CSMG providers

*The platforms and engines AO container management works with, how it reaches them and the phase that builds each client. No client is built yet; each provider is declared, not runnable.*

## The rules

- One provider id, several parts, one client: the family whose purpose is to drive a platform owns its client; other families contribute their own parts under the same provider id.
- A provider's state: `running` · `stopped` · `not installed` from its probes, `unknown` when a probe cannot answer; the cheap probes are polled, the slow `status` never.
- A provider declared without client code is shown greyed, with no buttons.

## The providers

| Provider | Reach | Licence | Phase | Also used by (same client) |
|---|---|---|---|---|
| Podman | libpod REST over unix socket (rootful, rootless; ssh tunnel for remote), CLI fallback | open | P1 | wlen runtime, prot drill-sandbox, pkmg provision scripts |
| Docker Engine | Docker Engine API over socket, TCP+TLS or ssh | open (Moby) / commercial (Desktop) | P1 | wlen runtime `docker` |
| containerd (+ nerdctl) | gRPC over socket (namespaces) | open | P2 | — |
| CRI-O | CRI gRPC — read and basic operations | open | P2 | — |
| runc / crun / youki | runtime classes of an engine | open | P2 | — |
| Incus | REST over unix socket / HTTPS — the client is the suite's | open | P2 | vmmg (Incus VMs) |
| LXD | REST | open | P2 | vmmg |
| LXC | `lxc-*` CLI (liblxc) | open | P2 | — |
| systemd-nspawn / machinectl | D-Bus `org.freedesktop.machine1`, machinectl | open | P2 | — |
| Proxmox LXC | Proxmox REST — the client is the suite's | open (AGPL) | P2 | vmmg |
| OpenVZ / Virtuozzo | `prlctl` / `vzctl` over ssh | open / commercial | P3 (profile only, then stub) | — |
| Kata Containers | an OCI runtime of podman, containerd, CRI-O | open | P4 | — |
| gVisor (runsc) | an OCI runtime | open | P4 | — |
| firecracker-containerd | containerd snapshotter + runtime | open | P4 | — |
| Apptainer / SingularityCE | CLI | open | P2 | wlen runtime `apptainer` (batch) |
| Enroot, Charliecloud | CLI | open | P3 | — |
| Sarus, Shifter | CLI | open | P3 (profile only) | — |
| wasmtime | CLI (`wasmtime run|serve`) | open | P2 | — |
| WasmEdge, Wasmer | CLI | open | P3 | — |
| runwasi | containerd runtime class | open | P4 | — |
| OCI registries | OCI distribution API (+ Harbor and Quay APIs for projects and robots) — the client is the suite's | open / commercial | P1 | vmmg (KubeVirt containerDisk) |
| Skopeo, Buildah | CLI | open | P1 | — |
| cosign, Notation | CLI | open | P4 | — |
| Trivy, Grype, Syft | CLI | open | P4 | — |

## Tests (target)

- Every provider: API-stub tests (recorded responses or a local stub server), command-line checks for CLI providers.
- Live only on free systems on the test host: podman, libvirt's mock driver `test:///default`, systemd-nspawn; LXC, Incus, Apptainer, wasmtime after installing them.
