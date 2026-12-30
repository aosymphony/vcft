---
kind: reference
topic: backups
---

# VCFT backups

## A container, a volume or a pod backed up, restored and tested — by prot

*Consumers: operators, engineers, workflow authors*

```sh
aoex vcft backup container --source web
aoex vcft list backups
aoex vcft verify backup --target web --restore-check 'pg_isready'
aoex vcft restore container --target web                     # lost: brought back
aoex vcft restore container --target web2 --source $AO_DATA/prot/chains/container/web
```

## The rule

- The backups are prot's: vcft writes none itself. `aoex prot backup` packs them into a prot chain, `aoex prot restore` unpacks them, `aoex prot list recoveries` lists them; they are verified, copied and archived as every prot chain.
- vcft says what belongs to the object and makes it again.

## What is in a backup

| Part | How |
|---|---|
| the definition | podman's own record of how the container (or the pod) was made: every option, its variables, its limits |
| the image | by its digest; an image no registry has (`localhost/…`) is in the backup itself |
| the volumes | every volume the container uses, named or not, with its content |
| **not** in it | directories of the host (`-v /srv/www:/www`): the result names them, `aoex prot backup` takes them; what the program wrote outside its volumes: `create snapshot` keeps that |

- The definition holds the container's variables, so passwords given as such are in the backup too: give them as Podman secrets (`--secret`), or encrypt the chain.
- A container made by another program (a compose library, a quadlet's unit) without podman's record is refused: that program makes it again; `backup volume` takes its data.

## A consistent state

| `--consistency` | While the volumes are read |
|---|---|
| `auto` | every running container that uses one of them is paused (all of a pod's, and others sharing the volume), and goes on right after |
| `stop` | they are stopped and started again: what a program writes at its end is in it. For a database without a log of its own |
| `crash` | they run on |

- The containers go on before prot packs, also when something fails.
- Each backup is whole; it stands alone. Its place until it is packed: `$AO_DATA/vcft/backup`, readable by the owner only.

## The chain

- `--target` empty: `$AO_DATA/prot/chains/container/<name>`, for a volume `volume-<name>`, for a pod `pod-<name>`. Each backup is a package of it.
- Old backups stay until prot's retention takes them: `aoex prot housekeeping retention`.

## Restore

- Under its own name the container runs again when it ran at the backup, and must be healthy. Under another name it is made beside, with volumes of its own (`<name>-<volume>`), and not started: its ports may be in use.
- Nothing that is there is written over: a container, a pod or a volume of the name refuses the restore. What a failed restore made is taken away.
- The image comes from this engine, from the backup or from its registry by its digest.
- The restored container has the label `ao.restored-from=<chain>#<package>`.
- An image rule does not hold up a restore.

## The restore test

`verify backup` restores the newest backup (or `--package-id`) under a name of its own without a network and without ports, starts it, waits until it runs and is healthy, runs `--restore-check` in it, and takes everything away. Directories of the host are there; what is written to them is thrown away. Exit 1 when it does not restore, does not run, or the check does not end with 0.

## What it works on

- Podman engines of this host, or reached over ssh. On another node of the estate the command is run there.

## What a broken-off run leaves

- Each run writes down which containers it holds still, before it holds them. A run that dies (killed, the host restarted) leaves them paused or stopped; the next `aoex vcft backup …` on this host lets them go on and removes what was left.
- Two backups at once have a directory each.

## Two objects of one name

- The chain `<name>` belongs to the object its first backup came from. An object of the same name on another engine gets the chain `<name>@<engine>`.
- A restore or a check without `--source` refuses a backup of another object than the one named.
