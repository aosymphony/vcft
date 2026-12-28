---
kind: reference
topic: providers
---

# VCFT providers

*The platforms and engines AO FT Container virtualisation works with, how it reaches them and whether each client is built. Podman (the crate `vcft-podman`), Docker Engine (`vcft-docker`), Proxmox LXC (`vcft-proxmox`) and Kubernetes (`vcft-kube`) are built, and so are containerd, the CRI of containerd and CRI-O, Incus, LXD, LXC, systemd-nspawn, Apptainer, Enroot, podman-hpc and wasmtime (the crate `vcft-engines`, one module each) and the sandboxed, WebAssembly, HPC and non-Linux engines of `vcft-types`; OpenVZ / Virtuozzo is declared, not runnable. [`container-types.md`](container-types.md) is the coverage by type.*

## The rules

- One provider id, several parts: the family whose purpose is to drive a platform owns its client; other families contribute their own parts under the same provider id, today with a client of their own ([promises.md](promises.md) 3.1).
- A provider's state: `running` · `stopped` · `not installed` from its probes, `unknown` when a probe cannot answer; the cheap probes are polled, the slow `status` never.
- A provider declared without client code is shown greyed, with no buttons; an engine of such a provider is registered and listed as not built (`VCFT1015E`, exit 2), with no containers.
- The scheme of an endpoint URI names its provider (`podman://`, `docker://`, `incus://` …), so no command has a `--kind`.

## The providers

