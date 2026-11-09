---
kind: reference
topic: commands
---

# CSMG commands

## Every csmg command — its purpose and its phase

*Consumers: operators, engineers, workflow authors*

- The table is generated from the command (`aoex csmg info --output json`); `aoex csmg <command> --help` gives each one's parameters.
- Phase P0 = built; a command of a later phase answers `CSMG1001E` "not built yet" and exits 2.
- Every command also takes `--policy <name>|none` (the fleet's parameter policies); `policy set | get` stores and reads them.
- `aoex csmg serve` is the family's REST API (`/api/v1/csmg`).

| Command | Sub-command | Group | Purpose | Phase |
|---|---|---|---|---|
| `container` | `list` | execute | List the containers of the registered engines, OCI and system ones together | P1 |
| `container` | `show` | execute | One container: its image, runtime, state, limits, mounts, ports, labels and owner | P1 |
| `container` | `create` | execute | Create a container from an image, without starting it | P1 |
| `container` | `run` | execute | Create a container from an image and start it | P1 |
| `container` | `start` | execute | Start a container | P1 |
| `container` | `stop` | execute | Stop a container | P1 |
| `container` | `restart` | execute | Restart a container | P1 |
| `container` | `kill` | execute | Kill a container's processes at once | P1 |
| `container` | `pause` | execute | Pause a container's processes | P1 |
| `container` | `unpause` | execute | Resume a paused container | P1 |
| `container` | `delete` | execute | Delete a container (--force: a running one too) | P1 |
| `container` | `logs` | execute | A container's log | P1 |
| `container` | `exec` | execute | Run a command inside a container (an audited session) | P1 |
| `container` | `attach` | execute | Attach to a container's console (an audited session) | P1 |
| `container` | `stats` | execute | A container's CPU, memory, I/O and network use | P1 |
| `container` | `top` | execute | The processes inside a container | P1 |
| `container` | `update` | execute | Change a container's limits or labels | P1 |
| `container` | `checkpoint` | execute | Checkpoint a running OCI container to disk (CRIU) | P2 |
| `container` | `restore` | execute | Restore an OCI container from its checkpoint | P2 |
| `container` | `status` | execute | A container's state and its health check | P1 |
| `pod` | `list` | execute | List the pods of the registered engines | P1 |
| `pod` | `show` | execute | One pod: its containers, its network, its state | P1 |
| `pod` | `create` | execute | Create a pod | P1 |
| `pod` | `start` | execute | Start a pod's containers | P1 |
| `pod` | `stop` | execute | Stop a pod's containers | P1 |
| `pod` | `delete` | execute | Delete a pod and its containers | P1 |
| `stack` | `list` | execute | List the stacks an engine runs (compose projects, quadlet units, kube plays) | P2 |
| `stack` | `show` | execute | One stack: its file, its containers, their state | P2 |
| `stack` | `apply` | execute | Bring a stack up from its compose file, quadlet directory or kube YAML | P2 |
| `stack` | `down` | execute | Take a stack down (its containers stopped and removed, its volumes kept) | P2 |
| `stack` | `delete` | execute | Delete a stack with its volumes | P2 |
| `image` | `list` | execute | List the images of an engine | P1 |
| `image` | `show` | execute | One image: its digest, layers, labels, size, history | P1 |
| `image` | `pull` | execute | Pull an image into an engine | P1 |
| `image` | `build` | execute | Build an image from a Containerfile directory | P1 |
| `image` | `tag` | execute | Give an image another name | P1 |
| `image` | `push` | execute | Push an image to a registry | P1 |
| `image` | `copy` | execute | Copy an image from one registry to another | P1 |
| `image` | `delete` | execute | Delete an image from an engine | P1 |
| `image` | `prune` | execute | Delete the images no container uses | P1 |
| `image` | `sign` | execute | Sign an image (cosign, Notation) | P4 |
| `image` | `verify` | execute | Verify an image's signature against the trust policy | P4 |
| `image` | `scan` | execute | Scan an image for known vulnerabilities | P4 |
| `image` | `sbom` | execute | The software bill of materials of an image | P4 |
| `image` | `convert` | execute | Convert an image: OCI to SIF (Apptainer), to an Enroot squashfs, to an Incus image | P2 |
| `registry` | `list` | execute | List the registries csmg knows | P1 |
| `registry` | `show` | execute | One registry: its address, its connection, its kind (Harbor, Quay, Zot, distribution …) | P1 |
| `registry` | `add` | execute | Add a registry with its connection (credentials by reference) | P1 |
| `registry` | `update` | execute | Change a registry's connection | P1 |
| `registry` | `remove` | execute | Remove a registry | P1 |
| `registry` | `catalog` | execute | The repositories a registry holds | P1 |
| `registry` | `tags` | execute | The tags of one repository | P1 |
| `network` | `list` | execute | List an engine's networks | P1 |
| `network` | `show` | execute | One network: its driver, subnet and the containers on it | P1 |
| `network` | `create` | execute | Create a network | P1 |
| `network` | `delete` | execute | Delete a network (with an approval when containers are on it) | P1 |
| `volume` | `list` | execute | List an engine's volumes | P1 |
| `volume` | `show` | execute | One volume: its driver, its size, the containers that mount it | P1 |
| `volume` | `create` | execute | Create a volume | P1 |
| `volume` | `delete` | execute | Delete a volume (with an approval: its data is lost) | P1 |
| `volume` | `export` | execute | Export a volume's content to an archive | P1 |
| `volume` | `import` | execute | Import an archive into a volume | P1 |
| `runtime` | `list` | execute | List the runtime classes registered in an engine (crun, runc, kata, gvisor, wasm shims) | P2 |
| `runtime` | `show` | execute | One runtime class: its binary, its isolation, its checks | P2 |
| `runtime` | `register` | execute | Register a runtime class in an engine | P2 |
| `runtime` | `unregister` | execute | Unregister a runtime class from an engine | P2 |
| `engine` | `list` | execute | List the engines and runtimes csmg manages and the state of each provider | P1 |
| `engine` | `show` | execute | One engine: its provider, its connection, its version, rootful or rootless | P1 |
| `engine` | `check` | execute | Check that csmg reaches an engine with its connection | P1 |
| `engine` | `probe` | execute | Ask an engine's provider whether it runs (running, stopped, not installed, unknown) | P1 |
| `snapshot` | `list` | execute | List a system container's snapshots | P2 |
| `snapshot` | `create` | execute | Take a snapshot of a system container | P2 |
| `snapshot` | `revert` | execute | Revert a system container to a snapshot (on env=prod with an approval) | P2 |
| `snapshot` | `delete` | execute | Delete a snapshot | P2 |
| `stats` |  | execute | The CPU, memory, I/O and network use of an engine's containers | P1 |
| `info` |  | execute | What csmg is, and which of its commands are built | P0 |
| `docs` |  | execute | The documents of csmg, or one of them | P0 |
| `config` |  | execute | The settings of csmg and the value each has here | P0 |
| `check` |  | execute | The self-test: the message catalogue, the settings and the command table agree | P0 |
| `policy` | `set`, `get` | govern | the fleet's parameter policies (ao-clap) | P0 |
| `serve` | | — | the REST API of csmg (ao-clap) | P0 |

## Examples

```sh
aoex csmg info
aoex csmg container list --target podman://h1
aoex csmg container run --target podman://h1/web --image oci://docker.io/library/nginx:1.27 --publish 8080:80
aoex csmg policy set --command "image pull" --name trusted --label trust=signed
```

- `aoex csmg info` answers today.
- `aoex csmg container run --target podman://h1/web --image oci://docker.io/library/nginx:1.27` answers "not built yet" with its phase and exits 2.
