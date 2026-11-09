---
kind: architecture
---

# CSMG processing

## How each csmg command is processed, step by step, marked built or target

*Consumers: engineers, product management, reviewers*

## A call today (built)

1. `aoex csmg serve …` starts the REST API (ao-clap `command_spec::rest`) and nothing else.
2. A call whose words name a command of a later phase (and asks for no help) is answered at once: message `CSMG1001E` with the phase, exit 2; nothing is parsed further, nothing runs, no workload is handed to wlen.
3. Every other call goes through the shared parser of ao-clap: the policies (`policy set | get`, `--policy`), the empty values, the access gate, the dry run, the hand-over to wlen of a command that changes state.
4. The built verbs run: `info`, `docs`, `config`, `check`.
5. A verb answers one catalogued message (`CSMG<NNNN>`, stderr and the family's message file) and its result on stdout (`--output text|json`).

## A management call (target, P1 onwards)

1. The target URI is resolved: its scheme names the provider, its host the connection.
2. The caller's rights are checked for the operation and its scope; a destructive operation on env=prod waits for an approval.
3. The parameter policy of the command fills what the call does not set (sizes, image trust).
4. The provider's client calls the platform or engine (its API first, its CLI as the fallback; secrets by environment or file, never on the command line).
5. The outcome is a catalogued message, a JSON result, an event (msgh, delivered by ntfr routes) and, for a create or delete of an asset, an iasm ingest.
6. Live state comes from the platforms' event streams where they have one, from polling where they have none.

## The compound commands (target)

| Card | Steps | Phase |
|---|---|---|
| `container-deploy` | image pull → image verify (signature policy) → image scan (severity gate) → container create → start → moni bind | P4 |
| `image-promote` | image copy from registry A to B after verify, scan and approve | P4 |
| `image-hygiene` | scheduled: prune the dangling images, report the old tags | P4 |
| `stack-update` | pull → recreate, with rollback | P4 |
