---
kind: reference
topic: backups
---

# VCFT backups

## A container, a volume or a pod backed up and restored — by prot, through vcft's cards

*Consumers: operators, engineers, workflow authors*

## The rule

- Backup and restore are prot's: vcft holds no backup logic of its own.
- vcft's `backup container|volume|pod`, `restore container|volume|pod` and `list backups` are CARDS (`specs/run/wf/base/`): each card's one step calls prot.
- prot reaches the container through vcft's commands (vcft is the client per container engine): prot's container kind is the only place that knows how a container becomes a backup.
- The same pattern as vvft's `backup vm`, `restore vm` and `list backups` (prot `docs/md/vm-backup.md`): the family's card is the front, prot's `backup` and `restore` cards pick their path by the source's or the target's kind.
- Phase P4: the cards come with prot's container kind; until then the commands answer "not built yet" (`VCFT1001E`, exit 2).

## vcft's cards (target)

| Card | Its one step | Musts | Defaults |
|---|---|---|---|
| `backup container` | `aoex prot backup --source-type container --source <container-uri> --target-type fs --target <chain> --target-copy-policy none --consistency <c>` | `--source` (the container) | `--target` (the chain) empty = `$AO_DATA/prot/chains/container/<name>`, `--consistency auto` |
| `backup volume` | the same, `--source <engine-uri>/volume/<name>` | `--source` (the volume) | `--target` (the chain) empty = `$AO_DATA/prot/chains/container/volume-<name>` |
| `backup pod` | the same, `--source <engine-uri>/pod/<name>` | `--source` (the pod) | `--target` (the chain) empty = `$AO_DATA/prot/chains/container/pod-<name>`; every container of the pod and their volumes |
| `restore container` | `aoex prot restore --source <chain> --target <container-uri> --package-id <id> --identity auto` | `--target` | `--source` (the chain) as the backup's, `--package-id` empty = the newest |
| `restore volume` | the same, `--target <engine-uri>/volume/<name>` | `--target` | as above |
| `restore pod` | the same, `--target <engine-uri>/pod/<name>` | `--target` | as above |
| `list backups` | `aoex prot recovery list --source <chain>` | — | `--target` empty = every chain under `$AO_DATA/prot/chains/container` |

A backup reads the object (`--source`) and writes the chain (`--target`); a restore reads the chain (`--source`) and writes the object (`--target`) — as prot's backup and restore. The old spellings (`backup … --target <object> --chain <chain>`, `restore … --chain <chain>`) are refused, the message naming the new flags.

- One chain per container, by its name; its packages are its backups: `aoex prot recovery list`, `restore`, `restore drill`, `archive` work on it as on every prot chain.
- `--consistency`: `auto` = a checkpoint of the running state where the engine is rootful (CRIU), else the container's filesystem committed with the container paused for that instant; `checkpoint` = refused on a rootless engine; `commit` = never a checkpoint.
- `--dry-run` passes to the prot step: the calls it would make, nothing written.

## prot's container kind (target, in prot)

| prot | Card | Steps | Chosen when |
|---|---|---|---|
| `backup` | `backup.yaml` | alternative `container`: `aoex prot backup container …` | the source is a container, a volume or a pod (`podman://…`) |
| `backup container` (internal) | `backup.container.yaml` | `aoex prot backup container execute … \| aoex pkmg pack --source stream:- --source-type stream --target <chain> --target-type fs --target-copy-policy none` | — |
| `restore` | `restore.yaml` | alternative `container`: `aoex prot restore container …` | the target is a container, a volume or a pod |
| `restore container` (internal) | `restore.container.yaml` | `aoex pkmg unpack` of the package into `<work>/view` → `aoex prot restore container execute --view` | — |

### What `backup container execute` does

| Step | What | vcft's command it calls |
|---|---|---|
| read | the container: its configuration, image, mounts, state | `aoex vcft show container --output json` |
| hold | a point in time: a checkpoint (rootful) or a commit snapshot `prot-<tag>-<point>` | `aoex vcft create snapshot` |
| image | the snapshot's image as an OCI archive (a checkpoint's archive as it is) | `aoex vcft save image` |
| volumes | each named volume the container mounts, as a tar | `aoex vcft export volume` |
| stream | `container.json` (the record), `image.oci.tar`, `volumes/<name>.tar` — the extract stream into `pkmg pack` | — |
| release | the hold's snapshot deleted, also after a failure | `aoex vcft delete snapshot` |

### What `restore container execute --view` does

- `load image` of `image.oci.tar`, `create volume` + `import volume` of each `volumes/<name>.tar`, `create container` from `container.json` with `--image` the loaded one; a checkpoint's archive is restored running (`revert snapshot`, a rootful engine).
- `--identity auto`: the backed-up name where `--target` names it and it is gone, else `<name>-restored`; a container that is there under the name is refused unless `--force-overwrite true`.
- The restored container is labelled `ao.restored-from=<chain>#<package-id>`.
- prot's restore drill makes the restored container without network (`--network none`) and runs the drill's check inside it.

## Where it stands

- Designed here, on the pattern vvft's `backup vm` follows (agent vm-backup: prot's `backup vm`, `restore vm`, the extract stream into `pkmg pack --source stream:-`).
- Built when vm-backup's prot changes are on main: prot's container kind beside its VM kind, then vcft's cards in place of the planned commands.
- The commands are in vcft's table at phase P4, so `aoex vcft backup container --help` shows them and a call answers "not built yet".
