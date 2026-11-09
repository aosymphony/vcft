---
kind: reference
topic: results
---

# CSMG results

*What a run of AO container management leaves behind for a person, in the three classes of results: outputs, statuses and events. CSMG declares no results of its own (no `specs/run/results.yaml`).*

## Outputs

| Command | Result | Where |
|---|---|---|
| `info` | What csmg is, and which of its commands are built | stdout (`--output text\|json`) |
| `docs` | The documents of csmg, or one of them | stdout (`--output text\|json`) |
| `config` | The settings of csmg and the value each has here | stdout (`--output text\|json`) |
| `check` | The self-test: the message catalogue, the settings and the command table agree | stdout (`--output text\|json`) |
| `policy set` | the stored policy, its next version | the policy store |

## Statuses

- `check`: ok, or every finding (exit 1).
- A command not built yet: exit 2 and `CSMG1001E`.

## Events

- Every run's messages (Results → Messages), each with its id (`CSMG<NNNN><S|I|W|E>`, catalogue `specs/msgs/messages.yaml`).
- The events of the platforms (VM or container stopped unexpectedly, a host unreachable, a snapshot past its retention, a pool over its threshold, a scan above the policy's severity, a console session on env=prod, an operation waiting for an approval) come with the providers (target).
