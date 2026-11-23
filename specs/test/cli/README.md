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
| `container-power` | `list containers`, `show container`, `status container`, `start container`, `stop container`, `restart container`, `pause container`, `unpause container`, `kill container`, `update container`, `logs container`, `top container`, `stats container`, `list events` |
| `container-lifecycle` | `create container`, `run container`, `pull image`, `commit container`, `delete container` |
| `sessions` | `exec container`, `attach container` |
| `images` | `build image`, `create image`, `list images`, `show image`, `tag image`, `save image`, `load image`, `push image`, `prune images`, `delete image` |
| `volumes` | `create volume`, `list volumes`, `show volume`, `import volume`, `export volume`, `delete volume` |
| `networks` | `create network`, `list networks`, `show network`, `delete network` |
| `pods` | `create pod`, `list pods`, `show pod`, `start pod`, `stop pod`, `restart pod`, `delete pod` |
| `snapshots` | `create snapshot`, `list snapshots`, `show snapshot`, `revert snapshot`, `delete snapshot` |
| `not-built-yet` | the 29 commands of the phases P1, P2 and P4: refused with VCFT1001E, exit 2, nothing done (excluded in `specs/test/plan.yaml` until built) |
| `podman-live` | LIVE: a container's whole life on the real podman — runs only with `AO_VCFT_LIVE=1` and a store of the test's own (`CONTAINERS_STORAGE_CONF`, `CONTAINERS_CONF`) |
