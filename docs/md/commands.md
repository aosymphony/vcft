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
| `list` | `image-rules` | execute | List what an image must have before a container starts from it | built |
| `list` | `scans` | execute | List the scanned images: how many known vulnerabilities, and the date of the database | built |
| `list` | `volumes` | execute | List the volumes of the registered engines | built |
| `list` | `networks` | execute | List the networks of the registered engines | built |
| `list` | `platforms` | execute | List the platforms — the container engines under management — and every provider vcft offers | built |
| `list` | `engines` | execute | List the engines vcft manages and the state of each | built |
| `list` | `snapshots` | execute | List a container's snapshots (commit and checkpoint), with their owner | built |
| `list` | `files` | execute | List a directory of a container, read only: its entries' names, kinds, sizes, modes, owners and times | built |
| `list` | `events` | execute | List vcft's own events: every change it made or refused, every console session, who asked, how it ended | built |
| `list` | `backups` | execute | List the backups prot holds of the containers, volumes and pods | built |
| `list` | `stacks` | execute | List the stacks an engine runs (compose projects, quadlet units, kube plays) | built |
| `list` | `failovers` | execute | List the containers, pods and stacks that are started on another host when their host fails, with their host and state ([failover.md](failover.md)) | built |
| `list` | `registries` | execute | List the registries vcft knows | P1 |
| `list` | `repositories` | execute | The repositories a registry holds | P1 |
| `list` | `tags` | execute | The tags of one repository | P1 |
| `list` | `runtimes` | execute | List the runtime classes registered in an engine (crun, runc, kata, gvisor, wasm shims) | P2 |
| `list` | `software` | execute | List the software of a container or an image as it was last read: its operating system, its application, its packages, each with where its version was read | built |
| `show` | `container` | execute | One container: its image, state, command, limits, mounts, ports, networks, labels and owner | built |
| `show` | `pod` | execute | One pod: its containers, its network, its state | built |
| `show` | `image` | execute | One image: its digest, size, layers, labels, history, the containers made from it | built |
| `show` | `volume` | execute | One volume: its driver, its mount point, the containers that mount it | built |
| `show` | `network` | execute | One network: its driver, subnet and the containers on it | built |
| `show` | `engine` | execute | One engine: its provider, its connection, its version, rootful or rootless, its store | built |
| `show` | `snapshot` | execute | One snapshot: its kind, when, what it holds, its owner and retention | built |
| `show` | `file` | execute | Show one file of a container, read only — or copy it out to a file of this host | built |
| `show` | `stack` | execute | One stack: its file, its containers, their state, the former definition it can return to | built |
| `show` | `registry` | execute | One registry: its address, its connection, its kind (Harbor, Quay, Zot, distribution …) | P1 |
| `show` | `runtime` | execute | One runtime class: its binary, its isolation, its checks | P2 |
| `show` | `scan` | execute | The last scan of an image: its known vulnerabilities and the database's date | built |
| `show` | `sbom` | execute | The packages of an image (a CycloneDX bill of materials; enterprise edition) | built |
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
| `kill` | `container` | execute | Send a signal to a container's processes (KILL by default; on env=prod with an approval) | built |
| `pause` | `container` | execute | Pause a container's processes (they stay in memory) | built |
| `unpause` | `container` | execute | Resume a paused container | built |
| `delete` | `container` | execute | Delete a container (--force: a running one too) | built |
| `delete` | `pod` | execute | Delete a pod and its containers | built |
| `delete` | `image` | execute | Delete an image from an engine | built |
| `delete` | `volume` | execute | Delete a volume (its data is lost) | built |
| `delete` | `network` | execute | Delete a network | built |
| `delete` | `snapshot` | execute | Delete a snapshot | built |
| `delete` | `stack` | execute | Delete a stack with its volumes | built |
| `logs` | `container` | execute | A container's log (--follow: as it comes) | built |
| `exec` | `container` | execute | Run a command inside a container — a shell by default (an audited session) | built |
| `attach` | `container` | execute | Attach to a container's console — its main process (an audited session; Ctrl-P Ctrl-Q detaches) | built |
| `top` | `container` | execute | The processes inside a container | built |
| `stats` | `container` | execute | A container's CPU, memory, I/O and network use | built |
| `stats` | `engine` | execute | The CPU, memory, I/O and network use of an engine's running containers | built |
| `status` | `container` | execute | A container's state, its exit code and its health check | built |
| `status` | `failover` | execute | The hosts of container failover, their container watches, and the orchestrators that reschedule by themselves | built |
| `update` | `container` | execute | Change a container: its image, limits, ports, mounts, networks, variables, health check | built |
| `update` | `registry` | execute | Change a registry's connection | P1 |
| `update` | `pod` | execute | Give a pod's containers a newer image | built |
| `update` | `stack` | execute | Pull the newer images of a stack and make what changed again | built |
| `update` | `workload` | execute | Give a Kubernetes workload another image — the rolling update | built |
| `rollback` | `container` | execute | Put the former container back — the one the last update kept | built |
| `rollback` | `pod` | execute | Make a pod's containers again from the images they had before the last update | built |
| `rollback` | `stack` | execute | Return a stack to its former definition, with the images it ran | built |
| `rollback` | `workload` | execute | Return a Kubernetes workload to a former revision | built |
| `commit` | `container` | execute | Make an image of a container's filesystem | built |
| `revert` | `snapshot` | execute | Revert a container to a snapshot (on env=prod with an approval) | built |
| `pull` | `image` | execute | Pull an image into an engine, verified by its digest | built |
| `build` | `image` | execute | Build an image from a Containerfile directory | built |
| `tag` | `image` | execute | Give an image another name | built |
| `push` | `image` | execute | Push an image to a registry (its credentials are the engine's) | built |
| `load` | `image` | execute | Load an image from an archive (OCI or docker archive) | built |
| `save` | `image` | execute | Save an image to an archive (OCI archive) | built |
| `prune` | `images` | execute | Delete the images no container uses (the untagged ones; --all every unused one; a snapshot's never) | built |
| `copy` | `image` | execute | Copy an image from one registry to another | P1 |
| `convert` | `image` | execute | Convert an image: OCI to SIF (Apptainer), to an Enroot squashfs, to an Incus image | P2 |
| `sign` | `image` | execute | Sign an image with a key | built |
| `verify` | `start` | execute | May this failover container, pod or stack start on this node now — the gate's answer, by hand | built |
| `verify` | `image` | execute | Check that an image is signed with a key | built |
| `scan` | `image` | execute | Scan an image for known vulnerabilities | built |
| `scan` | `images` | execute | Scan every named image of an engine for known vulnerabilities | built |
| `export` | `volume` | execute | Export a volume's content to an archive | built |
| `import` | `volume` | execute | Import an archive into a volume (made when it is not there) | built |
| `import` | `platforms` | execute | Move this node's own platform registry and credentials into the estate's (once per node) | built |
| `add` | `failover` | execute | Start a container, pod or stack on another host when its host fails — from its definition, never twice (Enterprise edition) | built |
| `add` | `platform` | execute | Put a container engine under management: register it, with its credentials | built |
| `create` | `image-rule` | execute | Say which images must be signed, and with which key, before a container starts from them | built |
| `add` | `engine` | execute | Register an engine vcft manages, by its endpoint URI | built |
| `add` | `registry` | execute | Add a registry with its connection (credentials by reference) | P1 |
| `remove` | `failover` | execute | Leave a container, pod or stack down when its host fails | built |
| `delete` | `image-rule` | execute | Delete an image rule | built |
| `remove` | `platform` | execute | Take a platform off vcft's registry and forget its credentials (its containers keep running) | built |
| `remove` | `engine` | execute | Take an engine off vcft's registry (its containers keep running) | built |
| `remove` | `registry` | execute | Remove a registry | P1 |
| `watch` | `failovers` | execute | This node's container watch: it starts the failover containers the estate gives this node, and puts down a copy that is another host's | built |
| `verify` | `platform` | execute | Test a platform's connection: its version, its nodes, its containers and images (read-only) | built |
| `verify` | `engine` | execute | Check that vcft reaches an engine with its connection | built |
| `probe` | `engine` | execute | Ask an engine whether it runs (running, stopped, not installed, unknown) | built |
| `detect` | `software` | execute | Read which operating system, application and packages a container or an image has, in their exact versions | built |
| `apply` | `stack` | execute | Bring a stack up, or change it, from its compose file, quadlet directory or kube YAML | built |
| `down` | `stack` | execute | Take a stack down (its containers stopped and removed, its volumes kept) | built |
| `register` | `runtime` | execute | Register a runtime class in an engine | P2 |
| `unregister` | `runtime` | execute | Unregister a runtime class from an engine | P2 |
| `backup` | `container`, `volume`, `pod` | protect | Back up a container, a volume or a pod through prot | built |
| `restore` | `container`, `volume`, `pod` | recover | Restore a container, a volume or a pod from its backup | built |
| `verify` | `backup` | recover | Test a backup: restore it without a network, start it, check it and take it away | built |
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
| `update container` | `--target` | every other one empty = unchanged; a list (`--publish`, `--volume`, `--network`, `--secret`) replaces the one it has, `none` empties it; `--timeout 2m` |
| `update pod` | `--target` and `--image <container>=<image>` or `--pull` | `--timeout 2m` |
| `update workload` | `--target`, `--image` (`<container>=<image>` where it has several) | `--timeout 2m` |
| `rollback container`, `rollback pod`, `rollback stack`, `rollback workload` | `--target` | `rollback workload --revision` empty = the one before |
| `apply stack` | `--source` (a compose file, a quadlet directory, a Kubernetes YAML) | `--target` empty = the default engine, `--name` empty = the one its file says, else its directory's or its file's |
| `update`, `show`, `down`, `delete` `stack` | `--target` (`<engine-uri>/stack/<name>`) | `delete stack --force` false = only one that is down |
| `detect software` | `--target` (a container or an image) | — |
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

## What a new container is like

- `create container` and `run container` on a Podman engine take what an administrator knows from `podman create`; the table against Docker, Podman and Proxmox LXC is [`container-parameters.md`](container-parameters.md).
- `--user 1000:1000`, `--workdir /srv/app`, `--hostname app-01`: who its process runs as, where, under which name.
- `--dns 192.0.2.53`, `--dns-search example.net`: its name servers and search domains; repeatable.
- `--cpu-pin 0-3`: the host CPUs it runs on; `--cpu-weight low|normal|high|<weight>`: its share when the CPUs are busy.
- `--memory-reserve 512MiB`: what it keeps when the host runs short; `--swap 2GiB`: its memory and swap together, with `--memory`; `--pids-limit 256`: the most processes.
- `--device /dev/fuse`, `--gpu 0` (NVIDIA through its CDI specification) or `--gpu amd.com/gpu=0`: devices of the host; repeatable.
- `--cap-drop all --cap-add net_bind_service`: its Linux capabilities; `--read-only on`: its root file system read-only, its volumes writable.
- `--security-opt no-new-privileges`, `seccomp=<profile>`, `apparmor=<profile>`, `label=type:…`.
- Refused, a privileged container by another name: `--cap-add all`, `--security-opt seccomp=unconfined`, `apparmor=unconfined`, `label=disable`.
- `--log-driver journald`, `--log-opt tag=app`: where its output goes.
- `--stop-signal SIGINT`, `--stop-timeout 30s`: how a stop asks it, how long it waits before it kills it.
- A restart delay is neither Podman's nor Docker's, and vcft offers none.
- A value the engine does not have (a CDI device it has no specification for) is refused by podman, its words said.

## Updates and the way back

- `update container --image <reference>` (or `--pull`: the newer image of the same name) makes the container again with everything it was made with. The new one starts in its place; one that ends, or does not become healthy within `--timeout`, is taken back and the former one runs again.
- Ports, volumes, networks, variables, labels, secrets and the health check change the same way. CPU, memory and the restart policy change at once, without a new container.
- The former container stays, stopped, as `<name>-vcft-previous`; `rollback container` puts it back, a second rollback goes forward again. `delete container` deletes both.
- A container another program made (a compose program, a Kubernetes YAML) is refused where what made it is not known to the engine; the message says what updates it.
- A container of a systemd unit takes the newer image of its name (`--pull`, or the label `io.containers.autoupdate`): its unit is started again. Its other settings are changed in the unit's file.
- `update pod` does the same for the containers of a pod; their former images are kept.
- `update workload` is the cluster's own rolling update. A rollout that does not finish is named with the cluster's reason; `rollback workload` returns to the revision before, or to `--revision`.
- Docker Engine platforms have no update by image.
- A secret is given by its name in the engine's secret store (`--secret db=PASSWORD`), never by its value.

## Stacks

- `apply stack` brings up what a compose file, a directory of quadlets or a Kubernetes YAML defines, in the order its parts wait for each other. Applied again, only what changed is made again.
- A compose key vcft does not carry over is refused by its name; nothing is left out silently.
- A definition that does not come up is taken back by itself.
- vcft keeps the definition in force and the one before in `$AO_DATA/vcft/stacks` (mode 0600: a definition may hold passwords). `rollback stack` brings the former one back with the images it ran.
- `update stack` pulls the newer images of the same names. `down stack` keeps the volumes and the definition, `delete stack` takes both.
- `list stacks` also names the compose projects and systemd units others made; those are shown, not changed.

## The software and its versions

- `detect software` reads the operating system and the packages from the container's or the image's own files (os-release; the databases of dpkg, apk and rpm). Nothing runs in it.
- The application is the program it starts. Its version is that of the package that owns the program, else what the image declares of itself (its variable `<PROGRAM>_VERSION`, its label `org.opencontainers.image.version`).
- Each version names its source. What is not found is `unknown`, with the reason.
- A label may come from the image it is based on: read the source beside the version.
- Kubernetes containers are not read.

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
aoex vcft update container --target podman:///user/web --image docker.io/library/nginx:1.28 --dry-run
aoex vcft rollback container --target podman:///user/web
aoex vcft detect software --target podman:///user/web
aoex vcft apply stack --source ./shop/compose.yaml
aoex vcft rollback stack --target podman:///user/stack/shop
aoex vcft container stop --target podman:///user/ao-example-ctr     # the other order: stop container
aoex vcft set policy --command "pull image" --name trusted --label trust=signed
```

- The example workflows run these end to end (`specs/example/wf`): `vcft-ubuntu-container` pulls the image, creates and starts the container; `vcft-ubuntu-container-cleanup` stops and deletes it, the image kept.
- `aoex vcft copy image …` answers "not built yet" with its phase and exits 2.
