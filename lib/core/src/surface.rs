//! The surface of `aoex vcft` — every command, its help, its flags and the
//! phase that builds it (0 = built). The binary's clap tree, its man pages,
//! its CLI spec and its atomic cards are generated from this table.
//!
//! An object command names its object by its own word (`--container <uri>`,
//! `--pod`, `--image`, `--volume`, `--network`, `--engine` …): the one acted
//! on, by its endpoint URI. The URI's scheme is the engine's kind (podman://, docker://,
//! containerd://, incus://, lxc://, nspawn://, apptainer://, wasm:// …), so
//! the same commands serve OCI and system containers and no command has a
//! `--kind`. A bare name (`web`) is the object on the default engine
//! (`vcft.engine.default`). "Container" here is always an OCI, system,
//! sandboxed or HPC container — never the archive container of a package
//! (that is pkct).

use crate::{Cmd, Family, Flag, Takes, DRY_RUN, OUTPUT};

// ── the objects a command acts on ─────────────────────────────────────

const CONTAINER: Flag = Flag { long: "container", value: "CONTAINER", takes: Takes::Must, help: "the container — <engine-uri>/<name> (podman:///user/web, podman://h1/web), or its name on the default engine" };
const ENGINES: Flag = Flag { long: "engine", value: "CONTAINER_ENGINE", takes: Takes::One, help: "the engine — its endpoint URI (podman:///user, podman:///system, podman://h1); empty = every registered engine (the local Podman when none is registered)" };
const PLATFORM_OF_LIST: Flag = Flag { long: "platform", value: "PLATFORM", takes: Takes::One, help: "the platform — its endpoint URI (podman:///user, podman:///system, podman://h1, kubernetes://…); empty = every registered one" };
const WATCH_DURATION: Flag = Flag { long: "duration", value: "DURATION", takes: Takes::One, help: "how long the engine is followed (30s, 10m, 8h); empty = until the command is stopped" };
/// What `watch events` is (its long help).
const WATCH_EVENTS_LONG: &str = "A standing command. It follows the event stream of a Podman engine (podman events) or of a registered Docker engine (its API; a stream that is cut is asked for again from the last event on) — and lists the containers of every other registered engine (containerd, Kubernetes, Swarm, Nomad, the system containers …) every vcft.events.poll seconds, what changed between two lists being the event — and writes what happens there into vcft's event record (`list events`), marked source: engine — a container created, started, paused, unpaused, renamed, removed, checkpointed or restored, one that ended as asked through vcft or by itself with exit 0 (outcome event); a container that ended with another exit code and that nobody stopped through vcft, one killed for memory, a health check that turned unhealthy (outcome unexpected); a container the engine started again; the stream ended before its time or three lists in a row unanswered, which is the engine not reached (outcome lost, exit 1). An end is asked for where vcft itself was stopping, killing, restarting, deleting, updating, rolling back or reverting the container when it ended; it is recorded ten seconds after it was heard, when vcft's own event had the time to arrive. What the engine does for itself — a command executed in a container, a mount, the cleanup after an end — is not recorded. What is unexpected or lost is told through the notifier (ntfr): the notice vcft.engine.container-unexpected of the container, vcft.engine.lost of the engine, critical; who gets it is ntfr's routing. Only what happens while the command runs is heard. Between two lists of an engine an end and a start are seen in its count of restarts alone.";
const ENGINE: Flag = Flag { long: "engine", value: "CONTAINER_ENGINE", takes: Takes::One, help: "the engine — its endpoint URI (podman:///user, podman:///system, podman://h1); empty = the default engine (vcft.engine.default)" };
const ENGINE_MUST: Flag = Flag { long: "engine", value: "CONTAINER_ENGINE", takes: Takes::Must, help: "the engine — its endpoint URI (podman:///user, podman:///system, podman://h1, podman://h1?url=ssh://app@h1/run/user/1001/podman/podman.sock)" };
const WORKLOAD: Flag = Flag { long: "workload", value: "WORKLOAD_OBJECT", takes: Takes::Must, help: "the workload — <platform-uri>/<namespace>/deployment/<name> (also statefulset, daemonset), e.g. kubernetes://api.k8s:6443/shop/deployment/web — or a Docker Swarm's service, <swarm>/service/<name>, or a group of a Nomad job, <nomad>/<namespace>/job/<job>/<group>" };
const WORKLOAD_OR_ITS_POD: Flag = Flag { long: "workload", value: "WORKLOAD_OBJECT", takes: Takes::Must, help: "the workload — <platform-uri>/<namespace>/deployment/<name> (also statefulset, daemonset) — or a pod or container of it (<platform-uri>/<namespace>/<pod>[/<container>]): its workload is restarted" };
const PLATFORMS_K8S: Flag = Flag { long: "platform", value: "PLATFORM", takes: Takes::One, help: "the platform — a Docker Swarm (swarm://<manager>), Nomad (nomad://<server>) or Kubernetes: kubernetes://<api-server>[:6443] (also k8s://, openshift://, okd://, k3s://), or one namespace of it (<platform-uri>/<namespace>); empty = every registered one" };
const SWARMS: Flag = Flag { long: "platform", value: "PLATFORM", takes: Takes::One, help: "the Docker Swarm — swarm://<manager>[:2376], swarm+ssh://[<user>@]<manager>, swarm:///system (this node's engine); empty = every registered one" };
const NODES_OF: Flag = Flag { long: "platform", value: "PLATFORM", takes: Takes::One, help: "the platform — a Docker Swarm (swarm://<manager>) or a Nomad cluster (nomad://<server>); empty = every registered one" };
const SERVICE: Flag = Flag { long: "workload", value: "WORKLOAD_OBJECT", takes: Takes::Must, help: "the workload — a Docker Swarm's service, swarm://manager1/service/shop_web, or a Nomad job, nomad://server1/default/job/web" };
const SWARM_NODE: Flag = Flag { long: "node", value: "NODE", takes: Takes::Must, help: "the node of a Docker Swarm or a Nomad cluster — <platform>/node/<name or id>, e.g. swarm://manager1/node/worker3" };
const AVAILABILITY: Flag = Flag { long: "availability", value: "AVAILABILITY", takes: Takes::Must, help: "active (takes tasks) · pause (takes no new one, keeps its own) · drain (its tasks move to other nodes)" };
const REPLICAS: Flag = Flag { long: "replicas", value: "REPLICAS", takes: Takes::Must, help: "the number of replicas the workload shall have (0 = none running)" };
const POD: Flag = Flag { long: "pod", value: "POD", takes: Takes::Must, help: "the pod — <engine-uri>/pod/<name> (podman:///user/pod/web), or its name on the default engine" };
const IMAGE_OBJ: Flag = Flag { long: "image", value: "IMAGE", takes: Takes::Must, help: "the image — <engine-uri>/image/<reference> (podman:///user/image/docker.io/library/ubuntu:24.04), or its reference or id on the default engine" };
const VOLUME_OBJ: Flag = Flag { long: "volume", value: "VOLUME", takes: Takes::Must, help: "the volume — <engine-uri>/volume/<name> (podman:///user/volume/data), or its name on the default engine" };
const NETWORK_OBJ: Flag = Flag { long: "network", value: "NETWORK", takes: Takes::Must, help: "the network — <engine-uri>/network/<name> (podman:///user/network/backend), or its name on the default engine" };
const SNAPSHOTS_OF: Flag = Flag { long: "container", value: "CONTAINER", takes: Takes::One, help: "the container whose snapshots — <engine-uri>/<name>; empty = every container's on the registered engines" };
const EVENTS_OF_CONTAINER: Flag = Flag { long: "container", value: "CONTAINER", takes: Takes::One, help: "a container — its endpoint URI; empty = every event; or --pod or --stack or --engine" };
const EVENTS_OF_POD: Flag = Flag { long: "pod", value: "POD", takes: Takes::One, help: "a pod — its endpoint URI; empty = every event; or --container or --stack or --engine" };
const EVENTS_OF_STACK: Flag = Flag { long: "stack", value: "STACK", takes: Takes::One, help: "a stack — its endpoint URI; empty = every event; or --container or --pod or --engine" };
const EVENTS_OF_ENGINE: Flag = Flag { long: "engine", value: "CONTAINER_ENGINE", takes: Takes::One, help: "an engine — its endpoint URI; empty = every event; or --container or --pod or --stack" };
const REGISTRY_ONE: Flag = Flag { long: "registry", value: "REGISTRY", takes: Takes::Must, help: "the registry — oci://<registry> (oci://quay.io, oci://localhost:5000)" };
const REPOSITORY_ONE: Flag = Flag { long: "repository", value: "REPOSITORY", takes: Takes::Must, help: "the repository — oci://<registry>/<repository> (oci://quay.io/team/web)" };
const REGISTRY_NAME: Flag = Flag { long: "name", value: "NAME", takes: Takes::One, help: "the registry's short name; empty = the first word of its host" };
const REGISTRY_CREDENTIALS: Flag = Flag { long: "credentials", value: "CREDENTIALS", takes: Takes::One, help: "where the registry's login is — a reference, never the login: safe://<path> of a secret that holds <user>:<password>; empty = the engine's own login (podman login), and no login where that has none" };
const REGISTRY_LIMIT: Flag = Flag { long: "limit", value: "LIMIT", takes: Takes::One, help: "at most this many names; empty = 1000" };
const IMAGE_COPY_TO: Flag = Flag { long: "target", value: "TARGET", takes: Takes::Must, help: "where it is copied to — oci://<registry>/<repository>:<tag>; a registry alone = the same repository there, no tag = the source's" };
const STACK_OBJ: Flag = Flag { long: "stack", value: "STACK", takes: Takes::Must, help: "the stack — <engine-uri>/stack/<name>" };
const BACKUP_OF_CONTAINER: Flag = Flag { long: "container", value: "CONTAINER", takes: Takes::One, help: "the container whose backups — its endpoint URI; empty = every one's; or --volume or --pod" };
const BACKUP_OF_VOLUME: Flag = Flag { long: "volume", value: "VOLUME", takes: Takes::One, help: "the volume whose backups — its endpoint URI; empty = every one's; or --container or --pod" };
const BACKUP_OF_POD: Flag = Flag { long: "pod", value: "POD", takes: Takes::One, help: "the pod whose backups — its endpoint URI; empty = every one's; or --container or --volume" };

// ── container failover (docs/md/failover.md) ──────────────────────────

const FAILOVER_TARGET_CONTAINER: Flag = Flag { long: "container", value: "CONTAINER", takes: Takes::Must, help: "the container — <engine-uri>/<name> of a node's own Podman (podman+node://<node>/system/web); or --pod or --stack" };
const FAILOVER_TARGET_POD: Flag = Flag { long: "pod", value: "POD", takes: Takes::Must, help: "the pod — <engine-uri>/pod/<name>; or --container or --stack" };
const FAILOVER_TARGET_STACK: Flag = Flag { long: "stack", value: "STACK", takes: Takes::Must, help: "the stack — <engine-uri>/stack/<name> (podman+node://<node>/user?account=<account>/stack/shop); or --container or --pod" };
const PRIORITY: Flag = Flag { long: "priority", value: "PRIORITY", takes: Takes::Default("0"), help: "its start priority, -1000 to 1000: the higher, the sooner it is placed and started" };
const READY: Flag = Flag { long: "ready", value: "READY", takes: Takes::One, help: "how a restarted container is asked whether it is recovered (its database has replayed its log): tcp:<host>:<port>, http://… or https://…, or exec:<a command in the container, exit 0 = ready>; empty = not asked, it is only known to be started" };
const READY_WITHIN: Flag = Flag { long: "ready-within", value: "READY_WITHIN", takes: Takes::Default("10m"), help: "how long the restarted container has for it: after that an alert says that it is not recovered" };
const ADDRESS: Flag = Flag { long: "address", value: "ADDRESS", takes: Takes::Default("host"), help: "how its clients find it on the next host: host = its published ports on the address of the host it runs on; route = a proxy's upstream follows it (the event container-started names the host)" };
const STARTS_EMPTY: Flag = Flag { long: "starts-empty", value: "STARTS_EMPTY", takes: Takes::Switch, help: "a volume on this host's disk starts empty on another host (said in the answer); without it such a volume refuses the failover" };

// ── what a command is given ────────────────────────────────────────────

