---
kind: reference
topic: container-types
---

# VCFT container types

*Every type of container AO FT Container virtualisation covers, engine by engine: what vcft does on it, how far that is proven and how the engine is reached. The engine table is `lib/core/src/providers.rs`; the type of an engine is the subclass of its provider part (`specs/providers/<provider>.yaml`, class container).*

## The types

| Type | Key | What it is |
|---|---|---|
| OCI containers | `oci` | an OCI container engine or runtime on a host |
| Container orchestrators | `orchestrator` | an orchestrator that places and runs containers across nodes |
| System containers | `system` | a container that runs a whole operating system |
| HPC and scientific | `hpc` | an unprivileged container runtime of HPC systems |
| Sandboxed | `sandboxed` | a container isolated by a user-space kernel or a microVM |
| WebAssembly | `wasm` | a WebAssembly runtime that runs modules as containers |
| Non-Linux | `non-linux` | the containers of other operating systems |

## The states

| State | Meaning |
|---|---|
| live | run against the real engine, through `aoex vcft`; the row names the version and what was not run |
| recordings | the client is built and tested on the engine's answers written from its documentation, and through the CLI with stand-in programs; never run against the engine |
| declared | the engine is in the table and is offered greyed; its client is not built |

## The coverage

| Engine | Type | List | Power | Console | Logs | State | How reached |
|---|---|---|---|---|---|---|---|
| Podman | oci | yes | start, stop, restart, kill, pause, unpause | exec | yes, followed | live | the `podman` command: the caller's, the host's socket, ssh |
| Docker Engine | oci | yes | start, stop, restart, kill, pause, unpause | exec | yes, followed | live: Docker Engine 29 over its unix socket; TLS on the same API as Podman serves it; ssh not run | Docker Engine API: unix socket, TLS, ssh |
| Kubernetes (OpenShift, OKD, K3s) | orchestrator | the pods with the containers inside, the workloads (Deployments, StatefulSets, DaemonSets) | restart workload (rollout restart), scale workload, delete pod; start, stop, pause and kill of a container refused | exec (the API's websocket) | yes, followed | live: kind (Kubernetes v1.37.0) read and changed, a lab K3s read | the cluster's API with a bearer token or a kubeconfig |
| Docker Swarm | orchestrator | the services' tasks (containers), the services (workloads), the nodes, the stacks, the networks; the names of the secrets and configs | restart, scale, update, rollback and delete workload, update node (active, pause, drain); start, stop, pause and kill of a container refused | refused: the node's own Docker engine has the session | yes, followed | live: Docker 29.10, two nodes, services on the host's network; overlay networks and published ports not proven | the Docker Engine API of a manager: unix socket, TLS, ssh |
| Nomad | orchestrator | the tasks of the allocations (containers), the jobs by task group (workloads), the nodes | restart, scale, update, rollback and delete workload, update node (active, pause, drain); start, stop, pause and kill of a container refused | refused: the Docker engine of its node has the session | yes; followed: the standard output | live: Nomad 2.1, one node, the docker driver; the ACL token and a drain on recordings | the HTTP API of an agent, TLS, an ACL token |
| containerd | oci | a namespace's containers; its CRI's pod sandboxes and their containers | start, stop, restart (the CRI: start and stop, restart refused — the kubelet restarts) | exec | yes, followed | live: rootless containerd 2.4 with nerdctl 2.4; the CRI's pods, containers and acts on recordings | `nerdctl` on the daemon's socket; its CRI through `crictl` |
| CRI-O | oci | pod sandboxes and their containers | start, stop; restart refused (the kubelet restarts) | exec | yes, followed | recordings | the CRI on its socket through `crictl` |
| Incus | system | the containers of every project (virtual machines are vvft's) | start, stop, restart; create, delete, snapshots (against a stand-in) | `incus exec` | the console log, read, not followed | live for verify, list, show and status (Incus 6.0); power, console log and session on recordings | REST over unix socket / HTTPS |
| LXD | system | as Incus | start, stop, restart; create, delete, snapshots (against a stand-in) | `lxc exec` | the console log, read, not followed | recordings | REST over unix socket / HTTPS |
| LXC | system | yes | start, stop, restart | `lxc-attach` | refused: LXC keeps a container's output only when it was started with a log file | recordings | `lxc-ls`, `lxc-start`, `lxc-stop`, `lxc-attach` |
| systemd-nspawn | system | the running containers and the images that rest | start, poweroff, reboot | `machinectl shell` | the unit's journal, followed | live for verify and the list (systemd 257); containers, acts, journal and shell on recordings | `machinectl`, `journalctl` |
| Proxmox LXC | system | yes | start, stop, restart, kill | the container's terminal | no: the log stays inside | live: Proxmox VE 8.4 | Proxmox VE REST API |
| OpenVZ / Virtuozzo | system | — | — | — | — | declared: the client is not built | — |
| Apptainer / SingularityCE | hpc | the caller's instances | start from its image, stop, restart | exec in the instance | the instance's two log files, followed | live: Apptainer 1.5, unprivileged | `apptainer instance …`, `apptainer exec instance://…` |
| Enroot | hpc | the caller's root filesystems and the containers that run on them | refused: a container starts and ends with its job; a root filesystem at rest is deleted | exec in a running one | refused: the job's output | live: Enroot 4.2, unprivileged | `enroot list --fancy`, `enroot exec`, `enroot remove` |
| podman-hpc | hpc | the containers of its own store | start, stop, restart, delete | exec | yes, followed | live: podman-hpc 1.2, rootless | `podman-hpc …`, on the node or over ssh |
| Charliecloud | hpc | the images of `ch-image`'s storage, of kind image; nothing lists the running ones | refused: a container starts and ends with its job; an image is deleted | a container of the image for the session | refused: the job's output | live: Charliecloud 0.45, unprivileged | `ch-image list`, `ch-image delete`, `ch-run` |
| Sarus | hpc | the caller's running containers; the images, of kind image | stop ends a running one, the rest refused: a container starts with its job; an image is deleted | a container of an image for the session; refused in a running one | refused: the job's output | on the answers of its user guide (Sarus 1.7); not run: it needs a setuid root program | `sarus ps`, `sarus images`, `sarus kill`, `sarus rmi`, `sarus run` |
| Shifter | hpc | the image gateway's images | refused: a container is a process of its batch job | a container of the image for the session | refused: the job's output | recordings | `shifterimg` and `shifter` over ssh or on the node; the image gateway's API with a munge credential |
| gVisor | sandboxed | the host engine's containers whose runtime is runsc | start, stop, restart; a new one from an image | exec | yes, followed | live under rootless Podman; under containerd and Docker written, not run | the host engine's command: `podman`, `nerdctl`, `docker`; another host over ssh |
| Kata Containers | sandboxed | containerd's containers whose runtime is the Kata shim | start, stop, restart; a new one from an image | exec | yes, followed | recordings | `nerdctl` (or `docker`) on the host or over ssh |
| Firecracker | sandboxed | the microVMs behind the API sockets of a directory | start (InstanceStart, Resumed), stop (SendCtrlAltDel); restart refused | refused: the serial console is its launcher's | refused: the log file is its launcher's | live on the API sockets; firecracker-containerd written, not run | the Firecracker API on each unix socket (`curl`); firecracker-containerd through `nerdctl` |
| wasmtime | wasm | the modules vcft keeps | run from a module file, stop, start again | refused: a module has no shell | yes, followed | live: wasmtime 51 | `wasmtime run`, as processes vcft keeps |
| WasmEdge | wasm | the modules vcft keeps | start, stop, restart; a new one from a module file | refused: a module has no shell | yes | live for kept modules; the runwasi shim written, not run | `wasmedge` as a process of the account; the shim's containers through `nerdctl` |
| Spin | wasm | the applications vcft keeps, with their address | start, stop, restart; a new one from an application | refused: an application has no shell | yes | live for kept applications; the Spin shim written, not run | `spin up` as a process of the account; the shim's containers through `nerdctl` |
| FreeBSD jails | non-linux | the running and the configured jails | start, stop, restart from the jail's configuration | `jexec` | the console log of its start | live: FreeBSD 14.5 (`jail-live`) | `jls`, `jail`, `jexec` over ssh or on the host |
| Solaris / illumos zones | non-linux | every configured zone but the global one | boot, halt or shutdown, reboot | `zlogin` | the zone's `/var/adm/messages` | recordings | `zoneadm`, `zlogin` over ssh or on the host |
| Windows containers | non-linux | the engine's containers with their isolation | start, stop, restart; a new one from an image | `cmd` in the container | yes, followed | live: Windows Server 2025 with Docker Engine 29 over TCP — a process-isolated container verified, listed, run, a command in it, logs, restart, stop; a Hyper-V-isolated one run; TLS, ssh and a session with a terminal not run | the Docker Engine of the Windows host: TCP, TLS or ssh, through the `docker` client |

## The rules

- An engine of a built provider is added as a platform (`aoex vcft add platform --platform <uri>`), tested (`verify platform`) and listed with its type (`list platforms`); its containers join `list containers` with `type` and `kind` in the JSON answer.
- `show`, `status`, `start`, `stop`, `restart`, `logs` and `exec container` take a container on such an engine; `delete container` one of Enroot's and podman-hpc's; every other command is refused there and does nothing.
- What an engine does not have is refused with the engine's reason and what does it instead; nothing is listed that the engine did not answer.
- A change shows its calls with `--dry-run` and makes exactly those calls in the run.
- A container that exists only while it runs is started from what the target names: `…/<name>?image=<reference>` (a runtime under a host engine, `&command=<word>+<word>`), `…/<name>?module=<file.wasm>` (WasmEdge, `&args=<a>+<b>`), `…/<name>?from=<application>&listen=<ip:port>` (Spin).
- The client programs are searched in the directories of `AO_VCFT_ENGINES_PATH` (separated by `:`) before `PATH`.

## Sandboxed

| Engine URI | What it reaches |
|---|---|
| `gvisor:///user` | the caller's rootless Podman, its containers that run with runsc |
| `gvisor:///system`, `gvisor://<host>` | the host's Podman; another host's over ssh |
| `gvisor://<host>?via=containerd`, `?via=docker` | containerd (runtime `io.containerd.runsc.v1`, `&namespace=`, `&socket=`) or Docker (runtime `runsc`) |
| `kata:///system`, `kata://<host>` | containerd, its containers that run with `io.containerd.kata.v2`; `?via=docker` for a Docker Engine with the shim |
| `firecracker:///system` | the microVMs whose API sockets lie under `/run/firecracker` (`?sockets=<dir>`), or one socket (`?socket=<path>`) |
| `firecracker:///user` | the same for an account: `$XDG_RUNTIME_DIR/firecracker` |
| `firecracker://<host>?via=containerd` | firecracker-containerd's containers (runtime `aws.firecracker`, socket `/run/firecracker-containerd/containerd.sock`) |

- gVisor and Kata Containers are no engines: their containers are containers of Podman, containerd or Docker created with that runtime, and vcft lists exactly those.
- Rootless, runsc cannot ask systemd for a cgroup nor apply an SELinux label: vcft calls Podman with `--cgroup-manager cgroupfs --runtime-flag ignore-cgroups` and runs a new sandbox with `--security-opt label=disable`.
- The pods of a Kubernetes RuntimeClass (`gvisor`, `kata`) are the Kubernetes platform's; the VM behind a Kata sandbox is Kata's own.
- A Firecracker microVM is named by its socket: the path below the directory without `.socket`; the jailer's `<id>/root/run/firecracker.socket` is `<id>`.
- A socket that no Firecracker answers is listed as ended: Firecracker leaves its socket behind.

### Firecracker: what is vcft's and what is vvft's

- A Firecracker microVM that is a machine of its own — a kernel and a root disk somebody creates, boots, snapshots and removes — is a VM: the VM family vvft owns it through its Firecracker provider.
- vcft shows the microVMs as the sandboxes containers run in and powers them through the API (start, stop); it creates none, changes no machine configuration and takes no snapshot.
- The containers of firecracker-containerd are containers and vcft's: listed, powered, entered and read as on containerd.
- The serial console and the log file of a microVM belong to the process that launched Firecracker; vcft has neither and says so.

## WebAssembly

| Engine URI | What it reaches |
|---|---|
| `wasmedge:///user` | the Wasm modules vcft keeps for the calling account, run by `wasmedge` |
| `wasmedge://<host>?via=containerd` | containerd's containers of the runwasi WasmEdge shim (`io.containerd.wasmedge.v1`) |
| `spin:///user` | the Spin applications vcft keeps for the calling account, run by `spin up` |
| `spin://<host>?via=containerd` | containerd's containers of the Spin shim (`io.containerd.spin.v2`) |

- WasmEdge and Spin have no daemon: vcft starts the module or the application detached with its output in a log and keeps a record of it in `$AO_DATA/vcft/wasmedge/` or `$AO_DATA/vcft/spin/` (what runs, the process, the moment the kernel started it).
- It is running while that very process lives; stop is SIGTERM to that process, then SIGKILL after the time limit; start runs the recorded one again.
- A Spin application is named by its directory, its `spin.toml` or a registry reference; the address it listens on (default `127.0.0.1:3000`) is listed.
- What `spin deploy` published to Fermyon Cloud runs on a service of its own and is not listed; the SpinApps of a Kubernetes cluster are the Kubernetes platform's.

## HPC

| Engine URI | What it reaches |
|---|---|
| `enroot:///user`, `enroot://<host>` | the calling account's Enroot: its root filesystems (`ENROOT_DATA_PATH`) and what runs on them; another host's over ssh |
| `podman-hpc:///user`, `podman-hpc://<host>` | the calling account's podman-hpc store; another host's over ssh |
| `shifter://<login-node>` | a site's Shifter over ssh: `shifterimg images` |
| `shifter:///system` | Shifter on this node |
| `shifter://<login-node>?gateway=http://<host>:5000&system=<name>` | the image gateway's API (`GET /api/list/<system>/`), authenticated with the caller's munge credential |

- A Shifter container is a process of a batch job: it starts with the job and ends with it, nothing lists the running ones and nothing powers one.
- vcft lists the gateway's images, each of kind `image` with the gateway's status (READY, PULLING, FAILURE); an image has no power state.
- `exec container` on an image runs `shifter --image=<type>:<tag>`: a container of that image for the length of the session.
- The jobs themselves are the workload manager's.
- An Enroot container is a process of its job too, but Enroot lists it: a root filesystem is `running` while a container runs on it and `stopped` at rest.
- A container Enroot started straight from a squashfs file has no name there: vcft lists it as `pid-<its first process>`.
- `delete container` on Enroot removes a root filesystem at rest; one with a running container is refused, `--force true` too.

### Jobs in containers

| Runtime of `aoex wlen submit --oci-runtime` | Image | Made by |
|---|---|---|
| `apptainer`, `singularity` | a SIF file, a sandbox directory, `docker://<reference>` | `aoex vcft convert image --format sif` |
| `podman-hpc` | an image reference | `podman-hpc pull` |
| `enroot` | a root filesystem's name, a squashfs file | `aoex vcft convert image --format enroot` |
| `pyxis` (a Slurm partition) | a reference, a squashfs file the nodes see | `aoex vcft convert image --format enroot` |

### An image converted

- `aoex vcft convert image --image podman:///user/image/<reference> --format sif` saves the image as an OCI archive and has `apptainer build` (else `singularity build`) make the SIF, unprivileged; any Podman engine's image.
- `--format enroot` has `enroot import` make the squashfs from the calling account's own Podman; an image of another engine is refused with that reason.
- The file is `--archive <path>`, else `$AO_DATA/vcft/exports/<name>-<time>.sif` or `.sqsh`; one that is there is never overwritten, half a file is removed.
- Enroot's import from a registry (`docker://`) needs the file capabilities of its package `enroot+caps`; the import from Podman needs none.

## Non-Linux

| Engine URI | What it reaches |
|---|---|
| `jail://<[user@]host>`, `jail:///system` | the jails of a FreeBSD host, over ssh or on the host; `?as=doas` or `?as=sudo` before the commands that need root |
| `zone://<[user@]host>`, `zone:///system` | the zones of a Solaris or illumos host; `?as=pfexec` or `?as=sudo`; `?stop=shutdown` for the zone's own orderly shutdown |
| `windows://<host>[:2375]` | the Docker Engine of a Windows host over TCP |
| `windows://<host>:2376?tls=1` | the same over TLS with the docker client's certificates |
| `windows://<host>?via=ssh` | the same through OpenSSH on the host |

- A jail that is configured (`jail -e`) and not running (`jls -n`) is listed stopped; start, stop and restart are `jail -c`, `jail -r` and `jail -rc` from its configuration.
- `jail -e` and `jail -c` read /etc/jail.conf and what it `.include`s: jails kept in /etc/jail.conf.d (rc.d/jail's place) need `.include "/etc/jail.conf.d/*.conf";` in /etc/jail.conf.
- The global zone is the host and no container; a zone that is only configured is not installed and is refused with that reason.
- A Windows engine must answer `windows` as its operating system: a Linux engine is the Docker Engine provider's and is refused with that answer.
- Every Windows container carries its isolation, `process` or `hyperv`; a new one is run with `?isolation=`, else with the engine's default.
