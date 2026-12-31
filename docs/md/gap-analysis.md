---
kind: analysis
---

# VCFT gap analysis

## AO FT Container virtualisation against 7 products

*Consumers: product management and sales engineering for vcft, the authors of vcft's why-we-win.md*

## 1. Scope and method

### 1.1 The scope rule

- A competitor is compared only where its scope matches; a row outside a product's scope is n/a, with the reason.
- A row is graded only where the product's scope covers it.
- Proxmox VE and Incus UI are compared on system containers only.
- Cockpit manages one host at a time; its multi-host rows are n/a.
- Portainer is compared in full for Docker, Podman and Swarm; its Kubernetes rows are n/a.
- Rancher, OpenShift and Morpheus are compared on node-level container rows only: Kubernetes cluster management is out of AO's scope.
- VMware vCenter and Nutanix Prism have no container rows here (their Kubernetes products are out of scope).

### 1.2 How the cells are filled

- Grades: full, full†, partial, missing, to verify.
- The vcft column says what is built; a row not built is graded missing; a row built for Podman only is partial.
- A competitor cell is filled only with a source: the cells of the rows C1–C4, C9, C10, C13, C15, C17, C19 carry the grade of the suite's gap analysis with its row (§5); every other competitor cell is to verify.
- The licence tier a cell depends on is named in the cell (a community or business edition).

## 2. Feature matrix

### 2.1 vcft's own rows

