---
kind: analysis
---

# VCFT gap analysis

## AO FT Container virtualisation against 7 products

*Consumers: product management and sales engineering for vcft, the authors of vcft's why-we-win.md, vcft's engineering roadmap*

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
- The vcft column says what is built; a row that a later phase builds is graded missing and names its phase; a row built for Podman only is partial.
- The competitor cells are to verify: the research with sources per product is part of the documentation phase; a cell is filled only with a source.
- The licence tier a cell depends on is named in the cell (a community or business edition).

## 2. Feature matrix

### 2.1 vcft's own rows

| Row | Capability | vcft | Proxmox VE (LXC) | Cockpit (cockpit-podman) | Incus UI | Portainer | Rancher | OpenShift console | HPE Morpheus |
|---|---|---|---|---|---|---|---|---|---|
| C1 | OCI container lifecycle: create, run, start, stop, restart, kill, pause, delete, update | **full** — Podman (rootless, rootful, remote), update to another image with the way back; other engines P1–P2 | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| C2 | Logs, stats, top, exec and attach (exec and attach audited) | **full** — Podman; exec and attach audited (events: opened, closed) | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| C3 | Pods | **partial** — Podman pods: list, show, create, start, stop, restart, update, rollback, delete | n/a — out of its scope | to verify | n/a — out of its scope | to verify | to verify | to verify | to verify |
| C4 | Engines: Podman (rootful and rootless), Docker, containerd, CRI-O (read) | **partial** — Podman built; Docker P1, containerd and CRI-O P2 | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| C5 | System containers: LXC, Incus, LXD, systemd-nspawn, Proxmox LXC, OpenVZ | **missing** — P2–P3 | to verify | to verify | to verify | n/a — out of its scope | to verify | to verify | to verify |
| C6 | Sandboxed runtimes: Kata, gVisor, firecracker-containerd as runtime classes | **missing** — P4 | n/a — out of its scope | to verify | n/a — out of its scope | to verify | to verify | to verify | to verify |
| C7 | HPC containers: Apptainer, Enroot, Charliecloud, Sarus, Shifter | **missing** — P2–P3 | n/a — out of its scope | to verify | n/a — out of its scope | n/a — out of its scope | to verify | to verify | to verify |
| C8 | Wasm modules: wasmtime, WasmEdge, Wasmer, runwasi | **missing** — P2–P4 | n/a — out of its scope | to verify | n/a — out of its scope | to verify | to verify | to verify | to verify |
| C9 | Images: pull, build, tag, push, copy, prune | **partial** — pull (verified by digest), build, tag, push, load, save, prune, the base-image catalogue; copy P1 | n/a — out of its scope | to verify | to verify | to verify | to verify | to verify | to verify |
| C10 | Registries as connections: catalogue, tags | **missing** — P1 | n/a — out of its scope | to verify | to verify | to verify | to verify | to verify | to verify |
| C11 | Image signing and verification as policy | **full** — Podman, Docker Engine: a signature of a given key before a start, refuse, warn or allow; keyless signatures are not read | n/a — out of its scope | to verify | n/a — out of its scope | to verify | to verify | to verify | to verify |
| C12 | Vulnerability scanning with a severity gate, SBOM | **full** — Podman images, by Trivy; the date of its database in every result | n/a — out of its scope | to verify | n/a — out of its scope | to verify | to verify | to verify | to verify |
| C13 | Stacks: compose, quadlet, kube play | **full** — Podman: apply, update, rollback, down, delete | n/a — out of its scope | to verify | n/a — out of its scope | to verify | to verify | to verify | to verify |
| C14 | Checkpoint and restore (CRIU); system container snapshots | **partial** — commit snapshots on any engine; CRIU checkpoints on a rootful engine; system containers P2 | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| C15 | Rights per operation and scope, the same on CLI, REST and GUI | **full** — one permission per operation on CLI, REST and GUI (`rights.rs`) | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| C16 | AO's own containers marked read-only with their owner | **full** — label ao.owner: listed with its owner, changed by its owner only | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| C17 | REST API derived from the CLI | **full** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| C18 | Live state and events from the engines | **partial** — live by polling the engine; Podman's event stream P1 | to verify | to verify | to verify | to verify | to verify | to verify | to verify |

### 2.2 The standard row groups

- The groups and their ids: [`ao/docs/md/gap-analysis-standard-rows.md`](../../../ao/docs/md/gap-analysis-standard-rows.md).
- Notification destinations (N1–N26): vcft raises no events of its own yet, so its only notice is a run's — partial where the notifier ntfr has the destination, missing where ntfr lacks it.
- User exits (UX1–UX9): the shared parser's exit points; the commands not built yet do nothing for an exit to wrap.
- Run constraints (RC1–RC6): every command runs under wlen like every family's; graded as the fleet's shared layer.
- Event correlation (EC1–EC6): missing until vcft raises events (P1).
- Learning and fulfilment (LF): values, not grades; to fill when the activities are built.