const SOURCE_IMAGE: Flag = Flag { long: "source", value: "SOURCE", takes: Takes::Must, help: "the image's reference — docker.io/library/ubuntu:24.04, oci://quay.io/…, with @sha256:… to pin it" };
const SOURCE_CREATE: Flag = Flag { long: "source", value: "SOURCE", takes: Takes::Must, help: "what the image is made from: base:<name> (the catalogue, `list base-images`), a registry reference (docker.io/library/ubuntu:24.04), dir:<path> (a Containerfile directory), container:<container-uri> (commit), archive:<path> (load)" };
const SOURCE_DIR: Flag = Flag { long: "source", value: "SOURCE", takes: Takes::Must, help: "the build context — a directory holding a Containerfile or Dockerfile" };
const SOURCE_ARCHIVE: Flag = Flag { long: "source", value: "SOURCE", takes: Takes::Must, help: "the archive read — an OCI or docker archive (.tar) of this host" };
const SOURCE_STACK: Flag = Flag { long: "source", value: "SOURCE", takes: Takes::Must, help: "the stack's definition — a compose file, a quadlet directory or a kube YAML" };
const SOURCE_COPY: Flag = Flag { long: "source", value: "SOURCE", takes: Takes::Must, help: "the image copied — oci://<registry>/<repository>:<tag>" };
const IMAGE_TARGET: Flag = Flag { long: "image", value: "IMAGE", takes: Takes::One, help: "the image made — <engine-uri>/image/<reference>, or a reference on the default engine; empty = the source's own name (base, registry), localhost/<directory>:latest (build), localhost/vcft/<container>:<time> (commit), the archive's name (load)" };
const BUILD_TARGET: Flag = Flag { long: "image", value: "IMAGE", takes: Takes::One, help: "the image built — <engine-uri>/image/<reference>, or a reference on the default engine; empty = localhost/<directory name>:latest" };
const DIGEST: Flag = Flag { long: "digest", value: "DIGEST", takes: Takes::One, help: "the digest the image must have (sha256:…); empty = the one the registry's index names for this host's platform" };
const SOFTWARE_OF_CONTAINER: Flag = Flag { long: "container", value: "CONTAINER", takes: Takes::Must, help: "the container — <engine-uri>/<name>; or --image" };
const SOFTWARE_OF_IMAGE: Flag = Flag { long: "image", value: "IMAGE", takes: Takes::Must, help: "the image — <engine-uri>/image/<reference>; or --container" };
const IMAGE: Flag = Flag { long: "image", value: "IMAGE", takes: Takes::Must, help: "the image the container is made from — a reference (docker.io/library/ubuntu:24.04) or an image id; on Incus and LXD an image server's alias (debian/12) or local:<alias>; a reference the engine does not hold is pulled first, verified by its digest" };
const COMMAND: Flag = Flag { long: "command", value: "COMMAND", takes: Takes::One, help: "the command the container runs, as a shell line; empty = the image's own" };
const ARGS: Flag = Flag { long: "args", value: "ARGS", takes: Takes::One, help: "the arguments handed to the image's own entrypoint, as words (quotes group: standalone start --http-addr 0.0.0.0:4000) — for an image whose entrypoint is its program, where --command (a shell line) cannot be used; empty = the image's own; not with --command" };
const TTY: Flag = Flag { long: "tty", value: "TTY", takes: Takes::Default("true"), help: "true = a terminal and stdin kept open (a shell image such as ubuntu keeps running, ready for the console); false = the image's command runs detached" };
const RUNTIME: Flag = Flag { long: "runtime", value: "RUNTIME", takes: Takes::One, help: "the runtime class: crun · runc · youki · kata · gvisor · wasm; empty = the engine's default" };
const CPUS_CREATE: Flag = Flag { long: "cpus", value: "CPUS", takes: Takes::Default("1"), help: "the CPU limit (1.5 = one and a half CPUs; default 1)" };
const MEMORY_CREATE: Flag = Flag { long: "memory", value: "MEMORY", takes: Takes::Default("1GiB"), help: "the memory limit, with its unit (512MiB, 2GiB; default 1GiB)" };
const CPUS: Flag = Flag { long: "cpus", value: "CPUS", takes: Takes::One, help: "the CPU limit (1.5 = one and a half CPUs); empty = unchanged" };
const MEMORY: Flag = Flag { long: "memory", value: "MEMORY", takes: Takes::One, help: "the memory limit, with its unit (512MiB, 2GiB); empty = unchanged" };
const VOLUME: Flag = Flag { long: "volume", value: "VOLUME", takes: Takes::Many, help: "a mount: <volume-or-path>:<path-inside>[:ro]; repeatable" };
const NETWORK: Flag = Flag { long: "network", value: "NETWORK", takes: Takes::Many, help: "a network the container joins; repeatable; none = the engine's default network" };
const PUBLISH: Flag = Flag { long: "publish", value: "PUBLISH", takes: Takes::Many, help: "a published port: [<host-address>:]<host-port>:<container-port>[/tcp|udp]; repeatable" };
const ENV: Flag = Flag { long: "env", value: "ENV", takes: Takes::Many, help: "an environment variable K=V (a secret by reference, never its value); repeatable" };
const LABEL: Flag = Flag { long: "label", value: "LABEL", takes: Takes::Many, help: "a label k=v (env=prod, owner=team-a); repeatable" };
const SECRET: Flag = Flag { long: "secret", value: "CONTAINER_SECRET", takes: Takes::Many, help: "a secret of the engine: <name> (the file /run/secrets/<name>) or <name>=<VARIABLE>; repeatable" };
const RESTART: Flag = Flag { long: "restart", value: "CONTAINER_RESTART", takes: Takes::One, help: "when the engine starts it again: no, always, unless-stopped, on-failure or on-failure:<times>; empty = no, or unchanged" };
const HEALTH_CMD: Flag = Flag { long: "health-cmd", value: "HEALTH_CMD", takes: Takes::One, help: "the health check: a command run inside, 0 = healthy; none = no check; empty = the image's, or unchanged" };
const HEALTH_INTERVAL: Flag = Flag { long: "health-interval", value: "HEALTH_INTERVAL", takes: Takes::One, help: "how often it is checked — 30s, 1m; a bare number = seconds; empty = 30s, or unchanged" };
const HEALTH_RETRIES: Flag = Flag { long: "health-retries", value: "HEALTH_RETRIES", takes: Takes::One, help: "how many failed checks make it unhealthy; empty = 3, or unchanged" };
const IMAGE_NEXT: Flag = Flag { long: "image", value: "IMAGE_NEXT", takes: Takes::One, help: "the image it is made from now on — a reference (docker.io/library/nginx:1.28) or an image id; pulled first when the engine lacks it, verified by its digest; empty = the one it has" };
const IMAGES_NEXT: Flag = Flag { long: "image", value: "IMAGE_NEXT", takes: Takes::Many, help: "a container's next image: <container>=<reference>; repeatable" };
const IMAGES_WORKLOAD: Flag = Flag { long: "image", value: "IMAGE_NEXT", takes: Takes::Many, help: "the next image: <reference> (a workload of one container) or <container>=<reference>; repeatable" };
const REVISION: Flag = Flag { long: "revision", value: "WORKLOAD_REVISION", takes: Takes::One, help: "the revision it returns to (a number); empty = the one before" };
const PULL_STACK: Flag = Flag { long: "pull", value: "PULL", takes: Takes::Switch, help: "also pull the newer images of the references it holds already" };
const STACK_NAME: Flag = Flag { long: "name", value: "STACK_NAME", takes: Takes::One, help: "the stack's name; empty = the one its file says, else its directory's or its file's" };
const PULL: Flag = Flag { long: "pull", value: "PULL", takes: Takes::Switch, help: "pull the image it has again and take the newer one" };
const PUBLISH_NEXT: Flag = Flag { long: "publish", value: "PUBLISH", takes: Takes::Many, help: "the published ports instead of the ones it has: [<host-address>:]<host-port>:<container-port>[/tcp|udp]; repeatable; none = none" };
const VOLUME_NEXT: Flag = Flag { long: "volume", value: "VOLUME", takes: Takes::Many, help: "the mounts instead of the ones it has: <volume-or-path>:<path-inside>[:ro]; repeatable; none = none" };
const NETWORK_NEXT: Flag = Flag { long: "network", value: "NETWORK", takes: Takes::Many, help: "the networks instead of the ones it has; repeatable; none = the engine's default network" };
const SECRET_NEXT: Flag = Flag { long: "secret", value: "CONTAINER_SECRET", takes: Takes::Many, help: "the secrets instead of the ones it has: <name> (the file /run/secrets/<name>) or <name>=<VARIABLE>; repeatable; none = none" };
const ENV_NEXT: Flag = Flag { long: "env", value: "ENV", takes: Takes::Many, help: "an environment variable set (K=V) or taken out (K-); a secret by reference, never its value; repeatable" };
const LABEL_NEXT: Flag = Flag { long: "label", value: "LABEL", takes: Takes::Many, help: "a label set (k=v) or taken out (k-); repeatable" };
const HEALTHY_IN: Flag = Flag { long: "timeout", value: "TIMEOUT", takes: Takes::Default("2m"), help: "how long the new one has to run and become healthy before the former one is put back — 30s, 2m; a bare number = seconds (default 2m)" };
const IN_POD: Flag = Flag { long: "pod", value: "POD", takes: Takes::One, help: "the pod the container joins — its name on the container's engine; empty = none" };
const FORCE: Flag = Flag { long: "force", value: "FORCE", takes: Takes::Switch, help: "also a running one (stopped first; on env=prod with an approval)" };
const FORCE_IMAGE: Flag = Flag { long: "force", value: "FORCE", takes: Takes::Switch, help: "also an image containers are made from (they are deleted with it)" };
const FOLLOW: Flag = Flag { long: "follow", value: "FOLLOW", takes: Takes::Switch, help: "keep printing as it comes, until stopped" };
const TAIL: Flag = Flag { long: "tail", value: "TAIL", takes: Takes::Default("200"), help: "the last this many lines (0 = the whole log; default 200)" };
const MOVE_HOST: Flag = Flag { long: "host", value: "HOST", takes: Takes::Must, help: "the host it moves to — host:<name>: the same engine of that node of the estate, else that host's registered Podman engine; or the engine's endpoint URI there (podman://kvm2)" };
const COPY_STORAGE: Flag = Flag { long: "copy-storage", value: "COPY_STORAGE", takes: Takes::Switch, help: "copy its volumes of this host's disk, and an image no registry has, with the move; without it such a move is refused" };
const DISCARD_CHANGES: Flag = Flag { long: "discard-changes", value: "DISCARD_CHANGES", takes: Takes::Switch, help: "what it wrote into its own layer may go (a move takes its volumes along, never its layer); without it such a move is refused, naming the paths" };
const MOVE_TIMEOUT: Flag = Flag { long: "timeout", value: "TIMEOUT", takes: Takes::Default("2m"), help: "how long it has to run and become healthy on the other host before it is taken back and started here again — 30s, 2m; a bare number = seconds (default 2m)" };
const MOVE_ID: Flag = Flag { long: "move", value: "MOVE", takes: Takes::Must, help: "the move — the name the node it comes from gave it (its files in the estate store, vcft/moves/<name>)" };
const MOVE_STEP: Flag = Flag { long: "step", value: "STEP", takes: Takes::Must, help: "check (changes nothing) · make · start · undo" };
const MOVE_LONG: &str = "docs/md/migration.md. It is made on the other host from its definition (its image by digest, its settings, networks and volumes), stopped here, started there, and removed here once it runs (and is healthy) there; its processes start anew — its memory and open connections are not carried. Every reason against the move is named before anything changes; what fails on the way takes back what was made there and starts it here again. --dry-run true ends after the checks of both hosts.";
const TIMEOUT: Flag = Flag { long: "timeout", value: "TIMEOUT", takes: Takes::Default("10s"), help: "how long the container's processes have to end after SIGTERM before they are killed — 10s, 1m; a bare number = seconds (default 10s)" };
const SIGNAL: Flag = Flag { long: "signal", value: "SIGNAL", takes: Takes::Default("KILL"), help: "the signal sent (KILL, TERM, HUP, INT, USR1 …; default KILL)" };
const EXEC_COMMAND: Flag = Flag { long: "command", value: "COMMAND", takes: Takes::One, help: "the command run inside, as a shell line; empty = a shell (bash where the image has it, else sh)" };
const EXEC_TTY: Flag = Flag { long: "tty", value: "TTY", takes: Takes::One, help: "true = an interactive terminal (the console's session); false = the command's output; empty = a terminal when stdin is one" };
const COMMIT_NAME: Flag = Flag { long: "name", value: "NAME", takes: Takes::One, help: "the image made — a reference; empty = localhost/vcft/<container>:<time>" };
const NEW_NAME: Flag = Flag { long: "name", value: "NAME", takes: Takes::Must, help: "the image's other name — a reference (localhost/web:1.2, quay.io/team/web:1.2)" };
const PUSH_TO: Flag = Flag { long: "name", value: "NAME", takes: Takes::One, help: "where it is pushed — a reference in a registry; empty = the image's own name" };
const SNAPSHOT_NAME: Flag = Flag { long: "name", value: "NAME", takes: Takes::Must, help: "the name of the snapshot (unique per container)" };
const SNAPSHOT_KIND: Flag = Flag { long: "snapshot-kind", value: "SNAPSHOT_KIND", takes: Takes::Default("commit"), help: "commit = the container's filesystem as an image (any engine), or the engine's own snapshot of a system container (Incus, LXD, Proxmox VE); checkpoint = its whole running state through CRIU (a rootful engine)" };
const LEAVE_RUNNING: Flag = Flag { long: "leave-running", value: "LEAVE_RUNNING", takes: Takes::Default("true"), help: "a checkpoint leaves the container running (true) or stops it (false)" };
const RETENTION: Flag = Flag { long: "retention", value: "RETENTION", takes: Takes::One, help: "how long the snapshot is kept (7d, 12h); empty = until deleted" };
const CONVERTED_OUT: Flag = Flag { long: "archive", value: "ARCHIVE", takes: Takes::One, help: "the file written (a .sif or .sqsh of this host); empty = $AO_DATA/vcft/exports/<name>-<time>.sif | .sqsh" };
const ARCHIVE_OUT: Flag = Flag { long: "archive", value: "ARCHIVE", takes: Takes::One, help: "the archive written (a .tar of this host); empty = $AO_DATA/vcft/exports/<name>-<time>.tar" };
const ALL_IMAGES: Flag = Flag { long: "all", value: "ALL", takes: Takes::Switch, help: "every image no container uses, not only the untagged ones (a snapshot's image never)" };
const FILE: Flag = Flag { long: "file", value: "FILE", takes: Takes::One, help: "the Containerfile, relative to the context; empty = Containerfile, else Dockerfile" };
const BUILD_ARG: Flag = Flag { long: "build-arg", value: "BUILD_ARG", takes: Takes::Many, help: "a build argument K=V; repeatable" };
const SUBNET: Flag = Flag { long: "subnet", value: "SUBNET", takes: Takes::One, help: "the network's subnet in CIDR (10.89.7.0/24); empty = the engine's choice" };
const INTERNAL: Flag = Flag { long: "internal", value: "INTERNAL", takes: Takes::Switch, help: "a network with no route out of the host" };
const ENGINE_NAME: Flag = Flag { long: "name", value: "NAME", takes: Takes::One, help: "a short name for the engine (empty = its host, or user / system)" };
const PLATFORM_MUST: Flag = Flag { long: "platform", value: "PLATFORM", takes: Takes::Must, help: "the platform — its endpoint URI (podman:///user, docker:///system, docker://h1:2376, docker+ssh://app@h1, proxmox://pve1:8006)" };
const PLATFORM_NAME: Flag = Flag { long: "name", value: "NAME", takes: Takes::One, help: "a short name for the platform (empty = its host, or user / system)" };
const PLATFORM_CREDENTIALS: Flag = Flag { long: "credentials", value: "PLATFORM_CREDENTIALS", takes: Takes::One, help: "a file of the platform's credentials (KEY=value lines, mode 0600 — Docker Engine: URL, CA_FILE, CERT_FILE, KEY_FILE, INSECURE, SSH_DIAL; Proxmox LXC: URL, USER, PASSWORD, TOKEN_ID, TOKEN, CA_FILE, INSECURE) — vcft checks them and writes them to $AO_HOME/config/vcft/credentials/<platform>.env (0600), the TLS files copied beside it; on a registered platform they replace its credentials; empty = none given (Podman, a Docker socket of this node, or credentials already there)" };
const NODE_FILTER: Flag = Flag { long: "node", value: "NODE", takes: Takes::One, help: "keep the containers that run on this node (the NODE column: an AO node, a Kubernetes or Proxmox node, an engine's host); empty = every node" };
const CLASS_FILTER: Flag = Flag { long: "class", value: "CONTAINER_CLASS_FILTER", takes: Takes::One, help: "keep the containers of this class: infra · service · lab · test; none = the containers without a class; empty = every container" };
const ENGINE_FILTER: Flag = Flag { long: "engine", value: "ENGINE_FILTER", takes: Takes::One, help: "keep the containers of this engine — its endpoint URI or its short name (ao02-system, kubevirt-lab); empty = every engine" };
const STATE_FILTER: Flag = Flag { long: "state", value: "STATE_FILTER", takes: Takes::One, help: "keep the containers in this state (running, exited, paused, created …); stopped = every state but running and paused; empty = every state" };
const OWNER_FILTER: Flag = Flag { long: "owner", value: "OWNER_FILTER", takes: Takes::One, help: "keep the containers of this owner (the lab's owner, else the AO family that owns it — ao.owner); none = the containers without one; empty = every container" };
const CONTAINER_CLASS: Flag = Flag { long: "class", value: "CONTAINER_CLASS", takes: Takes::One, help: "the class of the platform's containers — infra · service · lab · test (the label class=<class>; a container's own label wins); empty = none given" };
const REACH: Flag = Flag { long: "reach", value: "REACH", takes: Takes::One, help: "the one node of the estate that reaches the platform (a lab on that node's loopback or its internal address) — commands about it are handed to that node; empty = every node reaches it" };
const FROM_NODE: Flag = Flag { long: "node", value: "NODE", takes: Takes::One, help: "the node whose own registry is imported — the node the command runs on; empty = this node" };
const CORRELATED: Flag = Flag { long: "correlated", value: "CORRELATED", takes: Takes::Switch, help: "true = the troubles of the record, each one correlated event: what failed, was lost or happened unasked on a container or its engine within the rules' window is one row with its count, first and last seen, its root and its symptoms; false (default) = the events themselves" };
const DEDUP: Flag = Flag { long: "dedup", value: "DEDUP", takes: Takes::Switch, help: "true = repeated events (the same source, command, target and outcome) are one row with their count, first and last time; false (default) = every event" };
const LIMIT: Flag = Flag { long: "limit", value: "LIMIT", takes: Takes::One, help: "at most this many events, the newest first; empty = 100" };
const RT_BINARY: Flag = Flag { long: "binary", value: "BINARY", takes: Takes::Must, help: "the absolute path of the runtime's binary on this host (/usr/bin/kata-runtime, /usr/local/bin/runsc)" };
const RT_NAME: Flag = Flag { long: "name", value: "NAME", takes: Takes::Must, help: "the name of the runtime class" };
const KEY: Flag = Flag { long: "key", value: "KEY_REF", takes: Takes::Must, help: "the private key, by reference (file:/path, safe://…, env:NAME), never the key itself: ECDSA P-256 in PEM (PKCS #8)" };
const KEY_PUBLIC: Flag = Flag { long: "key", value: "KEY_REF", takes: Takes::One, help: "the public key: a PEM file of this host; empty = the keys of the image's rule" };
const KEYS_RULE: Flag = Flag { long: "key", value: "KEY_REF", takes: Takes::Many, help: "a public key: a PEM file of this host, kept in the rule; repeatable, a signature by one of them is enough; none = no signature counts" };
const RULE_SOURCE: Flag = Flag { long: "image", value: "IMAGE", takes: Takes::Must, help: "the images the rule is for: a registry (quay.io), a repository (docker.io/library), one image (docker.io/library/nginx), or * = every one" };
const UNSIGNED: Flag = Flag { long: "unsigned", value: "UNSIGNED_IMAGE", takes: Takes::Default("refuse"), help: "what happens with an image that is not signed with a key of the rule: refuse = it does not start · warn = it starts and the warning is recorded · allow = nothing is checked (default refuse)" };
const VULNERABLE: Flag = Flag { long: "vulnerable", value: "VULNERABLE_IMAGE", takes: Takes::Default("allow"), help: "what happens with an image that is not scanned or has a known vulnerability from --severity on: refuse = it does not start · warn = it starts and the warning is recorded · allow = nothing is checked (default allow)" };
const SEVERITY: Flag = Flag { long: "severity", value: "VULNERABILITY_SEVERITY", takes: Takes::Default("critical"), help: "from which severity on a vulnerability counts: critical · high · medium · low (default critical)" };
const SCAN_AGE: Flag = Flag { long: "scan-age", value: "SCAN_AGE", takes: Takes::Default("7d"), help: "how old the vulnerability database of the image's scan may be (default 7d)" };
const CHAIN_WRITTEN: Flag = Flag { long: "target", value: "TARGET", takes: Takes::One, help: "the prot chain the backup writes (a local directory); empty = one chain per object under prot's chains, $AO_DATA/prot/chains/container/<name>" };
/// restore …: the prot endpoint pair stays (--source the chain read, --target what is restored)
const RESTORED_CONTAINER: Flag = Flag { long: "target", value: "TARGET", takes: Takes::Must, help: "the container — <engine-uri>/<name> (podman:///user/web, podman://h1/web), or its name on the default engine" };
const RESTORED_VOLUME: Flag = Flag { long: "target", value: "TARGET", takes: Takes::Must, help: "the volume — <engine-uri>/volume/<name> (podman:///user/volume/data), or its name on the default engine" };
const RESTORED_POD: Flag = Flag { long: "target", value: "TARGET", takes: Takes::Must, help: "the pod — <engine-uri>/pod/<name> (podman:///user/pod/web), or its name on the default engine" };
const CHAIN_READ: Flag = Flag { long: "source", value: "SOURCE", takes: Takes::One, help: "the prot chain the restore reads (a local directory); empty = the object's chain under prot's chains, $AO_DATA/prot/chains/container/<name>" };
const CONTAINER_BACKED_UP: Flag = Flag { long: "source", value: "SOURCE", takes: Takes::Must, help: "the container backed up — <engine-uri>/<name> (podman:///user/web, podman://h1/web), or its name on the default engine" };
const VOLUME_BACKED_UP: Flag = Flag { long: "source", value: "SOURCE", takes: Takes::Must, help: "the volume backed up — <engine-uri>/volume/<name> (podman:///user/volume/data), or its name on the default engine" };
const POD_BACKED_UP: Flag = Flag { long: "source", value: "SOURCE", takes: Takes::Must, help: "the pod backed up — <engine-uri>/pod/<name> (podman:///user/pod/web), or its name on the default engine" };
const CONSISTENCY: Flag = Flag { long: "consistency", value: "CONSISTENCY", takes: Takes::Default("auto"), help: "auto (every container that uses the volumes is paused while they are read) · stop (stopped, then started: what its program writes at its end is in it) · crash (taken as it runs)" };
const BACKUP_TESTED: Flag = Flag { long: "target", value: "TARGET", takes: Takes::Must, help: "the container, volume or pod whose backup is tested — its endpoint URI, or a container's name on the default engine" };
const RESTORE_CHECK: Flag = Flag { long: "restore-check", value: "RESTORE_CHECK", takes: Takes::One, help: "a shell command run in the restored container; it must end with 0; empty = the container must run, and be healthy where it has a health check" };
const PACKAGE_ID: Flag = Flag { long: "package-id", value: "PACKAGE_ID", takes: Takes::One, help: "the recovery point — a package of the chain; empty = the newest" };

