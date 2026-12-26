---
kind: architecture
---

# VCFT processing

## How each vcft command is processed, step by step, marked built or target

*Consumers: engineers, product management, reviewers*

## A call (built)

1. `aoex vcft serve …` starts the REST API (clap `command_spec::rest`) and nothing else.
2. A released form whose words changed (`engine check`) runs as its new form (`verify engine`) and says `VCFT1010W` once (not inside a wlen job).
3. A call typed in the other order (`container start`, `image list`) is the command (`start container`, `list images`): normalized with the process's own arguments (clap `command_spec::syntax_order`), so the access check, the parser, the messages and the events see one name.
4. A call whose words name a command not built (and asks for no help) is answered at once: message `VCFT1001E` with the phase, exit 2; nothing runs.
5. The access check reads what the operation needs (`rights.rs`: read, operate, change, configure; four eyes where an edition registers such a rule — none does yet) before the shared parser, whose own check then has nothing left to do.
6. The shared parser of clap: the policies (`set | get policy`, `--policy`), the empty values, the dry run.
7. The target URI is resolved: a bare name on the default engine, the engine's scheme to its provider (`VCFT1016E` for a scheme no provider has, `VCFT1015E` exit 2 for a provider not built).
8. The provider's calls are planned (`vcft-podman`): with `--dry-run` they are shown (`8121`, `8120`) and nothing changes.
9. A change acts only from a state it can (start a stopped container, unpause a paused one); nothing to do is said, never an error.
10. A container labelled `ao.owner` is changed by its owner only (`VCFT1028E`).
11. The outcome is one catalogued message (`VCFT<NNNN>`, stderr and the family's message file), the answer on stdout (`--output text|json`) and, for a change, one event in `$AO_DATA/vcft/events.jsonl`.

## A console session (built)

1. The GUI's vcft worker takes a websocket whose first message names the container and carries the session's token; the session must hold `operate` (where the estate has accounts) and the container must run.
2. It runs `aoex vcft exec container --container <uri> --tty true` in a pseudo-terminal, with the session's token (`AO_SESSION`): the access check sees the account.
3. vcft records the session opened (`VCFT1070I`, an event), runs `podman exec -it <container> <shell>`, and records it closed with its exit and its length (`VCFT1071I`) — also when the browser closed it (SIGHUP).
4. The worker writes its own audit line of the family's messages (who, when, the container, closed).

## A pull verified by its digest (built)

1. The reference is read; the registry's index gives this platform's digest (or the pinned one is taken).
2. The image is pulled by its digest; the stored image's digest is compared; a difference refuses and removes what was pulled (`VCFT1061E`).
3. The tag is set; the answer and the event carry the digest and how it was verified.

## The compound commands

| Card | Steps | State |
|---|---|---|
| `backup container`, `backup volume`, `backup pod` | the containers that use the volumes paused → `save image` (an image of its own), `export volume` → they go on → `aoex prot backup` | built |
| `restore container`, `restore volume`, `restore pod` | `aoex prot restore` → volumes made and filled → image by its digest → container made → started | built |
| `verify backup` | the same without a network, under a name of its own → checked → taken away | built |
| `list backups` | `aoex prot list recoveries` | built |
| `container-deploy` | pull image → verify image (signature policy) → scan image (severity gate) → create container → start container → moni bind | not built |
| `image-promote` | copy image from registry A to B after verify, scan and approve | not built |
| `image-hygiene` | scheduled: prune images, report the old tags | not built |
| `stack-update` | `update stack`, with `rollback stack`, in a maintenance window | not built |
