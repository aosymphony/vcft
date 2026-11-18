//! The surface of `aoex csmg` — every command, its help, its flags and the
//! phase that builds it (0 = built). The binary's clap tree, its man pages,
//! its CLI spec and its atomic cards are generated from this table.
//!
//! An object command takes `--target <uri>`: the OCI container, the system
//! container, the pod, the image, the registry or the engine acted on, by
//! its endpoint URI. The URI's scheme is the engine's kind (podman://,
//! docker://, containerd://, incus://, lxc://, nspawn://, apptainer://,
//! wasm:// …), so the same `container` commands serve OCI and system
//! containers and no command has a `--kind`. "Container" here is always an
//! OCI, system, sandboxed or HPC container — never the archive container of
//! a package (that is ctnr).

use crate::{Cmd, Family, Flag, Takes, OUTPUT};

const CONTAINER: Flag = Flag { long: "target", value: "TARGET", takes: Takes::Must, help: "the container — its endpoint URI (podman://h1/web, docker://h1/web, incus://h2/default/db1, nspawn://h1/build1)" };
const ENGINE: Flag = Flag { long: "target", value: "TARGET", takes: Takes::One, help: "the engine — its endpoint URI (podman://h1, podman://h1?user=app, docker://h1, incus://h2); empty = every engine" };
const POD: Flag = Flag { long: "target", value: "TARGET", takes: Takes::Must, help: "the pod — its endpoint URI (podman://h1/pod/<name>)" };
const OBJECT: Flag = Flag { long: "target", value: "TARGET", takes: Takes::Must, help: "the object acted on — its endpoint URI (an engine's network or volume, an image oci://registry/repo:tag, a registry oci://registry)" };
const SOURCE: Flag = Flag { long: "source", value: "SOURCE", takes: Takes::Must, help: "where it comes from — an image (oci://…, sif://…), a Containerfile directory, a compose file, a quadlet directory, a kube YAML, an archive" };
/// volume export: the archive written (no must yet — phase 2)
const SOURCE_EXPORT: Flag = Flag { long: "source", value: "SOURCE", takes: Takes::One, help: "where it comes from — an image (oci://…, sif://…), a Containerfile directory, a compose file, a quadlet directory, a kube YAML, an archive" };
const IMAGE: Flag = Flag { long: "image", value: "IMAGE", takes: Takes::One, help: "the image to run (oci://registry/repo:tag@digest; a system image images:debian/12 for a system container); empty = unchanged" };
/// create, run: the image is a must
const IMAGE_CREATE: Flag = Flag { long: "image", value: "IMAGE", takes: Takes::Must, help: "the image to run (oci://registry/repo:tag@digest; a system image images:debian/12 for a system container)" };
const RUNTIME: Flag = Flag { long: "runtime", value: "RUNTIME", takes: Takes::One, help: "the runtime class: crun · runc · youki · kata · gvisor · wasm; empty = the engine's default" };
const CPUS: Flag = Flag { long: "cpus", value: "CPUS", takes: Takes::One, help: "the CPU limit (1.5 = one and a half CPUs); empty = unchanged" };
const MEMORY: Flag = Flag { long: "memory", value: "MEMORY", takes: Takes::One, help: "the memory limit, with its unit (512M, 2G); empty = unchanged" };
/// create, run: the limits a container gets when the call names none
const CPUS_CREATE: Flag = Flag { long: "cpus", value: "CPUS", takes: Takes::Default("1"), help: "the CPU limit (1.5 = one and a half CPUs; default 1)" };
const MEMORY_CREATE: Flag = Flag { long: "memory", value: "MEMORY", takes: Takes::Default("1G"), help: "the memory limit, with its unit (512M, 2G; default 1G)" };
const VOLUME: Flag = Flag { long: "volume", value: "VOLUME", takes: Takes::Many, help: "a mount: <volume-or-path>:<path-inside>[:ro]; repeatable" };
const NETWORK: Flag = Flag { long: "network", value: "NETWORK", takes: Takes::Many, help: "a network the container joins; repeatable" };
const PUBLISH: Flag = Flag { long: "publish", value: "PUBLISH", takes: Takes::Many, help: "a published port: [<host-address>:]<host-port>:<container-port>[/tcp|udp]; repeatable" };
const ENV: Flag = Flag { long: "env", value: "ENV", takes: Takes::Many, help: "an environment variable K=V (a secret by reference, never its value); repeatable" };
const LABEL: Flag = Flag { long: "label", value: "LABEL", takes: Takes::Many, help: "a label k=v (env=prod, owner=team-a); repeatable" };
const FORCE: Flag = Flag { long: "force", value: "FORCE", takes: Takes::Switch, help: "also a running container (stopped first; on env=prod with an approval)" };
const FOLLOW: Flag = Flag { long: "follow", value: "FOLLOW", takes: Takes::Switch, help: "keep printing as it comes" };
const NAME: Flag = Flag { long: "name", value: "NAME", takes: Takes::Must, help: "the name of the snapshot, checkpoint or runtime class" };
const KEY: Flag = Flag { long: "key", value: "KEY_REF", takes: Takes::One, help: "the signing or verification key (a key reference, never the key itself)" };
const SCANNER: Flag = Flag { long: "scanner", value: "SCANNER", takes: Takes::One, help: "the vulnerability scanner: trivy · grype" };

