---
kind: reference
topic: policies
---

# CSMG policies

*A policy of AO container management is a PARAMETER policy: a named set of one command's parameters with their values, stored and versioned — the fleet policy model (ao-clap `policy-lib`).*

## The default policy of every command

- The model, precedence, entry policies, `policy set` and `policy get`, the store and the messages 8000–8099: [parameter policies in every family](../../../ao-ao/docs/md/policies.md#parameter-policies-in-every-family).

## Policies this family uses for (target)

- Container sizes are parameter policies of `container create` and `container run` (`--cpus`, `--memory`, `--runtime`).
- Image trust — the allowed registries, a required signature, the highest severity a scan may find — is a parameter policy of `image pull`, `container create` and `image verify`, applied by the command's default policy so that it always holds.
- Templates are objects, not policies.
- Schedules are wfen's: a stored command with a schedule (a power schedule, a snapshot cleanup, an image hygiene run).
