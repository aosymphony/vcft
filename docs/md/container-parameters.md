---
kind: reference
---

# VCFT container parameters

## What an administrator sets on a container in Docker, Podman and Proxmox LXC, and where AO has it

*Consumers: operators coming from Docker, Podman or Proxmox VE, product management*

*Companion documents: [commands.md](commands.md) · [container-types.md](container-types.md) · gap-analysis.md · vvft's [vm-parameters.md](../../../vvft/docs/md/vm-parameters.md)*

## How to read it

- One row per parameter; the columns name the parameter as each product spells it.
- Docker: the reference of `docker container create` (docs.docker.com).
- Podman: `podman-create(1)` (docs.podman.io).
- Proxmox LXC: the container configuration reference `pct.conf(5)` (pve.proxmox.com/pve-docs/pct.conf.5.html).
- "to verify": the source read did not name it; "none": the product has no such setting.
- AO: the `aoex vcft` flag of `create container` and `run container` (Podman engines); "not built": vcft has no flag for it. vcft creates containers on Podman; on Docker Engine and Proxmox LXC it lists them, acts on their power and opens their console.
- A setting an engine cannot do is refused by name, never left out.

## General

| Parameter | Docker | Podman | Proxmox LXC | AO |
|---|---|---|---|---|
| Name | `--name` | `--name` | `hostname` (and the VMID) | `--container <engine>/<name>` |
| Image | the image argument | the image argument | `ostemplate` (`pct create`) | `--image` |
| Command | the command argument, `--entrypoint` | the command argument, `--entrypoint` | `entrypoint` | `--command`, `--args` |
| Labels | `--label` | `--label` | `tags` | `--label` |
| Description | `--annotation` (to verify) | `--annotation` | `description` | not built |
| User | `--user` | `--user` | `unprivileged` (the whole container) | `--user` |
| Working directory | `--workdir` | `--workdir` | none | `--workdir` |
| Host name | `--hostname` | `--hostname` | `hostname` | `--hostname` |
| Terminal | `--tty`, `--interactive` | `--tty`, `--interactive` | `console`, `tty` | `--tty` |
| Runtime | `--runtime` | `--runtime` | none | `--runtime` |
| Pod | none | `--pod` | none | `--pod` |
| Start with the host | `--restart always` | `--restart always`, a quadlet | `onboot`, `startup order=,up=` | `--restart` |

## CPU, memory, processes

| Parameter | Docker | Podman | Proxmox LXC | AO |
|---|---|---|---|---|
| CPU limit | `--cpus` | `--cpus` | `cpulimit` | `--cpus` |
| CPU weight | `--cpu-shares` | `--cpu-shares` | `cpuunits` | `--cpu-weight` (low, normal, high, a weight) |
| CPU pinning | `--cpuset-cpus`, `--cpuset-mems` | `--cpuset-cpus`, `--cpuset-mems` | none (to verify) | `--cpu-pin` |
| Memory limit | `--memory` | `--memory` | `memory` | `--memory` |
| Memory reservation | `--memory-reservation` | `--memory-reservation` | none | `--memory-reserve` |
| Swap | `--memory-swap` | `--memory-swap` | `swap` | `--swap` |
| Processes | `--pids-limit` | `--pids-limit` | none (to verify) | `--pids-limit` |
| Shared memory | `--shm-size` | `--shm-size` | none | not built |
| Limits of the processes | `--ulimit` | `--ulimit` | none | not built |
| Share of a resource pool (quota of an organisation) | none | none | `pool` of the cluster (no limits) | `--label pool=<name>`: `create container`, `run container` take the container's CPUs (a part counts as a whole one) and memory from the suite's pool before anything is pulled or made and are refused above its limit, `delete container` gives the share back (`aoex vift create pool`; scenario `resource-pools`). Not built: `update container`, stacks, pods, system containers |

## Storage and network

| Parameter | Docker | Podman | Proxmox LXC | AO |
|---|---|---|---|---|
| Mounts | `--volume`, `--mount` | `--volume`, `--mount` | `mp[n]` | `--volume` |
| Read-only root | `--read-only` | `--read-only` | `rootfs …,ro=1` (to verify) | `--read-only on` |
| Temporary file system | `--tmpfs` | `--tmpfs` | none | not built |
| Network | `--network` | `--network` | `net[n] bridge=` | `--network` |
| Published ports | `--publish` | `--publish` | none (a container has its own address) | `--publish` |
| Address | `--ip`, `--ip6`, `--mac-address` | `--ip`, `--ip6`, `--mac-address` | `net[n] ip=, ip6=, hwaddr=` | not built |
| DNS | `--dns`, `--dns-search`, `--dns-option` | `--dns`, `--dns-search`, `--dns-option` | `nameserver`, `searchdomain` | `--dns`, `--dns-search` |
| Host entries | `--add-host` | `--add-host` | none | not built |
| VLAN, rate, firewall | none | none | `net[n] tag=, rate=, firewall=` | none (an engine's network) |

## Devices and security

| Parameter | Docker | Podman | Proxmox LXC | AO |
|---|---|---|---|---|
| Devices | `--device` | `--device` | `dev[n]` | `--device` |
| GPU | `--gpus` | `--gpus`, `--device nvidia.com/gpu=…` (CDI) | `dev[n]` | `--gpu` (through CDI) |
| Capabilities | `--cap-add`, `--cap-drop` | `--cap-add`, `--cap-drop` | `features` (nesting, keyctl, fuse, mknod, mount) | `--cap-add`, `--cap-drop` (ALL refused for --cap-add) |
| Security options | `--security-opt` | `--security-opt` | `unprivileged`, `features` | `--security-opt` (unconfined refused) |
| Privileged | `--privileged` | `--privileged` | `unprivileged=0` | none: refused by AO's rules |
| Secrets | `--secret` (swarm) | `--secret` | none | `--secret` |
| Environment | `--env` | `--env` | `env` | `--env` |

## Life

| Parameter | Docker | Podman | Proxmox LXC | AO |
|---|---|---|---|---|
| Restart policy | `--restart` | `--restart` | `onboot` | `--restart` |
| Restart delay | none (Docker backs off by itself) | none (to verify) | `startup up=` | none: Podman and Docker have no restart delay |
| Stop signal | `--stop-signal` | `--stop-signal` | none | `--stop-signal` |
| Stop timeout | `--stop-timeout` | `--stop-timeout` | `startup down=` | `--stop-timeout`; `stop container --timeout` per stop |
| Health check | `--health-cmd`, `--health-interval`, `--health-retries` | the same | none | `--health-cmd`, `--health-interval`, `--health-retries` |
| Logging | `--log-driver`, `--log-opt` | `--log-driver`, `--log-opt` | the host's journal | `--log-driver`, `--log-opt` |
| Init process | `--init` | `--init` | `entrypoint` (`/sbin/init`) | not built |

## What comes next

- Creating containers on Docker Engine and Proxmox LXC over their APIs; today vcft creates containers on Podman.