const CT_SPEC: &[Flag] = &[CONTAINER, IMAGE, RUNTIME, CPUS, MEMORY, VOLUME, NETWORK, PUBLISH, ENV, LABEL, OUTPUT];
const CT_CREATE: &[Flag] = &[CONTAINER, IMAGE_CREATE, RUNTIME, CPUS_CREATE, MEMORY_CREATE, VOLUME, NETWORK, PUBLISH, ENV, LABEL, OUTPUT];
const CT_ONE: &[Flag] = &[CONTAINER, OUTPUT];
const CT_FORCE: &[Flag] = &[CONTAINER, FORCE, OUTPUT];
const CT_FOLLOW: &[Flag] = &[CONTAINER, FOLLOW, OUTPUT];

const CONTAINER_SUBS: &[Cmd] = &[
    Cmd { name: "list", about: "List the containers of the registered engines, OCI and system ones together", long: "", phase: 1, flags: &[ENGINE, LABEL, OUTPUT], subs: &[] },
    Cmd { name: "show", about: "One container: its image, runtime, state, limits, mounts, ports, labels and owner", long: "", phase: 1, flags: CT_ONE, subs: &[] },
    Cmd { name: "create", about: "Create a container from an image, without starting it", long: "", phase: 1, flags: CT_CREATE, subs: &[] },
    Cmd { name: "run", about: "Create a container from an image and start it", long: "", phase: 1, flags: CT_CREATE, subs: &[] },
    Cmd { name: "start", about: "Start a container", long: "", phase: 1, flags: CT_ONE, subs: &[] },
    Cmd { name: "stop", about: "Stop a container", long: "", phase: 1, flags: CT_ONE, subs: &[] },
    Cmd { name: "restart", about: "Restart a container", long: "", phase: 1, flags: CT_ONE, subs: &[] },
    Cmd { name: "kill", about: "Kill a container's processes at once", long: "", phase: 1, flags: CT_ONE, subs: &[] },
    Cmd { name: "pause", about: "Pause a container's processes", long: "", phase: 1, flags: CT_ONE, subs: &[] },
    Cmd { name: "unpause", about: "Resume a paused container", long: "", phase: 1, flags: CT_ONE, subs: &[] },
    Cmd { name: "delete", about: "Delete a container (--force: a running one too)", long: "", phase: 1, flags: CT_FORCE, subs: &[] },
    Cmd { name: "logs", about: "A container's log", long: "", phase: 1, flags: CT_FOLLOW, subs: &[] },
    Cmd { name: "exec", about: "Run a command inside a container (an audited session)", long: "", phase: 1, flags: &[CONTAINER], subs: &[] },
    Cmd { name: "attach", about: "Attach to a container's console (an audited session)", long: "", phase: 1, flags: &[CONTAINER], subs: &[] },
    Cmd { name: "stats", about: "A container's CPU, memory, I/O and network use", long: "", phase: 1, flags: CT_FOLLOW, subs: &[] },
    Cmd { name: "top", about: "The processes inside a container", long: "", phase: 1, flags: CT_ONE, subs: &[] },
    Cmd { name: "update", about: "Change a container's limits or labels", long: "", phase: 1, flags: CT_SPEC, subs: &[] },
    Cmd { name: "checkpoint", about: "Checkpoint a running OCI container to disk (CRIU)", long: "", phase: 2, flags: &[CONTAINER, NAME, OUTPUT], subs: &[] },
    Cmd { name: "restore", about: "Restore an OCI container from its checkpoint", long: "", phase: 2, flags: &[CONTAINER, NAME, OUTPUT], subs: &[] },
    Cmd { name: "status", about: "A container's state and its health check", long: "", phase: 1, flags: CT_ONE, subs: &[] },
];

