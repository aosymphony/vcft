---
kind: reference
topic: results
---

# CSMG results

*What a run of AO container management leaves behind for a person, in the three classes of results: outputs, statuses and events. CSMG declares no results of its own (no `specs/run/results.yaml`): its outputs are the engines' objects and its answers.*

## Outputs

| Command | Result | Where |
|---|---|---|
| `info` | What csmg is, and which of its commands are built | stdout (`--output text\|json`) |
| `docs` | The documents of csmg, or one of them | stdout (`--output text\|json`) |
| `config` | The settings of csmg and the value each has here | stdout (`--output text\|json`) |
| `check` | The self-test: the message catalogue, the settings and the command table agree | stdout (`--output text\|json`) |
| `policy set` | the stored policy, its next version | the policy store |
| `list …`, `show …`, `status container`, `top container`, `stats …` | the engine's objects as they are now | stdout (`--output text\|json`) |
| `create …`, `run container`, `pull image`, `build image`, `commit container`, `load image` | the container, pod, image, volume, network made on the engine | the engine's store |
| `create snapshot` | a commit image (`localhost/csmg-snapshot/<container>:<name>`) or a checkpoint archive | the engine's store; `$AO_DATA/csmg/checkpoints/` |
| `save image`, `export volume` | an archive | `--archive`, else `$AO_DATA/csmg/exports/` |
| `logs container` | the container's log | stdout |

## Statuses

- `check`: ok, or every finding (exit 1).
- A command not built yet: exit 2 and `CSMG1001E`.
- A change: `CSMG1017S` with the state before and after, or `CSMG1029E` refused with the reason (exit 1); nothing to do is said as such (exit 0).
- An engine not reached: `CSMG1012E` with the reason; a list names it among `unreached` and lists the others.

## Events

- csmg's own events (`aoex csmg list events`, `$AO_DATA/csmg/events.jsonl`): every change made, refused or failed, every console session opened and closed — when, who, the command, the target, how it ended.
- Every run's messages (Results → Messages), each with its id (`CSMG<NNNN><S|I|W|E>`, catalogue `specs/msgs/messages.yaml`).
- The events of the platforms (VM or container stopped unexpectedly, a host unreachable, a snapshot past its retention, a pool over its threshold, a scan above the policy's severity, a console session on env=prod, an operation waiting for an approval) come with the providers (target).
