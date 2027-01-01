---
kind: architecture
topic: failover
---

# Container failover

## A host fails: its containers, pods and stacks are started on another host, from their definition, and never run twice

*Consumers: operators of an estate of several nodes, architects, auditors*

- In one sentence: after a server failure the container starts again on another server; its memory is lost, data on the shared storage stays, and there is a short interruption. This is what "fault-tolerant" in the names of vift and vcft means; the running state is not taken over (decided: not offered).

*Companion documents: op/vvft `docs/md/failover.md` (VM failover: the same model, the same core) · [estate.md](estate.md) (nodes, the store, the node's own Podman) · [commands.md](commands.md) · [configs.md](configs.md) · [backups.md](backups.md) (the same record of a container) · [migration.md](migration.md) (a planned move: both hosts are there)*

## 1 · What it is

- A VM that fails over is restarted on another host: it boots again there. A container that fails over is started on another host: it starts again there. Both are a restart.
- Container failover is VM failover's model and words, on VM failover's core: one failover state of the estate, one store, one set of rules, one fence per host.
- A container, a pod or a stack (compose, quadlets, a kube YAML) is declared with `add failover`; its definition is kept in the estate store.
- The failover state lies in one directory every node mounts: `vcft.failover.store`, the same as the host watch's `vvft.failover.store`; empty = the estate store. A store on each node's own disk is refused.
- When its host fails and is confirmed fenced, the estate places it on a surviving host, and that host's container watch makes it again from the definition and starts it.
- The definition is kept, never the dead host's state: the container is made anew.

| After a failover | |
|---|---|
| kept | everything it wrote to shared storage that the storage acknowledged (CephFS, NFS, a volume on them) |
| kept | its image (by digest), its settings, its variables, its ports, its networks, its labels |
| lost | its memory, its open connections: the clients connect again |
| lost | what it wrote into its own layer, into a volume of the host's disk (unless `--starts-empty` said that is meant) |

## 2 · One core for VMs and containers

| Part | Where | Shared |
|---|---|---|
| the estate's failover state: which host may run which VM and which container, which host is fenced | op/vvft `lib/failover` (crate `vvft-failover`): `vvft/failover/state/<n>.json` in the estate store | yes: one document, VMs under `vms`, containers under `containers` |
| one change of the state: read, changed, created as the next number by a hard link | the same crate (`change_at`) | yes |
| the rules: the gate, the majority, the fence's begin, confirm and failure, what may be placed, who is let in | the same crate (`decide`) | yes: a workload is a VM's record or a container's |
| the recovered checks over the network (`tcp:`, `http(s)://`) | the same crate (`ready`) | yes; a VM adds `agent:`, a container `exec:` |
| declaring a host failed, fencing it (its BMC over IPMI or Redfish, Ceph), placing its workloads | vvft's host watch (`aoex vvft watch hosts`), `aoex vvft recover host` | yes: one fence of a host frees its VMs and its containers; one request to the workload manager places both |
| the containers' definitions, what may fail over, making them again, the gate of `start container` | vcft (`cli/src/failover.rs`), `vcft/failover/` in the estate store | vcft's own |

- Nothing of the core is copied: vvft's commands and vcft's commands call the same crate.
- A host is fenced once for both kinds; the host watch fences a host that holds a failover VM or a failover container.
- The state's writers keep what they do not know (a later release's fields).

### The edition

- Container failover is in the Enterprise edition only, as VM failover is: the licence's feature `container-failover`.
- An open source estate refuses `add failover` and `watch failovers`, each with one sentence.
- What stays possible there: `list failovers`, `status failover`, `verify start`, `remove failover`.

## 3 · The rules

