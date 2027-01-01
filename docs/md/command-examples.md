---
kind: reference
title: VCFT — examples of every command
---

# VCFT: examples of every command

136 commands, 333 examples. Find the task in the list, copy the call, change the names.

Names, paths and addresses are examples (`example.com`, `192.0.2.x`, `/srv/demo`). A secret is always a reference (`safe://…`, `file:…`, `env:…`), never a value.

What stands behind an example:

- **tested in** a scenario: the test suite runs a call with these parameters; names and paths are replaced here. *Needs the real system* means the scenario runs only where that system is present.
- **checked against the command's parameters**: every name and value is accepted, but nobody ran this call in a test.

Every parameter of a command: `aoex vcft <command> --help`. The tests: [`tests.md`](tests.md).

## Find a task

**Look** (see, changing nothing)

| You want to | Command |
|---|---|
| List the backups prot holds of the containers, volumes and pods | [`list backups`](#vcft-list-backups) |
| List the catalogue of official base images | [`list base-images`](#vcft-list-base-images) |
| List the names of the Docker Swarms' configs | [`list configs`](#vcft-list-configs) |
| List the containers of the estate in one table | [`list containers`](#vcft-list-containers) |
| One container | [`show container`](#vcft-show-container) |
| A container's state, its exit code and its health check | [`status container`](#vcft-status-container) |
| A container's log | [`logs container`](#vcft-logs-container) |
| A container's CPU, memory, I/O and network use | [`stats container`](#vcft-stats-container) |
| The processes inside a container | [`top container`](#vcft-top-container) |
| List the engines vcft manages and the state of each | [`list engines`](#vcft-list-engines) |
| One engine: its provider, its connection, its version, rootful or rootless, its store | [`show engine`](#vcft-show-engine) |
| The CPU, memory, I/O and network use of an engine's running containers | [`stats engine`](#vcft-stats-engine) |
| List vcft's own events | [`list events`](#vcft-list-events) |
| Follow an engine's own events and record them | [`watch events`](#vcft-watch-events) |
| List the containers, pods and stacks that are started on another host when their host fails | [`list failovers`](#vcft-list-failovers) |
| The hosts of container failover, their container watches, and the orchestrators that reschedule by themselves | [`status failover`](#vcft-status-failover) |
| This node's container watch | [`watch failovers`](#vcft-watch-failovers) |
| List a directory of a container, read only | [`list files`](#vcft-list-files) |
| Show one file of a container, read only | [`show file`](#vcft-show-file) |
| List the images of the registered engines | [`list images`](#vcft-list-images) |
| One image: its digest, size, layers, labels, history, the containers made from it | [`show image`](#vcft-show-image) |
| List the image rules | [`list image-rules`](#vcft-list-image-rules) |
| List the networks of the registered engines | [`list networks`](#vcft-list-networks) |
| One network: its driver, subnet and the containers on it | [`show network`](#vcft-show-network) |
| List the nodes of the Docker Swarms and the Nomad clusters | [`list nodes`](#vcft-list-nodes) |
| List the platforms | [`list platforms`](#vcft-list-platforms) |
| List the pods of the registered engines | [`list pods`](#vcft-list-pods) |
| One pod: its containers, its network, its state | [`show pod`](#vcft-show-pod) |
| List the registries vcft knows | [`list registries`](#vcft-list-registries) |
| One registry: its address, its connection, its kind (Harbor, Quay, else the distribution API) | [`show registry`](#vcft-show-registry) |
| The repositories a registry holds | [`list repositories`](#vcft-list-repositories) |
| List the runtime classes of an engine | [`list runtimes`](#vcft-list-runtimes) |
| One runtime class | [`show runtime`](#vcft-show-runtime) |
| The packages of an image | [`show sbom`](#vcft-show-sbom) |
| List the scanned images | [`list scans`](#vcft-list-scans) |
| The last scan of an image | [`show scan`](#vcft-show-scan) |
| List the names of the Docker Swarms' secrets | [`list secrets`](#vcft-list-secrets) |
| List a container's snapshots | [`list snapshots`](#vcft-list-snapshots) |
| One snapshot: its kind, when, what it holds, its owner and retention | [`show snapshot`](#vcft-show-snapshot) |
| List the software of a container or an image as it was last read | [`list software`](#vcft-list-software) |
| List the stacks an engine runs | [`list stacks`](#vcft-list-stacks) |
| One stack: its file, its containers, their state, the former definition it can return to | [`show stack`](#vcft-show-stack) |
| The tags of one repository | [`list tags`](#vcft-list-tags) |
| List the volumes of the registered engines | [`list volumes`](#vcft-list-volumes) |
| One volume: its driver, its mount point, the containers that mount it | [`show volume`](#vcft-show-volume) |
| List the workloads of the orchestrators | [`list workloads`](#vcft-list-workloads) |
| What vcft is, and which of its commands are built | [`info`](#vcft-info) |

**Check** (judge whether it is right)

| You want to | Command |
|---|---|
| Test a backup | [`verify backup`](#vcft-verify-backup) |
| Check that vcft reaches an engine with its connection | [`verify engine`](#vcft-verify-engine) |
| Ask an engine whether it runs | [`probe engine`](#vcft-probe-engine) |
| Check that an image is signed with a key | [`verify image`](#vcft-verify-image) |
| Scan an image for known vulnerabilities | [`scan image`](#vcft-scan-image) |
| Scan every named image of an engine for known vulnerabilities | [`scan images`](#vcft-scan-images) |
| Test a platform's connection | [`verify platform`](#vcft-verify-platform) |
| Read which operating system, application and packages a container or an image has, in their exact versions | [`detect software`](#vcft-detect-software) |
| May this failover container, pod or stack start on this node now | [`verify start`](#vcft-verify-start) |
| The self-test | [`check`](#vcft-check) |

**Run** (start or steer work)

| You want to | Command |
|---|---|
| Create a container from an image and start it | [`run container`](#vcft-run-container) |
| Start a container | [`start container`](#vcft-start-container) |
| Stop a container | [`stop container`](#vcft-stop-container) |
| Pause a container's processes | [`pause container`](#vcft-pause-container) |
| Resume a paused container | [`resume container`](#vcft-resume-container) |
| Restart a container | [`restart container`](#vcft-restart-container) |
| Send a signal to a container's processes | [`kill container`](#vcft-kill-container) |
| Run a command inside a container | [`exec container`](#vcft-exec-container) |
| Start a pod's containers | [`start pod`](#vcft-start-pod) |
| Stop a pod's containers | [`stop pod`](#vcft-stop-pod) |
| Restart a pod's containers | [`restart pod`](#vcft-restart-pod) |
| Stop a stack: its containers stopped and removed, its volumes and its definition kept | [`stop stack`](#vcft-stop-stack) |
| Bring a stack up, or change it, from its compose file, quadlet directory or kube YAML | [`apply stack`](#vcft-apply-stack) |
| Restart a workload of an orchestrator | [`restart workload`](#vcft-restart-workload) |
| Scale a Deployment, a StatefulSet, a Docker Swarm's service or a Nomad job's group to a number of replicas | [`scale workload`](#vcft-scale-workload) |

**Make & delete** (AO makes something new, or deletes it)

| You want to | Command |
|---|---|
| Create a container from an image, without starting it | [`create container`](#vcft-create-container) |
| Delete a container | [`delete container`](#vcft-delete-container) |
| Make an image of a container's filesystem | [`commit container`](#vcft-commit-container) |
| Create an image | [`create image`](#vcft-create-image) |
| Delete an image from an engine | [`delete image`](#vcft-delete-image) |
| Copy an image from one registry to another | [`copy image`](#vcft-copy-image) |
| Build an image from a Containerfile directory | [`build image`](#vcft-build-image) |
| Create an image rule | [`create image-rule`](#vcft-create-image-rule) |
| Delete an image rule | [`delete image-rule`](#vcft-delete-image-rule) |
| Create a network | [`create network`](#vcft-create-network) |
| Delete a network | [`delete network`](#vcft-delete-network) |
| Create a pod | [`create pod`](#vcft-create-pod) |
| Delete a pod and its containers | [`delete pod`](#vcft-delete-pod) |
| Take a snapshot of a container | [`create snapshot`](#vcft-create-snapshot) |
| Delete a snapshot | [`delete snapshot`](#vcft-delete-snapshot) |
| Delete a stack with its volumes | [`delete stack`](#vcft-delete-stack) |
| Create a volume | [`create volume`](#vcft-create-volume) |
| Delete a volume | [`delete volume`](#vcft-delete-volume) |
| Delete a service of a Docker Swarm or stop a Nomad job, with its tasks | [`delete workload`](#vcft-delete-workload) |

**Add & remove** (an existing thing in or out of a list)

| You want to | Command |
|---|---|
| Attach to a container's console | [`attach container`](#vcft-attach-container) |
| Register an engine vcft manages, by its endpoint URI | [`add engine`](#vcft-add-engine) |
| Take an engine off vcft's registry | [`remove engine`](#vcft-remove-engine) |
| Start a container, pod or stack on another host when its host fails | [`add failover`](#vcft-add-failover) |
| Leave a container, pod or stack down when its host fails | [`remove failover`](#vcft-remove-failover) |
| Give an image another name | [`tag image`](#vcft-tag-image) |
| Put a container engine under management | [`add platform`](#vcft-add-platform) |
| Take a platform off vcft's registry and forget its credentials | [`remove platform`](#vcft-remove-platform) |
| Add a registry with its connection | [`add registry`](#vcft-add-registry) |
| Remove a registry | [`remove registry`](#vcft-remove-registry) |
| Add a runtime class to an engine | [`add runtime`](#vcft-add-runtime) |
| Remove a runtime class from an engine | [`remove runtime`](#vcft-remove-runtime) |

**Change** (change something that exists)

| You want to | Command |
|---|---|
| Change a container | [`update container`](#vcft-update-container) |
| Set the availability of a Docker Swarm's or a Nomad cluster's node | [`update node`](#vcft-update-node) |
| Give a pod's containers a newer image | [`update pod`](#vcft-update-pod) |
| Change a registry's connection | [`update registry`](#vcft-update-registry) |
| Pull the newer images of a stack and make what changed again | [`update stack`](#vcft-update-stack) |
| Give a workload another image | [`update workload`](#vcft-update-workload) |

**Move data** (content in or out)

| You want to | Command |
|---|---|
| Back up a container | [`backup container`](#vcft-backup-container) |
| Restore a container from its backup | [`restore container`](#vcft-restore-container) |
| Move a container to another host | [`migrate container`](#vcft-migrate-container) |
| One step of a move to this node, asked by the node the container or pod comes from | [`receive container`](#vcft-receive-container) |
| Load an image from an archive | [`load image`](#vcft-load-image) |
| Save an image to an archive | [`save image`](#vcft-save-image) |
| Push an image to a registry | [`push image`](#vcft-push-image) |
| Pull an image into an engine, verified by its digest | [`pull image`](#vcft-pull-image) |
| Convert an OCI image of an engine to a file an HPC runtime starts | [`convert image`](#vcft-convert-image) |
| Move this node's own platform registry and credentials into the estate's | [`import platforms`](#vcft-import-platforms) |
| Back up a pod, its containers and their volumes | [`backup pod`](#vcft-backup-pod) |
| Restore a pod, its containers and their volumes from their backup | [`restore pod`](#vcft-restore-pod) |
| Move a pod with its containers to another host | [`migrate pod`](#vcft-migrate-pod) |
| Revert a container to a snapshot | [`revert snapshot`](#vcft-revert-snapshot) |
| Move a compose stack to another host | [`migrate stack`](#vcft-migrate-stack) |
| Back up a volume | [`backup volume`](#vcft-backup-volume) |
| Restore a volume from its backup | [`restore volume`](#vcft-restore-volume) |
| Export a volume's content to an archive | [`export volume`](#vcft-export-volume) |
| Import an archive into a volume | [`import volume`](#vcft-import-volume) |

**Decide** (approve, sign, hand over)

| You want to | Command |
|---|---|
| Sign an image in its registry | [`sign image`](#vcft-sign-image) |

**Keep & clean** (keep or clear old data)

| You want to | Command |
|---|---|
| Delete the images no container uses | [`prune images`](#vcft-prune-images) |

**Install** (put software in place or take it away)

| You want to | Command |
|---|---|
| Put the former container back | [`rollback container`](#vcft-rollback-container) |
| Make a pod's containers again from the images they had before the last update | [`rollback pod`](#vcft-rollback-pod) |
| Return a stack to its former definition, with the images it ran | [`rollback stack`](#vcft-rollback-stack) |
| Return a workload to a former revision | [`rollback workload`](#vcft-rollback-workload) |

**Settings & reference** (read or set the setup)

| You want to | Command |
|---|---|
| The settings of vcft and the value each has here | [`config`](#vcft-config) |
| The documents of vcft, or one of them | [`docs`](#vcft-docs) |

## Look

### vcft list backups

**List the backups prot holds of the containers, volumes and pods**

```sh
aoex vcft list backups
```

Result: One row per backup: the container, volume or pod, its chain and its package. Checked against the command's parameters.

**The answer as JSON, for a script**

```sh
aoex vcft list backups --output json
```

Shows: `--output json`. Checked against the command's parameters.

### vcft list base-images

**List the catalogue of official base images**

```sh
aoex vcft list base-images
```

Result: The text `, 0 on podman:///user`. Tested in [`family`](../../specs/test/cli/family.sh).

**The answer as JSON, for a script**

```sh
aoex vcft list base-images --output json
```

Shows: `--output json`. Tested in [`family`](../../specs/test/cli/family.sh).

### vcft list configs

**List the names of the Docker Swarms' configs**

```sh
aoex vcft list configs
```

Result: One row per config: its name, its stack and when it was made, never its content. Tested in [`swarm`](../../specs/test/cli/swarm.sh).

**The answer as JSON, for a script; the Docker Swarm**

```sh
aoex vcft list configs --platform swarm://m1 --output json
```

Shows: `--platform`, `--output json`. Tested in [`swarm`](../../specs/test/cli/swarm.sh).

### vcft list containers

**List the containers of the estate in one table**

```sh
aoex vcft list containers
```

Result: The text `6 container(s) on 1 engine(s)`. Tested in [`kubernetes`](../../specs/test/cli/kubernetes.sh).

**The answer as JSON, for a script; only one state**

```sh
aoex vcft list containers --state stopped --owner none --output json
```

Shows: `--state`, `--owner`, `--output json`. Tested in [`estate`](../../specs/test/cli/estate.sh).

**Keep the containers of this class**

```sh
aoex vcft list containers --class none --output json
```

Shows: `--class`. Tested in [`estate`](../../specs/test/cli/estate.sh).

**For one node**

```sh
aoex vcft list containers --node node02 --output json
```

Shows: `--node`. Tested in [`estate`](../../specs/test/cli/estate.sh).

**Keep the containers of this engine**

```sh
aoex vcft list containers --engine podman://h1 --output json
```

Shows: `--engine`. Tested in [`system-snapshots`](../../specs/test/cli/system-snapshots.sh).

### vcft show container

**One container**

```sh
aoex vcft show container --container podman+node://node01/system/web
```

Result: The text `state: running`. Tested in [`container-power`](../../specs/test/cli/container-power.sh).

**The answer as JSON, for a script**

```sh
aoex vcft show container --container docker://lab/web --output json
```

Shows: `--output json`. Tested in [`platforms`](../../specs/test/cli/platforms.sh).

### vcft status container

**A container's state, its exit code and its health check**

```sh
aoex vcft status container --container podman+node://node01/system/web
```

Result: The text `podman:///user/db: exited`. Tested in [`container-power`](../../specs/test/cli/container-power.sh).

**The answer as JSON, for a script**

```sh
aoex vcft status container --container docker://lab/job --output json
```

Shows: `--output json`. Result: JSON; its fields include `running`. Tested in [`platforms`](../../specs/test/cli/platforms.sh).

### vcft logs container

**A container's log**

```sh
aoex vcft logs container --container docker://lab/web --tail 5
```

Shows: `--container`, `--tail`. Result: The text `a warning`. Tested in [`platforms`](../../specs/test/cli/platforms.sh).

**The answer as JSON, for a script**

```sh
aoex vcft logs container --container podman+node://node01/system/web --output json
```

Shows: `--output json`. Checked against the command's parameters.

### vcft stats container

**A container's CPU, memory, I/O and network use**

```sh
aoex vcft stats container --container podman+node://node01/system/web
```

Result: The text `podman:///user/web: CPU 1%, memory 1MB / 1GB`. Tested in [`container-power`](../../specs/test/cli/container-power.sh).

**The answer as JSON, for a script**

```sh
aoex vcft stats container --container podman+node://node01/system/web --output json
```

Shows: `--output json`. Checked against the command's parameters.

### vcft top container

**The processes inside a container**

```sh
aoex vcft top container --container podman+node://node01/system/web
```

Result: One row per process. Tested in [`container-power`](../../specs/test/cli/container-power.sh).

**The answer as JSON, for a script**

```sh
aoex vcft top container --container podman+node://node01/system/web --output json
```

Shows: `--output json`. Checked against the command's parameters.

### vcft list engines

**List the engines vcft manages and the state of each**

```sh
aoex vcft list engines
```

Result: One row per engine with its provider, its state and which one is the default. Tested in [`engines`](../../specs/test/cli/engines.sh).

**The answer as JSON, for a script**

```sh
aoex vcft list engines --output json
```

Shows: `--output json`. Tested in [`engines`](../../specs/test/cli/engines.sh).

### vcft show engine

**One engine: its provider, its connection, its version, rootful or rootless, its store**

```sh
aoex vcft show engine
```

Result: The text `podman:///user`. Tested in [`engines`](../../specs/test/cli/engines.sh).

**The engine — its endpoint URI (podman:///user, podman:///system**

```sh
aoex vcft show engine --engine podman://h1
```

Shows: `--engine`. Result: The text `Podman 5.8.2 (rootless), linux amd64 on stubhost` and `store: /stub/root (overlay)`. Tested in [`engines`](../../specs/test/cli/engines.sh).

### vcft stats engine

**The CPU, memory, I/O and network use of an engine's running containers**

```sh
aoex vcft stats engine
```

Result: One row per running container: CPU, memory, I/O and network. Checked against the command's parameters.

**The answer as JSON, for a script**

```sh
aoex vcft stats engine --output json
```

Shows: `--output json`. Checked against the command's parameters.

### vcft list events

**List vcft's own events**

```sh
aoex vcft list events
```

Tested in [`engine-events`](../../specs/test/cli/engine-events.sh).

**Only the first rows**

```sh
aoex vcft list events --limit 2
```

Shows: `--limit`. Result: The text `list events: 2 event(s)`. Tested in [`container-power`](../../specs/test/cli/container-power.sh).

**The answer as JSON, for a script**

```sh
aoex vcft list events --output json
```

Shows: `--output json`. Result: The text `migrate container`. Tested in [`migrate-container`](../../specs/test/cli/migrate-container.sh).

**Dedup: repeated events; a container — its endpoint URI; empty = every event; or --pod or --stack or --engine**

```sh
aoex vcft list events --container podman+node://node01/system/web --dedup true
```

Shows: `--container`, `--dedup true`. Tested in [`container-power`](../../specs/test/cli/container-power.sh).

**The troubles of the record, each one correlated event**

```sh
aoex vcft list events --correlated true --output json
```

Shows: `--correlated true`. Tested in [`engine-events`](../../specs/test/cli/engine-events.sh).

### vcft watch events

**Follow an engine's own events and record them**

```sh
aoex vcft watch events
```

Result: One line per event as it happens; it runs until it is stopped. Checked against the command's parameters.

**The answer as JSON, for a script; the engine — its endpoint URI (podman:///user, podman:///system**

```sh
aoex vcft watch events --engine docker://h1 --duration 8s --output json
```

Shows: `--engine`, `--duration`, `--output json`. Result: The text `following the engine's events for 8 s`. Tested in [`docker-events`](../../specs/test/cli/docker-events.sh).

### vcft list failovers

**List the containers, pods and stacks that are started on another host when their host fails**

```sh
aoex vcft list failovers
```

Result: One row per container, pod or stack: host, state (running, off, starting, recovering, pending, unfenced), priority. Tested in [`container-failover`](../../specs/test/cli/container-failover.sh).

**The answer as JSON, for a script**

```sh
aoex vcft list failovers --output json
```

Shows: `--output json`. Tested in [`container-failover`](../../specs/test/cli/container-failover.sh).

### vcft status failover

**The hosts of container failover, their container watches, and the orchestrators that reschedule by themselves**

```sh
aoex vcft status failover
```

Result: One row per host: its state (in, fencing, fenced), whether its watch runs, and its containers. Checked against the command's parameters.

**The answer as JSON, for a script**

```sh
aoex vcft status failover --output json
```

Shows: `--output json`. Tested in [`container-failover`](../../specs/test/cli/container-failover.sh).

### vcft watch failovers

**This node's container watch**

```sh
aoex vcft watch failovers
```

Result: The text `watching`. Tested in [`container-failover`](../../specs/test/cli/container-failover.sh).

**The answer as JSON, for a script**

```sh
aoex vcft watch failovers --output json
```

Shows: `--output json`. Checked against the command's parameters.

### vcft list files

**List a directory of a container, read only**

```sh
aoex vcft list files --container podman+node://node01/system/web
```

Result: One row per entry: name, kind, size, mode, owner and time. Checked against the command's parameters.

**The directory in the container, absolute**

```sh
aoex vcft list files --container podman+node://node01/system/web --path /etc
```

Shows: `--path`. Result: The text `os-release`. Tested in [`viewer-access`](../../specs/test/cli/viewer-access.sh).

**The answer as JSON, for a script**

```sh
aoex vcft list files --container podman+node://node01/system/web --output json
```

Shows: `--output json`. Tested in [`files`](../../specs/test/cli/files.sh).

### vcft show file

**Show one file of a container, read only**

```sh
aoex vcft show file --container podman+node://node01/system/web --path /etc/mtab
```

Result: The text `is a link to ../proc/mounts`. Tested in [`files`](../../specs/test/cli/files.sh).

**Take the definition from a file**

```sh
aoex vcft show file \
  --container podman+node://node01/system/web \
  --path /bin/tool \
  --file /srv/demo/tool.dry
```

Shows: `--file`. Tested in [`files`](../../specs/test/cli/files.sh).

### vcft list images

**List the images of the registered engines**

```sh
aoex vcft list images
```

Result: One row per image, then the engines that were not reached. Tested in [`container-lifecycle`](../../specs/test/cli/container-lifecycle.sh).

**The answer as JSON, for a script**

```sh
aoex vcft list images --output json
```

Shows: `--output json`. Result: The text `localhost/vcft-previous/web:latest`. Tested in [`images`](../../specs/test/cli/images.sh).

**The engine — its endpoint URI (podman:///user, podman:///system**

```sh
aoex vcft list images --engine docker://lab --output json
```

Shows: `--engine`. Tested in [`platforms`](../../specs/test/cli/platforms.sh).

### vcft show image

**One image: its digest, size, layers, labels, history, the containers made from it**

```sh
aoex vcft show image --image registry.example.com/demo/web:1.4
```

Result: Digest, size, layers, labels, history and the containers made from it. Tested in [`images`](../../specs/test/cli/images.sh).

**The answer as JSON, for a script**

```sh
aoex vcft show image --image localhost/built:1 --output json
```

Shows: `--output json`. Tested in [`images`](../../specs/test/cli/images.sh).

### vcft list image-rules

**List the image rules**

```sh
aoex vcft list image-rules
```

Result: One row per rule with what it asks for; without a rule every image starts. Checked against the command's parameters.

**The answer as JSON, for a script**

```sh
aoex vcft list image-rules --output json
```

Shows: `--output json`. Checked against the command's parameters.

### vcft list networks

**List the networks of the registered engines**

```sh
aoex vcft list networks
```

Result: One row per network: engine, driver, subnets, whether it is internal. Tested in [`networks`](../../specs/test/cli/networks.sh).

**The answer as JSON, for a script**

```sh
aoex vcft list networks --output json
```

Shows: `--output json`. Tested in [`networks`](../../specs/test/cli/networks.sh).

### vcft show network

**One network: its driver, subnet and the containers on it**

```sh
aoex vcft show network --network net1
```

Result: The text `subnet: 10.89.7.0/24`. Tested in [`networks`](../../specs/test/cli/networks.sh).

**The answer as JSON, for a script**

```sh
aoex vcft show network --network demo-net --output json
```

Shows: `--output json`. Checked against the command's parameters.

### vcft list nodes

**List the nodes of the Docker Swarms and the Nomad clusters**

```sh
aoex vcft list nodes
```

Result: One row per node: role, availability, state and the containers on it. Tested in [`swarm`](../../specs/test/cli/swarm.sh).

**The platform — a Docker Swarm (swarm://<manager>) or a Nomad cluster (nomad://<server>);**

```sh
aoex vcft list nodes --platform swarm://manager1
```

Shows: `--platform`. Checked against the command's parameters.

### vcft list platforms

**List the platforms**

```sh
aoex vcft list platforms
```

Result: One row per platform with its provider, its transport and whether credentials are stored. Tested in [`platforms`](../../specs/test/cli/platforms.sh).

**The answer as JSON, for a script**

```sh
aoex vcft list platforms --output json
```

Shows: `--output json`. Tested in [`platforms`](../../specs/test/cli/platforms.sh).

### vcft list pods

**List the pods of the registered engines**

```sh
aoex vcft list pods
```

Result: One row per pod with its state and its containers. Tested in [`pods`](../../specs/test/cli/pods.sh).

**The answer as JSON, for a script; the engine — its endpoint URI (podman:///user, podman:///system**

```sh
aoex vcft list pods --engine podman://h1 --output json
```

Shows: `--engine`, `--output json`. Tested in [`kubernetes`](../../specs/test/cli/kubernetes.sh).

### vcft show pod

**One pod: its containers, its network, its state**

```sh
aoex vcft show pod --pod pod1
```

Result: The text `state: Created`. Tested in [`pods`](../../specs/test/cli/pods.sh).

**The answer as JSON, for a script**

```sh
aoex vcft show pod --pod pod1 --output json
```

Shows: `--output json`. Checked against the command's parameters.

### vcft list registries

**List the registries vcft knows**

```sh
aoex vcft list registries
```

Result: One row per registry: address, short name and where its login is kept. Tested in [`registries`](../../specs/test/cli/registries.sh).

**The answer as JSON, for a script**

```sh
aoex vcft list registries --output json
```

Shows: `--output json`. Tested in [`registries`](../../specs/test/cli/registries.sh).

### vcft show registry

**One registry: its address, its connection, its kind (Harbor, Quay, else the distribution API)**

```sh
aoex vcft show registry --registry oci://registry.example.com
```

Result: Exit 1 where it is not reached. Tested in [`registries-live`](../../specs/test/cli/registries-live.sh) (needs the real system).

**The answer as JSON, for a script**

```sh
aoex vcft show registry --registry oci://registry.example.com --output json
```

Shows: `--output json`. Tested in [`registries`](../../specs/test/cli/registries.sh).

### vcft list repositories

**The repositories a registry holds**

```sh
aoex vcft list repositories --registry oci://registry.example.com
```

Result: One row per repository, then how many there are and whether more follow. Checked against the command's parameters.

**The answer as JSON, for a script; only the first rows**

```sh
aoex vcft list repositories --registry oci://registry.example.com --limit 2 --output json
```

Shows: `--limit`, `--output json`. Tested in [`registries`](../../specs/test/cli/registries.sh).

### vcft list runtimes

**List the runtime classes of an engine**

```sh
aoex vcft list runtimes
```

Result: One row per runtime class with its binary. Checked against the command's parameters.

**The answer as JSON, for a script; the engine — its endpoint URI (podman:///user, podman:///system**

```sh
aoex vcft list runtimes --engine podman://root@other.example --output json
```

Shows: `--engine`, `--output json`. Tested in [`runtimes`](../../specs/test/cli/runtimes.sh).

### vcft show runtime

**One runtime class**

```sh
aoex vcft show runtime --name demo
```

Result: Its binary, its isolation, and the checks: the binary is there, may be run, answers. Checked against the command's parameters.

**The answer as JSON, for a script; the engine — its endpoint URI (podman:///user, podman:///system**

```sh
aoex vcft show runtime --engine podman://h1 --name sandbox --output json
```

Shows: `--engine`, `--output json`. Tested in [`runtimes`](../../specs/test/cli/runtimes.sh).

### vcft show sbom

**The packages of an image**

```sh
aoex vcft show sbom --image registry.example.com/demo/web:1.4
```

Result: The packages of the image with their versions, as a CycloneDX bill of materials. Checked against the command's parameters.

**The answer as JSON, for a script**

```sh
aoex vcft show sbom --image registry.example.com/demo/web:1.4 --output json
```

Shows: `--output json`. Checked against the command's parameters.

### vcft list scans

**List the scanned images**

```sh
aoex vcft list scans
```

Result: One row per image: the known vulnerabilities by severity and the date of the database. Checked against the command's parameters.

**The answer as JSON, for a script**

```sh
aoex vcft list scans --output json
```

Shows: `--output json`. Checked against the command's parameters.

### vcft show scan

**The last scan of an image**

```sh
aoex vcft show scan --image registry.example.com/demo/web:1.4
```

Result: The known vulnerabilities by severity, and the date of the database. Checked against the command's parameters.

**The answer as JSON, for a script**

```sh
aoex vcft show scan --image registry.example.com/demo/web:1.4 --output json
```

Shows: `--output json`. Checked against the command's parameters.

### vcft list secrets

**List the names of the Docker Swarms' secrets**

```sh
aoex vcft list secrets
```

Result: One row per secret: its name, its stack and when it was made, never its content. Checked against the command's parameters.

**The answer as JSON, for a script**

```sh
aoex vcft list secrets --output json
```

Shows: `--output json`. Tested in [`swarm`](../../specs/test/cli/swarm.sh).

### vcft list snapshots

**List a container's snapshots**

```sh
aoex vcft list snapshots
```

Result: The text `no snapshot`. Tested in [`snapshots`](../../specs/test/cli/snapshots.sh).

**The container whose snapshots**

```sh
aoex vcft list snapshots --container podman+node://node01/system/web
```

Shows: `--container`. Result: The text `no snapshot`. Tested in [`engine-failures`](../../specs/test/cli/engine-failures.sh).

**The answer as JSON, for a script**

```sh
aoex vcft list snapshots --output json
```

Shows: `--output json`. Tested in [`parallel-operations`](../../specs/test/cli/parallel-operations.sh).

### vcft show snapshot

**One snapshot: its kind, when, what it holds, its owner and retention**

```sh
aoex vcft show snapshot --container podman+node://node01/system/web --name before
```

Result: The text `kept by its engine`. Tested in [`system-snapshots`](../../specs/test/cli/system-snapshots.sh).

**The answer as JSON, for a script**

```sh
aoex vcft show snapshot --container podman+node://node01/system/web --name demo --output json
```

Shows: `--output json`. Checked against the command's parameters.

### vcft list software

**List the software of a container or an image as it was last read**

```sh
aoex vcft list software
```

Result: One row per operating system, application and package with its version and where the version was read. Checked against the command's parameters.

**The answer as JSON, for a script; the container**

```sh
aoex vcft list software --container podman+node://node01/system/web --output json
```

Shows: `--container`, `--output json`. Tested in [`updates`](../../specs/test/cli/updates.sh).

### vcft list stacks

**List the stacks an engine runs**

```sh
aoex vcft list stacks
```

Result: One row per stack: who made it, its state and its containers. Checked against the command's parameters.

**The answer as JSON, for a script; the engine — its endpoint URI (podman:///user, podman:///system**

```sh
aoex vcft list stacks --engine podman://h1 --output json
```

Shows: `--engine`, `--output json`. Tested in [`stacks`](../../specs/test/cli/stacks.sh).

### vcft show stack

**One stack: its file, its containers, their state, the former definition it can return to**

```sh
aoex vcft show stack --stack podman+node://node01/system/stack/shop
```

Result: Its file, its containers with their state, and the definition it can return to. Checked against the command's parameters.

**The answer as JSON, for a script**

```sh
aoex vcft show stack --stack podman+node://node01/system/stack/shop --output json
```

Shows: `--output json`. Tested in [`stacks`](../../specs/test/cli/stacks.sh).

### vcft list tags

**The tags of one repository**

```sh
aoex vcft list tags --repository /srv/demo/web
```

Result: One row per tag, then how many there are and whether more follow. Tested in [`registries`](../../specs/test/cli/registries.sh).

**The answer as JSON, for a script**

```sh
aoex vcft list tags --repository /srv/demo/api --output json
```

Shows: `--output json`. Tested in [`registries`](../../specs/test/cli/registries.sh).

### vcft list volumes

**List the volumes of the registered engines**

```sh
aoex vcft list volumes
```

Result: One row per volume: engine, driver, mount point, when it was made. Tested in [`volumes`](../../specs/test/cli/volumes.sh).

**The answer as JSON, for a script**

```sh
aoex vcft list volumes --output json
```

Shows: `--output json`. Tested in [`volumes`](../../specs/test/cli/volumes.sh).

### vcft show volume

**One volume: its driver, its mount point, the containers that mount it**

```sh
aoex vcft show volume --volume data1
```

Result: Its driver, its mount point and the containers that use it. Tested in [`volumes`](../../specs/test/cli/volumes.sh).

**The answer as JSON, for a script**

```sh
aoex vcft show volume --volume podman+node://node01/system/volume/data --output json
```

Shows: `--output json`. Checked against the command's parameters.

### vcft list workloads

**List the workloads of the orchestrators**

```sh
aoex vcft list workloads
```

Result: The text `4 workload(s) on 1 platform(s)`. Tested in [`kubernetes`](../../specs/test/cli/kubernetes.sh).

**The answer as JSON, for a script; the platform — a Docker Swarm (swarm://<manager>)**

```sh
aoex vcft list workloads --platform swarm://m1 --output json
```

Shows: `--platform`, `--output json`. Tested in [`swarm`](../../specs/test/cli/swarm.sh).

### vcft info

**What vcft is, and which of its commands are built**

```sh
aoex vcft info
```

Result: The text `vcft — `. Tested in [`family`](../../specs/test/cli/family.sh).

**The answer as JSON, for a script**

```sh
aoex vcft info --output json
```

Shows: `--output json`. Tested in [`family`](../../specs/test/cli/family.sh).

## Check

### vcft verify backup

**Test a backup**

```sh
aoex vcft verify backup --target web
```

Result: Exit 1 when it does not restore, does not run, or its check fails. Checked against the command's parameters.

**A shell command run in the restored container**

```sh
aoex vcft verify backup --target web --restore-check pg_isready
```

Shows: `--restore-check`. Checked against the command's parameters.

**See what would happen, and change nothing**

```sh
aoex vcft verify backup --target web --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Checked against the command's parameters.

### vcft verify engine

**Check that vcft reaches an engine with its connection**

```sh
aoex vcft verify engine
```

Result: The text `podman:///user reached`. Tested in [`podman-live`](../../specs/test/cli/podman-live.sh) (needs the real system).

**The answer as JSON, for a script; the engine — its endpoint URI (podman:///user, podman:///system**

```sh
aoex vcft verify engine --engine podman://h1 --output json
```

Shows: `--engine`, `--output json`. Tested in [`kubernetes`](../../specs/test/cli/kubernetes.sh).

### vcft probe engine

**Ask an engine whether it runs**

```sh
aoex vcft probe engine
```

Result: The state: running, stopped, not installed or unknown. Tested in [`engines`](../../specs/test/cli/engines.sh).

**The answer as JSON, for a script; the engine — its endpoint URI (podman:///user, podman:///system**

```sh
aoex vcft probe engine --engine podman://h1 --output json
```

Shows: `--engine`, `--output json`. Result: The text `"running"`. Tested in [`engines`](../../specs/test/cli/engines.sh).

### vcft verify image

**Check that an image is signed with a key**

```sh
aoex vcft verify image --image registry.example.com/demo/web:1.4
```

Result: Exit 1 with the reason when no signature of this image was made with one of the keys. Checked against the command's parameters.

**The answer as JSON, for a script**

```sh
aoex vcft verify image --image registry.example.com/demo/web:1.4 --output json
```

Shows: `--output json`. Checked against the command's parameters.

### vcft scan image

**Scan an image for known vulnerabilities**

```sh
aoex vcft scan image --image registry.example.com/demo/web:1.4
```

Result: The database's date is part of the result; without a database the image is not scanned, exit 1. Checked against the command's parameters.

**See what would happen, and change nothing**

```sh
aoex vcft scan image --image registry.example.com/demo/web:1.4 --dry-run true
```

Shows: `--dry-run true`. Result: The text `known vulnerabilities: 1 high`. Checked against the command's parameters.

### vcft scan images

**Scan every named image of an engine for known vulnerabilities**

```sh
aoex vcft scan images
```

Result: An image that could not be scanned is named, exit 1. Checked against the command's parameters.

**See what would happen, and change nothing**

```sh
aoex vcft scan images --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Checked against the command's parameters.

### vcft verify platform

**Test a platform's connection**

```sh
aoex vcft verify platform --platform docker://lab
```

Result: The version, the nodes and how many containers and images it has; nothing is changed. Tested in [`kubernetes`](../../specs/test/cli/kubernetes.sh).

**The answer as JSON, for a script**

```sh
aoex vcft verify platform --platform docker://lab --output json
```

Shows: `--output json`. Tested in [`platforms`](../../specs/test/cli/platforms.sh).

### vcft detect software

**Read which operating system, application and packages a container or an image has, in their exact versions**

```sh
aoex vcft detect software
```

Result: The operating system, the application and the number of packages, each with its exact version. Checked against the command's parameters.

**The answer as JSON, for a script; the container**

```sh
aoex vcft detect software --container podman+node://node01/system/web --output json
```

Shows: `--container`, `--output json`. Tested in [`updates`](../../specs/test/cli/updates.sh).

**See what would happen, and change nothing**

```sh
aoex vcft detect software --container podman+node://node01/system/web --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Tested in [`updates`](../../specs/test/cli/updates.sh).

### vcft verify start

**May this failover container, pod or stack start on this node now**

```sh
aoex vcft verify start
```

Result: Exit 1 when it may not, with the reason. Checked against the command's parameters.

**The answer as JSON, for a script; the container**

```sh
aoex vcft verify start --container podman+node://node01/system/web --output json
```

Shows: `--container`, `--output json`. Tested in [`container-failover`](../../specs/test/cli/container-failover.sh).

### vcft check

**The self-test**

```sh
aoex vcft check
```

Result: One row per container that breaks a rule of its class, and the engines that were not reached. Tested in [`family`](../../specs/test/cli/family.sh).

**The answer as JSON, for a script**

```sh
aoex vcft check --output json
```

Shows: `--output json`. Tested in [`estate`](../../specs/test/cli/estate.sh).

## Run

### vcft run container

**Create a container from an image and start it**

```sh
aoex vcft run container \
  --container podman+node://node01/system/web \
  --image registry.example.com/demo/web:1.4
```

Result: The text `podman:///user/c2: created from docker.io/library/ubuntu:24.04; running`. Tested in [`container-lifecycle`](../../specs/test/cli/container-lifecycle.sh).

**The answer as JSON, for a script; the memory limit, with its unit**

```sh
aoex vcft run container \
  --container podman+node://node01/system/web \
  --image debian/12 \
  --memory 512MiB \
  --label env=test \
  --output json
```

Shows: `--memory`, `--label`, `--output json`. Tested in [`system-snapshots`](../../specs/test/cli/system-snapshots.sh).

**See what would happen, and change nothing**

```sh
aoex vcft run container \
  --container podman+node://node01/system/web \
  --image debian/12 \
  --memory 512MiB \
  --label env=test \
  --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Tested in [`system-snapshots`](../../specs/test/cli/system-snapshots.sh).

**A mount: <volume-or-path>:<path-inside>[:ro]; repeatable**

```sh
aoex vcft run container --container app --image docker.io/library/ubuntu:24.04 --volume used:/d
```

Shows: `--volume`. Tested in [`volumes`](../../specs/test/cli/volumes.sh).

**A network the container joins**

```sh
aoex vcft run container \
  --container podman+node://node01/system/web \
  --image registry.example.com/demo/web:1.4 \
  --volume podman+node://node01/system/volume/data \
  --network demo-net \
  --memory 256MiB \
  --output json
```

Shows: `--network`. Tested in [`podman-live`](../../specs/test/cli/podman-live.sh) (needs the real system).

**The command the container runs, as a shell line**

```sh
aoex vcft run container \
  --container podman+node://node01/system/web \
  --image registry.example.com/demo/web:1.4 \
  --command 'echo hello'
```

Shows: `--command`. Checked against the command's parameters.

**A terminal and stdin kept open**

```sh
aoex vcft run container \
  --container podman+node://node01/system/web \
  --image registry.example.com/demo/web:1.4 \
  --tty ubuntu
```

Shows: `--tty`. Checked against the command's parameters.

**Publish: a published port**

```sh
aoex vcft run container \
  --container podman+node://node01/system/web \
  --image registry.example.com/demo/web:1.4 \
  --publish 8080:80
```

Shows: `--publish`. Checked against the command's parameters.

### vcft start container

**Start a container**

```sh
aoex vcft start container --container docker://lab/job
```

Result: The text `exited → running`. Tested in [`platforms`](../../specs/test/cli/platforms.sh).

**See what would happen, and change nothing**

```sh
aoex vcft start container --container podman+node://node01/system/web --dry-run true
```

Shows: `--dry-run true`. Result: The text `DRY RUN: nothing changed`. Tested in [`container-power`](../../specs/test/cli/container-power.sh).

**The answer as JSON, for a script**

```sh
aoex vcft start container --container podman+node://node01/system/web --output json
```

Shows: `--output json`. Tested in [`windows-containers-live`](../../specs/test/cli/windows-containers-live.sh) (needs the real system).

### vcft stop container

**Stop a container**

```sh
aoex vcft stop container --container podman+node://node01/system/web
```

Result: The container and its state, stopped. Tested in [`container-power`](../../specs/test/cli/container-power.sh).

**Wait no longer than this**

```sh
aoex vcft stop container --container docker://lab/job --timeout 3
```

Shows: `--timeout`. Result: The text `running → exited`. Tested in [`platforms`](../../specs/test/cli/platforms.sh).

### vcft pause container

**Pause a container's processes**

```sh
aoex vcft pause container --container podman+node://node01/system/web
```

Result: The text `running → paused`. Tested in [`container-power`](../../specs/test/cli/container-power.sh).

**See what would happen, and change nothing**

```sh
aoex vcft pause container --container podman+node://node01/system/web --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Checked against the command's parameters.

### vcft resume container

**Resume a paused container**

```sh
aoex vcft resume container --container podman+node://node01/system/web
```

Result: The text `paused → running`. Tested in [`container-power`](../../specs/test/cli/container-power.sh).

**See what would happen, and change nothing**

```sh
aoex vcft resume container --container podman+node://node01/system/web --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Checked against the command's parameters.

### vcft restart container

**Restart a container**

```sh
aoex vcft restart container --container podman+node://node01/system/web
```

Result: The container and its state. Tested in [`kubernetes`](../../specs/test/cli/kubernetes.sh).

**Wait no longer than this**

```sh
aoex vcft restart container --container podman+node://node01/system/web --timeout 2
```

Shows: `--timeout`. Tested in [`container-power`](../../specs/test/cli/container-power.sh).

### vcft kill container

**Send a signal to a container's processes**

```sh
aoex vcft kill container --container podman+node://node01/system/web
```

Result: The container and its state after the signal. Checked against the command's parameters.

**The signal sent**

```sh
aoex vcft kill container --container podman+node://node01/system/web --signal TERM
```

Shows: `--signal`. Result: The text `running → exited — SIGTERM`. Tested in [`container-power`](../../specs/test/cli/container-power.sh).

### vcft exec container

**Run a command inside a container**

```sh
aoex vcft exec container --container podman+node://node01/system/web --command id
```

Shows: `--container`, `--command`. Result: The text `exec-output`. Tested in [`viewer-access`](../../specs/test/cli/viewer-access.sh).

**An interactive terminal**

```sh
aoex vcft exec container \
  --container podman+node://node01/system/web \
  --command 'hostname; freebsd-version -u' \
  --tty false
```

Shows: `--tty`. Tested in [`jail-live`](../../specs/test/cli/jail-live.sh) (needs the real system).

### vcft start pod

**Start a pod's containers**

```sh
aoex vcft start pod --pod pod1
```

Result: The text `podman:///user/pod/pod1: created → running`. Tested in [`pods`](../../specs/test/cli/pods.sh).

**See what would happen, and change nothing**

```sh
aoex vcft start pod --pod pod1 --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Checked against the command's parameters.

### vcft stop pod

**Stop a pod's containers**

```sh
aoex vcft stop pod --pod pod1
```

Result: The text `running → exited`. Tested in [`pods`](../../specs/test/cli/pods.sh).

**See what would happen, and change nothing**

```sh
aoex vcft stop pod --pod pod1 --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Checked against the command's parameters.

### vcft restart pod

**Restart a pod's containers**

```sh
aoex vcft restart pod --pod pod1
```

Result: The pod's containers, each with its state. Tested in [`pods`](../../specs/test/cli/pods.sh).

**See what would happen, and change nothing**

```sh
aoex vcft restart pod --pod pod1 --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Checked against the command's parameters.

### vcft stop stack

**Stop a stack: its containers stopped and removed, its volumes and its definition kept**

```sh
aoex vcft stop stack --stack podman+node://node01/system/stack/shop
```

Result: Its containers are stopped and removed; its volumes and its definition stay. Tested in [`stacks`](../../specs/test/cli/stacks.sh).

**See what would happen, and change nothing**

```sh
aoex vcft stop stack --stack podman+node://node01/system/stack/shop --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Checked against the command's parameters.

### vcft apply stack

**Bring a stack up, or change it, from its compose file, quadlet directory or kube YAML**

```sh
aoex vcft apply stack --source shop --engine podman://h1
```

Shows: `--source`, `--engine`. Result: The text `down → up — db started, web started`. Tested in [`stacks`](../../specs/test/cli/stacks.sh).

**See what would happen, and change nothing**

```sh
aoex vcft apply stack --source shop --engine podman://h1 --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Tested in [`stacks`](../../specs/test/cli/stacks.sh).

**The answer as JSON, for a script**

```sh
aoex vcft apply stack --source /srv/demo/source --output json
```

Shows: `--output json`. Checked against the command's parameters.

### vcft restart workload

**Restart a workload of an orchestrator**

```sh
aoex vcft restart workload --workload swarm://m1/service/shop_web
```

Result: The rolling restart is done, one task after the other. Tested in [`kubernetes`](../../specs/test/cli/kubernetes.sh).

**See what would happen, and change nothing**

```sh
aoex vcft restart workload --workload swarm://m1/service/shop_web --dry-run true
```

Shows: `--dry-run true`. Result: The text `nothing was changed`. Tested in [`kubernetes`](../../specs/test/cli/kubernetes.sh).

**The answer as JSON, for a script**

```sh
aoex vcft restart workload --workload swarm://m1/service/shop_web --output json
```

Shows: `--output json`. Tested in [`kubernetes-live`](../../specs/test/cli/kubernetes-live.sh) (needs the real system).

### vcft scale workload

**Scale a Deployment, a StatefulSet, a Docker Swarm's service or a Nomad job's group to a number of replicas**

```sh
aoex vcft scale workload --workload swarm://m1/service/shop_web --replicas 5
```

Result: The workload with its new number of replicas. Tested in [`kubernetes`](../../specs/test/cli/kubernetes.sh).

**See what would happen, and change nothing**

```sh
aoex vcft scale workload --workload swarm://m1/service/shop_web --replicas 5 --dry-run true
```

Shows: `--dry-run true`. Result: The text `would be scaled from 2 to 5 replica(s); nothing was changed`. Tested in [`kubernetes`](../../specs/test/cli/kubernetes.sh).

## Make & delete

### vcft create container

**Create a container from an image, without starting it**

```sh
aoex vcft create container \
  --container podman+node://node01/system/web \
  --image registry.example.com/demo/web:1.4
```

Result: The container, its image by digest, and its state: it is made, not started. Tested in [`migrate-container`](../../specs/test/cli/migrate-container.sh).

**The answer as JSON, for a script; the memory limit, with its unit**

```sh
aoex vcft create container \
  --container podman+node://node01/system/web \
  --image registry.example.com/demo/web:1.4 \
  --memory 1GiB \
  --label env=test \
  --output json
```

Shows: `--memory`, `--label`, `--output json`. Tested in [`container-lifecycle`](../../specs/test/cli/container-lifecycle.sh).

**See what would happen, and change nothing**

```sh
aoex vcft create container \
  --container podman+node://node01/system/web \
  --image registry.example.com/demo/web:1.4 \
  --env A=1 \
  --publish 8081:80 \
  --label env=test \
  --command 'sleep 60' \
  --dry-run true
```

Shows: `--env`, `--publish`, `--command`, `--dry-run true`. Result: The text `DRY RUN: nothing changed`. Tested in [`container-lifecycle`](../../specs/test/cli/container-lifecycle.sh).

**The pod the container joins**

```sh
aoex vcft create container --container member --image docker.io/library/ubuntu:24.04 --pod shop
```

Shows: `--pod`. Tested in [`backups`](../../specs/test/cli/backups.sh).

**A mount: <volume-or-path>:<path-inside>[:ro]; repeatable**

```sh
aoex vcft create container \
  --container podman+node://node01/system/web \
  --image registry.example.com/demo/web:1.4 \
  --volume web-data:/in
```

Shows: `--volume`. Tested in [`migrate-container`](../../specs/test/cli/migrate-container.sh).

**A terminal and stdin kept open**

```sh
aoex vcft create container \
  --container podman+node://node01/system/web \
  --image registry.example.com/demo/web:1.4 \
  --tty ubuntu
```

Shows: `--tty`. Checked against the command's parameters.

**A network the container joins**

```sh
aoex vcft create container \
  --container podman+node://node01/system/web \
  --image registry.example.com/demo/web:1.4 \
  --network demo-net
```

Shows: `--network`. Checked against the command's parameters.

**A secret of the engine**

```sh
aoex vcft create container \
  --container podman+node://node01/system/web \
  --image registry.example.com/demo/web:1.4 \
  --secret safe://demo/secret
```

Shows: `--secret`. Checked against the command's parameters.

### vcft delete container

**Delete a container**

```sh
aoex vcft delete container --container podman+node://node01/system/web
```

Result: The text `container podman:///user/c1 deleted`. Tested in [`container-lifecycle`](../../specs/test/cli/container-lifecycle.sh).

**See what would happen, and change nothing**

```sh
aoex vcft delete container --container podman+node://node01/system/web --force true --dry-run true
```

Shows: `--force true`, `--dry-run true`. Result: The text `DRY RUN: nothing changed`. Tested in [`container-lifecycle`](../../specs/test/cli/container-lifecycle.sh).

### vcft commit container

**Make an image of a container's filesystem**

```sh
aoex vcft commit container --container podman+node://node01/system/web
```

Result: The container and the new image. Checked against the command's parameters.

**Under a name you choose**

```sh
aoex vcft commit container --container podman+node://node01/system/web --name localhost/c2-image:1
```

Shows: `--name`. Result: The text `podman:///user/c2: committed as localhost/c2-image:1`. Tested in [`container-lifecycle`](../../specs/test/cli/container-lifecycle.sh).

### vcft create image

**Create an image**

```sh
aoex vcft create image --source docker.io/library/ubuntu:24.04
```

Result: The image, verified by its digest. Tested in [`images`](../../specs/test/cli/images.sh).

**The image made**

```sh
aoex vcft create image --source /srv/demo/ctx --image localhost/built:2
```

Shows: `--image`. Result: The text `localhost/built:2 built on`. Tested in [`images`](../../specs/test/cli/images.sh).

**See what would happen, and change nothing**

```sh
aoex vcft create image --source docker.io/library/ubuntu:24.04 --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Checked against the command's parameters.

### vcft delete image

**Delete an image from an engine**

```sh
aoex vcft delete image --image localhost/built:1
```

Result: The text `image podman:///user/image/localhost/built:1 deleted`. Tested in [`images`](../../specs/test/cli/images.sh).

**See what would happen, and change nothing**

```sh
aoex vcft delete image --image registry.example.com/demo/web:1.4 --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Checked against the command's parameters.

### vcft copy image

**Copy an image from one registry to another**

```sh
aoex vcft copy image --source shop --target web
```

Result: The image and where it is now; every platform of it is copied. Tested in [`registries`](../../specs/test/cli/registries.sh).

**The answer as JSON, for a script**

```sh
aoex vcft copy image --source shop --target web --output json
```

Shows: `--output json`. Tested in [`registries`](../../specs/test/cli/registries.sh).

**See what would happen, and change nothing**

```sh
aoex vcft copy image --source shop --target web --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Tested in [`registries`](../../specs/test/cli/registries.sh).

### vcft build image

**Build an image from a Containerfile directory**

```sh
aoex vcft build image --source /srv/demo/source
```

Result: The image that was built and its size. Checked against the command's parameters.

**The image built; a label k=v (env=prod, owner=team-a); repeatable**

```sh
aoex vcft build image \
  --source /srv/demo/ctx \
  --image localhost/built:1 \
  --label team=a \
  --build-arg V=1
```

Shows: `--image`, `--label`, `--build-arg`. Result: The text `localhost/built:1 built on podman:///user`. Tested in [`images`](../../specs/test/cli/images.sh).

**See what would happen, and change nothing**

```sh
aoex vcft build image --source /srv/demo/source --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Checked against the command's parameters.

### vcft create image-rule

**Create an image rule**

```sh
aoex vcft create image-rule --image registry.example.com/demo/web:1.4
```

Result: The rule is in force for every start through vcft; an older rule for the same source is replaced. Checked against the command's parameters.

**What happens with an image that is not signed with a key of the rule**

```sh
aoex vcft create image-rule \
  --image docker.io \
  --unsigned allow \
  --vulnerable refuse \
  --severity critical \
  --scan-age 7d
```

Shows: `--unsigned`, `--vulnerable`, `--severity`, `--scan-age`. Checked against the command's parameters.

**A public key: a PEM file of this host, kept in the rule; repeatable**

```sh
aoex vcft create image-rule --image quay.io/team --key team.pub
```

Shows: `--key`. Checked against the command's parameters.

### vcft delete image-rule

**Delete an image rule**

```sh
aoex vcft delete image-rule --image registry.example.com/demo/web:1.4
```

Result: The rule is gone; images it held back can start. Checked against the command's parameters.

**See what would happen, and change nothing**

```sh
aoex vcft delete image-rule --image registry.example.com/demo/web:1.4 --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Checked against the command's parameters.

### vcft create network

**Create a network**

```sh
aoex vcft create network --network net2
```

Result: `network <name> created` with its subnet. Tested in [`networks`](../../specs/test/cli/networks.sh).

**A network with no route out of the host; the network's subnet in CIDR**

```sh
aoex vcft create network --network /srv/demo/net1 --subnet 192.0.2.0/24 --internal true
```

Shows: `--subnet`, `--internal true`. Result: The text `network podman:///user/network/net1 created: 10.89.7.0/24`. Tested in [`networks`](../../specs/test/cli/networks.sh).

**See what would happen, and change nothing**

```sh
aoex vcft create network --network demo-net --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Checked against the command's parameters.

### vcft delete network

**Delete a network**

```sh
aoex vcft delete network --network net1
```

Result: The text `network podman:///user/network/net1 deleted`. Tested in [`networks`](../../specs/test/cli/networks.sh).

**See what would happen, and change nothing**

```sh
aoex vcft delete network --network net1 --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Tested in [`networks`](../../specs/test/cli/networks.sh).

**Do it although something speaks against it**

```sh
aoex vcft delete network --network busy --force true
```

Shows: `--force true`. Tested in [`networks`](../../specs/test/cli/networks.sh).

### vcft create pod

**Create a pod**

```sh
aoex vcft create pod --pod shop
```

Result: `pod <name> created`. Tested in [`backups`](../../specs/test/cli/backups.sh).

**Publish: a published port; a label k=v (env=prod, owner=team-a); repeatable**

```sh
aoex vcft create pod --pod /srv/demo/pod1 --publish 8080:80 --label env=test
```

Shows: `--publish`, `--label`. Result: The text `pod podman:///user/pod/pod1 created`. Tested in [`pods`](../../specs/test/cli/pods.sh).

**See what would happen, and change nothing**

```sh
aoex vcft create pod --pod shop --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Checked against the command's parameters.

### vcft delete pod

**Delete a pod and its containers**

```sh
aoex vcft delete pod --pod pod1
```

Result: The pod and the containers that went with it. Tested in [`kubernetes`](../../specs/test/cli/kubernetes.sh).

**See what would happen, and change nothing**

```sh
aoex vcft delete pod --pod pod1 --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Tested in [`kubernetes`](../../specs/test/cli/kubernetes.sh).

**Do it although something speaks against it**

```sh
aoex vcft delete pod --pod pod2 --force true
```

Shows: `--force true`. Tested in [`pods`](../../specs/test/cli/pods.sh).

### vcft create snapshot

**Take a snapshot of a container**

```sh
aoex vcft create snapshot --container podman+node://node01/system/web --name s1
```

Result: The text `snapshot s1 taken` and `running → exited`. Tested in [`parallel-operations`](../../specs/test/cli/parallel-operations.sh).

**See what would happen, and change nothing**

```sh
aoex vcft create snapshot \
  --container podman+node://node01/system/web \
  --name before \
  --retention 7d \
  --dry-run true
```

Shows: `--retention`, `--dry-run true`. Result: The text `nothing was changed`. Tested in [`system-snapshots`](../../specs/test/cli/system-snapshots.sh).

**The answer as JSON, for a script; commit = the container's filesystem as an image**

```sh
aoex vcft create snapshot \
  --container podman+node://node01/system/web \
  --name cp2 \
  --snapshot-kind checkpoint \
  --output json
```

Shows: `--snapshot-kind`, `--output json`. Tested in [`snapshots`](../../specs/test/cli/snapshots.sh).

### vcft delete snapshot

**Delete a snapshot**

```sh
aoex vcft delete snapshot --container podman+node://node01/system/web --name before-patch
```

Result: The text `snapshot before-patch deleted`. Tested in [`snapshots`](../../specs/test/cli/snapshots.sh).

**See what would happen, and change nothing**

```sh
aoex vcft delete snapshot --container podman+node://node01/system/web --name demo --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Checked against the command's parameters.

### vcft delete stack

**Delete a stack with its volumes**

```sh
aoex vcft delete stack --stack podman+node://node01/system/stack/shop
```

Result: The stack's containers and its volumes are gone. Tested in [`stacks`](../../specs/test/cli/stacks.sh).

**Do it although something speaks against it**

```sh
aoex vcft delete stack --stack podman+node://node01/system/stack/shop --force true
```

Shows: `--force true`. Tested in [`stacks`](../../specs/test/cli/stacks.sh).

### vcft create volume

**Create a volume**

```sh
aoex vcft create volume --volume data
```

Result: `volume <name> created`. Tested in [`backups`](../../specs/test/cli/backups.sh).

**A label k=v (env=prod, owner=team-a); repeatable**

```sh
aoex vcft create volume --volume podman+node://node01/system/volume/data --label env=test
```

Shows: `--label`. Result: The text `volume podman:///user/volume/data1 created`. Tested in [`volumes`](../../specs/test/cli/volumes.sh).

**See what would happen, and change nothing**

```sh
aoex vcft create volume \
  --volume podman+node://node01/system/volume/data \
  --label env=test \
  --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Tested in [`volumes`](../../specs/test/cli/volumes.sh).

### vcft delete volume

**Delete a volume**

```sh
aoex vcft delete volume --volume data1
```

Result: The text `volume podman:///user/volume/data1 deleted`. Tested in [`volumes`](../../specs/test/cli/volumes.sh).

**See what would happen, and change nothing**

```sh
aoex vcft delete volume --volume used --force true --dry-run true
```

Shows: `--force true`, `--dry-run true`. Result: The text `with it the containers app (running)`. Tested in [`volumes`](../../specs/test/cli/volumes.sh).

### vcft delete workload

**Delete a service of a Docker Swarm or stop a Nomad job, with its tasks**

```sh
aoex vcft delete workload --workload swarm://m1/service/shop_web
```

Result: The service or job and its tasks are gone; volumes, networks, secrets and configs stay. Tested in [`swarm`](../../specs/test/cli/swarm.sh).

**See what would happen, and change nothing**

```sh
aoex vcft delete workload --workload swarm://m1/service/shop_web --dry-run true
```

Shows: `--dry-run true`. Result: The text `would be deleted with its 2 task(s)`. Tested in [`swarm`](../../specs/test/cli/swarm.sh).

## Add & remove

### vcft attach container

**Attach to a container's console**

```sh
aoex vcft attach container --container podman+node://node01/system/web
```

Result: The text `attached to web`. Tested in [`sessions`](../../specs/test/cli/sessions.sh).

### vcft add engine

**Register an engine vcft manages, by its endpoint URI**

```sh
aoex vcft add engine --engine podman://h1
```

Result: The engine and the file it is registered in. Checked against the command's parameters.

**Under a name you choose**

```sh
aoex vcft add engine --engine podman://h1.example.internal --name h1
```

Shows: `--name`. Result: The text `podman://h1.example.internal`. Tested in [`inventory-registry`](../../specs/test/cli/inventory-registry.sh).

**The answer as JSON, for a script**

```sh
aoex vcft add engine --engine openvz://h2 --output json
```

Shows: `--output json`. Tested in [`engines`](../../specs/test/cli/engines.sh).

**A label k=v (env=prod, owner=team-a); repeatable**

```sh
aoex vcft add engine --engine podman://h1 --name h1 --label env=test
```

Shows: `--label`. Tested in [`engines`](../../specs/test/cli/engines.sh).

### vcft remove engine

**Take an engine off vcft's registry**

```sh
aoex vcft remove engine --engine podman://h1
```

Result: The engine is off the registry; its containers keep running. Tested in [`engines`](../../specs/test/cli/engines.sh).

**See what would happen, and change nothing**

```sh
aoex vcft remove engine --engine podman://h1 --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Checked against the command's parameters.

### vcft add failover

**Start a container, pod or stack on another host when its host fails**

```sh
aoex vcft add failover
```

Result: The container's definition is in the estate store; `list failovers` shows it with its host and state. Checked against the command's parameters.

**See what would happen, and change nothing**

```sh
aoex vcft add failover --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Checked against the command's parameters.

**The answer as JSON, for a script**

```sh
aoex vcft add failover --output json
```

Shows: `--output json`. Checked against the command's parameters.

**The container**

```sh
aoex vcft add failover --container podman+node://node01/system/web
```

Shows: `--container`. Checked against the command's parameters.

### vcft remove failover

**Leave a container, pod or stack down when its host fails**

```sh
aoex vcft remove failover
```

Result: `<container>: stays down when its host fails`. Checked against the command's parameters.

**The answer as JSON, for a script; the container**

```sh
aoex vcft remove failover --container podman+node://node01/system/web --output json
```

Shows: `--container`, `--output json`. Tested in [`container-failover`](../../specs/test/cli/container-failover.sh).

**See what would happen, and change nothing**

```sh
aoex vcft remove failover --container podman+node://node01/system/web --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Tested in [`container-failover`](../../specs/test/cli/container-failover.sh).

### vcft tag image

**Give an image another name**

```sh
aoex vcft tag image --image localhost/built:1 --name localhost/built:stable
```

Result: The text `localhost/built:1 also named localhost/built:stable`. Tested in [`images`](../../specs/test/cli/images.sh).

**See what would happen, and change nothing**

```sh
aoex vcft tag image --image registry.example.com/demo/web:1.4 --name demo --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Checked against the command's parameters.

### vcft add platform

**Put a container engine under management**

```sh
aoex vcft add platform --platform docker://lab
```

Result: The platform is registered; its credentials are kept as a reference, never as a value. Checked against the command's parameters.

**The answer as JSON, for a script; under a name you choose**

```sh
aoex vcft add platform \
  --platform docker://lab \
  --name lab \
  --credentials safe://demo/api \
  --output json
```

Shows: `--name`, `--credentials`, `--output json`. Tested in [`platforms`](../../specs/test/cli/platforms.sh).

**See what would happen, and change nothing**

```sh
aoex vcft add platform \
  --platform docker://lab \
  --name lab \
  --credentials safe://demo/api \
  --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Tested in [`platforms`](../../specs/test/cli/platforms.sh).

### vcft remove platform

**Take a platform off vcft's registry and forget its credentials**

```sh
aoex vcft remove platform --platform podman://h1.example.internal
```

Result: The text `podman://h1.example.internal`. Tested in [`inventory-registry`](../../specs/test/cli/inventory-registry.sh).

**The answer as JSON, for a script**

```sh
aoex vcft remove platform --platform docker://lab --output json
```

Shows: `--output json`. Tested in [`platforms`](../../specs/test/cli/platforms.sh).

### vcft add registry

**Add a registry with its connection**

```sh
aoex vcft add registry --registry oci://registry.example.com
```

Result: The registry and the file of its row; the login stays a reference. Tested in [`registries`](../../specs/test/cli/registries.sh).

**The answer as JSON, for a script; under a name you choose**

```sh
aoex vcft add registry --registry oci://registry.example.com --name rega --output json
```

Shows: `--name`, `--output json`. Tested in [`registries`](../../specs/test/cli/registries.sh).

**See what would happen, and change nothing**

```sh
aoex vcft add registry --registry oci://registry.example.com --name rega --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Tested in [`registries`](../../specs/test/cli/registries.sh).

### vcft remove registry

**Remove a registry**

```sh
aoex vcft remove registry --registry oci://registry.example.com
```

Result: The text `removed from`. Tested in [`registries`](../../specs/test/cli/registries.sh).

**See what would happen, and change nothing**

```sh
aoex vcft remove registry --registry oci://registry.example.com --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Tested in [`registries`](../../specs/test/cli/registries.sh).

### vcft add runtime

**Add a runtime class to an engine**

```sh
aoex vcft add runtime --engine podman://h1 --name sandbox --binary /usr/bin/kata-runtime
```

Shows: `--engine`, `--name`, `--binary`. Result: The class is written as a configuration file of its own; `create container --runtime <name>` can use it. Tested in [`runtimes`](../../specs/test/cli/runtimes.sh).

**See what would happen, and change nothing**

```sh
aoex vcft add runtime \
  --engine podman://h1 \
  --name sandbox \
  --binary /usr/bin/kata-runtime \
  --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Tested in [`runtimes`](../../specs/test/cli/runtimes.sh).

**The answer as JSON, for a script**

```sh
aoex vcft add runtime --name demo --binary /usr/bin/kata-runtime --output json
```

Shows: `--output json`. Checked against the command's parameters.

### vcft remove runtime

**Remove a runtime class from an engine**

```sh
aoex vcft remove runtime --engine podman://h1 --name sandbox
```

Shows: `--engine`, `--name`. Result: The class is gone; one that vcft did not add is refused. Tested in [`runtimes`](../../specs/test/cli/runtimes.sh).

**See what would happen, and change nothing**

```sh
aoex vcft remove runtime --engine podman://h1 --name sandbox --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Tested in [`runtimes`](../../specs/test/cli/runtimes.sh).

## Change

### vcft update container

**Change a container**

```sh
aoex vcft update container --container podman+node://node01/system/web
```

Result: The text `nothing to change`. Tested in [`container-power`](../../specs/test/cli/container-power.sh).

**The memory limit, with its unit**

```sh
aoex vcft update container --container podman+node://node01/system/web --memory 2GiB
```

Shows: `--memory`. Result: The text `1 GiB → 2GiB memory`. Tested in [`container-power`](../../specs/test/cli/container-power.sh).

**See what would happen, and change nothing**

```sh
aoex vcft update container \
  --container podman+node://node01/system/web \
  --image docker.io/library/nginx:1.28 \
  --dry-run true
```

Shows: `--image`, `--dry-run true`. Result: What it would do; nothing is changed. Tested in [`updates`](../../specs/test/cli/updates.sh).

**The answer as JSON, for a script**

```sh
aoex vcft update container --container podman+node://node01/system/web --output json
```

Shows: `--output json`. Checked against the command's parameters.

**The mounts instead of the ones it has**

```sh
aoex vcft update container \
  --container podman+node://node01/system/web \
  --volume podman+node://node01/system/volume/data
```

Shows: `--volume`. Checked against the command's parameters.

### vcft update node

**Set the availability of a Docker Swarm's or a Nomad cluster's node**

```sh
aoex vcft update node --node swarm://m1/node/node2 --availability drain
```

Result: The node with its availability; `drain` moves its tasks to other nodes. Tested in [`swarm`](../../specs/test/cli/swarm.sh).

**See what would happen, and change nothing**

```sh
aoex vcft update node --node node01 --availability drain --dry-run true
```

Shows: `--dry-run true`. Result: The text `Availability=drain`. Checked against the command's parameters.

### vcft update pod

**Give a pod's containers a newer image**

```sh
aoex vcft update pod --pod pod1
```

Result: Each container with its former and its new image; one that does not become healthy gets its former image back. Checked against the command's parameters.

**See what would happen, and change nothing**

```sh
aoex vcft update pod --pod pod1 --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Checked against the command's parameters.

**The answer as JSON, for a script**

```sh
aoex vcft update pod --pod pod1 --output json
```

Shows: `--output json`. Checked against the command's parameters.

### vcft update registry

**Change a registry's connection**

```sh
aoex vcft update registry --registry oci://registry.example.com
```

Result: The registry's row with its new name or login. Checked against the command's parameters.

**Give it another name**

```sh
aoex vcft update registry --registry oci://registry.example.com --name first
```

Shows: `--name`. Result: The text `changed: its name first`. Tested in [`registries`](../../specs/test/cli/registries.sh).

**See what would happen, and change nothing**

```sh
aoex vcft update registry --registry oci://registry.example.com --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Checked against the command's parameters.

### vcft update stack

**Pull the newer images of a stack and make what changed again**

```sh
aoex vcft update stack --stack podman+node://node01/system/stack/shop
```

Result: The text `db unchanged`. Tested in [`stacks`](../../specs/test/cli/stacks.sh).

**See what would happen, and change nothing**

```sh
aoex vcft update stack --stack podman+node://node01/system/stack/shop --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Checked against the command's parameters.

### vcft update workload

**Give a workload another image**

```sh
aoex vcft update workload \
  --workload swarm://m1/service/shop_web \
  --image app=docker.io/library/nginx:1.29
```

Shows: `--image`. Result: The former and the new image once the update is done. Tested in [`kubernetes`](../../specs/test/cli/kubernetes.sh).

**See what would happen, and change nothing**

```sh
aoex vcft update workload \
  --workload swarm://m1/service/shop_web \
  --image app=docker.io/library/nginx:1.29 \
  --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Tested in [`kubernetes`](../../specs/test/cli/kubernetes.sh).

## Move data

### vcft backup container

**Back up a container**

```sh
aoex vcft backup container --source web
```

Result: What went into the chain: the definition, the image by its digest, the volumes; host directories it uses are named, not saved. Checked against the command's parameters.

**See what would happen, and change nothing**

```sh
aoex vcft backup container --source web --dry-run true
```

Shows: `--dry-run true`. Result: The text `no backup`. Checked against the command's parameters.

**The answer as JSON, for a script**

```sh
aoex vcft backup container --source web --output json
```

Shows: `--output json`. Checked against the command's parameters.

### vcft restore container

**Restore a container from its backup**

```sh
aoex vcft restore container --target web
```

Result: The container made from its backup; under its own name it runs again when it ran. Checked against the command's parameters.

**The prot chain the restore reads**

```sh
aoex vcft restore container --target web2 --source /srv/demo/web
```

Shows: `--source`. Checked against the command's parameters.

**See what would happen, and change nothing**

```sh
aoex vcft restore container --target web --dry-run true
```

Shows: `--dry-run true`. Result: The text `holds no backup 9`. Checked against the command's parameters.

### vcft migrate container

**Move a container to another host**

```sh
aoex vcft migrate container --container podman+node://node01/system/web --host host:node02
```

Result: The container runs on the other host; the one here is stopped and kept as the way back. Checked against the command's parameters.

**See what would happen, and change nothing**

```sh
aoex vcft migrate container \
  --container podman+node://node01/system/web \
  --host host:node02 \
  --copy-storage true \
  --discard-changes true \
  --dry-run true \
  --output json
```

Shows: `--copy-storage true`, `--discard-changes true`, `--dry-run true`, `--output json`. Result: The text `volume export`. Tested in [`migrate-container`](../../specs/test/cli/migrate-container.sh).

**Wait no longer than this**

```sh
aoex vcft migrate container \
  --container podman+node://node01/system/web \
  --host host:node02 \
  --copy-storage true \
  --discard-changes true \
  --timeout 10s \
  --output json
```

Shows: `--timeout`. Tested in [`migrate-container`](../../specs/test/cli/migrate-container.sh).

### vcft receive container

**One step of a move to this node, asked by the node the container or pod comes from**

```sh
aoex vcft receive container --move web-20270101 --step check
```

Result: What the step found or did; `check` changes nothing. Checked against the command's parameters.

**See what would happen, and change nothing**

```sh
aoex vcft receive container --move web-20270101 --step check --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Checked against the command's parameters.

**The answer as JSON, for a script**

```sh
aoex vcft receive container --move web-20270101 --step check --output json
```

Shows: `--output json`. Checked against the command's parameters.

### vcft load image

**Load an image from an archive**

```sh
aoex vcft load image --source /srv/demo/built.tar
```

Result: The text `loaded into podman:///user: localhost/built:1`. Tested in [`images`](../../specs/test/cli/images.sh).

**See what would happen, and change nothing**

```sh
aoex vcft load image --source /srv/demo/source --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Checked against the command's parameters.

### vcft save image

**Save an image to an archive**

```sh
aoex vcft save image --image registry.example.com/demo/web:1.4
```

Result: The archive with its format and size. Checked against the command's parameters.

**The archive written**

```sh
aoex vcft save image --image localhost/built:1 --archive /srv/demo/built.tar
```

Shows: `--archive`. Tested in [`images`](../../specs/test/cli/images.sh).

### vcft push image

**Push an image to a registry**

```sh
aoex vcft push image --image registry.example.com/demo/web:1.4
```

Result: The image and where it was pushed. Checked against the command's parameters.

**Under another name**

```sh
aoex vcft push image --image localhost/built:1 --name registry.example.org/team/built:1
```

Shows: `--name`. Result: The text `localhost/built:1 pushed to registry.example.org/team/built:1`. Tested in [`images`](../../specs/test/cli/images.sh).

### vcft pull image

**Pull an image into an engine, verified by its digest**

```sh
aoex vcft pull image --source docker.io/library/alpine:3
```

Result: The image and the digest it was verified with. Tested in [`container-lifecycle`](../../specs/test/cli/container-lifecycle.sh).

**The answer as JSON, for a script**

```sh
aoex vcft pull image --source docker.io/library/alpine:3 --output json
```

Shows: `--output json`. Tested in [`container-lifecycle`](../../specs/test/cli/container-lifecycle.sh).

**The engine — its endpoint URI (podman:///user, podman:///system**

```sh
aoex vcft pull image --engine podman://h1 --source docker.io/library/alpine:3
```

Shows: `--engine`. Tested in [`migrate-container`](../../specs/test/cli/migrate-container.sh).

### vcft convert image

**Convert an OCI image of an engine to a file an HPC runtime starts**

```sh
aoex vcft convert image --image registry.example.com/demo/web:1.4 --archive /srv/demo/u.sqsh
```

Shows: `--image`, `--archive`. Result: `image <name> converted to <format>` with the archive and its size. Tested in [`image-convert`](../../specs/test/cli/image-convert.sh).

**The answer as JSON, for a script**

```sh
aoex vcft convert image \
  --image registry.example.com/demo/web:1.4 \
  --archive /srv/demo/u.sif \
  --output json
```

Shows: `--output json`. Tested in [`image-convert`](../../specs/test/cli/image-convert.sh).

**See what would happen, and change nothing**

```sh
aoex vcft convert image \
  --image registry.example.com/demo/web:1.4 \
  --archive /srv/demo/u.sif \
  --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Tested in [`image-convert`](../../specs/test/cli/image-convert.sh).

### vcft import platforms

**Move this node's own platform registry and credentials into the estate's**

```sh
aoex vcft import platforms
```

Result: A platform already there is skipped; the same address reached from two nodes is a conflict (exit 1, nothing of it written). Checked against the command's parameters.

**See what would happen, and change nothing**

```sh
aoex vcft import platforms --dry-run true --output json
```

Shows: `--dry-run true`, `--output json`. Result: What it would do; nothing is changed. Tested in [`estate`](../../specs/test/cli/estate.sh).

### vcft backup pod

**Back up a pod, its containers and their volumes**

```sh
aoex vcft backup pod --source shop
```

Result: What went into the chain for the pod, each of its containers and their volumes. Checked against the command's parameters.

**See what would happen, and change nothing**

```sh
aoex vcft backup pod --source shop --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Checked against the command's parameters.

**The answer as JSON, for a script**

```sh
aoex vcft backup pod --source shop --output json
```

Shows: `--output json`. Checked against the command's parameters.

### vcft restore pod

**Restore a pod, its containers and their volumes from their backup**

```sh
aoex vcft restore pod --target shop2
```

Result: The pod, its containers and volumes made from their backup. Checked against the command's parameters.

**See what would happen, and change nothing**

```sh
aoex vcft restore pod --target shop2 --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Checked against the command's parameters.

**The answer as JSON, for a script**

```sh
aoex vcft restore pod --target shop2 --output json
```

Shows: `--output json`. Checked against the command's parameters.

### vcft migrate pod

**Move a pod with its containers to another host**

```sh
aoex vcft migrate pod --pod pod1 --host host:node02
```

Result: The pod runs on the other host; the one here is stopped and kept as the way back. Checked against the command's parameters.

**The answer as JSON, for a script**

```sh
aoex vcft migrate pod --pod /srv/demo/app --host host:node02 --output json
```

Shows: `--output json`. Tested in [`migrate-container`](../../specs/test/cli/migrate-container.sh).

**Wait no longer than this**

```sh
aoex vcft migrate pod --pod podman://kvm1/pod/shop --host podman://kvm2 --timeout 5m
```

Shows: `--timeout`. Checked against the command's parameters.

### vcft revert snapshot

**Revert a container to a snapshot**

```sh
aoex vcft revert snapshot --container podman+node://node01/system/web --name before-patch
```

Result: The text `reverted to snapshot before-patch (commit)`. Tested in [`snapshots`](../../specs/test/cli/snapshots.sh).

**The answer as JSON, for a script**

```sh
aoex vcft revert snapshot --container podman+node://node01/system/web --name s1 --output json
```

Shows: `--output json`. Tested in [`podman-live`](../../specs/test/cli/podman-live.sh) (needs the real system).

### vcft migrate stack

**Move a compose stack to another host**

```sh
aoex vcft migrate stack --stack podman+node://node01/system/stack/shop --host host:node02
```

Result: The stack runs on the other host; the containers here are stopped and kept as the way back. Checked against the command's parameters.

**Copy its volumes of this host's disk, and an image no registry has, with the move**

```sh
aoex vcft migrate stack \
  --stack podman+node://node01/system/stack/shop \
  --host host:node02 \
  --copy-storage true \
  --timeout 10s \
  --output json
```

Shows: `--copy-storage true`, `--timeout`, `--output json`. Tested in [`migrate-container`](../../specs/test/cli/migrate-container.sh).

**See what would happen, and change nothing**

```sh
aoex vcft migrate stack \
  --stack podman+node://node01/system/stack/shop \
  --host host:node02 \
  --copy-storage true \
  --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Tested in [`migrate-container`](../../specs/test/cli/migrate-container.sh).

### vcft backup volume

**Back up a volume**

```sh
aoex vcft backup volume --source late
```

Result: The volume and the package it is in. Tested in [`backups`](../../specs/test/cli/backups.sh).

**The answer as JSON, for a script**

```sh
aoex vcft backup volume --source late --output json
```

Shows: `--output json`. Tested in [`backups`](../../specs/test/cli/backups.sh).

**See what would happen, and change nothing**

```sh
aoex vcft backup volume --source late --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Checked against the command's parameters.

### vcft restore volume

**Restore a volume from its backup**

```sh
aoex vcft restore volume --target data3
```

Result: The volume made from its backup; one that is there already is refused. Checked against the command's parameters.

**See what would happen, and change nothing**

```sh
aoex vcft restore volume --target data3 --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Checked against the command's parameters.

**The answer as JSON, for a script**

```sh
aoex vcft restore volume --target data3 --output json
```

Shows: `--output json`. Checked against the command's parameters.

### vcft export volume

**Export a volume's content to an archive**

```sh
aoex vcft export volume --volume podman+node://node01/system/volume/data
```

Result: `volume <name> exported to <archive>` with its size. Checked against the command's parameters.

**The archive written**

```sh
aoex vcft export volume --volume data1 --archive /srv/demo/out.tar
```

Shows: `--archive`. Tested in [`volumes`](../../specs/test/cli/volumes.sh).

### vcft import volume

**Import an archive into a volume**

```sh
aoex vcft import volume --volume data1 --source /srv/demo/in.tar
```

Result: The text `volume podman:///user/volume/data1 imported from`. Tested in [`volumes`](../../specs/test/cli/volumes.sh).

**See what would happen, and change nothing**

```sh
aoex vcft import volume \
  --volume podman+node://node01/system/volume/data \
  --source /srv/demo/source \
  --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Checked against the command's parameters.

## Decide

### vcft sign image

**Sign an image in its registry**

```sh
aoex vcft sign image --image registry.example.com/demo/web:1.4 --key file:/etc/aoex/keys/cosign.key
```

Result: The digest that was signed; `verify image` finds the signature beside the image. Checked against the command's parameters.

**See what would happen, and change nothing**

```sh
aoex vcft sign image \
  --image registry.example.com/demo/web:1.4 \
  --key file:/etc/aoex/keys/cosign.key \
  --dry-run true
```

Shows: `--dry-run true`. Result: The text `would be signed`. Checked against the command's parameters.

## Keep & clean

### vcft prune images

**Delete the images no container uses**

```sh
aoex vcft prune images
```

Result: The text `image(s) pruned on podman:///user`. Tested in [`images`](../../specs/test/cli/images.sh).

**All of them; the answer as JSON, for a script**

```sh
aoex vcft prune images --all true --output json
```

Shows: `--all true`, `--output json`. Tested in [`images`](../../specs/test/cli/images.sh).

**See what would happen, and change nothing**

```sh
aoex vcft prune images --all true --dry-run true
```

Shows: `--dry-run true`. Result: The text `rmi docker.io/library/old:1`. Tested in [`images`](../../specs/test/cli/images.sh).

## Install

### vcft rollback container

**Put the former container back**

```sh
aoex vcft rollback container --container podman+node://node01/system/web
```

Result: The former container runs again; the one of now is kept, so a second rollback goes forward. Tested in [`updates`](../../specs/test/cli/updates.sh).

**See what would happen, and change nothing**

```sh
aoex vcft rollback container --container podman+node://node01/system/web --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Checked against the command's parameters.

### vcft rollback pod

**Make a pod's containers again from the images they had before the last update**

```sh
aoex vcft rollback pod --pod pod1
```

Result: The pod's containers, each with the image it had before. Checked against the command's parameters.

**See what would happen, and change nothing**

```sh
aoex vcft rollback pod --pod pod1 --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Checked against the command's parameters.

### vcft rollback stack

**Return a stack to its former definition, with the images it ran**

```sh
aoex vcft rollback stack --stack podman+node://node01/system/stack/shop
```

Result: The text `db unchanged, web updated`. Tested in [`stacks`](../../specs/test/cli/stacks.sh).

**See what would happen, and change nothing**

```sh
aoex vcft rollback stack --stack podman+node://node01/system/stack/shop --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Checked against the command's parameters.

### vcft rollback workload

**Return a workload to a former revision**

```sh
aoex vcft rollback workload --workload swarm://m1/service/shop_web
```

Result: The text `(revision 4)`. Tested in [`kubernetes`](../../specs/test/cli/kubernetes.sh).

**See what would happen, and change nothing**

```sh
aoex vcft rollback workload --workload swarm://m1/service/shop_web --dry-run true
```

Shows: `--dry-run true`. Result: What it would do; nothing is changed. Checked against the command's parameters.

## Settings & reference

### vcft config

**The settings of vcft and the value each has here**

```sh
aoex vcft config
```

Result: The text `vcft.podman.binary`. Tested in [`family`](../../specs/test/cli/family.sh).

**The answer as JSON, for a script**

```sh
aoex vcft config --output json
```

Shows: `--output json`. Tested in [`family`](../../specs/test/cli/family.sh).

### vcft docs

**The documents of vcft, or one of them**

```sh
aoex vcft docs
```

Result: The list of the documents; with a name the document itself. Checked against the command's parameters.

**The answer as JSON, for a script**

```sh
aoex vcft docs --output json
```

Shows: `--output json`. Checked against the command's parameters.

## Without an example

- `delete policy`, `get policy`, `set policy`: the same in every family
