---
kind: architecture
topic: estate
---

# vcft in an estate of several nodes

## One platform registry, every node's Podman a platform, one table of the containers on every node

*Consumers: operators of an estate of several nodes, engineers, technical reviewers*

*Companion documents: [architecture.md](architecture.md) · [providers.md](providers.md) · [commands.md](commands.md) · [configs.md](configs.md) · op/vvft `docs/md/estate.md` (the store, the nodes, the node key) · op/guip `docs/md/architecture.md` (the node API)*

## 1 · What it is

- vcft is independent of a node, as vvft is: `aoex vcft list containers` and the GUI's Containers:Inventory window show the estate's containers, the same on every node, whichever node serves the GUI.
- The estate has ONE container platform registry; `add platform`, `remove platform`, `list platforms` read and change it for every node.
- Every node's own Podman is a platform by itself, twice: its rootful engine `podman+node://<node>/system` and the daemons' account's own rootless one `podman+node://<node>/user?account=<account>`.
- A platform only one node reaches carries `reach: <node>`; commands about it run on that node.
- A command about another node's platform is handed to that node's GUI daemon, which runs it there.
- A single node without an estate store is its own estate: the registry is `$AO_DATA/estm/platforms.yaml` and nothing is handed over.

## 2 · The store, the nodes and the node key are vvft's

