---
kind: reference
topic: providers
---

# VCFT providers

*The platforms and engines AO FT Container virtualisation works with, how it reaches them and the phase that builds each client. Podman is built (the crate `vcft-podman`), and so are containerd, the CRI of containerd and CRI-O, Incus, LXD, LXC, systemd-nspawn, Apptainer and wasmtime (the crate `vcft-engines`, one module each); every other provider is declared, not runnable.*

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
| containerd (+ nerdctl) | `nerdctl` on the daemon's socket (namespaces); its CRI through `crictl` | open | built | — |
| CRI-O | the CRI on its socket through `crictl` (the CRI's gRPC client) | open | built | — |
| runc / crun / youki | runtime classes of an engine | open | P2 | — |
| Incus | REST over unix socket / HTTPS (`curl`); a session through `incus exec` | open | built | vvft (Incus VMs, its own client) |
| LXD | REST over unix socket / HTTPS (`curl`); a session through `lxc exec` | open | built | vvft |
| LXC | `lxc-ls`, `lxc-start`, `lxc-stop`, `lxc-attach` (liblxc) | open | built | — |
| systemd-nspawn / machinectl | `machinectl` (systemd-machined, `org.freedesktop.machine1`), `journalctl` | open | built | — |
| Proxmox LXC | Proxmox REST — the client is the suite's | open (AGPL) | P2 | vvft |
| OpenVZ / Virtuozzo | `prlctl` / `vzctl` over ssh | open / commercial | P3 (declared: the answer says the client is the Enterprise edition's, not built) | — |
| Kata Containers | an OCI runtime of podman, containerd, CRI-O | open | P4 | — |
| gVisor (runsc) | an OCI runtime | open | P4 | — |
| firecracker-containerd | containerd snapshotter + runtime | open | P4 | — |
| Apptainer / SingularityCE | `apptainer instance …`, `apptainer exec instance://…` | open | built | wlen runtime `apptainer` (batch) |
| Enroot, Charliecloud | CLI | open | P3 (declared: no engine to ask, the answer says so) | — |
| Sarus, Shifter | CLI | open | P3 (profile only) | — |
| wasmtime | `wasmtime run`, as processes vcft keeps | open | built | — |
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

## The engines beside Podman

- Their clients are the crate `vcft-engines` (`lib/engines`), one module per engine; the CLI reaches them in `cli/src/engines.rs`.
- The commands on them: `list containers`, `list pods` (the CRI's pod sandboxes), `show container`, `status container`, `start` · `stop` · `restart container`, `logs container`, `exec container` (the audited session), `list engines`, `show engine`, `verify engine`, `probe engine`, `add engine`, `remove engine`.
- Every other command on such an engine is refused and says what vcft does there (`VCFT1029E`).
- What an engine does not have is refused with the engine's reason, never imitated.
- The client programs are looked up in the directories of `vcft.engines.path` first, then on PATH; a call has the time limit `vcft.podman.timeout`.
- Every call runs with `LC_ALL=C` and stdin closed; `--dry-run` shows the calls a power act would make.
- `logs container --follow` is the engine's own stream: `nerdctl logs --follow`, `crictl logs --follow`, `journalctl --follow`, `tail -F` of an Apptainer instance's or a Wasm module's log until its process ends; the console log of Incus and LXD is read, not followed (the answer says so).
- A session is audited as on Podman (`VCFT1070I` opened, `VCFT1071I` closed, both in the events); its shell notes its pid in `/tmp/.vcft-session-<id>` of the container, and a terminal that hangs up ends that shell (HUP, then KILL) before the session is recorded as closed.
- An AO workload (label `ao.owner`; on Incus and LXD the instance's `user.ao.owner`) is changed by its owner only, as on Podman.

| Engine URI | What it reaches |
|---|---|
| `<scheme>:///user` | the caller's own: rootless containerd, the caller's LXC containers, Apptainer instances, Wasm modules, the Incus user socket |
| `<scheme>:///system` | the host's engine, through its socket or its tools |
| `<scheme>://<host>` | another host's: Incus and LXD over HTTPS (`<host>[:8443]`), every other engine over ssh |

- The schemes: `containerd`, `containerd+cri`, `crio`, `incus`, `lxd`, `lxc`, `nspawn`, `apptainer` (and `sif`), `wasm`; declared: `openvz`, `enroot`, `charliecloud`.
- Options follow a `?`: `socket=<path>`, `namespace=<containerd namespace>`, `project=<Incus/LXD project>`, `remote=<the incus/lxc client's remote>`, `lxcpath=<path>`, `client=singularity`.
- A container is `<engine-uri>/<name>`; an engine URI with options is registered (`add engine`) and its containers are found by that prefix.
- An Incus or LXD container in another project is `<engine-uri>/<project>/<name>`.

| Engine | List | Power | Logs | Session | Proven |
|---|---|---|---|---|---|
| containerd (`containerd://`) | a namespace's containers (`nerdctl ps`, `container inspect`) | start · stop · restart | `nerdctl logs` | `nerdctl exec` | live: rootless containerd 2.4 with nerdctl 2.4 |
| containerd's CRI (`containerd+cri://`) | pod sandboxes and their containers (`crictl pods`, `crictl ps -a`) | start of a created container, stop of a running one; restart refused (the CRI has none: the kubelet restarts) | `crictl logs` | `crictl exec` | live: version and lists on rootless containerd's CRI; pods, containers and acts against recordings only |
| CRI-O (`crio://`) | as containerd's CRI, on `/var/run/crio/crio.sock` | as containerd's CRI | `crictl logs` | `crictl exec` | tested against recordings only |
| Incus (`incus://`) | the containers of every project (`GET /1.0/instances`); virtual machines are vvft's | start · stop · restart (`PUT …/state`, the operation waited for) | the console log (`GET …/console`) | `incus exec` (the exec websocket); a remote server through the client's remote (`?remote=`) | live, reads only: verify, list, show and status over HTTPS against Incus 6.0; power, console log and session against recordings only |
| LXD (`lxd://`) | as Incus | as Incus | as Incus | `lxc exec` | tested against recordings only |
| LXC (`lxc://`) | `lxc-ls --fancy` | start · stop · restart (stop, then start) | refused: LXC keeps a container's output only when it was started with a log file | `lxc-attach` | tested against recordings only |
| systemd-nspawn (`nspawn://`) | the running containers of systemd-machined and the images that rest (`machinectl list`, `list-images`); registered VMs are vvft's | start · poweroff · reboot (without the right in polkit machined's refusal is the answer) | the unit's journal (`journalctl --unit systemd-nspawn@<name>`) | `machinectl shell` | live: verify and the list (systemd 257); containers, acts, journal and shell against recordings only |
| Apptainer / SingularityCE (`apptainer://`) | the caller's instances (`instance list --json`) | start from its image (`…/<name>?image=<file.sif>`: an instance exists only while it runs) · stop · restart | the instance's two log files | `apptainer exec instance://<name>` | live: Apptainer 1.5, unprivileged |
| wasmtime (`wasm:///user`) | the modules vcft keeps (`$AO_DATA/vcft/wasm/<name>.json`), running while their process lives | run from a module file (`…/<name>?module=<file.wasm>`) · stop (SIGTERM, then SIGKILL) · start again | the module's output | refused: a module has no shell | live: wasmtime 51 |
| OpenVZ / Virtuozzo (`openvz://`) | — | — | — | — | declared only: the client is the Enterprise edition's and is not built |
| Enroot, Charliecloud (`enroot://`, `charliecloud://`) | — | — | — | — | declared only: no engine to ask — a container is a process of its job |

- The recorded answers are `lib/engines/fixtures/<engine>.json`: containerd's and Apptainer's were recorded from the real engines, the CRI's, Incus's and LXD's, LXC's and nspawn's containers follow the documented answers of their API or tools.
- The live test is `cli/tests/engines_real.rs` (`AO_VCFT_LIVE_ENGINES=<directories of the engines' programs>`).
- The command on stand-in programs (a `machinectl`, a `journalctl`, a `curl` answering as the Incus API, an `incus`): `cli/tests/engines_stub.rs`.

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
- The engines beside Podman: each client against its recorded answers (`lib/engines/fixtures/`), the wasmtime client against a stand-in `wasmtime`; live (`AO_VCFT_LIVE_ENGINES`, `cli/tests/engines_real.rs`) rootless containerd with nerdctl, its CRI with crictl, Apptainer (`AO_VCFT_LIVE_SIF`), wasmtime and machinectl — the test touches only the container, instance and module it made.