| # | Rule | Where it is held |
|---|---|---|
| 1 | A failover container runs on the one host the estate names for it | the state, asked by the watch and by `start container`, `restart container`, `resume container`, `start pod`, `restart pod` |
| 2 | That host changes only after the old host is confirmed fenced | the core's `decide::assign` |
| 3 | No confirmed fence: nothing starts, an alert is raised | the host watch (vvft § 7) |
| 4 | A host is declared failed by a majority of the estate's nodes, over a settable time | the host watch (vvft § 6) |
| 5 | A host that comes back starts nothing before the estate has let it in again; a copy that is another host's is stopped and removed there | the host watch lets it in; the container watch puts the copy down |
| 6 | Nothing on the host starts a failover container by itself: no restart policy `always` or `unless-stopped`, no quadlet with `[Install]`, no kube YAML with `restartPolicy: Always` | `add failover` refuses them |

- Rule 6 is the container's form of "autostart is off" (vvft § 5): podman's restart service and systemd start at a boot, before any watch could ask the estate.

## 4 · Which containers

- Off by default: a container, pod or stack is added with `add failover --container <uri> --priority <n>`.
- `add failover` runs on the node that runs it (it reads the container there); the target is that node's own Podman: `podman+node://<node>/system/<name>`, `podman+node://<node>/user?account=<account>/<name>`, `…/pod/<name>`, `…/stack/<name>`.
- Its name in the estate is `<kind>/<engine part>/<name>`: `container/system/web`, `pod/user?account=aoadm/app`, `stack/system/shop`. The same name on every node.
- A refused one is refused with every reason, each by name:

| Refused | Why | What to do |
|---|---|---|
| a restart policy `always` or `unless-stopped` | podman starts it at a boot beside the copy elsewhere | `aoex vcft update container --restart on-failure` (or `no`) |
| a container systemd starts (`PODMAN_SYSTEMD_UNIT`) | systemd starts it at a boot | bring it up as a stack whose quadlet has no `[Install]` section, fail the stack over |
| a quadlet with an `[Install]` section | the same | take the section off |
| a kube YAML whose `restartPolicy` is `Always` (the default) | the same | `restartPolicy: OnFailure` (or `Never`) |
| a directory of this host's disk (a bind mount) | no other host has it | put it on CephFS or another shared filesystem every node mounts at the same path |
| a volume of this host's disk | it would start empty | `--starts-empty` says that is meant; else a volume on shared storage (`podman volume create --opt type=nfs --opt device=…`) |
| an image no registry has (`localhost/…`, no digest of a registry) | no other host pulls it | push it to a registry every node pulls from (arti) |
| a device of the host | it stays on the host | take it off |
| a container that podman did not record how it was made | it cannot be made again | fail its stack over (compose, quadlets) |
| an infrastructure container (class `infra`) | AO's own: its own cluster keeps it | — |
| a container of an orchestrator | its orchestrator reschedules it | nothing: § 5 |

- A shared filesystem is one of `ceph`, `fuse.ceph`, `fuse.ceph-fuse`, `nfs`, `nfs4`, `gpfs`, `lustre`, `beegfs`, `ocfs2`, `gfs2`, `wekafs` — the same list as VM failover's; the next host must have it mounted at the same place (the feature `fs.<mount>`).
- A volume with the options `type=nfs|nfs4|ceph|cifs|smb3` is shared: it is made again on the next host with the same options.
- A volume of another driver is said: every node must have the driver.
- A network other than podman's default is made again on the next host (a bridge with its subnet); one of another driver (macvlan, ipvlan) is said: the next host must have it.

### What the estate keeps of it

| In the store | What |
|---|---|
| `vvft/failover/state/<n>.json` | the shared state: `containers` beside `vms` |
| `vcft/failover/defs/<name>-<hash>.json` | its definition (mode 0600: it holds variables) |
| `vcft/failover/beats/<node>.json` | a node's container watch: the failover containers that run there |

| The definition holds | From |
|---|---|
| podman's own record of each container (`container inspect`: the command it was made with, its limits, mounts, ports, labels) | the node that ran it, at `add failover` |
| its image (`image inspect`) and the reference it is pulled by: `<repository>@sha256:…` | the same |
| the pod's record (`pod inspect`) | a pod |
| the stack's definition as vcft keeps it (the compose file read, the quadlets, the kube YAML) | a stack vcft brought up (`apply stack`) |
| its volumes and networks | to make them again where they are not |