| Provider | Reach | Licence | State | Families with a client of their own today |
|---|---|---|---|---|
| Podman | the `podman` command (rootless for the caller, rootful through the system socket, remote through podman's ssh connection URL); the libpod REST API comes after | open | built | wlen (runtime), prot (drill sandbox, its container kind), pkgm (provision scripts) |
| Docker Engine | Docker Engine API over the engine's unix socket, TCP with TLS (a client certificate where the engine asks one) or ssh (`docker system dial-stdio`) | open (Moby) / commercial (Desktop) | built | wlen runtime `docker` |
| Docker Swarm | the Docker Engine API of one of the swarm's managers: unix socket, TLS or ssh, as the Docker Engine — a container orchestrator (type `orchestrator`) | open (Moby) | built | — |
| Nomad | the cluster's HTTP API over TLS with an ACL token — a container orchestrator (type `orchestrator`) | BUSL (source available) | built | — |
| Kubernetes (OpenShift, OKD, K3s) | the cluster's API over HTTPS with a bearer token or a kubeconfig and the cluster's CA; the exec terminal over the API's websocket — a container orchestrator (type `orchestrator`) | open / commercial (OpenShift) | built | prot (a namespace's backup and restore), snap, wfen runner `k8s`, vvft (KubeVirt) |
| containerd (+ nerdctl) | `nerdctl` on the daemon's socket (namespaces); its CRI through `crictl` | open | built | — |
| CRI-O | the CRI on its socket through `crictl` (the CRI's gRPC client) | open | built | — |
| runc / crun / youki | runtime classes of a host's Podman (`list runtimes`, `show runtime`, `add runtime`, `remove runtime`; `--runtime` at the create) | open | built | — |
| Incus | REST over unix socket / HTTPS (`curl`); a session through `incus exec` | open | built | vvft (Incus VMs) |
| LXD | REST over unix socket / HTTPS (`curl`); a session through `lxc exec` | open | built | vvft |
| LXC | `lxc-ls`, `lxc-start`, `lxc-stop`, `lxc-attach` (liblxc) | open | built | — |
| systemd-nspawn / machinectl | `machinectl` (systemd-machined, `org.freedesktop.machine1`), `journalctl` | open | built | — |
| Proxmox LXC | Proxmox VE REST API (`/api2/json`) with vvft's transport and login (`vvft-remote`); the console over termproxy | open (AGPL) | built | — (vvft's Proxmox VMs: the same transport and login) |
| OpenVZ / Virtuozzo | `prlctl` / `vzctl` over ssh | open / commercial | not built (declared) | — |
| Kata Containers | the containers of containerd (or Docker) whose runtime is the Kata shim, through `nerdctl` (`docker`) | open | built | — |
| gVisor (runsc) | the containers of Podman, containerd or Docker whose runtime is runsc, through the host engine's command | open | built | — |
| Firecracker | the Firecracker API on each microVM's unix socket; firecracker-containerd's containers through `nerdctl` | open | built | vvft (Firecracker microVMs as VMs) |
| Apptainer / SingularityCE | `apptainer instance …`, `apptainer exec instance://…`; `apptainer build` / `singularity build` for `convert image` | open | built | wlen runtimes `apptainer`, `singularity` (batch) |
| Enroot | `enroot list --fancy`, `enroot exec`, `enroot remove`; `enroot import` for `convert image` | open | built | wlen runtimes `enroot`, `pyxis` (batch) |
| podman-hpc | `podman-hpc ps`, `start`, `stop`, `restart`, `rm`, `logs`, `exec` | open | built | wlen runtime `podman-hpc` (batch) |
| Charliecloud | `ch-image list`, `ch-image delete`, `ch-run` | open | built | wlen runtime `charliecloud` (batch) |
| Shifter | `shifterimg`, `shifter` over ssh; the image gateway's API | open | built | — |
| Sarus | `sarus ps`, `images`, `kill`, `rmi`, `run` | open | built | wlen runtime `sarus` (batch) |
| wasmtime | `wasmtime run`, as processes vcft keeps | open | built | — |
| WasmEdge | `wasmedge` as a process vcft keeps; the runwasi shim's containers through `nerdctl` | open | built | — |
| Spin | `spin up` as a process vcft keeps; the Spin shim's containers through `nerdctl` | open | built | — |
| Wasmer | CLI | open | not built | — |
| runwasi | containerd runtime class | open | not built | — |
| FreeBSD jails | `jls`, `jail`, `jexec` over ssh or on the host | open | built | — |
| Solaris / illumos zones | `zoneadm`, `zlogin` over ssh or on the host | commercial (Solaris) / open (illumos) | built | — |
| Windows containers | the Docker Engine of a Windows host (TCP, TLS, ssh) through the `docker` client | commercial | built | — |
| OCI registries | the OCI distribution API (`/v2/`, the catalogue, a repository's tags, manifests), asked in-process (`vcft-images`); Harbor and Quay are recognised, their own APIs for projects and robots are not used | open / commercial | built | vvft (KubeVirt containerDisk) |
| Skopeo | `skopeo copy --all` for `copy image` (the host's program, the setting `vcft.images.skopeo`) | open | built | — |
| Buildah | CLI | open | not built | — |
| CRIU | through Podman's checkpoint and restore (rootful engines) | open | built | — |
| Image signatures | read and written in the registry, in the form of cosign and podman; checked by vcft | open | built | — |
| Trivy | run as a container (`scan image`, `show sbom`) | open | built | — |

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
- `aoex vcft add platform --platform <uri> [--name <name>] [--credentials <file>]` registers it; on a registered platform `--credentials` replaces its credentials.
- `aoex vcft verify platform --platform <uri>` is the connection test, read-only: the version, the nodes of a Proxmox cluster, the count of its containers and images.
- `aoex vcft remove platform --platform <uri>` takes it off the registry and forgets its credentials; its containers keep running.
- `aoex vcft list platforms` lists the registered platforms and the whole provider table: every engine is offered, one whose client is not built marked so.
- The credentials file is `KEY=value` lines, mode 0600; vcft checks its keys, copies the TLS files it names and writes `<vcft's directory>/credentials/<platform>.env` (0600, the directory 0700): in an estate the estate store's `vcft/credentials`, on a single node `$AO_HOME/config/vcft/credentials`.
- The registry is the estate inventory's (family estm: `<estate store>/estm/platforms.yaml`, rows of kind `container`; a single node's `$AO_DATA/estm/platforms.yaml`), the same on every node; each node's own Podman is a platform by itself (`podman+node://<node>/system`, `podman+node://<node>/user?account=<account>`); a platform one node reaches carries `reach: <node>` ([estate.md](estate.md)).
- No answer, message or event carries a value of the credentials: the keys only.
- A platform's containers and images join `list containers` and `list images`; `show`, `status`, `start`, `stop`, `restart`, `kill`, `logs` and `exec container` take a container on it.
- Every other command says that it is not offered on that platform (`VCFT1077E`, exit 2) and does nothing.
- `--class infra|service|lab|test` gives the platform's containers their class (the label `class=<class>`), `--reach <node>` names the one node that reaches it.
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

- The client speaks HTTP/1.1 over the stream itself (`vcft-wire`); TLS is the fleet's own (the engine's certificate names its address as a subject alternative name and is checked before anything is sent) and ssh is `ssh`, a child whose standard input and output are the stream.
- A container on an engine is `<engine-uri>/<name>`.
- Built: the version, the containers, the images, one container, start, stop, restart, kill, pause, unpause, the log (followed too) and exec — a command, or a shell in a terminal (the console).
- Not built on Docker Engine: create, run, delete, update, commit, the image changes, volumes, networks, snapshots.
- A hung-up session is ended inside the container by the pid its shell noted, as on Podman.
- Proven: live against Docker Engine 29 over its unix socket; TLS against the same API as Podman serves it; ssh not run.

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
- Proven: live against Proxmox VE 8.4; another version is not run.