- The estate store and the platform registry are the estate inventory's (family estm); vcft reads and writes them through estm's library, keeps no registry of its own, writes no node and makes no key.
- The setting `estm.estate.store` (environment `AO_ESTM_ESTATE_STORE`) names the store; empty = `AO_ESTATE_STORE`, else the store this node was written into (`$AO_DATA/estm/estate-store`; vvft's note before, `$AO_DATA/vvft/estate-store`, beside it), else `$AO_DATA/cephfs/estate` where that directory is there, else none; `none` = no store.
- The old setting `vcft.estate.store` (`AO_VCFT_ESTATE_STORE`) is read as `estm.estate.store` this release only, with `VCFT1093W`; the next release reads only `estm.estate.store`.
- A store named or noted but not there (the shared filesystem not mounted) is said on every command that reads the registry (VCFT1044E, exit 1); vcft never starts a registry of its own on the local disk.
- The nodes are `nodes/<node>.yaml` of the store, written by `aoex vvft add node`; their addresses are where their GUI daemons answer their peers.
- The node key is the store's `node.key` (0600), made by vvft's first `add node`; a key others may read is refused.

| In the store | What | Mode |
|---|---|---|
| `estm/platforms.yaml` | the platform registry of the estate — the estate inventory's (family estm): vcft's platforms are its rows of kind `container`, each with its engine type (`oci`, `orchestrator`, `system`, `hpc`, `sandboxed`, `wasm`, `non-linux`); vvft's VM platforms are its rows of kind `vm` | the daemons' account |
| `estm/platforms.yaml.lock` | held for one change of the registry (`flock`), by vcft and vvft alike | the daemons' account |
| `vcft/platforms.yaml` | the registry vcft kept before: read as it stands until `aoex estm import registry --from vcft` takes it over (or vcft's first change carries it over); never written again | the daemons' account |
| `vcft/credentials/<platform>.env` | the credentials of a platform reached over its API, the TLS files beside them | 0600, the directory 0700 |
| `vcft/credentials/<scheme>/…` | the client certificate of an engine reached by its own client (Incus, LXD) | 0600 |
| `nodes/<node>.yaml`, `node.key` | the nodes (the estate inventory's records, written by `aoex vvft add node`) and the estate's node key | — |

## 3 · The platforms

| Platform | URI | Reached |
|---|---|---|
| a node's rootful Podman | `podman+node://<node>/system` | on that node: through `sudo -n podman` (`estm.collect.system-podman` = `sudo`, the default) or `/run/podman/podman.sock` (`socket`, `off`); there by itself for every node |
| the daemons' account's own Podman on a node | `podman+node://<node>/user?account=<account>` | on that node, as that account itself (§ 5); there by itself for every node |
| a Kubernetes cluster | `kubernetes://<api-server>:<port>` (also `k8s://`, `openshift://`, `okd://`, `k3s://`) | from the node the command runs on, or from the one `--reach` names |
| an Incus or LXD daemon | `incus://<host>:<port>` | the same |
| a Docker Engine, Proxmox LXC, another engine | its URI ([providers.md](providers.md)) | the same |

- `<account>` is the setting `vcft.estate.account`; `self` = the account the command runs as (on the nodes the daemons' account, aoadm).
- A node's own Podman is not registered and cannot be removed; `add platform --platform podman+node://<node>/system --class infra --label …` gives it a class and labels.
- `--reach` names a node written in the store; another name is refused.
- A Kubernetes platform's `TOKEN_FILE` or `KUBECONFIG` is read where it lies: in an estate it lies in the store or at the same path on every node that reaches it.

## 4 · A command handed to another node

- The node a target is reached from is the node of its `podman+node://` URI, else its registered platform's `reach`; no such node = the command runs where it was called.
- When that node is another one, vcft hands the whole command to it: `POST /api/v1/node/vcft/run` on that node's GUI daemon — the node API vvft's daemon serves, the same route family, key and checks as `/api/v1/node/vvft/run`.
- The daemon runs `aoex vcft <the same words>` there with `AO_VCFT_FORWARDED` (the calling node) and `AO_VCFT_BY` (the account that asked); the calling node prints its exit code, output and messages as its own.
- A list without a target asks every other node for its platforms' part, all at once, and joins the answers; a node that does not answer is named in `unreached` with the reason (VCFT1047W), never left out silently.
- Every call is signed with the estate's node key: HMAC-SHA256 over the calling node's name, the time, a nonce, the method, the path and the SHA-256 of the body, in `X-AO-Node`, `X-AO-Node-Time`, `X-AO-Node-Nonce`, `X-AO-Node-Sig`; the receiving daemon refuses (401) a call older than 90 s, from a node the store does not name, with a nonce it has seen, or not signed with the key.
- The person's permission is checked on the node they work at; on the owning node the command runs for `<account>@<node>`, which vcft's events record.
- A node's own Podman is never reached from another node: a command about it that is not handed over is refused (VCFT1078E, exit 2).

| Handed over | Not handed over (exit 2, VCFT1078E: run it on the node) |
|---|---|
| `list` containers, pods, images, volumes, networks, snapshots, workloads, stacks, software; `show` container, pod, image, volume, network, engine, snapshot; `status`, `logs`, `top`, `stats container`; `stats engine`; `verify platform`, `verify engine`, `probe engine` | `create container`, `run container` (the image pulled there, the command line's files) |
| `start`, `stop`, `restart`, `kill`, `pause`, `unpause`, `delete`, `update container`; `start`, `stop`, `restart pod`; `restart workload`, `scale workload`; `rollback container`; `migrate container`, `migrate pod`, `migrate stack` and `receive container` (a move's step, [migration.md](migration.md)); `update`, `rollback` pod and workload; `detect software`; `update`, `rollback`, `down`, `delete stack` | `apply stack` (its file is the calling node's); `exec container`, `attach container` (a terminal of this node) |
| `create`, `revert`, `delete snapshot` | `build`, `load`, `save`, `pull image`; `export`, `import volume` (files of the calling node) |

## 5 · The account's own Podman session

- A rootless Podman needs the session of the account it runs as: its home, its runtime directory (`/run/user/<uid>`, there while the account is logged in or lingering), a working directory it may enter.
- A command run as the daemons' account through `sudo -u` from an operator's shell inherits none of them right: the operator's working directory (podman's rootless re-exec then says "cannot chdir to /home/<operator>"), no `XDG_RUNTIME_DIR` (podman then keeps its state under /tmp and does not see the containers its systemd user session runs).
- Before every podman call vcft gives it the account's own session: `HOME` = the account's home where the one given is not its own, `XDG_RUNTIME_DIR` = `/run/user/<uid>` where the account owns it (else unset), `DBUS_SESSION_BUS_ADDRESS` = that directory's bus, the working directory = its home (else `/`) where the one given may not be entered.
- Only the account's own directories are ever named; another account's session is never reached.
- `podman+node://<node>/user?account=<account>` is reached only as that account itself; another account's is refused (VCFT1080E, exit 2) — the same rule as vvft's users' sessions (VVFT1065E).

## 6 · The container table

| Column (`list containers`) | Field of a row | From |
|---|---|---|
| NODE | `node` | a node's own Podman: that node; a Kubernetes pod: its cluster node; a Proxmox container: its PVE node; an engine of this host (`…:///…`): this node; else the engine's host |
| ENGINE | `platform_name` (`platform`, `engine`: the URI) | the registry: `<node>-system`, `<node>-<account>` for a node's own |
| CONTAINER | `name` (`container`: the container alone) | the engine; a Kubernetes container is `<pod>/<container>` |
| IMAGE, DIGEST | `image`, `digest` (12 characters), `image_digest` | the engine; Podman's inspect |
| STATE, UPTIME | `state`, `uptime_s` | the engine; a running Podman container's start |
| PORTS | `ports` | the engine |
| CPU, MEM | `cpu_percent`, `mem_bytes` (use); `cpus`, `memory_bytes` (limits) | Podman: one `container inspect` of an engine's containers, one `stats --no-stream` of the running ones (`vcft.containers.usage`); Proxmox LXC: its limits |
| POD/WORKLOAD | `pod`, `workload` | the engine; a Kubernetes pod's owner |
| CLASS | `class`, `acts` | § 7 |
| OWNER | `lab_owner`, else `owner` (the AO family, `ao.owner`) | the labels |
| LABELS | `labels` | the engine (the engine's own `io.*`, `org.*`, `com.*` and `PODMAN_SYSTEMD_UNIT` left out of the text) |

- `reached_by` names the node of the estate that reaches the row's platform (`any` = every node).
- `--node`, `--class`, `--engine` (URI or short name), `--state` (`stopped` = every state but running and paused) and `--owner` keep the rows of their column; `--class none` and `--owner none` the rows without one.
- The GUI's Containers:Inventory window has the same columns; node, engine, state, class and owner are its column filters.
- The GUI's Containers:Platforms window names for each platform the node that reaches it and its class.

## 7 · The classes of containers

| Class | What | Recognised by (`estm.class.<class>.match`) | Its acts (`estm.class.<class>.acts`) |
|---|---|---|---|
| `infra` | AO's infrastructure: the Ceph daemons of cephadm, the login cluster (Keycloak, its PostgreSQL, pooler, monitor), Pomerium, RustFS | `ceph-*`, `kc-*`, `keycloak*`, `pomerium*`, `rustfs*`, `pgaf*`; images `*/ceph/ceph*`, `*/keycloak*`, `*/pomerium*`, `*/rustfs*` | `none`: read only from vcft |
| `service` | a provider AO delivers as a container (the quadlets of sdlc and prvd) | `ao-*` | `all` |
| `lab` | a user's lab container | the label `lab=<owner>`, `env=lab` | `all` |
| `test` | a provider test lab (a kind or k3s node, a gate's scratch database) | `*-control-plane`, `*-worker`, `*-worker[0-9]*`, `aodb-*` | `all` |

- A container's class is its label `class=<class>`, else its platform's, else `lab` for a lab container, else what its name or image is recognised as, else none (`-`); `class=none` says none.
- A pattern with `/` is matched against the image's repository, one without against the container's name; `*` is any run of characters, `[0-9]` one digit.
- The classes are tried in the order infra, test, service: the kind node of a rootful kind cluster named `ao` (`ao-control-plane`) is a test container, not a service.
- `--class infra|service|lab|test` of `add platform` sets the platform's label.

| Acts rule | What vcft does on a container of the class |
|---|---|
| `none` | nothing: start, stop, restart, kill, pause, unpause, delete, update, commit, a snapshot, exec and attach are refused (VCFT1082E, exit 3, recorded in vcft's events) |
| `restart` | its start and restart (of a container, a pod, a workload) only |
| `all` | every act its engine offers |

- The rule is held for an act on a container, on a pod (its containers' classes) and on a Kubernetes workload (its pods' containers); the strictest class among them decides.
- On AO's nodes the infrastructure's containers run in the rootful Podman: `ceph-<fsid>-mon|mgr|mds|osd|crash-…` (cephadm), `keycloak-node`, `keycloak-pg`, `keycloak-pooler` and on one node `keycloak-pgaf-monitor` (the login cluster, systemd units `kc-*.service`); Pomerium and RustFS run as host services, not as containers.
- A kind cluster named `ao` in a node's rootful Podman (`ao-control-plane`) is of the class test.
- The daemons' account's own Podman runs the providers AO delivers (`ao-greptime`, `ao-collabora`: quadlets, `PODMAN_SYSTEMD_UNIT=ao-*.service`) — class `service`.

| Setting (per class: `estm.class.<class>.<rule>` — the estate's classes, family estm) | Values | infra | service | lab | test |
|---|---|---|---|---|---|
| `acts` | `none` · `restart` · `all` | none | all | all | all |
| `match` | patterns (above) | the infrastructure's names and images | `ao-*` | — | kind and k3s nodes, `aodb-*` |
| `nodes` | `all` = every node; `node1,node3` = only these; `!node2` = all but that one | all | all | all | all |

- The classes are the estate's (family estm): one set for VMs and containers, held by `aoex estm check classes` too.
- The old settings `vcft.class.<class>.acts`, `.match` and `.nodes` are read as their estm names this release only, with `VCFT1093W`; the next release reads only the estm names; a value vvft's old name gives the same setting (`vvft.class.<class>.nodes`) is read first.

### What `check` names

- `aoex vcft check` runs its self-test, then holds every container of the estate it reaches to its class's rules and names each finding (VCFT1083W; `container_findings` in its answer): a `lab` or `test` container without an owner, a container on a node its class may not run on, an infrastructure container that is not running.
- The findings are said, never a failure of the check: the containers are as they are.

## 8 · Kubernetes and system containers of the labs

- A KubeVirt lab (here `kubevirt-lab`, K3s with KubeVirt on node1, its API at `kubevirt-lab:16443` for every node) is a Kubernetes platform: its pods' containers join the table, `list workloads` its Deployments, StatefulSets and DaemonSets.
- An Incus lab (here `incus-lab` on node1, its API at `incus-lab:19110`) is an Incus platform: its system containers join the table (its virtual machines are vvft's).
- Both are of the class `test`, the lab of the account `alice`.

| On the nodes, as the daemons' account | Command |
|---|---|
| the store's directory there | `aoex vvft list nodes` (the same store on each node, it says it is there) |
| this node's own registry into the estate's (each node, once) | `aoex vcft import platforms --dry-run true`, then `aoex vcft import platforms` |
| the rootful Podman's class | `aoex vcft add platform --platform podman+node://<node>/system --class infra` (recognised by name already; the label makes it explicit) |
| the rootful Podman reached by the daemons' account (each node) | `systemctl edit podman.socket` with `[Socket]` `SocketGroup=aoadm` and `SocketMode=0660`, then `systemctl enable --now podman.socket` — or `estm.collect.system-podman=sudo` (the default) with a sudoers rule for `aoadm` naming `podman ps --all --format json`, `podman container inspect *`, `podman stats --no-stream --format json` |
| the KubeVirt lab | a reader's credentials file `TOKEN_FILE=<store>/vcft/credentials/kubevirt-lab.token`, `CA_FILE=<the lab CA>`; `aoex vcft add platform --platform kubernetes://kubevirt-lab:16443 --name kubevirt-lab --credentials <file> --class test --label lab=alice`; `aoex vcft verify platform --platform kubernetes://kubevirt-lab:16443` |
| the Incus lab | the client certificate in vcft's place for Incus: `<store>/vcft/credentials/incus/client.crt`, `client.key` (the lab's `secrets/client.pem` split), the server's `<store>/vcft/credentials/incus/incus-lab.crt` (the lab's `server.crt`); `aoex vcft add platform --platform incus://incus-lab:19110 --name incus-lab --class test --label lab=alice --reach node1` |
| the table | `aoex vcft list containers`, `aoex vcft list containers --class infra`, `aoex vcft check` |

- The `--reach node1` of the Incus lab is for a lab whose API answers only on node1; drop it where `incus-lab` resolves and answers on every node.
- The GUI (Containers:Inventory, Containers:Platforms) shows the same after the daemons read the store; no restart is needed.

## 9 · Moving the nodes' own registries into the estate's

The estate's registry is the estate inventory's (family estm). An estate whose store holds the registry vcft kept there (`vcft/platforms.yaml`) takes it over once:

1. As the daemons' account on any node: `aoex estm import registry --from vcft --dry-run true`, read what it says, then `aoex estm import registry --from vcft`.
2. Check: `aoex vcft list platforms` names the same platforms as before, without `VCFT1094W`; `aoex estm list platforms --kind container` lists them; a second `aoex estm import registry --from vcft --dry-run true` adds nothing.
3. The old file stays as it was; remove `vcft/platforms.yaml` once the check holds (the credentials under `vcft/credentials/` stay).

A node's own registry from before the estate store:

1. Check the store on every node: `aoex vvft list nodes` names the same store path on each and says it is there; the nodes are written (`aoex vvft add node`).
2. On every node, as the daemons' account: `aoex vcft import platforms --dry-run true`, read what it says, then `aoex vcft import platforms`.
3. The import writes each platform of `$AO_HOME/config/vcft/engines.yaml` into the estate's registry and copies its credentials 0600 into the store's `vcft/credentials`.
4. On any node: `aoex vcft list platforms`, `aoex vcft verify platform --platform <uri>` for each imported platform, `aoex vcft list containers`.
5. The nodes' own files stay; remove them when the estate's registry is checked.

| A node's platform | In the estate's registry |
|---|---|
| `podman:///system`, `podman:///user` without labels | nothing: the node's own Podman is a platform by itself |
| `podman:///system`, `podman:///user` with labels | `podman+node://<node>/system`, `podman+node://<node>/user?account=<account>` with them |
| a platform on the node's loopback, an engine of the node itself (`…:///…`) | the same URI with `reach: <node>` |
| any other platform | the same URI, reached from every node — or from the node `--reach` names |
| its credentials files | copied 0600 into the store |
| a platform already in the estate's registry | skipped |
| the same address reached from two nodes | a conflict: exit 1, nothing of it written |
| a name taken by another platform | `<name>-<node>` |

## 10 · Not there

- Container failover is its own page: [failover.md](failover.md) (a node fails, its failover containers, pods and stacks start on another node, never twice).
- A node's rootful Podman without the daemons' account in its socket's group or a sudoers rule: `list containers` names it in `unreached` with podman's reason.
- `create container`, the image commands and the sessions (`exec`, `attach`) from another node.
- Another account's own Podman: never reached.
- The console of another node's container in the GUI: refused (VCFT1078E) — open it from the GUI of the node that runs the container.
