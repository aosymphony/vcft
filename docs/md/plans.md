---
kind: reference
topic: plans
---

# VCFT plans

*What AO fault-tolerant virtualisation of containers will run, and when — as the workflow engine plans it. VCFT ships no plan of its own; its scheduled commands stand in the engine's plan with every other family's ([`wfen/docs/md/plans.md`](../../../wfen/docs/md/plans.md)).*

## The plan

- `aoex wfen plan`, what a planned run shows and the Plans windows: [the plan](../../../ao/docs/md/plans.md#the-plan).

## Projects

- Moving a service from one engine to another, or rolling out signed images, is a project: its automated steps are vcft commands (`copy image`, `apply stack`), its manual steps are `work:` steps planned in ao-proj.
- A planned command of a later phase can stand in a plan; it answers "not built yet" until its phase.