/// THE FLAGS WHOSE VALUE IS A FILESYSTEM PATH (a file or directory of this
/// host; a URI is no path and passes): typed `path` in the spec, judged by
/// the router's PATH VALUES rule — absolute, or resolved once at a shell.
/// The other `--source` / `--target` flags name objects by URI or name.
pub(crate) const PATH_VALUED: &[Flag] = &[SOURCE_DIR, SOURCE_ARCHIVE, SOURCE_STACK, ARCHIVE_OUT, CHAIN_WRITTEN, CHAIN_READ];

/// THE OBJECT OF A COMMAND: the flag that names what the command acts on, by
/// its own word (--container, --engine, --pod, --image, --volume, --network,
/// --stack, --workload, --platform, --registry, --repository, --node). A
/// command of several objects takes one of them (where one is a must).
pub(crate) const OBJECTS: &[Flag] = &[CONTAINER, ENGINE, ENGINE_MUST, WORKLOAD, WORKLOAD_OR_ITS_POD, SERVICE, PLATFORMS_K8S, SWARMS, NODES_OF, PLATFORM_MUST, SWARM_NODE, POD, IMAGE_OBJ, IMAGE_TARGET, BUILD_TARGET, RULE_SOURCE, VOLUME_OBJ, NETWORK_OBJ, SNAPSHOTS_OF, REGISTRY_ONE, REPOSITORY_ONE, STACK_OBJ, ENGINES, PLATFORM_OF_LIST, EVENTS_OF_CONTAINER, EVENTS_OF_POD, EVENTS_OF_STACK, EVENTS_OF_ENGINE, BACKUP_OF_CONTAINER, BACKUP_OF_VOLUME, BACKUP_OF_POD, FAILOVER_TARGET_CONTAINER, FAILOVER_TARGET_POD, FAILOVER_TARGET_STACK, SOFTWARE_OF_CONTAINER, SOFTWARE_OF_IMAGE];

