---
kind: reference
topic: providers
---

# VCFT providers

*The platforms and engines AO FT Container virtualisation works with, how it reaches them and the phase that builds each client. Podman (the crate `vcft-podman`) and Kubernetes (the crate `vcft-kube`) are built; every other provider is declared, not runnable.*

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
| Kubernetes (OpenShift, OKD, K3s) | the cluster's API over HTTPS with a bearer token or a kubeconfig and the cluster's CA; the exec terminal over the API's websocket — a container orchestrator (type `orchestrator`) | open / commercial (OpenShift) | built | prot (a namespace's backup and restore), snap, wfen runner `k8s`, vvft (KubeVirt) |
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

## Kubernetes — the built orchestrator provider

| Platform URI | What it reaches |
|---|---|
| `kubernetes://<api-server>[:6443]` | a Kubernetes cluster's API (`k8s://` is the same) |
| `openshift://<api-server>[:6443]` | an OpenShift cluster's Kubernetes API (`okd://` for OKD) |
| `k3s://<api-server>[:6443]` | a K3s cluster's API |

- A cluster is a container platform as a Podman engine is one: `add engine` registers it, `list engines` and `probe engine` show its state, and a list with no `--target` reads it with every other registered engine.
- The objects on a cluster: `<platform>/<namespace>/<pod>[/<container>]` (a container; no container named = the pod's first), `<platform>/<namespace>/pod/<name>` (a pod), `<platform>/<namespace>/deployment/<name>` (a workload; also `statefulset`, `daemonset`), `<platform>/<namespace>` (a list narrowed to one namespace).
- The words `pod`, `deployment`, `statefulset` and `daemonset` are reserved in the second place of a three-part path.
- The scheme names the distribution a person reads (Kubernetes, OpenShift, OKD, K3s); the client and the API are the same.

### The credentials

- A cluster's credentials are a file of its own: `$AO_HOME/config/vcft/credentials/<host>.env` (`<host>_<port>.env` where two platforms share a host), mode 0600; a file others may read is refused.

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
- A relative file lies beside the credentials file.
- A kubeconfig whose user logs in through an exec plugin is refused: vcft runs no plugin; a service account's token is the way.
- No token is ever on a command line, in a message, in an event or in an answer: curl reads its whole request from its standard input, and the terminal's upgrade carries the token inside the TLS stream.

### What vcft does on a cluster

| Command | On a cluster | The API's call |
|---|---|---|
| `verify engine` | the cluster reached, its version and distribution, its nodes, namespaces and containers counted, every right asked | `GET /version`, a `SelfSubjectAccessReview` per right |
| `list containers` | the containers inside the pods, one row each, named `<pod>/<container>` — init and ephemeral ones too (`kind`) | `GET /api/v1/pods` (one namespace: `/api/v1/namespaces/<ns>/pods`) |
| `list pods` | the pods with their containers, their node and their workload | the same |
| `list workloads` | Deployments, StatefulSets and DaemonSets: replicas wanted, ready, updated, available; images | `GET /apis/apps/v1/deployments`, `statefulsets`, `daemonsets` |
| `show container`, `status container`, `show pod` | one container or pod, live | `GET /api/v1/namespaces/<ns>/pods/<pod>` |
| `logs container` | the container's log, its last `--tail` lines, `--follow` as it comes | `GET …/pods/<pod>/log?container=…&tailLines=…[&follow=true]` |
| `exec container` | a command (its output, its error output, its exit code) or a terminal session — the console | `GET …/pods/<pod>/exec`, upgraded to a websocket (`console.md`) |
| `restart workload` | the rollout restart: the controller replaces the pods in its own order | `PATCH` the pod template's annotation `kubectl.kubernetes.io/restartedAt` |
| `restart container`, `restart pod` | the rollout restart of the workload that owns the pod; a bare pod is refused | the pod's ReplicaSet names its Deployment, then the same `PATCH` |
| `scale workload` | a Deployment or a StatefulSet set to `--replicas`; a DaemonSet is refused | `PATCH …/<workload>/scale` |
| `delete pod` | the pod deleted (`--force true`: no grace period); its workload starts another | `DELETE /api/v1/namespaces/<ns>/pods/<pod>` |

- A container's state is vcft's word for the API's: `running`, `created` (waiting), `exited` (terminated); the API's reason (`CrashLoopBackOff`, `Completed`, `OOMKilled`) is in its status.
- A container on a cluster is its pod's and a pod its workload's: `start`, `stop`, `pause`, `kill`, `create`, `delete container`, `commit` and `top` are an engine's verbs and are refused on a cluster (`VCFT1029E`), nothing asked; a cluster has no images, volumes, networks or snapshots of its own through vcft.
- Every change is recorded in vcft's events, refused on what carries the label `ao.owner`, and previewed by `--dry-run` with the call it would make.
- A cluster that is not reached, or credentials that lack a right, are named with the API's own words (`HTTP 403 — pods is forbidden …`); a list names the cluster in `unreached` and invents nothing.

### The rights `verify engine` asks

| Level | Right | For |
|---|---|---|
| read | `list namespaces`, `list nodes` (cluster-wide; not needed to manage one namespace) | the counts of `verify engine` |
| read | `list pods`, `get pods`, `get pods/log` | `list containers`, `list pods`, `show`, `status`, `logs container` |
| read | `list deployments`, `list statefulsets`, `list daemonsets` (group `apps`) | `list workloads` |
| operate | `patch deployments`, `patch statefulsets`, `patch daemonsets` (group `apps`) | `restart workload` |
| operate | `patch deployments/scale`, `patch statefulsets/scale` (group `apps`) | `scale workload` |
| operate | `delete pods` | `delete pod` |
| console | `get pods/exec`, `create pods/exec` | `exec container`, the console |

- Each right is one `SelfSubjectAccessReview` — a question the cluster answers and does not store; with `NAMESPACE` set it is asked in that namespace.
- A missing right is a warning (`VCFT1091W`) that names what will be refused and the rule of a Role or ClusterRole that grants it (`apiGroups: ["apps"], resources: ["deployments/scale"], verbs: ["patch"]`).
- A cluster is verified (exit 0) when the read level is held: operate and the console may be withheld on purpose (a read-only platform); without the read level `verify engine` ends with exit 1 and the missing grants.
- A restart given a pod or a container also reads its ReplicaSet (`get replicasets`, group `apps`).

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
- The Kubernetes client: the API read from the recorded answers of a real cluster (`lib/kube/tests/fixtures`, `lib/kube/tests/recorded.rs`), the credentials and the kubeconfig, the websocket's frames and channels against a stand-in on a local socket; the command against a stand-in API that keeps every request (`cli/tests/kube_recorded.rs`, the scenario `kubernetes`).
- Live on a cluster (`AO_VCFT_KUBE_LIVE=1`, the scenario `kubernetes-live`): read only with the cluster's credentials alone; with a namespace of the test's own (`AO_VCFT_KUBE_NAMESPACE`, `specs/test/cli/fixtures/kubernetes-workloads.yaml`) also exec, restart, scale and delete pod — nothing outside that namespace is changed.
- Live only on free systems on the test host: podman, libvirt's mock driver `test:///default`, systemd-nspawn; LXC, Incus, Apptainer, wasmtime after installing them.
