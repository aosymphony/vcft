---
kind: reference
topic: commands
---

# VCFT commands

## Every vcft command — its purpose and its phase

*Consumers: operators, engineers, workflow authors*

- The table is generated from the command (`aoex vcft info --output json`); `aoex vcft <command> --help` gives each one's parameters.
- Verb first, the object after it (`aoex vcft start container`).
- The other order is the same command (`aoex vcft container start`, `aoex vcft image list` for `list images`): both syntax orders are accepted, the call is normalized to the verb-first form before it is checked and run.
- The released forms whose words changed are read for one version and say VCFT1010W with the new form: `engine check` → `verify engine`, `registry catalog` → `list repositories`, `registry tags` → `list tags`, `image sbom` → `show sbom`, `container checkpoint` → `create snapshot --snapshot-kind checkpoint`, `container restore` → `revert snapshot`, `stats` → `stats engine`.
- built = it runs; a command of a later phase answers `VCFT1001E` "not built yet" and exits 2.
- A must is what the command refuses to run without (the object it acts on, the image a container is made from); every other parameter has a working default, so a command given its musts runs.
- An object is named by its endpoint URI (`podman:///user/web`); a bare name (`web`) is the object on the default engine (`vcft.engine.default`, `podman:///user`).
- Every command that changes something takes `--dry-run`: the engine's calls it would make, nothing changed.
- Every command also takes `--policy <name>|none` (the fleet's parameter policies); `set | get policy` stores and reads them.
- `aoex vcft serve` is the family's REST API (`/api/v1/vcft`).

| Command | Object | Group | Purpose | Phase |
|---|---|---|---|---|
| `list` | `containers` | execute | List the containers of the estate in one table: node, engine, container, image and digest, state, uptime, ports, CPU and memory, pod or workload, class, owner, labels | built |
| `list` | `pods` | execute | List the pods of the registered engines | built |
| `list` | `workloads` | execute | List the workloads of the Kubernetes platforms: Deployments, StatefulSets and DaemonSets, their replicas wanted and ready, their images | built |
| `list` | `images` | execute | List the images of the registered engines | built |
| `list` | `base-images` | execute | List the catalogue of official base images (ubuntu, debian, alpine, fedora, rockylinux, almalinux, opensuse) | built |
| `list` | `volumes` | execute | List the volumes of the registered engines | built |
| `list` | `networks` | execute | List the networks of the registered engines | built |
| `list` | `platforms` | execute | List the platforms — the container engines under management — and every provider vcft offers | built |
| `list` | `engines` | execute | List the engines vcft manages and the state of each | built |
| `list` | `snapshots` | execute | List a container's snapshots (commit and checkpoint), with their owner | built |
| `list` | `files` | execute | List a directory of a container, read only: its entries' names, kinds, sizes, modes, owners and times | built |
| `list` | `events` | execute | List vcft's own events: every change it made or refused, every console session, who asked, how it ended | built |
| `list` | `backups` | execute | List the backups prot holds of a container, a volume or a pod | P4 |
| `list` | `stacks` | execute | List the stacks an engine runs (compose projects, quadlet units, kube plays) | P2 |
| `list` | `registries` | execute | List the registries vcft knows | P1 |
| `list` | `repositories` | execute | The repositories a registry holds | P1 |
| `list` | `tags` | execute | The tags of one repository | P1 |
| `list` | `runtimes` | execute | List the runtime classes registered in an engine (crun, runc, kata, gvisor, wasm shims) | P2 |
| `show` | `container` | execute | One container: its image, state, command, limits, mounts, ports, networks, labels and owner | built |
| `show` | `pod` | execute | One pod: its containers, its network, its state | built |
| `show` | `image` | execute | One image: its digest, size, layers, labels, history, the containers made from it | built |
| `show` | `volume` | execute | One volume: its driver, its mount point, the containers that mount it | built |
| `show` | `network` | execute | One network: its driver, subnet and the containers on it | built |
| `show` | `engine` | execute | One engine: its provider, its connection, its version, rootful or rootless, its store | built |
| `show` | `snapshot` | execute | One snapshot: its kind, when, what it holds, its owner and retention | built |
| `show` | `file` | execute | Show one file of a container, read only — or copy it out to a file of this host | built |
| `show` | `stack` | execute | One stack: its file, its containers, their state | P2 |
| `show` | `registry` | execute | One registry: its address, its connection, its kind (Harbor, Quay, Zot, distribution …) | P1 |
| `show` | `runtime` | execute | One runtime class: its binary, its isolation, its checks | P2 |
| `show` | `sbom` | execute | The software bill of materials of an image | P4 |
| `create` | `container` | execute | Create a container from an image, without starting it | built |
| `create` | `pod` | execute | Create a pod | built |
| `create` | `image` | execute | Create an image: from the base-image catalogue, a registry, a Containerfile, a container or an archive | built |
| `create` | `volume` | execute | Create a volume | built |
| `create` | `network` | execute | Create a network | built |
| `create` | `snapshot` | execute | Take a snapshot of a container: its filesystem as an image (commit) or its whole state (checkpoint, CRIU) | built |
| `run` | `container` | execute | Create a container from an image and start it | built |
| `start` | `container`, `pod` | execute | Start a container, a pod's containers | built |
| `stop` | `container`, `pod` | execute | Stop a container, a pod's containers | built |
| `restart` | `container`, `pod`, `workload` | execute | Restart a container, a pod's containers, a workload of a Kubernetes platform (the rollout restart) | built |
| `scale` | `workload` | execute | Scale a Deployment or a StatefulSet of a Kubernetes platform to a number of replicas | built |
| `kill` | `container` | execute | Send a signal to a container's processes (KILL by default) | built |
| `pause` | `container` | execute | Pause a container's processes | built |
| `unpause` | `container` | execute | Resume a paused container | built |
| `delete` | `container` | execute | Delete a container (--force: a running one too) | built |
| `delete` | `pod` | execute | Delete a pod and its containers | built |
| `delete` | `image` | execute | Delete an image from an engine | built |
| `delete` | `volume` | execute | Delete a volume (its data is lost) | built |
| `delete` | `network` | execute | Delete a network | built |
| `delete` | `snapshot` | execute | Delete a snapshot | built |
| `delete` | `stack` | execute | Delete a stack with its volumes | P2 |
| `logs` | `container` | execute | A container's log (--follow: as it comes) | built |
| `exec` | `container` | execute | Run a command inside a container — a shell by default (an audited session) | built |
| `attach` | `container` | execute | Attach to a container's console (an audited session) | built |
| `top` | `container` | execute | The processes inside a container | built |
| `stats` | `container` | execute | A container's CPU, memory, I/O and network use | built |
| `stats` | `engine` | execute | The CPU, memory, I/O and network use of an engine's containers | built |
| `status` | `container` | execute | A container's state, its exit code and its health check | built |
| `update` | `container` | execute | Change a running container's CPU and memory limits | built |
| `update` | `registry` | execute | Change a registry's connection | P1 |
| `commit` | `container` | execute | Make an image of a container's filesystem | built |
| `revert` | `snapshot` | execute | Revert a container to a snapshot (on env=prod with an approval) | built |
| `pull` | `image` | execute | Pull an image into an engine, verified by its digest | built |
| `build` | `image` | execute | Build an image from a Containerfile directory | built |
| `tag` | `image` | execute | Give an image another name | built |
| `push` | `image` | execute | Push an image to a registry | built |
| `load` | `image` | execute | Load an image from an archive (OCI or docker archive) | built |
| `save` | `image` | execute | Save an image to an archive (OCI archive) | built |
| `prune` | `images` | execute | Delete the images no container uses | built |
| `copy` | `image` | execute | Copy an image from one registry to another | P1 |
| `convert` | `image` | execute | Convert an image: OCI to SIF (Apptainer), to an Enroot squashfs, to an Incus image | P2 |
| `sign` | `image` | execute | Sign an image (cosign, Notation) | P4 |
| `verify` | `image` | execute | Verify an image's signature against the trust policy | P4 |
| `scan` | `image` | execute | Scan an image for known vulnerabilities | P4 |
| `export` | `volume` | execute | Export a volume's content to an archive | built |
| `import` | `volume` | execute | Import an archive into a volume | built |
| `import` | `platforms` | execute | Move this node's own platform registry and credentials into the estate's (once per node) | built |
| `add` | `platform` | execute | Put a container engine under management: register it, with its credentials | built |
| `add` | `engine` | execute | Register an engine vcft manages, by its endpoint URI | built |
| `add` | `registry` | execute | Add a registry with its connection (credentials by reference) | P1 |
| `remove` | `platform` | execute | Take a platform off vcft's registry and forget its credentials (its containers keep running) | built |
| `remove` | `engine` | execute | Take an engine off vcft's registry (its containers keep running) | built |
| `remove` | `registry` | execute | Remove a registry | P1 |
| `verify` | `platform` | execute | Test a platform's connection: its version, its nodes, its containers and images (read-only) | built |
| `verify` | `engine` | execute | Check that vcft reaches an engine with its connection | built |
| `probe` | `engine` | execute | Ask an engine whether it runs (running, stopped, not installed, unknown) | built |
| `apply` | `stack` | execute | Bring a stack up from its compose file, quadlet directory or kube YAML | P2 |
| `down` | `stack` | execute | Take a stack down (its containers stopped and removed, its volumes kept) | P2 |
| `register` | `runtime` | execute | Register a runtime class in an engine | P2 |
| `unregister` | `runtime` | execute | Unregister a runtime class from an engine | P2 |
| `backup` | `container`, `volume`, `pod` | protect | Back up a container, a volume or a pod into a chain — a card whose steps call prot | P4 |
| `restore` | `container`, `volume`, `pod` | recover | Restore a container, a volume or a pod from a backup — a card whose steps call prot | P4 |
| `info` |  | execute | What vcft is, and which of its commands are built | built |
| `docs` |  | execute | The documents of vcft, or one of them | built |
| `config` |  | execute | The settings of vcft and the value each has here | built |
| `check` |  | execute | The self-test (the message catalogue, the settings and the command table agree) and every container held to its class's rules | built |
| `policy` | `set`, `get` | govern | the fleet's parameter policies (ao-clap) | built |
| `serve` | | — | the REST API of vcft (ao-clap) | built |

## The musts and the defaults

| Command | Musts | Defaults of the others |
|---|---|---|
| `create container`, `run container` | `--target` (the container: `<engine-uri>/<name>`), `--image` | `--cpus 1`, `--memory 1GiB`, `--tty true` (a shell image keeps running), `--command` (a shell line) empty = the image's own, `--args` (the words of the image's own entrypoint, not with `--command`) empty = the image's own, `--runtime` empty = the engine's |
| `start`, `stop`, `restart`, `pause`, `unpause`, `kill`, `delete`, `show`, `status`, `top`, `logs`, `stats`, `exec`, `attach`, `commit` `container` | `--target` | `stop --timeout 10`, `kill --signal KILL`, `logs --tail 200`, `exec --command` empty = a shell, `commit --name` empty = `localhost/vcft/<container>:<time>` |
| `update container` | `--target` | `--cpus`, `--memory` empty = unchanged |
| `restart workload`, `scale workload` | `--target` (the workload: `<platform-uri>/<namespace>/deployment/<name>`; a restart also takes a pod or a container of it), `scale`: `--replicas` | — |
| `list workloads` | — | `--target` empty = every registered Kubernetes platform |
| `pull image` | `--source` (the reference) | `--target` empty = the default engine, `--digest` empty = the digest the registry's index names for this host's platform |
| `create image` | `--source` (`base:<name>`, a registry reference, `dir:<path>`, `container:<uri>`, `archive:<path>`) | `--target` empty = the source's own name (base and registry), `localhost/<dir>:latest` (build), `localhost/vcft/<container>:<time>` (commit), the archive's name (load) |
| `create snapshot` | `--target` (the container), `--name` | `--snapshot-kind commit`, `--leave-running true` (checkpoint), `--retention` empty = until deleted |
| `revert snapshot`, `show snapshot`, `delete snapshot` | `--target`, `--name` | — |
| `list …` | — | `--target` empty = every platform: in an estate every node's own Podman and the registered ones (the local Podman when there is none) |
| `list containers` | — | `--node`, `--class`, `--engine`, `--state`, `--owner` empty = every row (`--class none`, `--owner none`: the rows without one; `--state stopped`: every state but running and paused) |
| `add platform` | `--target` | `--name` empty = its host, `--credentials` empty = none given, `--class` empty = none, `--reach` empty = every node reaches it |
| `import platforms` | — | `--node` empty = this node (another node is refused: its files are that node's), `--reach` empty = this node for a platform on its loopback, else every node |
| `create volume`, `create network`, `create pod` | `--target` | `--label` none, `create network --subnet` empty = the engine's choice |
| `export volume` | `--target` | `--archive` empty = `$AO_DATA/vcft/exports/<volume>-<time>.tar` |
| `import volume`, `load image` | `--target` / `--source` | — |
| `save image` | `--target` | `--archive` empty = `$AO_DATA/vcft/exports/<image>-<time>.tar` |
| `add engine`, `remove engine` | `--target` | `add engine --name` empty = its host, or `user` / `system` |

## Examples

```sh
aoex vcft info
aoex vcft list containers
aoex vcft list containers --node ao02 --class infra
aoex vcft list containers --class service --state stopped --output json
aoex vcft pull image --source docker.io/library/ubuntu:24.04
aoex vcft create container --target podman:///user/ao-example-ctr --image docker.io/library/ubuntu:24.04
aoex vcft start container --target podman:///user/ao-example-ctr
aoex vcft exec container --target podman:///user/ao-example-ctr --command 'cat /etc/os-release'
aoex vcft list files --target podman:///user/ao-example-ctr --path /etc                  # read only: copied out, never exec (a viewer's)
aoex vcft show file --target podman:///user/ao-example-ctr --path /etc/os-release
aoex vcft show file --target podman:///user/ao-example-ctr --path /var/log/app.log --file ./app.log   # copied out, a new file 0600
aoex vcft create snapshot --target podman:///user/ao-example-ctr --name before-patch
aoex vcft container stop --target podman:///user/ao-example-ctr     # the other order: stop container
aoex vcft set policy --command "pull image" --name trusted --label trust=signed
```

- The example workflows run these end to end (`specs/example/wf`): `vcft-ubuntu-container` pulls the image, creates and starts the container; `vcft-ubuntu-container-cleanup` stops and deletes it, the image kept.
- `aoex vcft backup container --target podman:///user/web` answers "not built yet" with its phase and exits 2 (its card comes with prot's container kind).