/// Is `f` one of [`OBJECTS`]?
pub(crate) fn is_object(f: &Flag) -> bool {
    OBJECTS.iter().any(|p| p.long == f.long && p.value == f.value && p.help == f.help)
}

/// Is `f` one of [`PATH_VALUED`]?
pub(crate) fn is_path_valued(f: &Flag) -> bool {
    PATH_VALUED.iter().any(|p| p.long == f.long && p.value == f.value && p.help == f.help)
}

const CT_USER: Flag = Flag { long: "user", value: "CONTAINER_USER", takes: Takes::One, help: "the user its process runs as: <user>[:<group>], a name or a number (1000:1000); empty = the image's" };
const WORKDIR: Flag = Flag { long: "workdir", value: "WORKDIR", takes: Takes::One, help: "its working directory, an absolute path in the container; empty = the image's" };
const CT_HOSTNAME: Flag = Flag { long: "hostname", value: "CONTAINER_HOSTNAME", takes: Takes::One, help: "its host name; empty = the engine's (its id)" };
const DNS: Flag = Flag { long: "dns", value: "DNS_SERVER", takes: Takes::Many, help: "a name server's address it asks (192.0.2.53), or none; repeatable; empty = the engine's" };
const DNS_SEARCH: Flag = Flag { long: "dns-search", value: "DNS_SEARCH", takes: Takes::Many, help: "a domain its short names are looked up in; repeatable; empty = the engine's" };
const CT_CPU_PIN: Flag = Flag { long: "cpu-pin", value: "CPU_PIN", takes: Takes::One, help: "the host CPUs it runs on: 0-3,8; empty = any" };
const CPU_WEIGHT: Flag = Flag { long: "cpu-weight", value: "CPU_WEIGHT", takes: Takes::One, help: "its share when the host's CPUs are busy: low, normal, high, or a weight 2 to 262144 (normal 1024); empty = normal" };
const CT_MEMORY_RESERVE: Flag = Flag { long: "memory-reserve", value: "CONTAINER_MEMORY_RESERVE", takes: Takes::One, help: "the memory it keeps when the host runs short (512MiB), below --memory; empty = none" };
const SWAP: Flag = Flag { long: "swap", value: "SWAP", takes: Takes::One, help: "its memory and swap together (2GiB), with --memory; none = no limit; empty = twice --memory" };
const PIDS_LIMIT: Flag = Flag { long: "pids-limit", value: "PIDS_LIMIT", takes: Takes::One, help: "the most processes it may have; none = no limit; empty = the engine's (2048)" };
const READ_ONLY: Flag = Flag { long: "read-only", value: "CONTAINER_READ_ONLY", takes: Takes::One, help: "on: its root file system read-only (its volumes stay writable); off; empty = off" };
const CT_DEVICE: Flag = Flag { long: "device", value: "CONTAINER_DEVICE", takes: Takes::Many, help: "a device of the host: /dev/<file>[:/dev/<in the container>][:rwm], or a CDI device vendor/class=name; repeatable" };
const GPU: Flag = Flag { long: "gpu", value: "GPU", takes: Takes::Many, help: "a GPU of the host: all, an index (0) — NVIDIA's through its CDI specification — or a CDI device (amd.com/gpu=0); repeatable" };
const CAP_ADD: Flag = Flag { long: "cap-add", value: "CAP_ADD", takes: Takes::Many, help: "a Linux capability it gets beyond the engine's set (NET_BIND_SERVICE); ALL is refused; repeatable" };
const CAP_DROP: Flag = Flag { long: "cap-drop", value: "CAP_DROP", takes: Takes::Many, help: "a Linux capability taken from it (ALL: every one, then --cap-add the few it needs); repeatable" };
const SECURITY_OPT: Flag = Flag { long: "security-opt", value: "SECURITY_OPT", takes: Takes::Many, help: "a security setting: no-new-privileges, seccomp=<profile>, apparmor=<profile>, label=type:…; unconfined is refused; repeatable" };
const LOG_DRIVER: Flag = Flag { long: "log-driver", value: "LOG_DRIVER", takes: Takes::One, help: "where its output goes: k8s-file, journald, json-file, passthrough or none; empty = the engine's" };
const LOG_OPT: Flag = Flag { long: "log-opt", value: "LOG_OPT", takes: Takes::Many, help: "a logging setting: max-size=<size>, path=<file>, tag=<text>; repeatable" };
const STOP_SIGNAL: Flag = Flag { long: "stop-signal", value: "STOP_SIGNAL", takes: Takes::One, help: "the signal that asks it to stop (SIGTERM, SIGINT …); empty = the image's, else SIGTERM" };
const STOP_TIMEOUT: Flag = Flag { long: "stop-timeout", value: "STOP_TIMEOUT", takes: Takes::One, help: "how long a stop waits before it kills it: 30s, 1m; empty = 10s" };
const CT_CREATE: &[Flag] = &[CONTAINER, IMAGE, COMMAND, ARGS, TTY, RUNTIME, CPUS_CREATE, MEMORY_CREATE, VOLUME, NETWORK, PUBLISH, ENV, SECRET, LABEL, RESTART, HEALTH_CMD, HEALTH_INTERVAL, HEALTH_RETRIES, IN_POD, CT_USER, WORKDIR, CT_HOSTNAME, DNS, DNS_SEARCH, CT_CPU_PIN, CPU_WEIGHT, CT_MEMORY_RESERVE, SWAP, PIDS_LIMIT, READ_ONLY, CT_DEVICE, GPU, CAP_ADD, CAP_DROP, SECURITY_OPT, LOG_DRIVER, LOG_OPT, STOP_SIGNAL, STOP_TIMEOUT, DRY_RUN, OUTPUT];
const CT_UPDATE: &[Flag] = &[CONTAINER, IMAGE_NEXT, PULL, CPUS, MEMORY, VOLUME_NEXT, NETWORK_NEXT, PUBLISH_NEXT, ENV_NEXT, SECRET_NEXT, LABEL_NEXT, RESTART, HEALTH_CMD, HEALTH_INTERVAL, HEALTH_RETRIES, HEALTHY_IN, DRY_RUN, OUTPUT];
const CT_ONE: &[Flag] = &[CONTAINER, OUTPUT];
/// a container's files, read only: the directory listed, the file shown or copied out
const FILES_PATH: Flag = Flag { long: "path", value: "CONTAINER_PATH", takes: Takes::Default("/"), help: "the directory in the container, absolute (default /): its entries — name, kind, size, mode, owner, changed" };
const FILE_PATH: Flag = Flag { long: "path", value: "CONTAINER_PATH", takes: Takes::Must, help: "the file in the container, absolute (/etc/os-release)" };
const COPY_TO: Flag = Flag { long: "file", value: "LOCAL_FILE", takes: Takes::One, help: "a file of this host the container's file is copied to (made new, mode 0600; at most 1 GiB); empty = the file is shown (text, at most 1 MiB)" };
const CT_ACT: &[Flag] = &[CONTAINER, DRY_RUN, OUTPUT];
const SNAPSHOT_ACT: &[Flag] = &[CONTAINER, SNAPSHOT_NAME, DRY_RUN, OUTPUT];

// VERB FIRST, THE OBJECT AFTER IT (the fleet's command naming, user-ruled
// 2026-11-17): `aoex vcft start container`, `aoex vcft list images`, `aoex
// vcft revert snapshot`. The other order (`container start`, `image list`)
// is the same command (the two syntax orders, ao-clap
// `command_spec::syntax_order`); the released forms whose words changed
// (`engine check`, `registry catalog` …) are read for one version
// ([`RENAMES`]).

const fn of(name: &'static str, about: &'static str, long: &'static str, phase: u8, flags: &'static [Flag]) -> Cmd {
    Cmd { name, about, long, phase, flags, subs: &[] }
}

const LIST_SUBS: &[Cmd] = &[
    of("containers", "List the containers of the estate in one table: node, engine, container, image and digest, state, uptime, ports, CPU and memory, pod or workload, class, owner, labels", "Every container of every platform (or of the one --platform names), running or not, live from its engine — in an estate the platforms of every node, each node's own Podman (podman+node://<node>/system, the daemons' account's podman+node://<node>/user?account=<account>) asked on that node; a platform that is not reached is named with the reason, never left out silently. The limits are read in one inspect per engine, what a running container uses in one stats call (vcft.containers.usage). --label k=v keeps the containers that carry the label; --node, --class, --engine, --state and --owner keep the rows of their column. A container's class is its label class=, else its platform's, else lab for a lab container, else what its name or image is recognised as (estm.class.<class>.match). A container labelled ao.owner belongs to an AO family and is shown with its owner.", 0, &[PLATFORM_OF_LIST, LABEL, NODE_FILTER, CLASS_FILTER, ENGINE_FILTER, STATE_FILTER, OWNER_FILTER, OUTPUT]),
    of("pods", "List the pods of the registered engines", "", 0, &[ENGINES, OUTPUT]),
    of("workloads", "List the workloads of the orchestrators: a Kubernetes platform's Deployments, StatefulSets and DaemonSets, a Docker Swarm's services, a Nomad cluster's jobs by group; their replicas wanted and ready, their images", "", 0, &[PLATFORMS_K8S, OUTPUT]),
    of("nodes", "List the nodes of the Docker Swarms and the Nomad clusters: role, availability, state, the containers that run on them", "", 0, &[NODES_OF, OUTPUT]),
    of("secrets", "List the names of the Docker Swarms' secrets", "Their names, their stack and when they were made; a secret's content is never read.", 0, &[SWARMS, OUTPUT]),
    of("configs", "List the names of the Docker Swarms' configs", "Their names, their stack and when they were made; a config's content is not shown.", 0, &[SWARMS, OUTPUT]),
    of("images", "List the images of the registered engines", "", 0, &[ENGINES, OUTPUT]),
    of("scans", "List the scanned images: how many known vulnerabilities, and the date of the database", "docs/md/image-scans.md", 0, &[OUTPUT]),
    of("image-rules", "List the image rules: what an image must have before a container starts from it", "docs/md/image-rules.md. No rule: every image starts.", 0, &[OUTPUT]),
    of("base-images", "List the catalogue of official base images (ubuntu, debian, alpine, fedora, rockylinux, almalinux, opensuse)", "Each with its registry reference and whether the engine holds it. `create image --source base:<name>` pulls one, verified by the digest its registry's index names.", 0, &[ENGINE, OUTPUT]),
    of("volumes", "List the volumes of the registered engines", "", 0, &[ENGINES, OUTPUT]),
    of("networks", "List the networks of the registered engines", "", 0, &[ENGINES, OUTPUT]),
    of("platforms", "List the platforms — the container engines under management — and every provider vcft offers", "The registered platforms (`add platform`), each with its provider, whether its client is built, its transport and whether credentials are stored (never their values) — and the whole provider table: every container engine vcft knows, built or with the phase that builds its client.", 0, &[OUTPUT]),
    of("engines", "List the engines vcft manages and the state of each", "The registered engines (`add engine`) — the caller's own Podman when none is registered — each with its provider and the state from a cheap probe: running, stopped, not installed, unknown, or not built for a provider whose client is a later phase.", 0, &[OUTPUT]),
    of("snapshots", "List a container's snapshots (commit and checkpoint), with their owner", "", 0, &[SNAPSHOTS_OF, OUTPUT]),
    of("files", "List a directory of a container, read only: its entries' names, kinds, sizes, modes, owners and times", "Copied out of the container by its engine (podman cp / docker cp <container>:<path> -, a tar stream read here) — nothing runs in the container, no exec, no attach. It asks for the permission operate, as a console in the container does: a container's files hold its passwords and keys. A container stopped or running alike. The listing stops after 64 MiB of the container's files and says so — name a deeper directory. Podman and Docker; a Kubernetes container's files are copied through exec, so they are not offered there.", 0, &[CONTAINER, FILES_PATH, OUTPUT]),
    of("software", "List the software of a container or an image as it was last read: its operating system, its application, its packages, each with where its version was read", "`detect software` reads it. A container that was not read itself shows what its image has.", 0, &[SOFTWARE_OF_CONTAINER, SOFTWARE_OF_IMAGE, OUTPUT]),
    of("events", "List vcft's own events: every change it made or refused, every console session, who asked, how it ended", "The append-only record of vcft's operations ($AO_DATA/vcft/events.jsonl). No event is ever changed or deleted. --correlated true shows the troubles instead, correlated by the fleet's correlator: the rules are the file the setting vcft.events.correlation names, else $AO_HOME/config/vcft/correlation.yaml, else the shipped ones (what failed, was lost or happened unasked on an asset within 10 minutes; the same refusal of the same call); a container depends on its engine, so a lost engine and its containers' unexpected ends are one correlated event with the engine as its root.", 0, &[EVENTS_OF_CONTAINER, EVENTS_OF_POD, EVENTS_OF_STACK, EVENTS_OF_ENGINE, LIMIT, DEDUP, CORRELATED, OUTPUT]),
    of("backups", "List the backups prot holds of the containers, volumes and pods", "docs/md/backups.md", 0, &[BACKUP_OF_CONTAINER, BACKUP_OF_VOLUME, BACKUP_OF_POD, OUTPUT]),
    of("stacks", "List the stacks an engine runs (compose projects, quadlet units, kube plays)", "Those vcft brought up, with their definition in force, and those others made: compose projects and systemd units, by their labels.", 0, &[ENGINES, OUTPUT]),
    of("failovers", "List the containers, pods and stacks that are started on another host when their host fails, with their host and state", "docs/md/failover.md. States: running, off, starting, recovering (its check has not answered yet), pending (it waits for a host with room), unfenced (its host failed and is not confirmed fenced: nothing is started). FROM and WHY say where it ran before its last failover and why it moved.", 0, &[OUTPUT]),
    of("registries", "List the registries vcft knows", "Each with its short name and where its login is (a safe:// reference, or the engine's own login) — never a login. No registry is asked.", 0, &[OUTPUT]),
    of("repositories", "The repositories a registry holds", "The registry's catalogue (GET /v2/_catalog), page by page up to --limit. A registry may keep its catalogue to itself (Docker Hub, Quay, GHCR do): its refusal is the answer. The registry need not be registered.", 0, &[REGISTRY_ONE, REGISTRY_LIMIT, OUTPUT]),
    of("tags", "The tags of one repository", "GET /v2/<repository>/tags/list, page by page up to --limit. The registry need not be registered: the engine's own login is used where it has one.", 0, &[REPOSITORY_ONE, REGISTRY_LIMIT, OUTPUT]),
    of("runtimes", "List the runtime classes of an engine (crun, runc, kata, runsc, youki, wasm …)", "The OCI runtimes a container of a Podman engine of this host can be created with (create container --runtime <name>): Podman's own classes whose binary is installed, and every class the engine's containers.conf files name. Each with its binary, how it isolates, whether it is the engine's default, and the file that names it. Another host's engine keeps its classes in that host's files: it is left out of the list of every engine, and refused by name.", 0, &[ENGINES, OUTPUT]),
];

