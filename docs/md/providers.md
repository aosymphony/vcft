---
kind: reference
topic: providers
---

# VCFT providers

*The platforms and engines AO fault-tolerant virtualisation of containers works with, how it reaches them and the phase that builds each client. Podman is built (the crate `vcft-podman`); every other provider is declared, not runnable.*

## The rules

- One provider id, several parts, one client: the family whose purpose is to drive a platform owns its client; other families contribute their own parts under the same provider id.
- A provider's state: `running` · `stopped` · `not installed` from its probes, `unknown` when a probe cannot answer; the cheap probes are polled, the slow `status` never.
- A provider declared without client code is shown greyed, with no buttons; an engine of such a provider is registered and listed as not built (`VCFT1015E`, exit 2), with no containers.
- The scheme of an endpoint URI names its provider (`podman://`, `docker://`, `incus://` …), so no command has a `--kind`.

## The providers

| Provider | Reach | Licence | Phase | Also used by (same client) |
|---|---|---|---|---|
| Podman | the `podman` command (rootless for the caller, rootful through the system socket, remote through podman's ssh connection URL); the libpod REST API comes after | open | built | wlen runtime, prot drill-sandbox and its container kind, pkmg provision scripts |
| Docker Engine | Docker Engine API over socket, TCP+TLS or ssh | open (Moby) / commercial (Desktop) | P1 | wlen runtime `docker` |
| containerd (+ nerdctl) | gRPC over socket (namespaces) | open | P2 | — |
| CRI-O | CRI gRPC — read and basic operations | open | P2 | — |
| runc / crun / youki | runtime classes of an engine | open | P2 | — |
| Incus | REST over unix socket / HTTPS — the client is the suite's | open | P2 | vvft (Incus VMs) |
| LXD | REST | open | P2 | vvft |
| LXC | `lxc-*` CLI (liblxc) | open | P2 | — |
| systemd-nspawn / machinectl | D-Bus `org.freedesktop.machine1`, machinectl | open | P2 | — |
| Proxmox LXC | Proxmox REST — the client is the suite's | open (AGPL) | P2 | vvft |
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
| OCI registries | OCI distribution API (+ Harbor and Quay APIs for projects and robots) — the client is the suite's | open / commercial | P1 | vvft (KubeVirt containerDisk) |
| Skopeo, Buildah | CLI | open | P1 | — |
| CRIU | through Podman's checkpoint and restore (rootful engines) | open | built | — |
| cosign, Notation | CLI | open | P4 | — |
| Trivy, Grype, Syft | CLI | open | P4 | — |

## Podman — the built provider

| Engine URI | What it reaches | How |
|---|---|---|
| `podman:///user` | the caller's own Podman (rootless for a person's account) | `podman` as the caller |
| `podman:///system` | the host's rootful Podman | `podman --remote --url unix:///run/podman/podman.sock` (`podman.socket` enabled; plain `podman` when the caller is root) |
| `podman://<host>` | a remote host's Podman | `podman --remote --url ssh://<host>/run/podman/podman.sock` |
| `podman://<host>?url=<connection-url>` | a remote Podman by its connection URL (a rootless one: `ssh://app@h1/run/user/1001/podman/podman.sock`) | `podman --remote --url <connection-url>` |

- The objects on an engine are `<engine-uri>/<name>` (a container), `<engine-uri>/pod/<name>`, `<engine-uri>/volume/<name>`, `<engine-uri>/network/<name>`, `<engine-uri>/image/<reference>`.
- A bare name is the object on the default engine (`vcft.engine.default`, `podman:///user`).
- Every call runs `podman` with `LC_ALL=C`, stdin closed and a time limit (`vcft.podman.timeout`, 60 s; `vcft.podman.pull-timeout`, 1800 s for a pull, a build, a push, a load and a save); nothing is cached and nothing is invented: what podman does not answer is an error that says why (not installed, not reached, not found, no answer in time, refused, failed).
- The calls a change makes are built apart from running them, so `--dry-run` shows them and the run makes them.
- The engine's own store, configuration and credentials are the engine's: vcft reads `CONTAINERS_CONF`, `CONTAINERS_STORAGE_CONF` and `REGISTRY_AUTH_FILE` as podman does, and passes them on.
- Checkpoint and restore need a rootful engine: Podman refuses them rootless, and vcft says so (`VCFT1052E`) before it asks.

## The base-image catalogue

| Name | Reference | What |
|---|---|---|
| `ubuntu-24.04` | `docker.io/library/ubuntu:24.04` | Ubuntu 24.04 LTS (Noble Numbat) |
| `ubuntu-22.04` | `docker.io/library/ubuntu:22.04` | Ubuntu 22.04 LTS (Jammy Jellyfish) |
| `debian-12` | `docker.io/library/debian:12` | Debian 12 (bookworm) |
| `debian-12-slim` | `docker.io/library/debian:12-slim` | Debian 12, the slim variant |
| `alpine-3` | `docker.io/library/alpine:3` | Alpine Linux 3, its newest release |
| `fedora-42` | `registry.fedoraproject.org/fedora:42` | Fedora 42 |
| `rockylinux-9` | `quay.io/rockylinux/rockylinux:9` | Rocky Linux 9 |
| `almalinux-9` | `docker.io/library/almalinux:9` | AlmaLinux OS 9 |
| `opensuse-leap-15.6` | `registry.opensuse.org/opensuse/leap:15.6` | openSUSE Leap 15.6 |

- Each entry is a registry, a repository and a tag — the publisher's own registry or Docker's official library.
- A tag moves; its digest is resolved at the pull and verified (see `images.md`), never written into the catalogue.

## Tests

- The Podman client: its readers against recorded answers (`podman … --format json`), its plans, its URIs; the command against a stand-in podman (`cli/tests/fixtures/podman-stub.sh`).
- Live (`AO_VCFT_LIVE=1`): the real rootless Podman in a store of the test's own (`CONTAINERS_STORAGE_CONF`, `CONTAINERS_CONF`), never the user's images, containers or volumes; only `docker.io/library/alpine` and `docker.io/library/ubuntu:24.04` are pulled; every container made is removed.
- Live only on free systems on the test host: podman, libvirt's mock driver `test:///default`, systemd-nspawn; LXC, Incus, Apptainer, wasmtime after installing them.
