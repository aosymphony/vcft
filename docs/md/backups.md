---
kind: reference
topic: backups
---

# CSMG backups

## A container, a volume or a pod backed up and restored — by prot, through csmg's cards

*Consumers: operators, engineers, workflow authors*

## The rule

- Backup and restore are prot's: csmg holds no backup logic of its own.
- csmg's `backup container|volume|pod`, `restore container|volume|pod` and `list backups` are CARDS (`specs/run/wf/base/`): their steps call prot.
- prot reaches the container through csmg's commands (csmg is the client per container engine): prot's container kind is the only place that knows how a container becomes a backup.
- The same pattern as vmmg's `backup vm` and `restore vm`.
- Phase P4: the cards come with prot's container kind; until then the commands answer "not built yet" (`CSMG1001E`, exit 2).

## The cards (target)

| Card | Its step | Musts | Defaults |
|---|---|---|---|
| `backup container` | `aoex prot backup asset --source <container-uri> --target <chain>` | `--target` (the container) | `--chain` empty = `$AO_DATA/prot/chains/csmg/<engine>/<container>/chain`, `--kind commit` (checkpoint on a rootful engine), `--with-volumes true` |
| `backup volume` | `aoex prot backup asset --source <engine-uri>/volume/<name> --target <chain>` | `--target` (the volume) | `--chain` empty = `…/csmg/<engine>/volume/<name>/chain` |
| `backup pod` | `aoex prot backup asset --source <engine-uri>/pod/<name> --target <chain>` | `--target` (the pod) | `--chain` empty = `…/csmg/<engine>/pod/<name>/chain`, every container of the pod, their volumes |
| `restore container` | `aoex prot restore --source <chain> --target <container-uri> --package-id <id>` | `--target`, `--chain` | `--package-id` empty = the newest, `--identity new`, `--start false` |
| `restore volume` | the same, `--target <engine-uri>/volume/<name>` | `--target`, `--chain` | `--package-id` empty = the newest |
| `restore pod` | the same, `--target <engine-uri>/pod/<name>` | `--target`, `--chain` | `--package-id` empty = the newest |
| `list backups` | `aoex prot recovery list --source <chain>` | — | `--target` empty = every chain under `$AO_DATA/prot/chains/csmg` |

- The chain of a backup is a prot chain (pkmg's packages), the same as every prot backup: `aoex prot recovery list`, `restore`, `restore drill`, `archive` work on it.
- `--dry-run` passes to the prot step: the calls it would make, nothing changed.

## prot's container kind (target, in prot)

| Step | What it does | csmg's command it calls |
|---|---|---|
| hold | a point in time: a commit snapshot (rootless) or a checkpoint (rootful, `--kind checkpoint`) | `aoex csmg create snapshot` |
| extract | into the run's staging directory: the configuration (`show container --output json`), the snapshot's image as an OCI archive, each named volume as a tar | `show container`, `save image`, `export volume` |
| emit | the staging directory packed into the chain | `aoex pkmg pack` (prot's `backup`) |
| release | the hold's snapshot deleted | `aoex csmg delete snapshot` |

- The endpoint table of the fleet names the kind by the scheme: `podman://…` = `ctr-podman`, a container, its `pod/` or its `volume/`.
- Restore runs the steps backwards: unpack into staging (`aoex pkmg unpack`), `load image`, `create volume` + `import volume`, `create container` from the saved configuration with `--image` the loaded one; a checkpoint is restored with `revert snapshot` on a rootful engine.
- A restored container is labelled `ao.restored-from=<chain>#<package-id>`; `--identity new` gives it a new name (`<name>-restored`), `preserve` its own (the old one must be gone).
- prot's restore drill boots the restored container without network (`--network none`) and runs the drill's check inside it.

## Where it stands

- Designed here; the cards and prot's container kind are built after vmmg's `backup vm` (agent vm-backup) has landed its prot changes, on top of them.
- The commands are in csmg's table at phase P4, so `aoex csmg backup container --help` shows them and a call answers "not built yet".