const POD_SUBS: &[Cmd] = &[
    Cmd { name: "list", about: "List the pods of the registered engines", long: "", phase: 1, flags: &[ENGINE, OUTPUT], subs: &[] },
    Cmd { name: "show", about: "One pod: its containers, its network, its state", long: "", phase: 1, flags: &[POD, OUTPUT], subs: &[] },
    Cmd { name: "create", about: "Create a pod", long: "", phase: 1, flags: &[POD, PUBLISH, LABEL, OUTPUT], subs: &[] },
    Cmd { name: "start", about: "Start a pod's containers", long: "", phase: 1, flags: &[POD, OUTPUT], subs: &[] },
    Cmd { name: "stop", about: "Stop a pod's containers", long: "", phase: 1, flags: &[POD, OUTPUT], subs: &[] },
    Cmd { name: "delete", about: "Delete a pod and its containers", long: "", phase: 1, flags: &[POD, FORCE, OUTPUT], subs: &[] },
];

const STACK_SUBS: &[Cmd] = &[
    Cmd { name: "list", about: "List the stacks an engine runs (compose projects, quadlet units, kube plays)", long: "", phase: 2, flags: &[ENGINE, OUTPUT], subs: &[] },
    Cmd { name: "show", about: "One stack: its file, its containers, their state", long: "", phase: 2, flags: &[OBJECT, OUTPUT], subs: &[] },
    Cmd { name: "apply", about: "Bring a stack up from its compose file, quadlet directory or kube YAML", long: "", phase: 2, flags: &[SOURCE, ENGINE, OUTPUT], subs: &[] },
    Cmd { name: "down", about: "Take a stack down (its containers stopped and removed, its volumes kept)", long: "", phase: 2, flags: &[OBJECT, OUTPUT], subs: &[] },
    Cmd { name: "delete", about: "Delete a stack with its volumes", long: "", phase: 2, flags: &[OBJECT, FORCE, OUTPUT], subs: &[] },
];

