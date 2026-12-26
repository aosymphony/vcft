---
kind: reference
topic: results
---

# VCFT results

*What a run of AO FT Container virtualisation leaves behind for a person, in the three classes of results: outputs, statuses and events. VCFT declares no results of its own (no `specs/run/results.yaml`): its outputs are the engines' objects and its answers.*

## Outputs

| Command | Result | Where |
|---|---|---|
| `info` | What vcft is, and which of its commands are built | stdout (`--output text\|json`) |
| `docs` | The documents of vcft, or one of them | stdout (`--output text\|json`) |
| `config` | The settings of vcft and the value each has here | stdout (`--output text\|json`) |
| `check` | The self-test: the message catalogue, the settings and the command table agree | stdout (`--output text\|json`) |
| `set policy` | the stored policy, its next version | the policy store |
| `list …`, `show …`, `status container`, `top container`, `stats …` | the engine's objects as they are now | stdout (`--output text\|json`) |
| `create …`, `run container`, `pull image`, `build image`, `commit container`, `load image` | the container, pod, image, volume, network made on the engine | the engine's store |
| `create snapshot` | a commit image (`localhost/vcft-snapshot/<container>:<name>`) or a checkpoint archive | the engine's store; `$AO_DATA/vcft/checkpoints/` |
| `save image`, `export volume` | an archive | `--archive`, else `$AO_DATA/vcft/exports/` |
| `logs container` | the container's log | stdout |

## Statuses

- `check`: ok, or every finding (exit 1).
- A command not built yet: exit 2 and `VCFT1001E`.
- A change: `VCFT1017S` with the state before and after, or `VCFT1029E` refused with the reason (exit 1); nothing to do is said as such (exit 0).
- An engine not reached: `VCFT1012E` with the reason; a list names it among `unreached` and lists the others.

## Events

- vcft's own events (`aoex vcft list events`, `$AO_DATA/vcft/events.jsonl`): every change made, refused or failed, every console session opened and closed — when, who, the command, the target, how it ended.
- The engine's own events in the same record (`source: engine`), while `aoex vcft watch events` follows a Podman engine: outcome `event` (created, started, paused, unpaused, renamed, removed, ended as asked or by itself with exit 0), `unexpected` (ended with another exit code and not asked through vcft, killed for memory, unhealthy), `lost` (the engine not reached); each with the engine's word (`event`), the image and the exit code.
- `watch events` answers with the counts `events`, `unexpected`, `notified` (the notices ntfr took) and `lost`.
- Repeated events as one: `aoex vcft list events --dedup true` shows the events of the same source, command, target and outcome as one row — the newest, with `count`, `first_seen` and `last_seen`; the record itself keeps every event.
- Every run's messages (Results → Messages), each with its id (`VCFT<NNNN><S|I|W|E>`, catalogue `specs/msgs/messages.yaml`).
- The events of the platforms (VM or container stopped unexpectedly, a host unreachable, a snapshot past its retention, a pool over its threshold, a scan above the policy's severity, a console session on env=prod, an operation waiting for an approval) come with the providers (target).
