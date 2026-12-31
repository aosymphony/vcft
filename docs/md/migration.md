---
kind: architecture
topic: migration
---

# Moving a container

## A container or a pod goes to another host and starts there, or stays where it ran

*Consumers: operators of an estate of several nodes, or of several Podman hosts*

*Companion documents: [failover.md](failover.md) (the same definition, when the host is gone) · [estate.md](estate.md) (nodes, the store, the node API) · [commands.md](commands.md) · op/vift `docs/md/hosts-and-estates.md` (a host emptied of its VMs and containers)*

## 1 · What it is

- `migrate container` and `migrate pod` move a container, or a pod with its containers, to another Podman host; `migrate stack` moves a compose stack that `apply stack` brought up.
- It is a stop here and a start there: its processes start anew. Its memory and its open connections are not carried.
- It is made there from the definition podman keeps of it — the one a failover starts it from — and compared with the one here.
- It is removed here only after it runs there, and is healthy there where it has a health check.

| What | How it gets there |
|---|---|
| its settings, variables, ports, labels, limits, restart policy | podman's own record of how it was made |
| its image | pulled there by its digest; one that no registry has is copied (`--copy-storage`) |
| its networks | a bridge network is made there with its subnet where it is not; one of another driver must be there |
| a volume on shared storage (`type=nfs`, `ceph` …) | made there with the same options |
| a volume of this host's disk | copied after the stop (`--copy-storage`); the one here stays |
| a directory of a shared filesystem | the other host has it mounted at the same place |
| what it wrote into its own layer | it does not move: refused, naming the paths, unless `--discard-changes` |

## 2 · The order

1. Read here: what it is made of, and everything that speaks against the move.
2. Asked there, changing nothing: names, ports, volumes, secrets, shared directories, the architecture.
3. Made there, not started. It still runs here.
4. Stopped here; its volumes copied.
5. Started there: it must run, and be healthy, within `--timeout`.
6. Removed here, with the former container an update kept.

- `--dry-run` ends after step 2.
- What fails in step 3 leaves it running here.
- What fails in step 4 or 5 takes back what was made there, then starts it here again.
- If what was made there cannot be taken back, it is not started here: two copies never run. The message says what to delete there.
- The answer names how long it was down (`down_seconds`).
- A move that is cut off (the command killed) after step 4 leaves it stopped here: `start container` starts it here, `delete container` removes the one made there.

## 3 · The other host

| `--host` | The engine |
|---|---|
| `host:<node>` | the same engine of that node of the estate: the rootful Podman, or the same account's |
| `host:<name>` | the registered Podman engine of that host or of that name; with several, the URI names the one |
| `podman://kvm2` | the engine of that URI |

- Another node's own Podman is never reached from here: that node does its steps itself (`receive container`, handed over by the node API, signed with the estate's node key).
- The definition and the copied data go through the estate store (`vcft/moves/<move>/`, mode 0700), and are gone with the move. The store needs room for the copied volumes.
- A step on the other node ends within `vcft.estate.timeout`; a large image is best pulled there first (`pull image`).
- A directory of the host is compared on the estate's nodes only: for a container with one, the other host must be a node.

- A host a must rule of the suite forbids (`aoex vift create placement-rule`, vift.enterprise) is refused with the rule's name; a should rule is said. `create container` and `run container` hold them too.

## 4 · What does not move

| Refused | What to do |
|---|---|
| a container in a pod | `migrate pod` |
| a container of a compose project | `migrate stack` |
| a stack of quadlets or of a Kubernetes YAML | `apply stack` on the other host, `delete stack` here; `migrate pod` for a pod of the YAML |
| a stack that is down, or with a service that has no container | `update stack` first |
| a container systemd makes (a quadlet) | its quadlet goes to the other host |
| one started with `--rm`, one podman has no record of, one with a device of this host, a paused one | named with the reason |
| a container whose class does not allow it (`estm.class.<class>.acts`, `estm.class.<class>.nodes`) | the estate's rule |
| an AO family's own container | its family moves it |
| a container of Kubernetes, OpenShift or a Docker Swarm | its orchestrator reschedules it |
| a Docker container of a compose project, with a directory of the host, a device or a link | bring the project up there; the API does not say whether a directory is shared |

## 5 · Between two Docker engines

- `migrate container --container docker://<engine>/<name> --host host:<name>` moves a container to another registered Docker engine, over the APIs of both; this node need not be either of them.
- It is made there from what its engine says of it, and compared: a setting the other engine does not take refuses the move while it still runs here.
- Its image goes along as an archive when it is not there; the same name for another image refuses the move. A named network it is in is made there with its addresses when it is not there.
- The content of its volumes goes through this node, in a directory of mode 0700 that is deleted afterwards (`--copy-storage true`). A volume that mounts a network share (NFS, SMB, Ceph) is made there with the same options, its content is not copied.
- It gets its restart policy there only when it runs, and loses it here before it stops: no boot starts a second one.
- State: tested against two stand-in engines, not on two real Docker hosts.

## 6 · A stack

- All its containers go in one move, with one way back: what fails for one of them takes back all of them there and starts all of them here again.
- They are stopped here from the last to the first and started there in the order of the definition, each when the one before it runs (and is healthy). The services are down between the first stop and the last start.
- They are made there from the stack's definition, which goes along: `update stack`, `stop stack` and `delete stack` work there from then on. The definition before the present one does not go along: `rollback stack` has none until the next change.
- The networks it made are made there with the same words, and removed here. A secret it uses must be there.
- A container that had ended (a one-time job) is made there and not run again.

## 7 · A container that fails over

- The estate names the one host that may run it. The move is said to the estate before anything is made there, and settled after it: the gate and the container watches of both nodes follow.
- It goes only to a node whose container watch runs (`watch failovers`).
- When its host fails during the move, the other host has it.

## 8 · Examples

```sh
aoex vcft migrate container --container podman+node://node1/system/web --host host:node2 --dry-run true
aoex vcft migrate container --container podman+node://node1/system/web --host host:node2 --copy-storage true
aoex vcft migrate pod --pod podman://kvm1/pod/shop --host podman://kvm2 --timeout 5m
aoex vcft migrate stack --stack podman+node://node1/system/stack/shop --host host:node2 --copy-storage true
```