| Row | Capability | vcft | Proxmox VE (LXC) | Cockpit (cockpit-podman) | Incus UI | Portainer | Rancher | OpenShift console | HPE Morpheus |
|---|---|---|---|---|---|---|---|---|---|
| C1 | OCI container lifecycle: create, run, start, stop, restart, kill, pause, delete, update | **full** — Podman (rootless, rootful, remote), update to another image with the way back; other engines list, power and enter their containers (C4) | partial (R14) | to verify | to verify | full (R14) | partial‡ (R14) | partial‡ (R14) | to verify |
| C2 | Logs, stats, top, exec and attach (exec and attach audited) | **full** — Podman; exec and attach audited (events: opened, closed) | partial (R14) | to verify | to verify | full (R14) | partial‡ (R14) | partial‡ (R14) | to verify |
| C3 | Pods | **partial** — Podman pods: list, show, create, start, stop, restart, update, rollback, delete; Kubernetes pods: list, show, logs, exec, delete, changed through their workload; a pod of its own is not created there | n/a — out of its scope | to verify | n/a — out of its scope | full (R14) | partial‡ (R14) | partial‡ (R14) | to verify |
| C4 | Engines: Podman (rootful and rootless), Docker, containerd, CRI-O (read) | **full** — Podman (rootless, rootful, remote: everything); Docker Engine over its API (list, power, logs, exec — live: Docker Engine 29 over its unix socket; create, images, volumes and networks not built there); Docker Swarm through one of its managers (live: nodes, services, tasks; scale, restart, update, rollback, delete, a node's availability); Nomad over its HTTP API (live: the same on its jobs); containerd through nerdctl (live: rootless containerd 2.4); the CRI of containerd (live for the lists) and of CRI-O (recordings only): read, start and stop ([container-types.md](container-types.md)) | partial (R15) | to verify | to verify | partial (R15) | to verify | to verify | to verify |
| C5 | System containers: LXC, Incus, LXD, systemd-nspawn, Proxmox LXC, OpenVZ | **partial** — list, power, logs and a session on Incus (live for the reads, Incus 6.0; power on recordings), LXD and LXC (recordings only), systemd-nspawn (live for verify and the list), Proxmox LXC (live: Proxmox VE 8.4); OpenVZ / Virtuozzo declared only; made from an image, deleted and snapshotted on Incus and LXD, snapshotted on Proxmox LXC (against stand-ins); no create on LXC, systemd-nspawn and Proxmox LXC, no image list of these engines | to verify | to verify | to verify | n/a — out of its scope | to verify | to verify | to verify |
| C6 | Sandboxed runtimes: Kata, gVisor, firecracker-containerd as runtime classes | **partial** — the containers of a host engine whose runtime is gVisor (live under rootless Podman) or Kata, Firecracker microVMs on their API sockets (live), firecracker-containerd written, not run; the runtime classes of a host's Podman are listed, shown with their checks, added and removed (`list runtimes`, `show runtime`, `add runtime`, `remove runtime`; scenario `runtimes`, a stand-in runtime) | n/a — out of its scope | to verify | n/a — out of its scope | to verify | to verify | to verify | to verify |
| C7 | HPC containers: Apptainer, SingularityCE, podman-hpc, Enroot, Charliecloud, Sarus, Shifter | **partial** — Apptainer / SingularityCE instances: list, start, stop, exec, logs (live: Apptainer 1.5, unprivileged); podman-hpc: list, start, stop, restart, delete, exec, logs (live: 1.2, rootless); Enroot: root filesystems and what runs on them, exec, delete (live: 4.2, unprivileged); `convert image` from OCI to SIF and to an Enroot squashfs (live); jobs in all of them through wlen; Charliecloud: images, a session, delete (live: 0.45, unprivileged); Shifter and Sarus built, not run | n/a — out of its scope | to verify | n/a — out of its scope | n/a — out of its scope | to verify | to verify | to verify |
| C8 | Wasm modules: wasmtime, WasmEdge, Wasmer, runwasi | **partial** — wasmtime modules as processes vcft keeps (live: wasmtime 51), WasmEdge and Spin (live for kept modules and applications; their containerd shims written, not run); Wasmer and runwasi not built | n/a — out of its scope | to verify | n/a — out of its scope | to verify | to verify | to verify | to verify |
| C9 | Images: pull, build, tag, push, copy, prune | **full** — pull (verified by digest), build, tag, push, load, save, prune, the base-image catalogue on Podman; `copy image` from registry to registry through skopeo, every platform, done when the target names the source's digest (live: quay.io into a distribution registry and on into a second) | n/a — out of its scope | to verify | to verify | full (R17) | to verify | full‡ (R17) | to verify |
| C10 | Registries as connections: catalogue, tags | **full** — `add registry`, `update registry`, `remove registry`, `list registries`, `show registry` (reached, how it wants to be asked, whether the login is taken, Harbor / Quay / the distribution API), `list repositories` (the catalogue), `list tags`, page by page; the login by reference (`safe://`) or the engine's own — live against distribution registries and quay.io; a login from safe, a token registry's catalogue, Harbor and Quay recognised: tested on written answers only | n/a — out of its scope | to verify | to verify | full (R17) | to verify | full‡ (R17) | to verify |
| C11 | Image signing and verification as policy | **full** — Podman, Docker Engine: a signature of a given key before a start, refuse, warn or allow; keyless signatures are not read | n/a — out of its scope | to verify | n/a — out of its scope | to verify | to verify | to verify | to verify |
| C12 | Vulnerability scanning with a severity gate, SBOM | **full** — Podman images, by Trivy; the date of its database in every result | n/a — out of its scope | to verify | n/a — out of its scope | to verify | to verify | to verify | to verify |
| C13 | Stacks: compose, quadlet, kube play | **full** — Podman: apply, update, rollback, down, delete | n/a — out of its scope | to verify | n/a — out of its scope | full (R14) | partial‡ (R14) | partial‡ (R14) | to verify |
| C14 | Checkpoint and restore (CRIU); system container snapshots | **full†** — commit snapshots on any engine; CRIU checkpoints on a rootful engine; the snapshots of a system container on Incus, LXD and Proxmox VE (proven against stand-ins of their APIs); LXC of its own tools and systemd-nspawn have none | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| C15 | Rights per operation and scope, the same on CLI, REST and GUI | **full** — one permission per operation on CLI, REST and GUI (`rights.rs`) | partial (R23) | to verify | to verify | partial (R23) | to verify | to verify | partial (R23) |
| C16 | AO's own containers marked read-only with their owner | **full** — label ao.owner: listed with its owner, changed by its owner only | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| C17 | REST API derived from the CLI | **full** | partial‡ (R25) | to verify | to verify | full (R25) | full‡ (R25) | full‡ (R25) | to verify |
| C18 | Live state and events from the engines | **partial** — live state by polling every engine; a Podman engine's event stream followed and recorded (`watch events`: a container that ended unexpectedly, killed for memory, unhealthy, the engine lost — live on rootless Podman; each told through ntfr as `vcft.engine.container-unexpected` or `vcft.engine.lost`); a Docker engine's event stream the same way (stand-in), asked for again from the last event on when it is cut; every other engine and Kubernetes by lists compared every `vcft.events.poll` seconds, a container's restarts among them (stand-ins of Docker's and Kubernetes' APIs); the GUI is not pushed the events | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| C19 | Move a container or a pod to another host | **partial** — Podman: `migrate container`, `migrate pod`, `migrate stack` (a compose stack with its definition, all or nothing; made there from its definition, its volumes copied, taken back when it does not run there); a stop and a start, not with its memory; between two Docker engines `migrate container` over their APIs (tested against stand-ins, not on two real hosts); system containers not | full‡ (R19) | to verify | to verify | to verify | full‡ (R19) | full‡ (R19) | to verify |

### 2.2 The standard row groups

- The groups and their ids: [`ao/docs/md/gap-analysis-standard-rows.md`](../../../ao/docs/md/gap-analysis-standard-rows.md).
- Notification destinations (N1–N26): vcft's notices are a run's, its engine watch's and its failover's (`vcft.engine.container-unexpected`, `vcft.engine.lost`, through ntfr) — the grade is the notifier ntfr's for the destination: full where ntfr has the typed channel, partial where a run against the real service is missing.
- User exits (UX1–UX9): the shared parser's exit points.
- Run constraints (RC1–RC6): every command runs under wlen like every family's; graded as the fleet's shared layer.
- Event correlation (EC1–EC6): vcft records its events (`list events`, `watch events`) and shows repeated ones as one (`list events --dedup true`, EC1) and the troubles of rules and topology as correlated events (`--correlated true`, EC2, EC3; EC4 and EC5 while its watch runs); the GUI does not show them (EC6).
- Learning and fulfilment (LF): values, not grades; to fill when the activities are built.

| Row | Capability | vcft | Proxmox VE (LXC) | Cockpit (cockpit-podman) | Incus UI | Portainer | Rancher | OpenShift console | HPE Morpheus |
|---|---|---|---|---|---|---|---|---|---|
| N1 | Email (SMTP) notifications | **full** — ntfr's typed channel; vcft's notices go through ntfr | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N2 | Generic outbound webhook (JSON POST) | **full** — ntfr's typed channel; vcft's notices go through ntfr | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N3 | Slack | **full** — ntfr's typed channel; vcft's notices go through ntfr | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N4 | Microsoft Teams | **full** — ntfr's typed channel; vcft's notices go through ntfr | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N5 | Mattermost | **full** — ntfr's typed channel; vcft's notices go through ntfr | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N6 | Google Chat | **full** — ntfr's typed channel; vcft's notices go through ntfr (not proven against the real service) | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N7 | Matrix | **full** — ntfr's typed channel; vcft's notices go through ntfr | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N8 | Rocket.Chat | **full** — ntfr's typed channel; vcft's notices go through ntfr (not proven against the real service) | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N9 | Discord | **full** — ntfr's typed channel; vcft's notices go through ntfr (not proven against the real service) | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N10 | Telegram | **full** — ntfr's typed channel; vcft's notices go through ntfr (not proven against the real service) | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N11 | PagerDuty | **full** — ntfr's typed channel; vcft's notices go through ntfr | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N12 | Opsgenie / Jira Service Management alerts | **full** — ntfr's typed channel; vcft's notices go through ntfr | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N13 | Splunk On-Call (VictorOps) | **full** — ntfr's typed channel; vcft's notices go through ntfr (not proven against the real service) | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N14 | SMS | **full** — ntfr's typed channel; vcft's notices go through ntfr | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N15 | Mobile push (ntfy, Gotify, own app) | **full** — ntfr's typed channel; vcft's notices go through ntfr | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N16 | Prometheus Alertmanager | **full** — ntfr's typed channel; vcft's notices go through ntfr | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N17 | Syslog / CEF | **full** — ntfr's typed channel; vcft's notices go through ntfr | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N18 | Splunk HEC (HTTP Event Collector) | **full** — ntfr's typed channel; vcft's notices go through ntfr (not proven against the real service) | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N19 | SNMP trap | **full** — ntfr's typed channel (proven against net-snmp) | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N20 | ServiceNow incident | **partial** — ntfr's desk destination in the closed source part; no recorded run against a real instance | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N21 | Jira issue | **partial** — ntfr's desk destination in the closed source part; no recorded run against a real instance | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N22 | Own incident record (AO: an icsf incident; elsewhere: the product's own incident or ITSM module) | **full** — ntfr's desk destination `icsf`; vcft's notices take the same route | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N23 | Routing per family or area, event, severity and job | **full** — ntfr routes per family, event and severity; vcft's notices carry the family and the event name | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N24 | Escalation and on-call (time-based levels, on-call rotas) | **full** — ntfr's rotas with stand-ins and its multi-level escalation until acknowledged; vcft's notices are routed like every family's | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N25 | Acknowledge / resolve back (two-way with the target) | **partial** — ntfr reads the acknowledgement back (PagerDuty, Opsgenie, Splunk On-Call, Alertmanager); no recorded run against the real services | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N26 | Throttling / de-duplication of notifications | **full** — ntfr's suppression per route; vcft sets a dedup key per object and kind | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| UX1 | Named, documented exit points at moments of the product's operations (before, after, on failure) | **full** — every command has its points `vcft.<activity>.before`, `.after`, `.failed` (`aoex vcft exits points`); the ones vcft names stand in `specs/exits/exits.yaml` with their fields | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| UX2 | A no-code exit: an existing operation, job or workflow of the product attached to an exit point, with its parameters | **partial** — an AO command, a stored policy or a card attached with its parameters (`exits attach`); around a run an engine starts only the veto points are asked | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| UX3 | Conditions on when an exit fires (policy or job, outcome, time window, fields) | **partial** — policy, command, outcome, fields, time window and calendar (`when:`); not around a run an engine starts | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| UX4 | A `before` exit can veto the operation, with a message the operator sees | **full** — the points `veto: true` before what makes, changes, moves or deletes; a non-zero exit blocks the command with its message, exit code 4, an engine's step as well | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| UX5 | The exit is governed like the work itself: rights to attach it, approval by a second person, an audit record, its own run record, retries, timeout | **partial** — the right configure, a second person's approval, an audit record, its own run record, retries, timeout; it runs as the caller, not as the attachment's owner | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| UX6 | Script exit (shell, PowerShell, Python) with a timeout | **full** — shell and Python with a timeout, approved by a second person | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| UX7 | Script exit isolated: sandbox, resource limits, network and file-system restrictions | **full** — a transient unit: no network, a read-only file system but its scratch, limits of CPU, memory, tasks and output | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| UX8 | Exits configured as data in layers (estate-wide and per product), through GUI, CLI and API | **partial** — data in layers (estate, product, family) by CLI and file; no GUI page | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| UX9 | Code-level extension: SDK, plug-ins, providers, custom node or job types | **partial** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| RC1 | Per-step time limit | **full** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| RC2 | Per-step resource limits (CPU, memory, GPU, placement) | **partial** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| RC3 | One declaration for time and resources | **full** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| RC4 | One enforcer for workflow steps and commands run on their own | **full** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| RC5 | The limits visible with the work | **full** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| RC6 | The end reason per step | **full** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| EC1 | Deduplication: repeated events of the same source/key become one event, with a count / first / last seen | **full** — `list events --dedup true`: repeated events of the same source, command, target and outcome are one row with count, first and last time; the notices carry a dedup key per object and kind | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| EC2 | Rule-based grouping across sources and assets (match, key, time window) | **full** — `list events --correlated true`: the estate's rules file (`vcft.events.correlation`), else the shipped rules | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| EC3 | Topology-aware root / symptom: a dependent's events grouped under the root cause | **full** — a container depends on its engine: an engine that was lost and its containers' unexpected ends are one event with the engine as its root | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| EC4 | Standing correlation over the live stream (not only a one-shot command) | **full** — `watch events` keeps a correlator over the engine's events while it runs, and one started again takes up what is still open from the record, under the same key | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| EC5 | One notification / ticket per correlated event, not per member | **partial** — what `watch events` tells carries the correlated event's id as its dedup key, so ntfr sends one notice per correlated event; vcft's other notices (failover) keep their own keys | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| EC6 | Correlated events visible with their members: CLI and GUI view, drill-down to members | **partial** — the CLI (`list events --correlated true`, its members with `--output json`); no GUI view | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| | **Learning and fulfilment** (values, not grades) | |  |  |  |  |  |  |  |
| LF1 | Concepts before a first run | **2** (the activity, its parameters) | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| LF2.1 | GUI: run one OCI container from an image, the first time | **3** (Images ▸ Create image, Containers ▸ create, Start) | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| LF3.1 | CLI: run one OCI container from an image, the first time | **1** (`aoex vcft run container --container web --image docker.io/library/ubuntu:24.04`) | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| LF4 | Time to learn: official training to operator (administrator) level | no course yet (acds) | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| LF5 | Errors prevented before the run (E1–E8), checked after it (V) | not measured | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| LF6 | Same activity on every surface (CLI · GUI · workflow step · REST) | **4 of 4** for the built commands — one table, one card | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| LF7.1 | Side steps for the first run | not measured | to verify | to verify | to verify | to verify | to verify | to verify | to verify |