const IMAGE_ARGS: &[Flag] = &[SOURCE, OBJECT, OUTPUT];
const IMAGE_SUBS: &[Cmd] = &[
    Cmd { name: "list", about: "List the images of an engine", long: "", phase: 1, flags: &[ENGINE, OUTPUT], subs: &[] },
    Cmd { name: "show", about: "One image: its digest, layers, labels, size, history", long: "", phase: 1, flags: &[OBJECT, OUTPUT], subs: &[] },
    Cmd { name: "pull", about: "Pull an image into an engine", long: "", phase: 1, flags: IMAGE_ARGS, subs: &[] },
    Cmd { name: "build", about: "Build an image from a Containerfile directory", long: "", phase: 1, flags: IMAGE_ARGS, subs: &[] },
    Cmd { name: "tag", about: "Give an image another name", long: "", phase: 1, flags: IMAGE_ARGS, subs: &[] },
    Cmd { name: "push", about: "Push an image to a registry", long: "", phase: 1, flags: IMAGE_ARGS, subs: &[] },
    Cmd { name: "copy", about: "Copy an image from one registry to another", long: "", phase: 1, flags: IMAGE_ARGS, subs: &[] },
    Cmd { name: "delete", about: "Delete an image from an engine", long: "", phase: 1, flags: &[OBJECT, FORCE, OUTPUT], subs: &[] },
    Cmd { name: "prune", about: "Delete the images no container uses", long: "", phase: 1, flags: &[ENGINE, OUTPUT], subs: &[] },
    Cmd { name: "sign", about: "Sign an image (cosign, Notation)", long: "", phase: 4, flags: &[OBJECT, KEY, OUTPUT], subs: &[] },
    Cmd { name: "verify", about: "Verify an image's signature against the trust policy", long: "", phase: 4, flags: &[OBJECT, KEY, OUTPUT], subs: &[] },
    Cmd { name: "scan", about: "Scan an image for known vulnerabilities", long: "", phase: 4, flags: &[OBJECT, SCANNER, OUTPUT], subs: &[] },
    Cmd { name: "sbom", about: "The software bill of materials of an image", long: "", phase: 4, flags: &[OBJECT, OUTPUT], subs: &[] },
    Cmd { name: "convert", about: "Convert an image: OCI to SIF (Apptainer), to an Enroot squashfs, to an Incus image", long: "", phase: 2, flags: IMAGE_ARGS, subs: &[] },
];

const REGISTRY_SUBS: &[Cmd] = &[
    Cmd { name: "list", about: "List the registries csmg knows", long: "", phase: 1, flags: &[OUTPUT], subs: &[] },
    Cmd { name: "show", about: "One registry: its address, its connection, its kind (Harbor, Quay, Zot, distribution …)", long: "", phase: 1, flags: &[OBJECT, OUTPUT], subs: &[] },
    Cmd { name: "add", about: "Add a registry with its connection (credentials by reference)", long: "", phase: 1, flags: &[OBJECT, OUTPUT], subs: &[] },
    Cmd { name: "update", about: "Change a registry's connection", long: "", phase: 1, flags: &[OBJECT, OUTPUT], subs: &[] },
    Cmd { name: "remove", about: "Remove a registry", long: "", phase: 1, flags: &[OBJECT, OUTPUT], subs: &[] },
    Cmd { name: "catalog", about: "The repositories a registry holds", long: "", phase: 1, flags: &[OBJECT, OUTPUT], subs: &[] },
    Cmd { name: "tags", about: "The tags of one repository", long: "", phase: 1, flags: &[OBJECT, OUTPUT], subs: &[] },
];

const NETWORK_SUBS: &[Cmd] = &[
    Cmd { name: "list", about: "List an engine's networks", long: "", phase: 1, flags: &[ENGINE, OUTPUT], subs: &[] },
    Cmd { name: "show", about: "One network: its driver, subnet and the containers on it", long: "", phase: 1, flags: &[OBJECT, OUTPUT], subs: &[] },
    Cmd { name: "create", about: "Create a network", long: "", phase: 1, flags: &[OBJECT, LABEL, OUTPUT], subs: &[] },
    Cmd { name: "delete", about: "Delete a network (with an approval when containers are on it)", long: "", phase: 1, flags: &[OBJECT, OUTPUT], subs: &[] },
];

const VOLUME_SUBS: &[Cmd] = &[
    Cmd { name: "list", about: "List an engine's volumes", long: "", phase: 1, flags: &[ENGINE, OUTPUT], subs: &[] },
    Cmd { name: "show", about: "One volume: its driver, its size, the containers that mount it", long: "", phase: 1, flags: &[OBJECT, OUTPUT], subs: &[] },
    Cmd { name: "create", about: "Create a volume", long: "", phase: 1, flags: &[OBJECT, LABEL, OUTPUT], subs: &[] },
    Cmd { name: "delete", about: "Delete a volume (with an approval: its data is lost)", long: "", phase: 1, flags: &[OBJECT, FORCE, OUTPUT], subs: &[] },
    Cmd { name: "export", about: "Export a volume's content to an archive", long: "", phase: 1, flags: &[OBJECT, SOURCE_EXPORT, OUTPUT], subs: &[] },
    Cmd { name: "import", about: "Import an archive into a volume", long: "", phase: 1, flags: &[OBJECT, SOURCE, OUTPUT], subs: &[] },
];