const SHOW_SUBS: &[Cmd] = &[
    of("container", "One container: its image, state, command, limits, mounts, ports, networks, labels and owner", "", 0, CT_ONE),
    of("pod", "One pod: its containers, its network, its state", "", 0, &[POD, OUTPUT]),
    of("image", "One image: its digest, size, layers, labels, history, the containers made from it", "", 0, &[IMAGE_OBJ, OUTPUT]),
    of("volume", "One volume: its driver, its mount point, the containers that mount it", "", 0, &[VOLUME_OBJ, OUTPUT]),
    of("network", "One network: its driver, subnet and the containers on it", "", 0, &[NETWORK_OBJ, OUTPUT]),
    of("engine", "One engine: its provider, its connection, its version, rootful or rootless, its store", "", 0, &[ENGINE, OUTPUT]),
    of("snapshot", "One snapshot: its kind, when, what it holds, its owner and retention", "", 0, &[CONTAINER, SNAPSHOT_NAME, OUTPUT]),
    of("file", "Show one file of a container, read only — or copy it out to a file of this host", "Copied out by the container's engine (podman cp / docker cp <container>:<path> -) — nothing runs in the container, no exec: the way to read a configuration or a log file. Text up to 1 MiB is shown; --file copies any file up to 1 GiB to a new file of this host (mode 0600). A directory is listed with `list files`; a link says where it points. Podman and Docker; not a Kubernetes container (its files are copied through exec).", 0, &[CONTAINER, FILE_PATH, COPY_TO, OUTPUT]),
    of("stack", "One stack: its file, its containers, their state, the former definition it can return to", "", 0, &[STACK_OBJ, OUTPUT]),
    of("registry", "One registry: its address, its connection, its kind (Harbor, Quay, else the distribution API)", "What vcft keeps of it (name, where its login is) and what it answers now: whether it is reached, over HTTPS or plain HTTP (a registry on this host only), how it wants to be asked (none, basic, token), whether the login is taken, and what it is — Harbor and Quay say so; every other registry is the distribution API and nothing more is known. Exit 1 where it is not reached.", 0, &[REGISTRY_ONE, OUTPUT]),
    of("runtime", "One runtime class: its binary, its isolation, its checks", "The checks: the binary is there, it may be run, it answers --version.", 0, &[ENGINE, RT_NAME, OUTPUT]),
    of("scan", "The last scan of an image: its known vulnerabilities and the database's date", "", 0, &[IMAGE_OBJ, OUTPUT]),
    of("sbom", "The packages of an image (a CycloneDX bill of materials)", "docs/md/image-scans.md. Made by Trivy, run as a container without a network.", 0, &[IMAGE_OBJ, OUTPUT]),
];

const CREATE_SUBS: &[Cmd] = &[
    of("container", "Create a container from an image, without starting it", "The container is made on the engine its --container names (<engine-uri>/<name>), stopped. --image is pulled first when the engine does not hold it, verified by its digest. With --tty true (the default) a terminal and stdin are kept open, so a shell image (ubuntu) keeps running once started and the console has a shell to join. --cpus 1 and --memory 1GiB unless given. What it is like beyond that, as podman takes it: --user, --workdir, --hostname, --dns, --dns-search; --cpu-pin, --cpu-weight, --memory-reserve, --swap, --pids-limit; --device and --gpu (the host's devices, a GPU through its CDI specification); --cap-add, --cap-drop, --read-only, --security-opt (ALL capabilities, unconfined and label=disable are refused: a privileged container by another name); --log-driver, --log-opt; --stop-signal, --stop-timeout. A value the engine does not have is refused by podman, its words said. A Podman engine's container; Docker Engine and Proxmox LXC containers are not created here.", 0, CT_CREATE),
    of("pod", "Create a pod", "", 0, &[POD, PUBLISH, LABEL, DRY_RUN, OUTPUT]),
    of("image", "Create an image: from the base-image catalogue, a registry, a Containerfile, a container or an archive", "--source says where from: base:<name> (`list base-images`), a registry reference, dir:<path>, container:<container-uri>, archive:<path>. A pull is verified by its digest (the registry's index, or the one pinned). docs/md/images.md.", 0, &[SOURCE_CREATE, IMAGE_TARGET, DIGEST, FILE, BUILD_ARG, LABEL, DRY_RUN, OUTPUT]),
    of("volume", "Create a volume", "", 0, &[VOLUME_OBJ, LABEL, DRY_RUN, OUTPUT]),
    of("network", "Create a network", "", 0, &[NETWORK_OBJ, SUBNET, INTERNAL, LABEL, DRY_RUN, OUTPUT]),
    of("snapshot", "Take a snapshot of a container: its filesystem as an image (commit) or its whole state (checkpoint, CRIU)", "commit (the default) keeps the container's own filesystem as the image localhost/vcft-snapshot/<container>:<name> — any engine, rootless too; its volumes are not part of it. checkpoint keeps the running state through CRIU as an archive under $AO_DATA/vcft/checkpoints — a rootful engine only (Podman refuses it rootless). The snapshot is recorded as the operator's, with its retention. A system container's (Incus, LXD, Proxmox VE) is its engine's own snapshot: Incus and LXD delete it themselves when its retention has passed.", 0, &[CONTAINER, SNAPSHOT_NAME, SNAPSHOT_KIND, LEAVE_RUNNING, RETENTION, DRY_RUN, OUTPUT]),
    of("image-rule", "Create an image rule: what an image must have — a signature, a scan — before a container starts from it", "docs/md/image-rules.md. The most exact rule is in force; a second rule for the same source replaces the first. Checked are the starts through vcft (run, start, restart, update, stacks, pods) on Podman and Docker. Images no rule is for start as before.", 0, &[RULE_SOURCE, KEYS_RULE, UNSIGNED, VULNERABLE, SEVERITY, SCAN_AGE, DRY_RUN, OUTPUT]),
];

const DELETE_SUBS: &[Cmd] = &[
    of("container", "Delete a container (--force true: a running one too)", "The former container an update set aside (<name>-vcft-previous) is deleted with it; its volumes and snapshots stay.", 0, &[CONTAINER, FORCE, DRY_RUN, OUTPUT]),
    of("pod", "Delete a pod and its containers", "", 0, &[POD, FORCE, DRY_RUN, OUTPUT]),
    of("workload", "Delete a service of a Docker Swarm or stop a Nomad job, with its tasks", "Its volumes, networks, secrets and configs stay. A Kubernetes workload is not deleted through vcft.", 0, &[SERVICE, DRY_RUN, OUTPUT]),
    of("image", "Delete an image from an engine", "", 0, &[IMAGE_OBJ, FORCE_IMAGE, DRY_RUN, OUTPUT]),
    of("volume", "Delete a volume (its data is lost)", "", 0, &[VOLUME_OBJ, FORCE, DRY_RUN, OUTPUT]),
    of("network", "Delete a network", "", 0, &[NETWORK_OBJ, FORCE, DRY_RUN, OUTPUT]),
    of("snapshot", "Delete a snapshot", "", 0, SNAPSHOT_ACT),
    of("stack", "Delete a stack with its volumes", "", 0, &[STACK_OBJ, FORCE, DRY_RUN, OUTPUT]),
    of("image-rule", "Delete an image rule", "", 0, &[RULE_SOURCE, DRY_RUN, OUTPUT]),
];

const fn on(name: &'static str, about: &'static str, flags: &'static [Flag]) -> Cmd {
    Cmd { name, about, long: "", phase: 0, flags, subs: &[] }
}