## 3. Gaps — where vcft is behind

- vcft's own rows: 19 — 11 full (C1, C2, C4, C9–C13, C15–C17), 1 full† (C14), 7 partial (C3, C5–C8, C18, C19), none missing.
- Behind: pods on Podman only (C3); system, sandboxed, HPC and Wasm containers are listed, powered and entered, not created, and several of their engines are tested on recordings or declared only (C5–C8); only Podman's event stream is followed, the other engines are polled (C18).

## 4. Outstanding features (target)

- One activity model on every surface: a VM or container operation is the same command on the CLI, a REST call, a GUI action and a workflow step, gated by the same permission.
- One client per platform shared by the families that need it (protection, snapshots, discovery, extraction), with AO's own workloads marked, not hidden.
- Policies as parameter sets: sizes and image trust are policies of the commands, not separate objects.

## 5. Sources of the competitor cells

- A cell with a row in brackets (R1 … R30) is the grade of that row in the suite's gap analysis of vift (the suite vcft is a member of), which compares the suite as a whole against these products; the row there names what was compared.
- **‡**: the grade rests on the product's scope as its vendor documents it in general; it was not checked again.
- **n/a**: outside the product's scope.
- A cell that still says to verify has no source yet; no product was installed or tried for these cells.
- Columns: Proxmox VE (LXC) = Proxmox VE 9.1 / 9.2; Portainer = Business Edition; Rancher = SUSE Virtualization (Harvester) 1.6 / 1.7 with Rancher; OpenShift console = Red Hat OpenShift Virtualization 4.20; HPE Morpheus = HPE Morpheus VM Essentials.
- Cockpit (cockpit-podman) and Incus UI are not columns of the suite's analysis: their cells stay to verify.
- Proxmox VE 9.1: https://proxmox.com/en/about/company-details/press-releases/proxmox-virtual-environment-9-1
- Red Hat OpenShift Virtualization 4.20: https://docs.redhat.com/en/documentation/openshift_container_platform/4.20/html/virtualization/release-notes
- HPE Morpheus VM Essentials: https://www.hpe.com/int/en/products/software/morpheus-software/virtualization.html
- SUSE Virtualization: https://documentation.suse.com/cloudnative/virtualization/v1.7/en/release-notes/v1.7.1.html
- Portainer: https://github.com/portainer/portainer ; https://hub.docker.com/r/portainer/portainer-ee
