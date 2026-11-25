---
kind: reference
topic: providers
---

# VCFT providers

*The platforms and engines AO FT Container virtualisation works with, how it reaches them and the phase that builds each client. Podman (the crate `vcft-podman`), Docker Engine (`vcft-docker`), Proxmox LXC (`vcft-proxmox`) and the sandboxed, WebAssembly, HPC and non-Linux engines of `vcft-types` are built; every other provider is declared, not runnable. [`container-types.md`](container-types.md) is the coverage by type.*

## The rules

- One provider id, several parts, one client: the family whose purpose is to drive a platform owns its client; other families contribute their own parts under the same provider id.
- A provider's state: `running` · `stopped` · `not installed` from its probes, `unknown` when a probe cannot answer; the cheap probes are polled, the slow `status` never.
- A provider declared without client code is shown greyed, with no buttons; an engine of such a provider is registered and listed as not built (`VCFT1015E`, exit 2), with no containers.
- The scheme of an endpoint URI names its provider (`podman://`, `docker://`, `incus://` …), so no command has a `--kind`.

## The providers

| Provider | Reach | Licence | Phase | Also used by (same client) |
|---|---|---|---|---|
| Podman | the `podman` command (rootless for the caller, rootful through the system socket, remote through podman's ssh connection URL); the libpod REST API comes after | open | built | wlen runtime, prot drill-sandbox and its container kind, pkmg provision scripts |
| Docker Engine | Docker Engine API over the engine's unix socket, TCP with TLS (a client certificate where the engine asks one) or ssh (`docker system dial-stdio`) | open (Moby) / commercial (Desktop) | built | wlen runtime `docker` |
| containerd (+ nerdctl) | gRPC over socket (namespaces) | open | P2 | — |
| CRI-O | CRI gRPC — read and basic operations | open | P2 | — |
| runc / crun / youki | runtime classes of an engine | open | P2 | — |
| Incus | REST over unix socket / HTTPS — the client is the suite's | open | P2 | vvft (Incus VMs) |
| LXD | REST | open | P2 | vvft |
| LXC | `lxc-*` CLI (liblxc) | open | P2 | — |
| systemd-nspawn / machinectl | D-Bus `org.freedesktop.machine1`, machinectl | open | P2 | — |
| Proxmox LXC | Proxmox VE REST API (`/api2/json`) with vvft's transport and login (`vvft-remote`); the console over termproxy | open (AGPL) | built | vvft (Proxmox VMs) |
| OpenVZ / Virtuozzo | `prlctl` / `vzctl` over ssh | open / commercial | P3 (profile only, then stub) | — |
| Kata Containers | the containers of containerd (or Docker) whose runtime is the Kata shim, through `nerdctl` (`docker`) | open | built | — |
| gVisor (runsc) | the containers of Podman, containerd or Docker whose runtime is runsc, through the host engine's command | open | built | — |
| Firecracker | the Firecracker API on each microVM's unix socket; firecracker-containerd's containers through `nerdctl` | open | built | vvft (Firecracker microVMs as VMs: its own client) |
| Apptainer / SingularityCE | CLI | open | P2 | wlen runtime `apptainer` (batch) |
| Enroot, Charliecloud | CLI | open | P3 | — |
| Shifter | `shifterimg`, `shifter` over ssh; the image gateway's API | open | built | — |
| Sarus | CLI | open | P3 (profile only) | — |
| wasmtime | CLI (`wasmtime run|serve`) | open | P2 | — |
| WasmEdge | `wasmedge` as a process vcft keeps; the runwasi shim's containers through `nerdctl` | open | built | — |
| Spin | `spin up` as a process vcft keeps; the Spin shim's containers through `nerdctl` | open | built | — |
| Wasmer | CLI | open | P3 | — |
| runwasi | containerd runtime class | open | P4 | — |
| FreeBSD jails | `jls`, `jail`, `jexec` over ssh or on the host | open | built | — |
| Solaris / illumos zones | `zoneadm`, `zlogin` over ssh or on the host | commercial (Solaris) / open (illumos) | built | — |
| Windows containers | the Docker Engine of a Windows host (TCP, TLS, ssh) through the `docker` client | commercial | built | — |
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

## Platforms — the engines under management

- A platform is a container engine vcft manages: an entry of the engine registry and, for an engine reached over its API, its credentials.
- `aoex vcft add platform --target <uri> [--name <name>] [--credentials <file>]` registers it; on a registered platform `--credentials` replaces its credentials.
- `aoex vcft verify platform --target <uri>` is the connection test, read-only: the version, the nodes of a Proxmox cluster, the count of its containers and images.
- `aoex vcft remove platform --target <uri>` takes it off the registry and forgets its credentials; its containers keep running.
- `aoex vcft list platforms` lists the registered platforms and the whole provider table: every engine is offered, one whose client is not built yet with its phase.
- The credentials file is `KEY=value` lines, mode 0600; vcft checks its keys, copies the TLS files it names and writes `$AO_HOME/config/vcft/credentials/<platform>.env` (0600, the directory 0700).
- No answer, message or event carries a value of the credentials: the keys only.
- A platform's containers and images join `list containers` and `list images`; `show`, `status`, `start`, `stop`, `restart`, `kill`, `logs` and `exec container` take a container on it.
- Every other command says that it is not offered on that platform (`VCFT1077E`, exit 2) and does nothing.
- The GUI's window Containers ▸ Platforms adds, tests, edits and removes platforms and lists a platform's containers with start, stop, restart and the console.

## Docker Engine

| Engine URI | What it reaches | How |
|---|---|---|
| `docker:///system` | the host's Docker Engine | the unix socket `/var/run/docker.sock` |
| `docker:///user` | the caller's rootless Docker Engine | the unix socket `$XDG_RUNTIME_DIR/docker.sock` |
| `docker://<host>[:2376]` | a remote engine | TLS; `CA_FILE`, and `CERT_FILE` with `KEY_FILE` where the engine asks a client certificate |
| `docker+ssh://[<user>@]<host>[:<port>]` | a remote engine through ssh | `ssh <host> docker system dial-stdio` with the service account's keys |

| Credentials key | Meaning |
|---|---|
| `URL` | the connection, before the one the URI implies: `unix:///path`, `tcp://host:2375` (plain, a lab), `https://host:2376`, `ssh://user@host` |
| `CA_FILE` | the engine's CA (PEM) |
| `CERT_FILE`, `KEY_FILE` | the client's certificate and key (PEM), together |
| `INSECURE` | `true` leaves a lab's certificate unchecked |
| `SSH_DIAL` | the command that joins ssh to the engine's socket where it is not `docker system dial-stdio` |

- The client speaks HTTP/1.1 over the stream itself (`vcft-wire`); TLS is `openssl s_client` and ssh is `ssh`, each a child whose standard input and output are the stream.
- A container on an engine is `<engine-uri>/<name>`.
- Built: the version, the containers, the images, one container, start, stop, restart, kill, pause, unpause, the log (followed too) and exec — a command, or a shell in a terminal (the console).
- Not built on Docker Engine: create, run, delete, update, commit, the image changes, volumes, networks, snapshots.
- A hung-up session is ended inside the container by the pid its shell noted, as on Podman.

## Proxmox LXC

| URI | What it names |
|---|---|
| `proxmox://<host>[:8006]` | the platform: a Proxmox VE node or cluster (the same URI a VM platform of vvft has) |
| `proxmox://<host>:8006/<node>/<vmid>` | a container; also `…/<node>/lxc/<vmid>`, `…/<vmid>` and `…/<name>` (its node read from the cluster) |

| Credentials key | Meaning |
|---|---|
| `TOKEN_ID`, `TOKEN` | an API token (`user@realm!name` and its secret) |
| `USER`, `PASSWORD` | a user whose ticket Proxmox VE 8's terminal asks for (it refuses API tokens there) |
| `URL` | the API's base URL when it is not `https://<host>:<port>` |
| `CA_FILE`, `INSECURE` | the platform's CA (PEM); `true` leaves a lab's certificate unchecked |

- Built: the containers (`/cluster/resources`, type lxc; templates left out), one container's state, start, stop (a clean shutdown, stopped hard after `--timeout`), kill (stopped at once), restart (reboot), and the console (termproxy over a websocket; Ctrl-] leaves it).
- A power act is a Proxmox task; vcft waits for its end and reports what it says.
- vcft never creates, changes or deletes a Proxmox container; a container's log stays inside it, and its templates are no images of vcft's.

## Sandboxed, WebAssembly, HPC and non-Linux engines

- The crate `vcft-types` has one client per engine: gVisor, Kata Containers, Firecracker, WasmEdge, Spin, Shifter, FreeBSD jails, Solaris / illumos zones, Windows containers.
- Each is added, verified and removed as a platform and takes no credentials of vcft's: it is reached with the caller's own programs and keys (the host engine's command, ssh, the docker client's certificates).
- Built on them: the list, one container and its state, start, stop, restart where the engine has the act, the log and the session; an act an engine does not have is refused with the engine's reason.
- Their URIs, what each engine lists and how far each is proven: [`container-types.md`](container-types.md).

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

- The Docker Engine client: its readers, power acts, log and exec against a recorded engine on a unix socket; its URIs and endpoints.
- The Proxmox LXC client: its readers and power tasks against recorded answers (vvft's `Recorded` transport).
- The wire: HTTP/1.1 bodies (chunked, by length, to the end), the upgrade, websocket frames.
- The Podman client: its readers against recorded answers (`podman … --format json`), its plans, its URIs; the command against a stand-in podman (`cli/tests/fixtures/podman-stub.sh`).
- Live (`AO_VCFT_LIVE=1`): the real rootless Podman in a store of the test's own (`CONTAINERS_STORAGE_CONF`, `CONTAINERS_CONF`), never the user's images, containers or volumes; only `docker.io/library/alpine` and `docker.io/library/ubuntu:24.04` are pulled; every container made is removed.
- Live only on free systems on the test host: podman, libvirt's mock driver `test:///default`, systemd-nspawn; LXC, Incus, Apptainer, wasmtime after installing them.
