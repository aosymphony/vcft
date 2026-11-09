---
kind: reference
topic: configs
---

# CSMG configuration

## The settings, the files and the environment of csmg

*Consumers: operators, deployment engineers*

- The settings catalogue is `specs/configs/settings.yaml` (the fleet's format, ao-cfgs); `aoex csmg config` shows each setting and the value it has here; `aoex cfgs set <key> <value>` changes one.

| Setting | Environment | File | Default | What |
|---|---|---|---|---|
| `csmg.runs.wl-launch` | `AO_CSMG_WL_LAUNCH` | `$AO_HOME/config/csmg/runs.env` | default | how a run of csmg reaches the workload engine wlen (daemon · spawn) |
| `csmg.runs.wl-fast` | `AO_CSMG_WL_FAST` | `$AO_HOME/config/csmg/runs.env` | default | whether a step of csmg runs as a fast wlen run |

## The places

- `$AO_HOME/csmg/` — the installed family: `bin/aoex-csmg`, man pages, specs, docs.
- `$AO_HOME/config/csmg/` — its configuration files.
- `$AO_DATA/` — its messages and the REST server's run records (`$AO_DATA/state/csmg/rest/runs/`).

## The ports

- The GUI port of csmg is the next free one of the estate's port map (`fgui-ports.map`), appended at the install.
- The REST port of `aoex csmg serve` is the GUI port + 100.
- csmg listens on nothing else, so it declares no `specs/deploy/host/ports.yaml`.

## Connections (target)

- A platform or engine is reached through a provider connection (ao-prvd connection types) with its secrets by reference (`_file`, `_env`, `_ref`) — never inline, never on a command line.