const RUNTIME_SUBS: &[Cmd] = &[
    Cmd { name: "list", about: "List the runtime classes registered in an engine (crun, runc, kata, gvisor, wasm shims)", long: "", phase: 2, flags: &[ENGINE, OUTPUT], subs: &[] },
    Cmd { name: "show", about: "One runtime class: its binary, its isolation, its checks", long: "", phase: 2, flags: &[ENGINE, NAME, OUTPUT], subs: &[] },
    Cmd { name: "register", about: "Register a runtime class in an engine", long: "", phase: 2, flags: &[ENGINE, NAME, OUTPUT], subs: &[] },
    Cmd { name: "unregister", about: "Unregister a runtime class from an engine", long: "", phase: 2, flags: &[ENGINE, NAME, OUTPUT], subs: &[] },
];

const ENGINE_SUBS: &[Cmd] = &[
    Cmd { name: "list", about: "List the engines and runtimes csmg manages and the state of each provider", long: "", phase: 1, flags: &[OUTPUT], subs: &[] },
    Cmd { name: "show", about: "One engine: its provider, its connection, its version, rootful or rootless", long: "", phase: 1, flags: &[ENGINE, OUTPUT], subs: &[] },
    Cmd { name: "check", about: "Check that csmg reaches an engine with its connection", long: "", phase: 1, flags: &[ENGINE, OUTPUT], subs: &[] },
    Cmd { name: "probe", about: "Ask an engine's provider whether it runs (running, stopped, not installed, unknown)", long: "", phase: 1, flags: &[ENGINE, OUTPUT], subs: &[] },
];

const SNAPSHOT_SUBS: &[Cmd] = &[
    Cmd { name: "list", about: "List a system container's snapshots", long: "", phase: 2, flags: CT_ONE, subs: &[] },
    Cmd { name: "create", about: "Take a snapshot of a system container", long: "", phase: 2, flags: &[CONTAINER, NAME, OUTPUT], subs: &[] },
    Cmd { name: "revert", about: "Revert a system container to a snapshot (on env=prod with an approval)", long: "", phase: 2, flags: &[CONTAINER, NAME, OUTPUT], subs: &[] },
    Cmd { name: "delete", about: "Delete a snapshot", long: "", phase: 2, flags: &[CONTAINER, NAME, OUTPUT], subs: &[] },
];

