---
kind: reference
topic: images
---

# VCFT images

## Where an image comes from, how it is verified, and the GUI's image wizard

*Consumers: operators, engineers*

## The five sources of `create image`

| `--source` | What is made | The engine's calls | `--image` empty = |
|---|---|---|---|
| `base:<name>` | an official base image of the catalogue (`aoex vcft list base-images`) | the pull of its reference, verified by digest | the reference (`docker.io/library/ubuntu:24.04`) |
| a registry reference (`docker.io/library/ubuntu:24.04`, `oci://quay.io/…`, with `@sha256:…` to pin it) | the image pulled from its registry | the same pull | the reference |
| `dir:<path>`, or a directory holding a `Containerfile` or `Dockerfile` | the image built from the directory | `podman build` | `localhost/<directory name>:latest` |
| `container:<container-uri>` | the container's filesystem as an image | `podman commit` | `localhost/vcft/<container>:<time>` |
| `archive:<path>` | the image in an OCI or docker archive | `podman load` | the name the archive carries |

- `create image` is the one command behind the wizard; `pull image`, `build image`, `commit container` and `load image` are the same operations with their own words.
- The image is created on the engine its `--engine` names (`<engine-uri>/image/<reference>`), else on the default engine.
- Every create is one event of vcft (`list events`), with the digest of what was made.
- `sign image` and `verify image` are about its signature: [`image-rules.md`](image-rules.md).
- `scan image` and `show sbom` are about its packages: [`image-scans.md`](image-scans.md).
- `convert image` makes a SIF or an Enroot squashfs of an image for the HPC runtimes: [`container-types.md`](container-types.md).

## Pulls through the estate's artifact repository

Every node's Podman pulls the public registries' images through arti, the estate's artifact repository (the family every estate has): its repository `containers` holds the estate's own images and the caches of docker.io, quay.io and ghcr.io (`docker-io`, `quay-io`, `ghcr-io`).