## The engines beside Podman

- Their clients are the crate `vcft-engines` (`lib/engines`), one module per engine; the CLI reaches them in `cli/src/engines.rs`.
- The commands on them: `list containers`, `list pods` (the CRI's pod sandboxes), `show container`, `status container`, `start` · `stop` · `restart container`, `logs container`, `exec container` (the audited session), `list engines`, `show engine`, `verify engine`, `probe engine`, `add engine`, `remove engine`.
- Every other command on such an engine is refused and says what vcft does there (`VCFT1029E`).
- What an engine does not have is refused with the engine's reason, never imitated.
- The client programs are looked up in the directories of `vcft.engines.path` first, then on PATH; a call has the time limit `vcft.podman.timeout`.
- Every call runs with `LC_ALL=C` and stdin closed; `--dry-run` shows the calls a power act would make.
- `logs container --follow true` is the engine's own stream: `nerdctl logs --follow`, `crictl logs --follow`, `journalctl --follow`, `tail -F` of an Apptainer instance's or a Wasm module's log until its process ends; the console log of Incus and LXD is read, not followed (the answer says so).
- A session is audited as on Podman (`VCFT1070I` opened, `VCFT1071I` closed, both in the events); its shell notes its pid in `/tmp/.vcft-session-<id>` of the container, and a terminal that hangs up ends that shell (HUP, then KILL) before the session is recorded as closed.
- An AO workload (label `ao.owner`; on Incus and LXD the instance's `user.ao.owner`) is changed by its owner only, as on Podman.

| Engine URI | What it reaches |
|---|---|
| `<scheme>:///user` | the caller's own: rootless containerd, the caller's LXC containers, Apptainer instances, Enroot root filesystems, podman-hpc's containers, Charliecloud's and Sarus's images, Wasm modules, the Incus user socket |
| `<scheme>:///system` | the host's engine, through its socket or its tools |
| `<scheme>://<host>` | another host's: Incus and LXD over HTTPS (`<host>[:8443]`), every other engine over ssh |

- The schemes: `containerd`, `containerd+cri`, `crio`, `incus`, `lxd`, `lxc`, `nspawn`, `apptainer` (and `sif`), `enroot`, `podman-hpc`, `charliecloud`, `sarus`, `wasm`; declared: `openvz`.
- Options follow a `?`: `socket=<path>`, `namespace=<containerd namespace>`, `project=<Incus/LXD project>`, `remote=<the incus/lxc client's remote>`, `lxcpath=<path>`, `client=singularity`.
- A container is `<engine-uri>/<name>`; an engine URI with options is registered (`add engine`) and its containers are found by that prefix.
- `create container` and `run container` on Incus and LXD make a system container from the public image server (`--image debian/12`) or the daemon's own images (`--image local:<alias>`), with `--cpus`, `--memory`, `--label` and `--env`; its disk and network are the daemon's default profile; `delete container` takes its snapshots with it.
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
| OpenVZ / Virtuozzo (`openvz://`) | — | — | — | — | declared only: the client is closed source and is not built |
| Enroot (`enroot://`) | the caller's root filesystems, each with the containers that run on it; a container started from a squashfs file as `pid-<n>` (`enroot list --fancy`) | refused: a container starts and ends with its job; a root filesystem at rest is deleted (`enroot remove`) | refused: the job's output | `enroot exec <pid>` in a running one | live: Enroot 4.2, unprivileged |
| podman-hpc (`podman-hpc://`) | the containers of its own store (`podman-hpc ps --all`) | start · stop · restart · delete | `podman-hpc logs` | `podman-hpc exec` | live: podman-hpc 1.2, rootless |
| Charliecloud (`charliecloud://`) | the images of `ch-image`'s storage (`CH_IMAGE_STORAGE`, else its default), each `…/<image reference>`; nothing lists the running containers | refused: a container starts and ends with its job; an image is deleted (`ch-image delete`) | refused: the job's output | `ch-run <image>`: a container of the image for the session | live: Charliecloud 0.45, unprivileged |
| Sarus (`sarus://`) | the caller's running containers (`sarus ps`) and the images (`sarus images`) | stop of a running one (`sarus kill`); start and restart refused; an image is deleted (`sarus rmi`) | refused: the job's output | `sarus run <image>`: a container of the image for the session; refused in a running one | not run: on the answers of Sarus 1.7's user guide |

- Enroot's clean-up after an import from Podman calls `docker`; `convert image` gives it a `docker` that is Podman for that one call, so no container of the import stays.
- The recorded answers are `lib/engines/fixtures/<engine>.json`: containerd's, Apptainer's, Enroot's, podman-hpc's and Charliecloud's were recorded from the real engines, the CRI's, Incus's and LXD's, LXC's, nspawn's and Sarus's follow the documented answers of their API or tools.
- The live test is `cli/tests/engines_real.rs` (`AO_VCFT_LIVE_ENGINES=<directories of the engines' programs>`).
- The command on stand-in programs (a `machinectl`, a `journalctl`, a `curl` answering as the Incus API, an `incus`): `cli/tests/engines_stub.rs`.

## Docker Swarm — the orchestrator in the Docker Engine

| Platform URI | What it reaches |
|---|---|
| `swarm://<manager>[:2376]` | the Docker Engine API of one of the swarm's managers, over TLS |
| `swarm+ssh://[<user>@]<manager>` | the same over ssh |
| `swarm:///system` | this node's engine, where it is a manager |

- A swarm is a container platform of the type `orchestrator`; its client and its credentials are the Docker Engine's.
- The engine alone stays `docker://<host>`: its containers, images and volumes; a swarm is registered beside it.
- The objects: `<swarm>/service/<name>` (a workload), `<swarm>/<service>.<slot>` (a container; `list containers` names it with its task id), `<swarm>/node/<host name or id>` (a node).
- A worker cannot answer for the swarm: the command is refused and the message names the managers.
- An engine that is in no swarm is refused with that reason.

| Command | In a swarm | The API's call |
|---|---|---|
| `verify platform` | the swarm reached, its nodes, its managers reachable, how many of them may be lost | `GET /info`, `/nodes`, `/services`, `/tasks` |
| `list nodes` | role, availability, state, running containers, engine version | `GET /nodes`, `/tasks` |
| `list workloads` | the services: mode, replicas wanted and running, image; the stack is the namespace | `GET /services?status=true` |
| `list containers`, `show container`, `status container` | the services' tasks, of each slot the newest, of a job every one | `GET /tasks` |
| `logs container` | a task's log, its last `--tail` lines, `--follow true` as it comes | `GET /tasks/<id>/logs` |
| `list stacks` | the services of one `com.docker.stack.namespace` label | `GET /services` |
| `list networks` | the swarm's networks | `GET /networks` |
| `list secrets`, `list configs` | their names, never a content | `GET /secrets`, `/configs` |
| `restart workload` | a forced rolling update | `POST /services/<id>/update` (`ForceUpdate`) |
| `scale workload` | a replicated service set to `--replicas`; a global service and a job are refused | the same (`Replicas`) |
| `update workload` | another image, pinned to the digest its registry gives; waits until the swarm says the update is done | the same (`Image`) |
| `rollback workload` | the one former specification a swarm keeps; `--revision` is refused | the same (`rollback=previous`) |
| `delete workload` | the service with its tasks; volumes, networks, secrets and configs stay | `DELETE /services/<name>` |
| `update node` | `--availability active`, `pause` or `drain` | `POST /nodes/<id>/update` |

- An update that does not finish within `--timeout` fails with the tasks' own reason and names `rollback workload`; vcft rolls nothing back by itself.
- Every change names the version of the object it read: one changed by someone else in between is refused, nothing done.
- Every change is recorded in vcft's events, refused on what carries the label `ao.owner`, and previewed by `--dry-run`.
- `exec container` is refused: a manager opens no session in a task's container; the message names the node whose Docker engine does.
- `list secrets` and `list configs` are a swarm's alone; `list nodes`, `update node` and `delete workload` a swarm's and a Nomad cluster's.

```
aoex vcft add platform --platform swarm://manager1 --credentials /etc/ao/manager1.cred
aoex vcft verify platform --platform swarm://manager1
aoex vcft list nodes --platform swarm://manager1
aoex vcft scale workload --workload swarm://manager1/service/shop_web --replicas 3
aoex vcft update workload --workload swarm://manager1/service/shop_web --image registry.example/shop/web:2.1
aoex vcft rollback workload --workload swarm://manager1/service/shop_web
aoex vcft update node --node swarm://manager1/node/worker3 --availability drain
```

## Nomad

| Platform URI | What it reaches |
|---|---|
| `nomad://<server>[:4646]` | the HTTP API of one of the cluster's agents, over TLS |

| Key | What |
|---|---|
| `TOKEN` | an ACL token, where the cluster asks for one; it goes in a header, never on a command line |
| `URL` | the API's address when it is not TLS to the URI's host: `https://<host>:4646`, `http://127.0.0.1:4646`, `unix:///<socket>` |
| `CA_FILE`, `CERT_FILE`, `KEY_FILE` | the cluster's CA, a client certificate and its key (PEM) |
| `INSECURE` | `true` = the certificate unchecked — a lab's, never a production estate's |

- The objects: `<nomad>/<namespace>/job/<job>/<group>` (a workload: one task group; the group is left out where the job has one), `<nomad>/<namespace>/<allocation>/<task>` (a container; the start of the allocation's id is enough), `<nomad>/node/<name or id>`.
- `ao.owner` and the other labels are read from the `meta` of the job, its group and its task, and from the docker and podman drivers' `labels`.

| Command | On a cluster | The API's call |
|---|---|---|
| `verify platform` | version, region, servers alive, how many may be lost, nodes, containers | `GET /v1/agent/self`, `/v1/agent/members`, `/v1/nodes` |
| `list nodes` | availability, state, running containers, version | `GET /v1/nodes` |
| `list workloads` | the jobs of every namespace by task group | `GET /v1/jobs`, `/v1/job/<id>` |
| `list containers`, `show container`, `status container` | the tasks of the allocations; one another took the place of is left out | `GET /v1/allocations` |
| `logs container` | the last `--tail` lines of both streams; `--follow true`: the standard output as it comes | `GET /v1/client/fs/logs/<allocation>` |
| `restart workload` | its allocations restarted in their place, one after the other, the next when the last runs again | `POST /v1/client/allocation/<id>/restart` |
| `scale workload` | the group's count; a system job is refused, and Nomad refuses it during a deployment | `POST /v1/job/<id>/scale` |
| `update workload` | another image (`<task>=<image>` where the group has several); waits for the deployment | `POST /v1/job/<id>` with the job's index: one changed meanwhile is refused |
| `rollback workload` | the newest version that was healthy, or `--revision` | `POST /v1/job/<id>/revert` |
| `delete workload` | the job stopped; a group of a job with several is refused | `DELETE /v1/job/<id>` |
| `update node` | `pause`: not eligible; `drain`: its tasks move as each group's `migrate` block says | `POST /v1/node/<id>/eligibility`, `/drain` |

- Only a service job has a deployment: an update of a batch or a system job is not waited for, and the answer says so.
- The default region of the agent is read and changed, no other one.

```
aoex vcft add platform --platform nomad://server1 --credentials /etc/ao/nomad.cred
aoex vcft list workloads --platform nomad://server1
aoex vcft update workload --workload nomad://server1/default/job/web --image registry.example/shop/web:2.1
aoex vcft rollback workload --workload nomad://server1/default/job/web
```

## Kubernetes — the built orchestrator provider

| Platform URI | What it reaches |
|---|---|
| `kubernetes://<api-server>[:6443]` | a Kubernetes cluster's API (`k8s://` is the same) |
| `openshift://<api-server>[:6443]` | an OpenShift cluster's Kubernetes API (`okd://` for OKD) |
| `k3s://<api-server>[:6443]` | a K3s cluster's API |

- A cluster is a container platform of the type `orchestrator`: `add platform` registers it with its credentials, `verify platform` (and `verify engine`) reaches it, `list platforms`, `list engines` and `probe engine` show its state, and a list with no `--engine` reads it with every other registered engine.
- The objects on a cluster: `<platform>/<namespace>/<pod>[/<container>]` (a container; no container named = the pod's first), `<platform>/<namespace>/pod/<name>` (a pod), `<platform>/<namespace>/deployment/<name>` (a workload; also `statefulset`, `daemonset`), `<platform>/<namespace>` (a list narrowed to one namespace).
- The words `pod`, `deployment`, `statefulset` and `daemonset` are reserved in the second place of a three-part path.
- The scheme names the distribution a person reads (Kubernetes, OpenShift, OKD, K3s); the client and the API are the same.

### The credentials

- A cluster's credentials are given with `add platform --platform <platform-uri> --credentials <file>` and kept in the platforms' store as every platform's are (mode 0600, the CA and a client certificate copied beside them); a file others may read is refused.
- `TOKEN_FILE` and `KUBECONFIG` name absolute paths and are read where they lie, never copied.

| Key | What |
|---|---|
| `TOKEN` | a bearer token (a service account's) |
| `TOKEN_FILE` | the file that holds the token, mode 0600, read at every call (a rotated token is followed) |
| `KUBECONFIG` | a kubeconfig, mode 0600: its server, its CA, its token or its client certificate |
| `CONTEXT` | the kubeconfig's context; empty = its current one |
| `CA_FILE` | the cluster's CA (PEM) |
| `CERT_FILE`, `KEY_FILE` | a client certificate and its key (PEM) |
| `URL` | the API's base URL when it is not `https://<host>:<port>` of the URI (a proxy, a Rancher cluster path) |
| `NAMESPACE` | the one namespace the credentials are for (a namespaced Role); empty = the cluster |
| `INSECURE` | `true` = the certificate unchecked — a lab's, never a production estate's |

- A value set directly wins over the kubeconfig's.
- A kubeconfig whose user logs in through an exec plugin is refused: vcft runs no plugin; a service account's token is the way.
- No token is ever on a command line, in a file, in a message, in an event or in an answer: the API calls go through the fleet's one HTTP leg (fndn-http, in-process; https, or http to a loopback address), and the terminal's upgrade carries the token inside the TLS stream.

### What vcft does on a cluster

| Command | On a cluster | The API's call |
|---|---|---|
| `verify platform`, `verify engine` | the cluster reached, its version and distribution, its nodes, namespaces and containers counted, every right asked | `GET /version`, a `SelfSubjectAccessReview` per right |
| `list containers` | the containers inside the pods, one row each, named `<pod>/<container>` — init and ephemeral ones too (`kind`) | `GET /api/v1/pods` (one namespace: `/api/v1/namespaces/<ns>/pods`) |
| `list pods` | the pods with their containers, their node and their workload | the same |
| `list workloads` | Deployments, StatefulSets and DaemonSets: replicas wanted, ready, updated, available; images | `GET /apis/apps/v1/deployments`, `statefulsets`, `daemonsets` |
| `show container`, `status container`, `show pod` | one container or pod, live | `GET /api/v1/namespaces/<ns>/pods/<pod>` |
| `logs container` | the container's log, its last `--tail` lines, `--follow true` as it comes | `GET …/pods/<pod>/log?container=…&tailLines=…[&follow=true]` |
| `exec container` | a command (its output, its error output, its exit code) or a terminal session — the console | `GET …/pods/<pod>/exec`, upgraded to a websocket (`console.md`) |
| `restart workload` | the rollout restart: the controller replaces the pods in its own order | `PATCH` the pod template's annotation `kubectl.kubernetes.io/restartedAt` |
| `restart container`, `restart pod` | the rollout restart of the workload that owns the pod; a bare pod is refused | the pod's ReplicaSet names its Deployment, then the same `PATCH` |
| `scale workload` | a Deployment or a StatefulSet set to `--replicas`; a DaemonSet is refused | `PATCH …/<workload>/scale` |
| `delete pod` | the pod deleted (`--force true`: no grace period); its workload starts another | `DELETE /api/v1/namespaces/<ns>/pods/<pod>` |

- A container's state is vcft's word for the API's: `running`, `created` (waiting), `exited` (terminated); the API's reason (`CrashLoopBackOff`, `Completed`, `OOMKilled`) is in its status.
- A container on a cluster is its pod's and a pod its workload's: `start`, `stop`, `pause`, `kill`, `create`, `delete container`, `commit` and `top` are an engine's commands and are refused on a cluster (`VCFT1029E`), nothing asked; a cluster has no images, volumes, networks or snapshots of its own through vcft.
- Every change is recorded in vcft's events, refused on what carries the label `ao.owner`, and previewed by `--dry-run` with the call it would make.
- A cluster that is not reached, or credentials that lack a right, are named with the API's own words (`HTTP 403 — pods is forbidden …`); a list names the cluster in `unreached` and invents nothing.

### The rights `verify platform` asks

| Level | Right | For |
|---|---|---|
| read | `list namespaces`, `list nodes` (cluster-wide; not needed to manage one namespace) | the counts of `verify engine` |
| read | `list pods`, `get pods`, `get pods/log` | `list containers`, `list pods`, `show`, `status`, `logs container` |
| read | `list deployments`, `list statefulsets`, `list daemonsets` (group `apps`) | `list workloads` |
| operate | `patch deployments`, `patch statefulsets`, `patch daemonsets` (group `apps`) | `restart workload`, `update workload`, `rollback workload` |
| operate | `list replicasets`, `list controllerrevisions` (group `apps`) | `rollback workload` |
| operate | `patch deployments/scale`, `patch statefulsets/scale` (group `apps`) | `scale workload` |
| operate | `delete pods` | `delete pod` |
| console | `get pods/exec`, `create pods/exec` | `exec container`, the console |

- Each right is one `SelfSubjectAccessReview` — a question the cluster answers and does not store; with `NAMESPACE` set it is asked in that namespace.
- A missing right is a warning (`VCFT1091W`) that names what will be refused and the rule of a Role or ClusterRole that grants it (`apiGroups: ["apps"], resources: ["deployments/scale"], verbs: ["patch"]`).
- A cluster is verified (exit 0) when the read level is held: operate and the console may be withheld on purpose (a read-only platform); without the read level `verify engine` ends with exit 1 and the missing grants.
- A restart given a pod or a container also reads its ReplicaSet (`get replicasets`, group `apps`).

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

- The Docker Engine client: its readers, power acts, log and exec against a recorded engine on a unix socket; its URIs and endpoints; live against a Docker Engine.
- Docker Swarm: the client and the command against the recorded answers of a real swarm (`lib/docker/fixtures/swarm.json`, `cli/tests/swarm_recorded.rs`); live with `AO_VCFT_LIVE_SWARM=<a manager's socket>`, on a service of the test's own.
- Nomad: the client and the command against the recorded answers of a real cluster (`lib/nomad/fixtures/nomad.json`, `cli/tests/nomad_recorded.rs`); live with `AO_VCFT_LIVE_NOMAD=<a socket of an agent's API>`, on a job of the test's own.
- The Proxmox LXC client: its readers and power tasks against recorded answers (vvft's `Recorded` transport).
- The wire: HTTP/1.1 bodies (chunked, by length, to the end), the upgrade, websocket frames.
- The Podman client: its readers against recorded answers (`podman … --format json`), its plans, its URIs; the command against a stand-in podman (`cli/tests/fixtures/podman-stub.sh`).
- Live (`AO_VCFT_LIVE=1`): the real rootless Podman in a store of the test's own (`CONTAINERS_STORAGE_CONF`, `CONTAINERS_CONF`), never the user's images, containers or volumes; only `docker.io/library/alpine` and `docker.io/library/ubuntu:24.04` are pulled; every container made is removed.
- The Kubernetes client: the API read from the recorded answers of a real cluster (`lib/kube/tests/fixtures`, `lib/kube/tests/recorded.rs`), the credentials and the kubeconfig, the websocket's frames and channels against a stand-in on a local socket; the command against a stand-in API that keeps every request (`cli/tests/kube_recorded.rs`, the scenario `kubernetes`).
- Live on a cluster (`AO_VCFT_KUBE_LIVE=1`, the scenario `kubernetes-live`): read only with the cluster's credentials alone; with a namespace of the test's own (`AO_VCFT_KUBE_NAMESPACE`, `specs/test/cli/fixtures/kubernetes-workloads.yaml`) also exec, restart, scale and delete pod — nothing outside that namespace is changed.
- The engines beside Podman: each client against its recorded answers (`lib/engines/fixtures/`), the wasmtime client against a stand-in `wasmtime`; live (`AO_VCFT_LIVE_ENGINES`, `cli/tests/engines_real.rs`) rootless containerd with nerdctl, its CRI with crictl, Apptainer (`AO_VCFT_LIVE_SIF`), wasmtime and machinectl — the test touches only the container, instance and module it made.
