---
kind: reference
topic: policies
---

# CSMG policies

*A policy of AO container management is a PARAMETER policy: a named set of one command's parameters with their values, stored and versioned — the fleet policy model (ao-clap `policy-lib`).*

## The default policy of every command

- Every command has its default policy, named like the command: its parameters that have a default, with their defaults.
- `aoex csmg policy get --command <command>` shows a command's policies; `aoex csmg policy set --command <command> --name <name> --<param> <value> …` stores one.
- `aoex csmg <command> --policy <name>` runs with it; a parameter given on the call overrides the policy's value (warned, `CSMG8003W`).

## Policies this family uses for (target)

- Container sizes are parameter policies of `container create` and `container run` (`--cpus`, `--memory`, `--runtime`).
- Image trust — the allowed registries, a required signature, the highest severity a scan may find — is a parameter policy of `image pull`, `container create` and `image verify`, applied by the command's default policy so that it always holds.
- Templates are objects, not policies.
- Schedules are wfen's: a stored command with a schedule (a power schedule, a snapshot cleanup, an image hygiene run).