const COMMANDS: &[Cmd] = &[
    Cmd {
        name: "container",
        about: "The containers, OCI and system ones: list, show, create, run, power, delete, logs, exec, stats, update, checkpoint, status",
        long: "A container is named by its endpoint URI; the scheme is its engine (podman://, docker://, containerd://, crio:// read-only, incus://, lxc://, nspawn://, openvz://, proxmox://…/lxc/). Power operations need the permission operate, create and delete the permission change, exec and attach the console permission (an audited session). Containers AO runs itself (wlen's tasks, prot's restore drills) are listed read-only with their owner.",
        phase: 0,
        flags: &[],
        subs: CONTAINER_SUBS,
    },
    Cmd { name: "pod", about: "Pods: list, show, create, start, stop, delete", long: "", phase: 0, flags: &[], subs: POD_SUBS },
    Cmd { name: "stack", about: "Stacks from a compose file, quadlet units or kube YAML: list, show, apply, down, delete", long: "", phase: 0, flags: &[], subs: STACK_SUBS },
    Cmd { name: "image", about: "Images: list, show, pull, build, tag, push, copy, delete, prune, sign, verify, scan, sbom, convert", long: "", phase: 0, flags: &[], subs: IMAGE_SUBS },
    Cmd { name: "registry", about: "Registries: list, show, add, update, remove, catalog, tags", long: "", phase: 0, flags: &[], subs: REGISTRY_SUBS },
    Cmd { name: "network", about: "An engine's networks: list, show, create, delete", long: "", phase: 0, flags: &[], subs: NETWORK_SUBS },
    Cmd { name: "volume", about: "An engine's volumes: list, show, create, delete, export, import", long: "", phase: 0, flags: &[], subs: VOLUME_SUBS },
    Cmd { name: "runtime", about: "The runtime classes of an engine — sandboxed and Wasm runtimes: list, show, register, unregister", long: "", phase: 0, flags: &[], subs: RUNTIME_SUBS },
    Cmd { name: "engine", about: "The engines and runtimes and their providers: list, show, check, probe", long: "", phase: 0, flags: &[], subs: ENGINE_SUBS },
    Cmd { name: "snapshot", about: "A system container's snapshots: list, create, revert, delete", long: "", phase: 0, flags: &[], subs: SNAPSHOT_SUBS },
    Cmd { name: "stats", about: "The CPU, memory, I/O and network use of an engine's containers", long: "", phase: 1, flags: &[ENGINE, FOLLOW, OUTPUT], subs: &[] },
    Cmd { name: "info", about: "What csmg is, and which of its commands are built", long: "", phase: 0, flags: &[OUTPUT], subs: &[] },
    Cmd { name: "docs", about: "The documents of csmg, or one of them", long: "", phase: 0, flags: &[Flag { long: "name", value: "NAME", takes: Takes::One, help: "one document by its name (architecture, commands …); empty = the list" }, OUTPUT], subs: &[] },
    Cmd { name: "config", about: "The settings of csmg and the value each has here", long: "", phase: 0, flags: &[OUTPUT], subs: &[] },
    Cmd { name: "check", about: "The self-test: the message catalogue, the settings and the command table agree", long: "", phase: 0, flags: &[OUTPUT], subs: &[] },
];

/// The family csmg.
pub static FAMILY: Family = Family {
    code: "csmg",
    binary: "aoex-csmg",
    title: "container management",
    about: "AO Platform — the csmg family CLI: container management — OCI containers and pods, system containers, sandboxed and HPC containers, Wasm modules, images and registries",
    long_about: "The family executor: every `aoex csmg <verb> …` resolves to this binary.\n\n\
        csmg manages the customer's containers: OCI containers and pods (Podman, Docker, containerd, CRI-O), system \
        containers (LXC, Incus, LXD, systemd-nspawn, OpenVZ/Virtuozzo), sandboxed runtimes (Kata, gVisor, \
        firecracker-containerd), HPC container images and instances (Apptainer, Enroot, Charliecloud, Sarus, Shifter), \
        Wasm modules (wasmtime, WasmEdge, Wasmer, runwasi), and the images and registries they come from. It is THE \
        client per container engine: wlen and prot use its providers. A member of the suite vmcs, which holds the \
        hosts under management and the combined estate view. Never the archive containers of a package — that is ctnr.",
    class: "product · application · member of vmcs · container",
    suite: Some("vmcs"),
    members: &[],
    community: "Podman, Docker, containerd, CRI-O (read), runc/crun/youki, LXC, Incus, LXD, systemd-nspawn, Apptainer, wasmtime; images (build, pull, push, copy), OCI registries, stacks (compose, quadlet, kube)",
    enterprise: "sandbox-runtime governance (Kata, gVisor, firecracker-containerd), signing enforcement and attestation, scanning gates and SBOM reporting, vendor registry APIs (Harbor, Quay, Artifactory projects, robots, replication), OpenVZ/Virtuozzo, Enroot, Sarus, Shifter",
    commands: COMMANDS,
    catalog: include_str!("../../../specs/msgs/messages.yaml"),
    settings: include_str!("../../../specs/configs/settings.yaml"),
};