const COMMANDS: &[Cmd] = &[
    Cmd { name: "list", about: "List: containers, pods, workloads, nodes, secrets, configs, software, images, image-rules, scans, base-images, volumes, networks, platforms, engines, snapshots, events, backups, stacks, registries, repositories, tags, runtimes", long: "", phase: 0, flags: &[], subs: LIST_SUBS },
    Cmd { name: "show", about: "Show one: container, pod, image, volume, network, engine, snapshot, stack, registry, runtime, scan, sbom", long: "", phase: 0, flags: &[], subs: SHOW_SUBS },
    Cmd { name: "create", about: "Create: container, pod, image, volume, network, snapshot, image-rule", long: "", phase: 0, flags: &[], subs: CREATE_SUBS },
    Cmd { name: "run", about: "Create a container and start it", long: "", phase: 0, flags: &[], subs: &[of("container", "Create a container from an image and start it", "create container, then start container — the same flags.", 0, CT_CREATE)] },
    Cmd { name: "start", about: "Start: container, pod", long: "", phase: 0, flags: &[], subs: &[on("container", "Start a container", CT_ACT), on("pod", "Start a pod's containers", &[POD, DRY_RUN, OUTPUT])] },
    Cmd { name: "stop", about: "Stop: container, pod, stack", long: "", phase: 0, flags: &[], subs: &[on("container", "Stop a container (SIGTERM, then SIGKILL after --timeout)", &[CONTAINER, TIMEOUT, DRY_RUN, OUTPUT]), on("pod", "Stop a pod's containers", &[POD, DRY_RUN, OUTPUT]), of("stack", "Stop a stack: its containers stopped and removed, its volumes and its definition kept", "", 0, &[STACK_OBJ, DRY_RUN, OUTPUT])] },
    Cmd { name: "restart", about: "Restart: container, pod, workload", long: "", phase: 0, flags: &[], subs: &[on("container", "Restart a container", &[CONTAINER, TIMEOUT, DRY_RUN, OUTPUT]), on("pod", "Restart a pod's containers", &[POD, DRY_RUN, OUTPUT]), of("workload", "Restart a workload of an orchestrator — the rollout restart", "A Docker Swarm's service: a forced rolling update, in the order of its update settings. A Nomad job: its allocations restarted in their place, one after the other. Kubernetes: The pod template's annotation kubectl.kubernetes.io/restartedAt is set (as kubectl rollout restart does); the controller replaces the pods in its own order. Given a pod or a container, its workload is restarted; a bare pod is refused.", 0, &[WORKLOAD_OR_ITS_POD, DRY_RUN, OUTPUT])] },
    Cmd { name: "scale", about: "Scale a workload", long: "", phase: 0, flags: &[], subs: &[of("workload", "Scale a Deployment, a StatefulSet, a Docker Swarm's service or a Nomad job's group to a number of replicas", "Kubernetes: the workload's scale subresource is patched. What runs one on every node (a DaemonSet, a global service, a system job) has no replicas and is refused.", 0, &[WORKLOAD, REPLICAS, DRY_RUN, OUTPUT])] },
    Cmd { name: "kill", about: "Send a signal to a container", long: "", phase: 0, flags: &[], subs: &[on("container", "Send a signal to a container's processes (KILL by default; on env=prod with an approval)", &[CONTAINER, SIGNAL, DRY_RUN, OUTPUT])] },
    Cmd { name: "pause", about: "Pause a container", long: "", phase: 0, flags: &[], subs: &[on("container", "Pause a container's processes (they stay in memory)", CT_ACT)] },
    Cmd { name: "resume", about: "Resume: container", long: "", phase: 0, flags: &[], subs: &[on("container", "Resume a paused container", CT_ACT)] },
    Cmd { name: "delete", about: "Delete: container, pod, workload, image, volume, network, snapshot, stack, image-rule", long: "", phase: 0, flags: &[], subs: DELETE_SUBS },
    Cmd { name: "logs", about: "A container's log", long: "", phase: 0, flags: &[], subs: &[on("container", "A container's log (--follow true: as it comes)", &[CONTAINER, FOLLOW, TAIL, OUTPUT])] },
    Cmd { name: "exec", about: "Run a command inside a container", long: "", phase: 0, flags: &[], subs: &[of("container", "Run a command inside a container — a shell by default (an audited session)", "With --tty true (or a terminal on stdin and no --command) an interactive session: the console of the GUI is one. Every session is recorded in vcft's events when it opens and when it closes (who, when, how it ended); what is typed is not recorded.", 0, &[CONTAINER, EXEC_COMMAND, EXEC_TTY])] },
    Cmd { name: "attach", about: "Attach to a container's console", long: "", phase: 0, flags: &[], subs: &[on("container", "Attach to a container's console — its main process (an audited session; Ctrl-P Ctrl-Q detaches)", &[CONTAINER])] },
    Cmd { name: "top", about: "The processes inside a container", long: "", phase: 0, flags: &[], subs: &[on("container", "The processes inside a container", CT_ONE)] },
    Cmd { name: "stats", about: "Statistics: container, engine", long: "", phase: 0, flags: &[], subs: &[on("container", "A container's CPU, memory, I/O and network use", &[CONTAINER, FOLLOW, OUTPUT]), on("engine", "The CPU, memory, I/O and network use of an engine's running containers", &[ENGINES, FOLLOW, OUTPUT])] },
    Cmd { name: "status", about: "The state of: container, failover", long: "", phase: 0, flags: &[], subs: &[on("container", "A container's state, its exit code and its health check", CT_ONE), of("failover", "The hosts of container failover, their container watches, and the orchestrators that reschedule by themselves", "docs/md/failover.md. Each host's state in the estate's failover state (in, fencing, fenced), whether its container watch runs, how many failover containers it holds and runs; a Kubernetes, OpenShift, OKD or K3s platform says `orchestrator`: its orchestrator reschedules, vcft never starts a second copy. Whether the estate absorbs the loss of each host is asked by `aoex vvft status failover` (VMs and containers together). Nothing is changed.", 0, &[OUTPUT])] },
    Cmd { name: "update", about: "Change: container, pod, stack, workload, node, registry", long: "", phase: 0, flags: &[], subs: &[
        of("container", "Change a container: its image, limits, ports, mounts, networks, variables, health check", "The limits and the restart policy change at once, a running container keeps running. Everything else needs a new container: it is made beside the old one with every setting kept, compared with it, and takes its name; it must run and be healthy within --timeout, else the former one is put back. The former one is kept, stopped, as <name>-vcft-previous (`rollback container`). A pull is verified by its digest. A container of a systemd unit (a quadlet) is made by its unit: --pull true takes the newer image and restarts the unit. The label io.containers.autoupdate (registry, local) says what an update without --image does.", 0, CT_UPDATE),
        of("pod", "Give a pod's containers a newer image", "Each container is made again from the image --image names for it, or with --pull true from the newest of the image it has; one that does not become healthy puts the ones before it back. `rollback pod` returns to the former images.", 0, &[POD, IMAGES_NEXT, PULL, HEALTHY_IN, DRY_RUN, OUTPUT]),
        of("stack", "Pull the newer images of a stack and make what changed again", "A container whose image is the same keeps running.", 0, &[STACK_OBJ, HEALTHY_IN, DRY_RUN, OUTPUT]),
        of("workload", "Give a workload another image — the rolling update", "A Docker Swarm's service: its image is changed, pinned to the digest its registry gives, and the command ends when the swarm says the update is done, or with the reason when it stopped. A Nomad job: registered again with the image, until its deployment is successful. Kubernetes: The pod template's containers get the image; the controller replaces the pods in its own order, and the command ends when every pod is a new one, or with the reason when that is not so within --timeout (the former pods keep serving until then). `rollback workload` returns.", 0, &[WORKLOAD, IMAGES_WORKLOAD, HEALTHY_IN, DRY_RUN, OUTPUT]),
        of("node", "Set the availability of a Docker Swarm's or a Nomad cluster's node: active, pause or drain", "drain: the platform starts the node's tasks on other nodes and ends them there; pause: it gets no new task; active: it takes tasks again. It moves nothing back by itself.", 0, &[SWARM_NODE, AVAILABILITY, DRY_RUN, OUTPUT]),
        of("registry", "Change a registry's connection", "Its short name, or where its login is (--credentials: a safe:// reference; given empty: the engine's own login again). The registry is asked with it before the change is kept.", 0, &[REGISTRY_ONE, REGISTRY_NAME, REGISTRY_CREDENTIALS, DRY_RUN, OUTPUT])] },
    Cmd { name: "commit", about: "Make an image of a container", long: "", phase: 0, flags: &[], subs: &[on("container", "Make an image of a container's filesystem", &[CONTAINER, COMMIT_NAME, DRY_RUN, OUTPUT])] },
    Cmd { name: "revert", about: "Revert a container to a snapshot", long: "", phase: 0, flags: &[], subs: &[of("snapshot", "Revert a container to a snapshot (on env=prod with an approval)", "commit: the container made again from the snapshot's image with its own configuration, under its name, started when it was running; checkpoint: restored from the archive, running where it was (a rootful engine). Its volumes are not touched. A system container goes back to its engine's snapshot; what changed since is lost.", 0, SNAPSHOT_ACT)] },
    Cmd { name: "pull", about: "Pull an image", long: "", phase: 0, flags: &[], subs: &[of("image", "Pull an image into an engine, verified by its digest", "The digest is the one --digest or the reference pins, else the one the registry's index names for this host's platform; the image is pulled by it and its digest in the store compared — a difference refuses the pull and removes what was pulled. The tag is then set on the verified image.", 0, &[SOURCE_IMAGE, ENGINE, DIGEST, DRY_RUN, OUTPUT])] },
    Cmd { name: "build", about: "Build an image", long: "", phase: 0, flags: &[], subs: &[on("image", "Build an image from a Containerfile directory", &[SOURCE_DIR, BUILD_TARGET, FILE, BUILD_ARG, LABEL, DRY_RUN, OUTPUT])] },
    Cmd { name: "tag", about: "Give an image another name", long: "", phase: 0, flags: &[], subs: &[on("image", "Give an image another name", &[IMAGE_OBJ, NEW_NAME, DRY_RUN, OUTPUT])] },
    Cmd { name: "push", about: "Push an image", long: "", phase: 0, flags: &[], subs: &[on("image", "Push an image to a registry (its credentials are the engine's)", &[IMAGE_OBJ, PUSH_TO, DRY_RUN, OUTPUT])] },
    Cmd { name: "load", about: "Load an image from an archive", long: "", phase: 0, flags: &[], subs: &[on("image", "Load an image from an archive (OCI or docker archive)", &[SOURCE_ARCHIVE, ENGINE, DRY_RUN, OUTPUT])] },
    Cmd { name: "save", about: "Save an image to an archive", long: "", phase: 0, flags: &[], subs: &[on("image", "Save an image to an archive (OCI archive)", &[IMAGE_OBJ, ARCHIVE_OUT, DRY_RUN, OUTPUT])] },
    Cmd { name: "prune", about: "Delete the images no container uses", long: "", phase: 0, flags: &[], subs: &[on("images", "Delete the images no container uses (the untagged ones; --all true every unused one; a snapshot's never)", &[ENGINE, ALL_IMAGES, DRY_RUN, OUTPUT])] },
    Cmd { name: "copy", about: "Copy an image between registries", long: "", phase: 0, flags: &[], subs: &[of("image", "Copy an image from one registry to another", "From registry to registry, nothing kept on this host: skopeo copies every platform of the image (skopeo copy --all; the program is the host's, the setting vcft.images.skopeo). The source is read first — an image that is not there is refused before anything is written — and the copy is done when the target names the source's digest. Each side's login is its registered registry's (a safe:// reference, handed to skopeo in a file of its own for the copy), else the engine's own. A registry on this host may speak plain HTTP.", 0, &[SOURCE_COPY, IMAGE_COPY_TO, DRY_RUN, OUTPUT])] },
    Cmd { name: "convert", about: "Convert an image", long: "", phase: 0, flags: &[], subs: &[of("image", "Convert an OCI image of an engine to a file an HPC runtime starts: SIF (Apptainer, SingularityCE) or an Enroot squashfs", "The image is one of a Podman engine. sif: it is saved as an OCI archive and `apptainer build` (else `singularity build`) makes the SIF of it, unprivileged. enroot: `enroot import` makes the squashfs of it — from the calling account's own Podman (podman:///user), the one Enroot reads. The file is written once: one that is there is refused. `aoex wlen submit --oci-runtime apptainer | singularity | enroot --oci-image <file>` runs a job in it.", 0, &[IMAGE_OBJ, Flag { long: "format", value: "FORMAT", takes: Takes::One, help: "what it becomes: sif · enroot; empty = sif" }, CONVERTED_OUT, DRY_RUN, OUTPUT])] },
    Cmd { name: "sign", about: "Sign an image", long: "", phase: 0, flags: &[], subs: &[of("image", "Sign an image in its registry", "The image's digest is signed and the signature put beside the image in its registry, where cosign, podman and `verify image` read it. An image of several platforms is signed as a whole. Signatures that are there stay.", 0, &[IMAGE_OBJ, KEY, DRY_RUN, OUTPUT])] },
    Cmd { name: "verify", about: "Verify: start, platform, engine, image, backup", long: "", phase: 0, flags: &[], subs: &[of("start", "May this failover container, pod or stack start on this node now — the gate's answer, by hand", "docs/md/failover.md. A failover workload starts only on the host the estate's failover state names, and only while that host is in; one the state does not know starts as any other. Exit 1 when it may not, with the reason. Nothing is changed.", 0, &[FAILOVER_TARGET_CONTAINER, FAILOVER_TARGET_POD, FAILOVER_TARGET_STACK, OUTPUT]), of("platform", "Test a platform's connection: its version, its nodes, its containers and images (read-only)", "vcft reaches the platform with its stored connection and credentials and reads its version, the nodes of a Proxmox cluster, the count of its containers and images; exit 1 when it is not reached, with the reason. Nothing is changed.", 0, &[PLATFORM_MUST, OUTPUT]), of("engine", "Check that vcft reaches an engine with its connection", "It asks the engine for its version and its store; exit 1 when the engine is not reached, with the reason.", 0, &[ENGINE, OUTPUT]), of("image", "Check that an image is signed with a key", "The signatures are read from the image's registry and checked here: cosign's attachments and sigstore bundles, made with a key. Exit 1 with the reason when no signature of this image was made with one of the keys.", 0, &[IMAGE_OBJ, KEY_PUBLIC, OUTPUT]), of("backup", "Test a backup: restore it without a network, start it, check it and take it away", "docs/md/backups.md. Nothing of the running ones is touched. Exit 1 when it does not restore, does not run, or its check fails.", 0, &[BACKUP_TESTED, CHAIN_READ, PACKAGE_ID, RESTORE_CHECK, DRY_RUN, OUTPUT])] },
    Cmd { name: "scan", about: "Scan an image, or every image of an engine", long: "", phase: 0, flags: &[], subs: &[of("image", "Scan an image for known vulnerabilities", "docs/md/image-scans.md. Trivy, run as a container, compares the image's packages with its vulnerability database, which is updated first. The database's date is part of the result; without a database the image is not scanned, exit 1. The result is kept (list scans, show scan), and the image rules read it.", 0, &[IMAGE_OBJ, DRY_RUN, OUTPUT]), of("images", "Scan every named image of an engine for known vulnerabilities", "As `scan image`, with one update of the database. An image that could not be scanned is named, exit 1.", 0, &[ENGINE, DRY_RUN, OUTPUT])] },
    Cmd { name: "export", about: "Export a volume", long: "", phase: 0, flags: &[], subs: &[on("volume", "Export a volume's content to an archive", &[VOLUME_OBJ, ARCHIVE_OUT, DRY_RUN, OUTPUT])] },
    Cmd { name: "import", about: "Import: volume, platforms", long: "", phase: 0, flags: &[], subs: &[on("volume", "Import an archive into a volume (made when it is not there)", &[VOLUME_OBJ, SOURCE_ARCHIVE, DRY_RUN, OUTPUT]), of("platforms", "Move this node's own platform registry and credentials into the estate's (once per node)", "Before the estate store a node kept its own registry ($AO_HOME/config/vcft/engines.yaml) and credentials ($AO_HOME/config/vcft/credentials). Run on each node once, as the daemons' account: every platform goes into the estate's registry — the node's own Podman (podman:///system, podman:///user) under podman+node://<node>/… (only when it carries labels: else it is a platform by itself), a platform on the node's loopback with reach: <node>, any other reached from every node (or from the one --reach names); its credentials files are copied 0600 into the estate store. A platform already there is skipped; the same address reached from two nodes is a conflict (exit 1, nothing of it written). The node's own files stay; --dry-run true shows what would happen.", 0, &[FROM_NODE, REACH, DRY_RUN, OUTPUT])] },
    Cmd { name: "add", about: "Register: failover, platform, engine, registry, runtime", long: "", phase: 0, flags: &[], subs: &[of("failover", "Start a container, pod or stack on another host when its host fails — from its definition, never twice", "Enterprise edition only (docs/md/failover.md). Its definition is kept in the estate store: podman's own record of its containers, their images by digest, the pod's, the stack's definition, its volumes and networks. Kept: what it wrote to shared storage. Lost: its memory, its open connections. Refused, each reason named: a restart policy always or unless-stopped, a quadlet with [Install], a kube YAML with restartPolicy Always (podman or systemd would start it at a boot beside the copy elsewhere); a directory of this host's disk; a volume of this host's disk (unless --starts-empty true); an image no registry has; a device of the host; a container an orchestrator runs (it reschedules by itself). Its host is fenced before it starts elsewhere (the host watch, aoex vvft watch hosts): it never runs twice. The node's container watch (watch failovers) starts it where the estate places it.", 0, &[FAILOVER_TARGET_CONTAINER, FAILOVER_TARGET_POD, FAILOVER_TARGET_STACK, PRIORITY, READY, READY_WITHIN, ADDRESS, STARTS_EMPTY, DRY_RUN, OUTPUT]), of("platform", "Put a container engine under management: register it, with its credentials", "The platform is registered by its endpoint URI (the engine registry) — any engine of the provider table: Podman, Docker Engine (its socket, TCP with TLS and a client certificate, or ssh), Proxmox LXC (the API of a Proxmox VE node or cluster); a provider whose client is not built yet is registered and listed as not built. --credentials names a file vcft checks (its keys, the TLS files it names) and writes to its own credentials directory, mode 0600; on a registered platform they replace its credentials (Edit). `verify platform` then reaches it. The platform is a row of the estate inventory (family estm: <estate store>/estm/platforms.yaml, kind container, with its engine type; vcft keeps no registry of its own) and in an estate the credentials are written to its vcft/credentials; --reach names the one node that reaches the platform (a lab on that node's address), --class the class of its containers (the label class=<class>). A node's own Podman (podman+node://<node>/system) is a platform by itself: added, it gets its labels and class.", 0, &[PLATFORM_MUST, PLATFORM_NAME, PLATFORM_CREDENTIALS, LABEL, CONTAINER_CLASS, REACH, DRY_RUN, OUTPUT]), of("engine", "Register an engine vcft manages, by its endpoint URI", "The engine is a row of the estate inventory (family estm: estm/platforms.yaml in the estate store, else $AO_DATA/estm/platforms.yaml — kind container, with its engine type); vcft keeps no registry of its own. An engine whose provider has no client yet is registered and listed as not built, with no containers.", 0, &[ENGINE_MUST, ENGINE_NAME, LABEL, DRY_RUN, OUTPUT]), of("registry", "Add a registry with its connection (credentials by reference)", "A row of vcft's registries (registries.yaml in the estate store's vcft directory, else $AO_HOME/config/vcft): the address, a short name and where the login is — a safe:// reference to <user>:<password>, never the login itself; without one the engine's own login is used (podman login), and none where that has none. The registry is asked before it is kept: an address no registry answers at is refused. Added again, it is replaced.", 0, &[REGISTRY_ONE, REGISTRY_NAME, REGISTRY_CREDENTIALS, DRY_RUN, OUTPUT]), of("runtime", "Add a runtime class to an engine", "A Podman engine of this host: the class is written as one drop-in of vcft's own (containers.conf.d/50-vcft-runtime-<name>.conf — the caller's for podman:///user, the host's for podman:///system), and a container can be created with it at once. The binary must be a file that may be run. A class another file names is changed there; one of Podman's own names may be given another binary.", 0, &[ENGINE, RT_NAME, RT_BINARY, DRY_RUN, OUTPUT])] },
    Cmd { name: "remove", about: "Take off: failover, platform, engine, registry, runtime", long: "", phase: 0, flags: &[], subs: &[of("failover", "Leave a container, pod or stack down when its host fails", "Refused on a node that is not the one the estate has it on: there it would leave a copy that could start beside the one that runs.", 0, &[FAILOVER_TARGET_CONTAINER, FAILOVER_TARGET_POD, FAILOVER_TARGET_STACK, DRY_RUN, OUTPUT]), on("platform", "Take a platform off vcft's registry and forget its credentials (its containers keep running)", &[PLATFORM_MUST, DRY_RUN, OUTPUT]), on("engine", "Take an engine off vcft's registry (its containers keep running)", &[ENGINE_MUST, DRY_RUN, OUTPUT]), of("registry", "Remove a registry", "It is taken off vcft's registries; the registry itself, its images and the secret its login is in are untouched.", 0, &[REGISTRY_ONE, DRY_RUN, OUTPUT]), of("runtime", "Remove a runtime class from an engine", "Only a class vcft added (its drop-in is deleted); Podman's own classes and the ones another file names are not vcft's to remove, and the engine's default runtime is never taken off. A container created with the class does not start any more.", 0, &[ENGINE, RT_NAME, DRY_RUN, OUTPUT])] },
    Cmd { name: "probe", about: "Ask whether it runs: engine", long: "", phase: 0, flags: &[], subs: &[on("engine", "Ask an engine whether it runs (running, stopped, not installed, unknown)", &[ENGINES, OUTPUT])] },
    Cmd { name: "detect", about: "Find what is there: software", long: "", phase: 0, flags: &[], subs: &[of("software", "Read which operating system, application and packages a container or an image has, in their exact versions", "Read from its own files, copied out by the engine (os-release; the databases of dpkg, apk and rpm) — nothing runs in it. The application is the program it starts: the version is that of the package that owns the program, else what the image declares of itself (its variable <PROGRAM>_VERSION, its label org.opencontainers.image.version). The answer names the source of each; what no source says is unknown, with the reason. An image is read through a container of it that never starts and is removed. It is kept for `show container`, `show image` and `list software`. Podman's and Docker's containers.", 0, &[SOFTWARE_OF_CONTAINER, SOFTWARE_OF_IMAGE, DRY_RUN, OUTPUT])] },
    Cmd { name: "migrate", about: "Move to another host: container, pod, stack", long: "", phase: 0, flags: &[], subs: &[
        of("container", "Move a container to another host: made there from its definition, stopped here, started there", MOVE_LONG, 0, &[CONTAINER, MOVE_HOST, COPY_STORAGE, DISCARD_CHANGES, MOVE_TIMEOUT, DRY_RUN, OUTPUT]),
        of("pod", "Move a pod with its containers to another host: made there from its definition, stopped here, started there", MOVE_LONG, 0, &[POD, MOVE_HOST, COPY_STORAGE, DISCARD_CHANGES, MOVE_TIMEOUT, DRY_RUN, OUTPUT]),
        of("stack", "Move a compose stack to another host: its containers, networks, volumes and its definition, with one way back", "docs/md/migration.md. A stack that `apply stack` brought up from a compose file. All its containers are made on the other host, then stopped here from the last to the first and started there in the order of the definition, each when the one before it is well; the definition goes along, so `update stack` and `delete stack` work there. What fails on the way takes back all of it there and starts all of it here again. Its services are down between the first stop and the last start. A secret must be there already; its volumes stay here. A quadlet or Kubernetes stack is refused with what to do instead. --dry-run true ends after the checks of both hosts.", 0, &[STACK_OBJ, MOVE_HOST, COPY_STORAGE, DISCARD_CHANGES, MOVE_TIMEOUT, DRY_RUN, OUTPUT]),
    ] },
    Cmd { name: "receive", about: "Take in a moved container: container", long: "", phase: 0, flags: &[], subs: &[of("container", "One step of a move to this node, asked by the node the container or pod comes from", "docs/md/migration.md. `migrate container` runs it on the other node through the node API; a person calls `migrate container`.", 0, &[ENGINE, MOVE_ID, MOVE_STEP, MOVE_TIMEOUT, DRY_RUN, OUTPUT])] },
    Cmd { name: "rollback", about: "Go back to what was there before an update: container, pod, stack, workload", long: "", phase: 0, flags: &[], subs: &[
        of("container", "Put the former container back — the one the last update kept", "The two change over: the container of now is kept as <name>-vcft-previous, so a second rollback goes forward again. Its volumes are not touched.", 0, &[CONTAINER, HEALTHY_IN, DRY_RUN, OUTPUT]),
        of("pod", "Make a pod's containers again from the images they had before the last update", "", 0, &[POD, HEALTHY_IN, DRY_RUN, OUTPUT]),
        of("stack", "Return a stack to its former definition, with the images it ran", "The two change over, so a second rollback goes forward again. Its volumes are not touched.", 0, &[STACK_OBJ, HEALTHY_IN, DRY_RUN, OUTPUT]),
        of("workload", "Return a workload to a former revision", "A Docker Swarm keeps one former specification of a service: it returns to that. A Nomad job returns to its newest healthy version, or to --revision. Kubernetes: Its whole pod template is the former one's again — images, variables, limits; the controller replaces the pods in its own order. A Deployment keeps its revisions as ReplicaSets, a StatefulSet and a DaemonSet as ControllerRevisions (the credentials must list them).", 0, &[WORKLOAD, REVISION, HEALTHY_IN, DRY_RUN, OUTPUT]),
    ] },
    Cmd { name: "apply", about: "Bring a stack up", long: "", phase: 0, flags: &[], subs: &[of("stack", "Bring a stack up, or change it, from its compose file, quadlet directory or kube YAML", "Only what changed is made again; what a new definition does not have any more is removed. A stack that does not come up, or not healthy, within --timeout is taken back to its former definition. A compose file is read by vcft itself: a key it does not carry over is refused by its name, and variables come from the .env beside the file. Quadlets go to systemd's directory of the engine's account and run as its units; a Kubernetes YAML is played by Podman. Images are pulled by their digest. vcft keeps the definition (mode 0600) and the one before.", 0, &[SOURCE_STACK, ENGINE, STACK_NAME, PULL_STACK, HEALTHY_IN, DRY_RUN, OUTPUT])] },
    Cmd { name: "backup", about: "Back up through prot: container, volume, pod", long: "", phase: 0, flags: &[], subs: &[
        of("container", "Back up a container: its definition, its image by digest and its volumes", "docs/md/backups.md. prot writes the backup into its chain (aoex prot backup). Directories of the host the container uses are not in it and are named.", 0, &[CONTAINER_BACKED_UP, CHAIN_WRITTEN, CONSISTENCY, DRY_RUN, OUTPUT]),
        of("volume", "Back up a volume", "docs/md/backups.md", 0, &[VOLUME_BACKED_UP, CHAIN_WRITTEN, CONSISTENCY, DRY_RUN, OUTPUT]),
        of("pod", "Back up a pod, its containers and their volumes", "docs/md/backups.md", 0, &[POD_BACKED_UP, CHAIN_WRITTEN, CONSISTENCY, DRY_RUN, OUTPUT]),
    ] },
    Cmd { name: "restore", about: "Restore from a backup through prot: container, volume, pod", long: "", phase: 0, flags: &[], subs: &[
        of("container", "Restore a container from its backup", "docs/md/backups.md. Under its own name it runs again when it ran; under another name it is made beside, with volumes of its own, and not started. Nothing that is there is written over.", 0, &[RESTORED_CONTAINER, CHAIN_READ, PACKAGE_ID, DRY_RUN, OUTPUT]),
        of("volume", "Restore a volume from its backup", "docs/md/backups.md. A volume that is there is not written over.", 0, &[RESTORED_VOLUME, CHAIN_READ, PACKAGE_ID, DRY_RUN, OUTPUT]),
        of("pod", "Restore a pod, its containers and their volumes from their backup", "docs/md/backups.md", 0, &[RESTORED_POD, CHAIN_READ, PACKAGE_ID, DRY_RUN, OUTPUT]),
    ] },
    Cmd { name: "watch", about: "Watch: events, failovers", long: "", phase: 0, flags: &[], subs: &[of("events", "Follow an engine's own events and record them: a container that ended unexpectedly, the engine lost", WATCH_EVENTS_LONG, 0, &[ENGINE, WATCH_DURATION, OUTPUT]), of("failovers", "This node's container watch: it starts the failover containers the estate gives this node, and puts down a copy that is another host's", "A standing command, one on every node beside the host watch (aoex vvft watch hosts), which declares hosts failed, fences them and places their VMs and containers. Enterprise edition only. It writes the node's beat into the estate store; a host the store names fenced, or whose host watch put its workloads down, stops its failover containers; a host that stood still pauses them until the store says where they run. Every start is an event (container-started, with moved: from, to, why).", 0, &[OUTPUT])] },
    Cmd { name: "info", about: "What vcft is, and which of its commands are built", long: "", phase: 0, flags: &[OUTPUT], subs: &[] },
    Cmd { name: "docs", about: "The documents of vcft, or one of them", long: "", phase: 0, flags: &[Flag { long: "name", value: "NAME", takes: Takes::One, help: "one document by its name (architecture, commands …); empty = the list" }, OUTPUT], subs: &[] },
    Cmd { name: "config", about: "The settings of vcft and the value each has here", long: "", phase: 0, flags: &[OUTPUT], subs: &[] },
    Cmd { name: "check", about: "The self-test (the message catalogue, the settings and the command table agree) and every container held to its class's rules", long: "The self-test, then every container vcft reaches held to its class's rules (estm.class.<class>.*): a lab or test container without an owner, a container on a node its class may not run on, an infrastructure container that is not running — each a finding (VCFT1083W; `container_findings` in the answer), never a failure: the containers are as they are.", phase: 0, flags: &[OUTPUT], subs: &[] },
];