- The record is the one a backup keeps of a container ([backups.md](backups.md)): the same way of making a container again.
- The definition is the one of the moment of `add failover`: after a change of the container, `add failover` again keeps the new one.

### Its address

| `--address` | How its clients find it on the next host |
|---|---|
| `host` (default) | its published ports are on the address of the host it runs on: a client that names the host must name the new one |
| `route` | a proxy's upstream follows it: the event `container-started` names the host it runs on now; the proxy's owner moves the route (AO's pa-routes are not changed by vcft) |

- A floating address that moves with the container is not built: refused with a sentence.

## 5 · Orchestrated containers

- A Kubernetes, OpenShift, OKD or K3s platform reschedules its pods on another node by itself.
- vcft never starts a second copy: `add failover` on such a container is refused with that sentence.
- `status failover` names each such platform: `orchestrator`.
- Docker Swarm and Nomad are providers of vcft (type `orchestrator`): their schedulers start the tasks of a lost node on another one by themselves, so `add failover` on a container of theirs is refused with the same sentence.

## 6 · Placing and starting

- The host watch hands the workload manager the VMs and the containers of the failed host together: cores and memory (a container's limits), what they need, their class's rules, their priority, the room of each host.
- A container goes only to a host whose container watch runs (the feature `vcft`: its beat moved within `vcft.failover.after`); a VM only to a host whose libvirt asks the gate (`gate`).
- The classes' rules are the estate's (family estm): `estm.class.<class>.nodes`, `estm.class.<class>.spread: nodes` — the same for VMs and containers; a service-class workload is never placed so that all of the class is on one host.
- A container without a CPU or memory limit asks for no room: said at `add failover`.
- The host watch writes the answer into the state: the container's `host` is the new one, `from` the old one, `moved_why` why (`node1 was fenced`).
- The named host's container watch makes it from the definition and starts it:

| Kind | Made by |
|---|---|
| container | its networks and volumes where they are not; its image pulled by its digest and verified; podman's own command it was made with, the labels `ao.failover=on` and `ao.failover.from=<node>` added; started |
| pod | the pod made with its own command, its containers in it as above; the pod started |
| stack | as `apply stack` brings it up, from the kept definition; what does not come up is taken back; that node keeps the definition from then on |

- A container that does not start on the named host (three tries) is given back: it waits for another host, and that host is not asked again for it.
- A container still there from before (the host came back and the estate kept it there) is started as it is.

### The run's journal

| Event (vcft's events, ntfr `vcft.failover.<event>`) | When |
|---|---|
| `container-failed` | its host was declared failed (the host watch says it: `vvft.failover.container-failed`) |
| `container-started` | it was started on this host; `moved: {from, to, why}` when it came from another one |
| `container-recovered` | its check answered |
| `container-not-recovered` | its check did not answer in time |
| `container-put-down` | a copy that is another host's was stopped and removed here |

- `--ready` says how a restarted container is asked: `tcp:<host>:<port>`, `http(s)://…`, `exec:<command>` (run in its container, exit 0 = ready); asked until `--ready-within` (10m).
- Without a check it is called `started`, never `recovered`.

## 7 · The node's container watch

- `watch failovers` runs on every node beside the host watch.
- Its round (a fifteenth of `vcft.failover.after`, half a second to five seconds):

| Step | |
|---|---|
| its beat | `vcft/failover/beats/<node>.json`: the failover containers that run here |
| the host watch put this node's workloads down (`$AO_DATA/vvft/failover-down`) | every failover container here is stopped and remembered |
| the store names this host `fenced` | the same |
| this host is `fencing` | nothing starts |
| the majority is back, this host is in | what was put down here and is still this host's starts again |
| a copy here that is another host's | stopped and removed; a running one is an alert (`double`) |
| what the state gives this host | made and started |

- A host that stood still for half of `vcft.failover.after` pauses its failover containers until the store says where this host stands: in = they go on, fenced = they are stopped.
- A store that only hangs stops nothing.
- The host watch writes `$AO_DATA/vvft/failover-down` whenever it puts this node's VMs down by itself (no majority heard, fenced) and removes it when the majority is heard again or the host is let in: the container watch follows it.

## 8 · The host comes back

1. Its failover containers do not start: no restart policy, no `[Install]` starts them, and `start container` asks the state.
2. The host watch lets the host in; the container watch stops and removes what is left of containers that run elsewhere now.
3. A container that still waited for room may be placed on it again.
4. Failing back is an operator's command, never by itself: `aoex vcft migrate container` moves a failover container back ([migration.md](migration.md)).

- After a fence by Ceph alone the host may have only hung and woken up with the containers in its memory: they cannot write to Ceph (it refuses them), and the container watch stops them at its first round. For that time the address is there twice. With `bmc` this does not happen: the host has no power.

## 9 · Commands

| Command | What |
|---|---|
| `add failover`, `remove failover` | a container, pod or stack is started on another host when its host fails, or no longer |
| `list failovers` | the failover containers, pods and stacks with their host, priority, state (`running`, `starting`, `recovering`, `pending`, `unfenced`, `off`), where they came from and why |
| `status failover` | the hosts, their container watches, their containers; the orchestrators |
| `verify start` | may this container start on this node now — the gate's answer |
| `watch failovers` | the node's container watch |
| `aoex vvft status failover` | whether the estate absorbs the loss of each host: VMs and containers together |
| `aoex vvft recover host` | fence a host by hand and place its VMs and containers |

## 10 · Proven and not

| What | How |
|---|---|
| no confirmed fence: no container is placed elsewhere; one fence frees a host's VMs and containers; nothing given away starts on the returned host | the core's unit tests (`decide`) |
| a container goes only where the container watch runs, a VM only where the gate is; one request for both | vvft's unit test of the request |
| what may fail over, each refusal by name | vcft's unit tests (`failover.rs`) |
| an open source estate refuses it; an orchestrator's container is never doubled; a floating address is refused; `list failovers`, `status failover` and `verify start` read the one state (VMs beside containers), the gate answers yes on the host the state names only, and nowhere while it is fencing | `cli/tests/failover_cli.rs` (no engine asked) |
| two stand-in nodes with the real Podman (each its own store, one estate store of three nodes): what may not fail over is refused by name; before the fence is confirmed nothing is placed and nothing starts; after it the next node's container watch makes the container from its definition (image by digest, labels, limits) and starts it, the journal says `moved` (from, to, why), its check says recovered; the fenced node puts its copy down, `start container` there is refused, let in again it removes the copy; the host watch's put-down stops it and it starts again after | `cli/tests/failover_real.rs` with `AO_VCFT_LIVE=1` |
| a failover on the estate's nodes, the time it takes | not run: switched on with the operator, lab first (as VM failover was) |

## 11 · Not there

- A floating address that moves with the container.
- Moving the route of a proxy (pa-routes) by vcft itself: the event says where the container runs.
- Failing back by itself (it is the operator's `migrate container`).
- A definition kept true by itself after a change of the container (`add failover` again).
- A stack vcft did not bring up (a compose project another program made): its containers fail over one by one, or `apply stack` takes it over first.
- A container of an engine other than a node's own Podman (Docker Engine, Incus, Proxmox LXC).

## What counts as down

- A workload is down here only when its engine says so: what cannot be stopped or removed is said and alerted (`vcft.failover.double`), and the watch tries again every round.
- A stack's units are stopped first, then its containers; a container that only has the name of one of them stays.
- A host that stood still holds its failover containers, pods and stacks (paused) until the store says where they run, also while the store does not answer.
- One engine that does not answer keeps no other engine of the node from its round.
