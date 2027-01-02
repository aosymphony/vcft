# vcft — the CLI scenario suite

`scenarios.tab` is the table: one row per scenario, with its tier
(single command, or a journey). `scripts/aoex.sh vcft test cli all` executes them, one sandbox
each, reporting by name — exit 77 from a case means SKIP.

The cases are shell scripts over `common.sh`: the checkout's `aoex-vcft`, an estate of the
case's own (`AO_HOME`, `AO_DATA`, `HOME` under `CASE_TMP`) and a stand-in container engine (tier
`-fake`): `fixtures/podman-stand-in.sh` is the podman vcft calls (the setting `vcft.podman.binary`).
Its containers, images, volumes, networks and pods are files under `$STUB_DIR`, every call is in
`$STUB_DIR/calls`. No engine is asked, no registry reached, the estate's engine registry is never read.

| scenario | commands |
|---|---|
| `family` | `info`, `config`, `check`, `docs`, `list base-images` |
| `engines` | `list engines`, `add engine`, `remove engine`, `show engine`, `probe engine`, `verify engine`, `stats engine` |
| `platforms` | `list platforms`, `add platform`, `verify platform`, `remove platform`, and on a Docker Engine platform (a stand-in Engine API, `fixtures/docker-stand-in.py`) `list containers`, `list images`, `show container`, `status container`, `start container`, `stop container`, `restart container`, `logs container`, `exec container` |
| `container-power` | `list containers`, `show container`, `status container`, `start container`, `stop container`, `restart container`, `pause container`, `resume container`, `kill container`, `update container`, `logs container`, `top container`, `stats container`, `list events` |
| `container-lifecycle` | `create container`, `run container`, `pull image`, `commit container`, `delete container` |
| `container-settings` | `create container` with its user, working directory, host name, DNS, CPU pinning and weight, memory reservation, swap, process limit, devices and GPU, capabilities, read-only root, security options, logging, stop signal and timeout; the refusals |
| `sessions` | `exec container`, `attach container` |
| `files` | `list files`, `show file` — a container's files copied out (cp <name>:<path> -), never exec: entries, text shown, a binary copied out (0600), the refusals |
| `viewer-access` | an estate with accounts (AO_ACCESS_CLI=enforce): a viewer reads (`show container`, `status container`, `logs container`, `top container`, `stats container`) and is refused `list files`, `show file`, `exec container`, `attach container`, `stop container`, `kill container` with exit 3, the engine never asked; the operator's exec goes through |
| `image-rules` | `create image-rule`, `list image-rules`, `delete image-rule`, `sign image`, `verify image` — and the starts they refuse |
| `image-scans` | `scan image`, `scan images`, `list scans`, `show scan`, `show sbom` — and the starts a rule refuses by them |
| `backups` | `backup`, `restore` `container`, `volume`, `pod`, `list backups`, `verify backup` |
| `images` | `build image`, `create image`, `list images`, `show image`, `tag image`, `save image`, `load image`, `push image`, `prune images`, `delete image` |
| `volumes` | `create volume`, `list volumes`, `show volume`, `import volume`, `export volume`, `delete volume` |
| `networks` | `create network`, `list networks`, `show network`, `delete network` |
| `pods` | `create pod`, `list pods`, `show pod`, `start pod`, `stop pod`, `restart pod`, `delete pod` |
| `updates` | `run container`, `update container`, `rollback container`, `update pod`, `rollback pod`, `detect software`, `list software`, `show container` |
| `image-convert` | `convert image` — to a SIF and to an Enroot squashfs, with stand-ins of `apptainer` and `enroot` |
| `swarm` | a Docker Swarm behind a stand-in manager (`fixtures/swarm-stand-in.py`, the recorded answers of `lib/docker/fixtures`): `list nodes`, `list secrets`, `list configs`, `update node`, `delete workload`, and the refusals |
| `stacks` | `apply stack`, `update stack`, `rollback stack`, `list stacks`, `show stack`, `stop stack`, `delete stack` |
| `system-snapshots` | the same commands on a system container of Incus and of Proxmox VE (stand-ins of their APIs, `fixtures/system-stand-in.py`): its engine keeps the snapshot |
| `snapshots` | `create snapshot`, `list snapshots`, `show snapshot`, `revert snapshot`, `delete snapshot` |
| `kubernetes` | a Kubernetes cluster behind a stand-in API (`fixtures/kubernetes-stand-in.py`, the recorded answers of `lib/kube/tests/fixtures`): `add platform`, `list platforms`, `verify platform`, `remove platform`, `verify engine`, `list engines`, `probe engine`, `show engine`, `list containers`, `list pods`, `list workloads`, `show container`, `status container`, `show pod`, `logs container`, `restart workload`, `restart container`, `scale workload`, `update workload`, `rollback workload`, `delete pod` |
| `estate` | an estate of three nodes (a store of the case's own; ao02 behind a stand-in of its GUI daemon's node API, `fixtures/node-api-stand-in.py`, which checks the signature and runs the command as ao02; ao03 not answering): `list platforms` (each node's own Podman), `list containers` (one table over the nodes, its filters `--node --class --engine --state --owner`, a node's platform by its URI), `stop container` and `restart container` held to the classes' acts (infra read only), an act handed to ao02, `exec container` there refused, another account's Podman refused, `check` (the classes' findings), `import platforms` (dry run, real, again, another node's refused), a store that is not there |
| `runtimes` | the runtime classes of this host's Podman: `add runtime` (dry run, refusals, the drop-in written), `list runtimes`, `show runtime` with its checks, `remove runtime`; a class another file names is not vcft's to remove |
| `registries` | registries as connections against two stand-in registries: `add registry` (asked before it is kept; an address nothing answers at, a name taken and a login given in place of a reference refused), `list registries`, `show registry` (how it wants to be asked, whether the login is taken), `update registry`, `remove registry`; `list repositories` and `list tags` page by page, `--limit`, a registry without a catalogue, one that wants a login — refused without, answered with the engine's own (its auth file); `copy image` between the two (skopeo, a stand-in): a dry run, the copy verified by its digest, an image that is not there, a copy the target refuses; the login in no output and no event |
| `registries-live` | LIVE: two real registries (distribution) as containers of the case's own, the real skopeo — an image copied from quay.io into the first (every platform, the digest the same), from there into the second by tag and by digest, the catalogues and tags listed, both registered and shown — runs only with `AO_VCFT_LIVE=1`, podman with the image `docker.io/library/registry:2`, skopeo, and quay.io reachable |
| `podman-live` | LIVE: a container's whole life on the real podman — runs only with `AO_VCFT_LIVE=1` and a store of the test's own (`CONTAINERS_STORAGE_CONF`, `CONTAINERS_CONF`) |
| `kubernetes-live` | LIVE: a Kubernetes cluster over its API — `add platform`, `verify platform` (the rights asked, the missing grants named), `list containers`, `list pods`, `list workloads`, `show container`, `status container`, `logs container`; with a namespace of the test's own (`fixtures/kubernetes-workloads.yaml`) also `exec container` (a command and a terminal session), `restart workload`, `restart container`, `scale workload`, `delete pod` — runs only with `AO_VCFT_KUBE_LIVE=1`, `AO_VCFT_KUBE_TARGET`, `AO_VCFT_KUBE_CREDENTIALS` (`AO_VCFT_KUBE_NAMESPACE` for the changes; read only without it) |
| `jail-live` | LIVE: the jails of a real FreeBSD host over ssh (the lab VM of `fixtures/live/bsd-lab.sh`: FreeBSD's official VM image in the user's libvirt session, one jail from its own base system) — `verify engine` (the release), `list containers` (the jail stopped from its configuration, then running with jid, hostname, path), `start container`, `exec container`, `logs container` (its console log), `restart container` (a new jid), `stop container` — runs only with `AO_VCFT_JAIL_LIVE=1`, `AO_VCFT_JAIL_TARGET`, `AO_VCFT_JAIL_SSH_CONFIG`, `AO_VCFT_JAIL_NAME` |
| `parallel-operations` | stress: 24 containers started, snapshotted and stopped in parallel while 8 engines are added — no lost registry update, every event whole (`VCFT_STRESS_CONTAINERS`, `VCFT_STRESS_ENGINES`) |
| `engine-failures` | failure: the engine refuses a start, does not answer (time limit), a refused pull, a failed snapshot commit, a socket that is gone, an unwritable events file, a registry that does not parse |
| `engine-events` | an engine's own events followed and recorded (`watch events`) against the stand-in's event stream: a start and a removal are events, an end with exit 137 nobody asked for is unexpected, so are a kill for memory and an unhealthy health check, an end with exit 0 ended by itself, an end vcft was asking for is asked; the engine's housekeeping is not recorded; `list events` shows each with its source; the stream ending before its time is the engine lost (exit 1); what is unexpected or lost told through a stand-in notifier, keyed by its correlated event; `list events --correlated true` shows the troubles, one per container; another engine and a duration that is none are refused |
| `engine-lists` | an engine beside Podman followed by its lists (`watch events` on the stand-in Docker engine): an end with exit 137 nobody asked for and an unhealthy health check are unexpected and told, an end asked through vcft, one with exit 0, a new and a gone container are events; the engine not answering is lost (exit 1); an engine that is not registered is refused |
| `cluster-events` | a cluster that says when something changed (`watch events` on the stand-in Kubernetes API, listed every ten minutes): a container that ended with exit 137 is recorded within seconds, told by the watch of the pods, and is unexpected |
| `engine-events-live` | LIVE: `watch events` on the real podman's event stream — a container stopped through vcft (asked), started again and killed by podman from outside vcft (unexpected, exit 137), one run by podman alone that ends by itself (exit 0), the kill alone told through a stand-in notifier — runs only with `AO_VCFT_LIVE=1` and a store of the test's own (`CONTAINERS_STORAGE_CONF`, `CONTAINERS_CONF`) |
| `resource-pools` | a container in a resource pool of the suite (its label `pool=<name>`), the real `aoex vift` beside the stand-in engine: its share is taken before anything is pulled or made and held when the container is there; without `--cpus` and `--memory` the command's defaults are its share; a container above the pool's limit is refused by the suite's sentence, nothing pulled and nothing made; a dry run holds nothing; another organisation's account gets a pool that is not there; four creates at the same moment for a pool with room for two: two are made; `delete container` gives the share back. Skips where no `aoex-vift` is built |
| `placement-rules` | the suite's placement rules where a container is made, against a stand-in of the suite's answer to `aoex vift list placement-rules`: a host a must rule forbids is refused by the rule's name and nothing is made (`create container`, `run container`); a container the rule does not name is made; a should rule is said and the container is made; rules that cannot be read are said and hold nothing up |

## The test plan

`specs/test/plan.yaml` names the plans (gate, nightly, weekly), the policies of `specs/test/policies/` and the
commands that must have a stress and a failure test. The policies run against the same stand-in:
`AO_REPO_ROOT=<checkout> ao/scripts/run/run-test-plan.py <checkout> run --plan nightly`, the checkout's `aoex` first on PATH.

The stand-in's faults: `$STUB_DIR/fail.<podman command>` (or `fail.<command>@<name>`) makes that call fail with the
file's text, `$STUB_DIR/slow` holds the seconds every call waits.