/// THE RELEASED FORMS RENAMED and their new forms — read for one version:
/// the call runs as its new form (with the arguments the new form needs to
/// mean the same), says VCFT1010W naming it, and the old form is gone from
/// help. A released object-first form that is the new form in the other
/// order (`container start`, `image list`) is no rename: both syntax orders
/// are accepted for good (ao-clap `command_spec::syntax_order`, normalized
/// before the parser), so only the forms whose words changed are here.
pub const RENAMES: &[(&[&str], &[&str], &[&str])] = &[
    (&["engine", "check"], &["verify", "engine"], &[]),
    (&["registry", "catalog"], &["list", "repositories"], &[]),
    (&["registry", "tags"], &["list", "tags"], &[]),
    (&["image", "sbom"], &["show", "sbom"], &[]),
    (&["container", "checkpoint"], &["create", "snapshot"], &["--snapshot-kind", "checkpoint"]),
    (&["container", "restore"], &["revert", "snapshot"], &[]),
    (&["stats"], &["stats", "engine"], &[]),
    // an image rule exists only through AO: created and deleted (create ↔
    // delete for what AO makes, add ↔ remove for what goes into a list AO
    // keeps — the fleet's rule, op/ao docs/md/commands.md)
    (&["add", "image-rule"], &["create", "image-rule"], &[]),
    (&["remove", "image-rule"], &["delete", "image-rule"], &[]),
    (&["image-rule", "add"], &["create", "image-rule"], &[]),
    (&["image-rule", "remove"], &["delete", "image-rule"], &[]),
    (&["unpause", "container"], &["resume", "container"], &[]),
    (&["container", "unpause"], &["resume", "container"], &[]),
    (&["down", "stack"], &["stop", "stack"], &[]),
    (&["stack", "down"], &["stop", "stack"], &[]),
    (&["register", "runtime"], &["add", "runtime"], &[]),
    (&["runtime", "register"], &["add", "runtime"], &[]),
    (&["unregister", "runtime"], &["remove", "runtime"], &[]),
    (&["runtime", "unregister"], &["remove", "runtime"], &[]),
];