- The node kit writes the drop-in `/etc/containers/registries.conf.d/50-ao-arti.conf` (`fleet/nodes/install/arti-node.sh mirrors`, from `aoex arti show client --repo containers`); vcft writes no registry configuration.
- A pull of `docker.io/…`, `quay.io/…`, `ghcr.io/…` asks arti first (the node's own daemon, `127.0.0.1:7490/<cache>`) and the registry itself when arti cannot answer; the reference and its digest stay the registry's, so the verification below is unchanged.
- The estate's own images: `127.0.0.1:7490/containers-local/<image>:<tag>` (a push needs an arti token: `podman login 127.0.0.1:7490`), pulled through the virtual `127.0.0.1:7490/containers/<image>:<tag>`.
- What vcft takes from arti and puts there: `specs/artifacts.yaml` (the gate check-artifacts).

## A pull verified by its digest

1. The reference is read: its registry, repository, tag and digest (`docker.io` is the registry of a short name).
2. Without a digest: the registry's index of the tag is read (`podman manifest inspect`) and the digest of this host's platform (`linux/amd64` here) is taken from it.
3. With a digest (`@sha256:…` or `--digest`): that digest.
4. The image is pulled by its digest; Podman refuses content whose digest differs, so what lands is what the digest names.
5. The image's digest in the store is compared with the expected one; a difference refuses the pull (`VCFT1061E`) and removes what was pulled, unless the image was there before.
6. The tag is set on the verified image, so `docker.io/library/ubuntu:24.04` names it.
7. The answer and the event carry the digest, the index digest and how it was verified (`index` · `pinned`).

- An image that is already in the store under its digest is not pulled again; the answer says it was there.
- A registry whose index cannot be read (no answer, a private registry without credentials) refuses the pull with the reason; a pinned digest still pulls.
- Credentials are the engine's (`REGISTRY_AUTH_FILE`, `podman login`); vcft never takes a password on its command line.

## Registries as connections

A registry is `oci://<host>[:<port>]`, a repository `oci://<host>/<repository>`, an image `oci://<host>/<repository>:<tag>` or `…@sha256:<digest>`.

| command | what it does |
|---|---|
| `add registry --registry oci://<registry> [--name] [--credentials safe://…]` | asks the registry (`GET /v2/`) and keeps it: an address no registry answers at is refused |
| `update registry` | its short name, or where its login is |
| `remove registry` | takes it off the list; the registry, its images and the secret of its login are untouched |
| `list registries` | the list: name, address, where the login is — never a login |
| `show registry` | what is kept and what it answers now: reached, HTTPS or plain HTTP, how it wants to be asked (`none`, `basic`, `token`), whether the login is taken, what it is |
| `list repositories --registry oci://<registry>` | its catalogue (`GET /v2/_catalog`), page by page up to `--limit` (1000) |
| `list tags --repository oci://<registry>/<repository>` | the repository's tags (`GET /v2/<repository>/tags/list`), page by page |
| `copy image --source oci://…:<tag> --target oci://<registry>[/<repository>[:<tag>]]` | the image from one registry into another |

- The registries vcft knows are rows of `registries.yaml` in vcft's directory (the estate store's `vcft/`, else `$AO_HOME/config/vcft`).
- A login is never kept and never given on a command line: `--credentials` is a `safe://` reference to a secret that holds `<user>:<password>`; without one the engine's own login is used (`podman login`: `$REGISTRY_AUTH_FILE`, `$XDG_RUNTIME_DIR/containers/auth.json`, `~/.config/containers/auth.json`), and none where that has none.
- A registry need not be registered to be asked: `list repositories`, `list tags` and `copy image` take any `oci://` address with the engine's own login.
- A registry on this host (`localhost`, `127.0.0.1`) may speak plain HTTP; every other one is asked over HTTPS with the host's trust store.
- A registry that wants a token (Docker Hub, Quay, GHCR, Harbor) is asked for one at the realm it names, with the scope `registry:catalog:*` for the catalogue and `repository:<name>:pull` for the tags.
- A registry may keep its catalogue to itself: Docker Hub and GHCR refuse it, Quay answers an empty one to a caller without a login; the tags of a named repository are read all the same.
- What a registry is: Harbor (`/api/v2.0/systeminfo`) and Quay (`/api/v1/discovery`) say so; every other one is `distribution` — the API of the specification, and nothing more is known of it.
- `copy image` copies from registry to registry and keeps nothing on this host: `skopeo copy --all` — every platform of a multi-platform image (the host's skopeo; the setting `vcft.images.skopeo`).
- The source is read first: an image that is not there is refused before anything is written. The copy is done when the target names the source's digest; any other answer is a failure.
- A login from safe is handed to skopeo in a file of its own (mode 0600, in a directory only the caller enters) that is removed when the copy ended; the engine's own login skopeo reads itself.
- Proven: live against two distribution registries on this host (the scenario `registries-live`: quay.io into the first, on into the second, by tag and by digest) and against quay.io for the tags; a login from safe, the token of a registry's catalogue, Harbor and Quay recognised are tested on written answers only (`lib/images/src/registry.rs`).
- Not built: a registry's own objects beyond the specification (Harbor projects and robot accounts, Quay organisations), deleting a tag or a repository, a CA of its own for a registry (the host's trust store is the registry's).

## The base-image catalogue

- The catalogue is compiled into vcft (`lib/podman/src/catalog.rs`), one row per image; `providers.md` lists it.
- `list base-images` shows each with its reference and whether the default engine holds it.
- A catalogue image is pulled like any reference: verified by the digest its registry's index names at the moment of the pull.

## The image wizard (the GUI)

- A window of vcft's Images view: **Create image**; the wizard frame vvft's image wizard uses (three steps, a step bar, Back · Next · Create).
- Step 1 — Source: one of the five sources; the catalogue shows its rows with a tick where the engine holds the image; a reference, a directory, a container (picked from the list) or an archive path is typed.
- Step 2 — Build options: the image's name (`--image`, prefilled with the default the command would take; `<engine-uri>/image/<reference>` puts it on another engine than the default), for a pull the digest to pin (empty = the index's), for a build the Containerfile's name.
- Step 3 — Review: the command line the wizard runs (`aoex vcft create image …`), its dry run's calls (`--dry-run`), Create.
- Create runs the command under the caller's session (the `change` permission); the answer — the image, its digest, how it was verified — is shown, and the Images list shows the new row.

## Images and the rest of vcft

- `create container --image` takes any image of the engine, by its reference or its id; a reference the engine does not hold is pulled first, verified the same way.
- A snapshot of kind commit is an image (`localhost/vcft-snapshot/<container>:<name>`), labelled with its container; `list images` shows it, `list snapshots` names it.
- `prune images` deletes the images no container uses, a snapshot image never (it carries the label `ao.vcft.snapshot`). `--all true` deletes every unused one, but not the former image a `rollback` of a container or a stack needs (`localhost/vcft-previous/…`); one that came into use meanwhile stays and is named.
