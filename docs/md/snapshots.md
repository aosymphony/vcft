---
kind: reference
topic: snapshots
---

# VCFT snapshots

## A container's points in time: commit and checkpoint

*Consumers: operators, engineers*

## The two kinds

| Kind | What it holds | Where it is kept | Needs |
|---|---|---|---|
| `commit` (the default) | the container's own filesystem (its writable layer on its image), not its volumes, not its memory | an image on the container's engine, `localhost/vcft-snapshot/<container>:<name>`, labelled `ao.vcft.snapshot.of=<container-uri>` | any engine, rootless too |
| `checkpoint` | the running container's whole state through CRIU: its processes, their memory, its filesystem changes | an archive, `$AO_DATA/vcft/checkpoints/<engine>/<container>/<name>.tar.gz` (`vcft.checkpoints.dir`) | a rootful engine and CRIU on its host |

- `create snapshot --snapshot-kind commit|checkpoint` takes one; `--name` names it, unique per container.
- A snapshot records its owner (the operator who asked; a prot or snap run that asked names itself), when it was taken and its retention (`--retention 7d`, empty = until deleted).
- A commit pauses the container for the moment of the commit; a checkpoint leaves it running (`--leave-running true`) unless asked to stop it.
- Checkpoint on a rootless engine is refused before anything is asked (`VCFT1052E`): Podman checkpoints only as root. This host's Podman is rootless; CRIU 3.19 is installed.

## The commands

| Command | What it does |
|---|---|
| `list snapshots --container <container>` | the container's snapshots of both kinds, newest first; empty = every container's |
| `show snapshot --container <container> --name <n>` | one snapshot: kind, time, owner, retention, size, the image or the archive |
| `create snapshot --container <container> --name <n>` | takes one (`--snapshot-kind`, `--leave-running`, `--retention`) |
| `revert snapshot --container <container> --name <n>` | the container made again from the snapshot, same name, same configuration |
| `delete snapshot --container <container> --name <n>` | the snapshot's image or archive deleted |

## Revert

- commit: the container is cloned from the snapshot's image with its own configuration (`podman container clone`: ports, mounts, environment, labels, limits), the old one deleted, the clone renamed to the container's name and started when the container was running.
- checkpoint: the container is deleted and restored from the archive under its name (`podman container restore --import`), running where it was.
- The volumes of the container are not part of a snapshot and stay as they are: a revert never touches a volume.
- A revert on env=prod needs an approval (the closed source build's four eyes).
- `--dry-run` shows the engine's calls; nothing changes.

## Snapshots and the rest of vcft

- `prune images` never deletes a commit snapshot's image.
- `delete container` leaves its snapshots; `list snapshots` still names them, with the container gone.
- A backup is not a snapshot: a snapshot lives on the container's engine, a backup in a chain of prot (`backups.md`).