| Row | Capability | vcft | Proxmox VE (LXC) | Cockpit (cockpit-podman) | Incus UI | Portainer | Rancher | OpenShift console | HPE Morpheus |
|---|---|---|---|---|---|---|---|---|---|
| N1 | Email (SMTP) notifications | **partial** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N2 | Generic outbound webhook (JSON POST) | **partial** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N3 | Slack | **partial** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N4 | Microsoft Teams | **partial** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N5 | Mattermost | **partial** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N6 | Google Chat | **missing** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N7 | Matrix | **partial** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N8 | Rocket.Chat | **missing** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N9 | Discord | **missing** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N10 | Telegram | **missing** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N11 | PagerDuty | **partial** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N12 | Opsgenie / Jira Service Management alerts | **partial** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N13 | Splunk On-Call (VictorOps) | **missing** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N14 | SMS | **partial** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N15 | Mobile push (ntfy, Gotify, own app) | **partial** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N16 | Prometheus Alertmanager | **partial** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N17 | Syslog / CEF | **partial** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N18 | Splunk HEC (HTTP Event Collector) | **missing** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N19 | SNMP trap | **missing** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N20 | ServiceNow incident | **missing** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N21 | Jira issue | **missing** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N22 | Own incident record (AO: an ifsv incident; elsewhere: the product's own incident or ITSM module) | **partial** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N23 | Routing per family or area, event, severity and job | **partial** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N24 | Escalation and on-call (time-based levels, on-call rotas) | **partial** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N25 | Acknowledge / resolve back (two-way with the target) | **partial** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| N26 | Throttling / de-duplication of notifications | **partial** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| UX1 | Named, documented exit points at moments of the product's operations (before, after, on failure) | **partial** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| UX2 | A no-code exit: an existing operation, job or workflow of the product attached to an exit point, with its parameters | **partial** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| UX3 | Conditions on when an exit fires (policy or job, outcome, time window, fields) | **partial** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| UX4 | A `before` exit can veto the operation, with a message the operator sees | **partial** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| UX5 | The exit is governed like the work itself: rights to attach it, approval by a second person, an audit record, its own run record, retries, timeout | **partial** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| UX6 | Script exit (shell, PowerShell, Python) with a timeout | **missing** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| UX7 | Script exit isolated: sandbox, resource limits, network and file-system restrictions | **missing** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| UX8 | Exits configured as data in layers (estate-wide and per product), through GUI, CLI and API | **partial** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| UX9 | Code-level extension: SDK, plug-ins, providers, custom node or job types | **partial** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| RC1 | Per-step time limit | **partial** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| RC2 | Per-step resource limits (CPU, memory, GPU, placement) | **partial** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| RC3 | One declaration for time and resources | **partial** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| RC4 | One enforcer for workflow steps and commands run on their own | **full** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| RC5 | The limits visible with the work | **full** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| RC6 | The end reason per step | **full** | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| EC1 | Deduplication: repeated events of the same source/key become one event, with a count / first / last seen | **missing** — P1 | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| EC2 | Rule-based grouping across sources and assets (match, key, time window) | **missing** — P1 | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| EC3 | Topology-aware root / symptom: a dependent's events grouped under the root cause | **missing** — P1 | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| EC4 | Standing correlation over the live stream (not only a one-shot command) | **missing** — P1 | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| EC5 | One notification / ticket per correlated event, not per member | **missing** — P1 | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| EC6 | Correlated events visible with their members: CLI and GUI view, drill-down to members | **missing** — P1 | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| | **Learning and fulfilment** (values, not grades) | |  |  |  |  |  |  |  |
| LF1 | Concepts before a first run | **2** (the activity, its parameters) | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| LF2.1 | GUI: run one OCI container from an image, the first time | **3** (Images ▸ Create image, Containers ▸ create, Start) | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| LF3.1 | CLI: run one OCI container from an image, the first time | **1** (`aoex vcft run container --target web --image docker.io/library/ubuntu:24.04`) | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| LF4 | Time to learn: official training to operator (administrator) level | no course yet (acds) | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| LF5 | Errors prevented before the run (E1–E8), checked after it (V) | P1 | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| LF6 | Same activity on every surface (CLI · GUI · workflow step · REST) | **4 of 4** for the built verbs — one table, one card | to verify | to verify | to verify | to verify | to verify | to verify | to verify |
| LF7.1 | Side steps for the first run | P1 | to verify | to verify | to verify | to verify | to verify | to verify | to verify |

## 3. Gaps — where vcft is behind

- The first live slice is built on Podman (C1–C3, C9, C14–C16 full or partial); the rest of the own rows close with the later phases.
- The order the gaps close in is the phase plan: P1 the first live slice, P2 the open breadth, P3 the commercial breadth, P4 the integration, P5 the GUI depth.

## 4. Outstanding features (target)

- One activity model on every surface: a VM or container operation is the same command on the CLI, a REST call, a GUI action and a workflow step, gated by the same permission.
- One client per platform shared by the families that need it (protection, snapshots, discovery, extraction), with AO's own workloads marked, not hidden.
- Policies as parameter sets: sizes and image trust are policies of the commands, not separate objects.
