---
kind: reference
topic: plans
---

# CSMG plans

*What AO container management will run, and when — as the workflow engine plans it. CSMG ships no plan of its own; its scheduled commands stand in the engine's plan with every other family's ([`ao-wfen/docs/md/plans.md`](../../../ao-wfen/docs/md/plans.md)).*

## The plan

```sh
aoex wfen plan --hours 24                  # what runs in the next 24 hours
aoex wfen plan --project <project>         # one project's runs, to its end
```

## Projects

- Moving a service from one engine to another, or rolling out signed images, is a project: its automated steps are csmg commands (`image copy`, `stack apply`), its manual steps are `work:` steps planned in ao-proj.
- In phase P0 no command of the family changes anything; a plan can name them, and they answer "not built yet".