/// The call in its verb-first form, with the released form it came in and
/// the new one (`None`: it is no released form). A released form is the
/// whole command: the word after it is a flag or nothing (`stats --target
/// h` is released, `stats container` is not).
pub fn verb_first<S: AsRef<str>>(argv: &[S]) -> Option<(Vec<String>, String, String)> {
    for (old, new, extra) in RENAMES {
        let words_match = argv.len() >= old.len() && argv.iter().zip(old.iter()).all(|(a, o)| a.as_ref() == *o);
        let whole = argv.get(old.len()).is_none_or(|n| n.as_ref().starts_with('-'));
        if words_match && whole {
            let mut out: Vec<String> = new.iter().map(|s| s.to_string()).collect();
            out.extend(argv[old.len()..].iter().map(|a| a.as_ref().to_string()));
            out.extend(extra.iter().map(|s| s.to_string()));
            let shown = if extra.is_empty() { new.join(" ") } else { format!("{} {}", new.join(" "), extra.join(" ")) };
            return Some((out, old.join(" "), shown));
        }
    }
    None
}

/// The family vcft.
pub static FAMILY: Family = Family {
    code: "vcft",
    binary: "aoex-vcft",
    title: "FT Container virtualisation",
    about: "AO Platform — the vcft family CLI: container management — OCI containers and pods, system containers, sandboxed and HPC containers, Wasm modules, images and registries",
    long_about: "The family executor: every `aoex vcft <verb> <object> …` resolves to this binary.\n\n\
        vcft manages the customer's containers: OCI containers and pods (Podman, Docker, containerd, CRI-O), system \
        containers (LXC, Incus, LXD, systemd-nspawn, OpenVZ/Virtuozzo), sandboxed runtimes (Kata, gVisor, \
        firecracker-containerd), HPC container images and instances (Apptainer, Enroot, Charliecloud, Sarus, Shifter), \
        Wasm modules (wasmtime, WasmEdge, Wasmer, runwasi), and the images and registries they come from. It is THE \
        client per container engine: wlen and prot use its providers. A member of the suite vift, which holds the \
        hosts under management and the combined estate view. Never the archive containers of a package — that is pkct.\n\n\
        Verb first (`aoex vcft start container`); the other order (`aoex vcft container start`) is the same command.",
    class: "product · application · member of vift · container",
    suite: Some("vift"),
    members: &[],
    community: "Podman, Docker, Docker Swarm, Nomad, Kubernetes (OpenShift, OKD, K3s — a cluster as a container platform), containerd, CRI-O (read), runc/crun/youki, LXC, Incus, LXD, systemd-nspawn, Apptainer, wasmtime; images (build, pull, push, copy), OCI registries, stacks (compose, quadlet, kube)",
    enterprise: "sandbox-runtime governance (Kata, gVisor, firecracker-containerd), signing enforcement and attestation, scanning gates and SBOM reporting, vendor registry APIs (Harbor, Quay, Artifactory projects, robots, replication), four-eyes flows on prod, OpenVZ/Virtuozzo, Enroot, Sarus, Shifter",
    commands: COMMANDS,
    catalog: include_str!("../../../specs/msgs/messages.yaml"),
    settings: include_str!("../../../specs/configs/settings.yaml"),
};

#[cfg(test)]
mod tests {
    use super::*;

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_released_form_whose_words_changed_runs_as_its_new_form() {
        let (new, old, now) = verb_first(&v(&["engine", "check", "--target", "podman:///user"])).unwrap();
        assert_eq!((new, old.as_str(), now.as_str()), (v(&["verify", "engine", "--target", "podman:///user"]), "engine check", "verify engine"));
        let (new, _, now) = verb_first(&v(&["container", "checkpoint", "--target", "web", "--name", "c1"])).unwrap();
        assert_eq!(new, v(&["create", "snapshot", "--target", "web", "--name", "c1", "--snapshot-kind", "checkpoint"]));
        assert_eq!(now, "create snapshot --snapshot-kind checkpoint");
        assert_eq!(verb_first(&v(&["stats", "--target", "podman:///user"])).unwrap().0, v(&["stats", "engine", "--target", "podman:///user"]));
        assert_eq!(verb_first(&v(&["stats"])).unwrap().0, v(&["stats", "engine"]));
        assert!(verb_first(&v(&["stats", "container", "--target", "web"])).is_none(), "the new form is no released one");
        assert!(verb_first(&v(&["container", "start"])).is_none(), "the other order is no rename");
        assert!(verb_first(&v(&["start", "container"])).is_none());
    }

    // tests: create image-rule, delete image-rule
    #[test]
    fn an_image_rule_is_created_and_deleted_and_the_old_words_run_as_the_new() {
        for (old, new) in [("add", "create"), ("remove", "delete")] {
            let (now, was, is) = verb_first(&v(&[old, "image-rule", "--target", "registry.example.net"])).unwrap();
            assert_eq!((now, was, is), (v(&[new, "image-rule", "--target", "registry.example.net"]), format!("{old} image-rule"), format!("{new} image-rule")));
            assert_eq!(verb_first(&v(&["image-rule", old])).unwrap().0, v(&[new, "image-rule"]));
            assert!(verb_first(&v(&[new, "image-rule"])).is_none());
        }
        let leaves: Vec<String> = crate::leaves(&FAMILY).into_iter().map(|(p, _)| p).collect();
        assert!(leaves.contains(&"create image-rule".to_string()) && leaves.contains(&"delete image-rule".to_string()));
        assert!(!leaves.contains(&"add image-rule".to_string()) && !leaves.contains(&"remove image-rule".to_string()));
        // what goes into a list AO keeps stays added and removed
        assert!(leaves.contains(&"add engine".to_string()) && leaves.contains(&"remove registry".to_string()));
    }

    #[test]
    fn every_rename_lands_on_a_command_of_the_table() {
        let leaves: Vec<String> = crate::leaves(&FAMILY).into_iter().map(|(p, _)| p).collect();
        for (_, new, _) in RENAMES {
            assert!(leaves.contains(&new.join(" ")), "{new:?}");
        }
    }

    #[test]
    fn a_must_has_no_default_and_create_container_needs_its_image() {
        let (_, c) = crate::leaves(&FAMILY).into_iter().find(|(p, _)| p == "create container").unwrap();
        let musts: Vec<&str> = c.flags.iter().filter(|f| f.takes == Takes::Must).map(|f| f.long).collect();
        assert_eq!(musts, ["container", "image"]);
        let (_, c) = crate::leaves(&FAMILY).into_iter().find(|(p, _)| p == "list containers").unwrap();
        assert!(c.flags.iter().all(|f| f.takes != Takes::Must), "a list runs with its defaults");
    }
}
