---
kind: reference
topic: schedules
---

# VCFT schedules

*When AO fault-tolerant virtualisation of containers's commands run. VCFT ships no schedule; every command runs when it is called, or when a stored command with a schedule calls it (wfen).*

## Schedules this family is made for (target)

- The image hygiene: dangling images pruned, old tags reported (`image-hygiene`).
- A stack update in a maintenance window (`stack-update`).
- They are wfen's command templates with schedules — the one command with its parameters, and when it runs; no family-own scheduler.
