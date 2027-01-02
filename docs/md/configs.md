---
kind: reference
topic: configs
---

# VCFT configuration

## The settings, the files and the environment of vcft

*Consumers: operators, deployment engineers*

- The settings catalogue is `specs/configs/settings.yaml` (the fleet's format, cfgs); `aoex vcft config` shows each setting and the value it has here; `aoex cfgs set key --key <key> --value <value>` changes one.

| Setting | Environment | File | Default | What |
|---|---|---|---|---|
| `vcft.runs.wl-launch` | `AO_VCFT_RUNS_WL_LAUNCH` | `$AO_HOME/config/vcft/runs.env` | default | how a run of vcft reaches the workload engine wlen (daemon · spawn) |
| `vcft.runs.wl-fast` | `AO_VCFT_RUNS_WL_FAST` | `$AO_HOME/config/vcft/runs.env` | default | whether a step of vcft runs as a fast wlen run |
| `vcft.engine.default` | `AO_VCFT_ENGINE_DEFAULT` | `$AO_HOME/config/vcft/vcft.env` | `podman:///user` | the engine of a bare name and of a command given no engine |
| `vcft.engines.file` | `AO_VCFT_ENGINES_FILE` | `$AO_HOME/config/vcft/vcft.env` | `config/vcft/engines.yaml` | DEPRECATED, removed in the next release: where a single node kept its engine registry before (under `$AO_HOME` when relative) — `aoex estm import registry --from vcft` finds it there; vcft keeps no registry of its own (the platforms are the estate inventory's rows, family estm) |
| `vcft.failover.store` | `AO_VCFT_FAILOVER_STORE` | `$AO_HOME/config/vcft/vcft.env` | empty | the directory of the failover state, the same as `vvft.failover.store`, on a filesystem every node mounts; empty = the estate store; a store on the node's own disk is refused |
| `vcft.estate.store`, `vcft.estate.system-podman`, `vcft.class.<class>.acts`, `.match`, `.nodes` | `AO_VCFT_ESTATE_STORE`, `AO_VCFT_ESTATE_SYSTEM_PODMAN`, `AO_VCFT_CLASS_<CLASS>_ACTS`, `_MATCH`, `_NODES` | `$AO_HOME/config/vcft/vcft.env` | — | DEPRECATED, removed in the next release: read as `estm.estate.store`, `estm.collect.system-podman` (default `sudo`), `estm.class.<class>.acts`, `.match`, `.nodes` (family estm) where those are not set, with `VCFT1093W` |
| `vcft.events.poll` | `AO_VCFT_EVENTS_POLL` | `$AO_HOME/config/vcft/vcft.env` | `10` | the seconds between two lists of the containers where `watch events` follows an engine by its lists, and between two attempts to have a Docker engine's stream again (1 to 3600) |
| `vcft.stats.store` | `AO_VCFT_STATS_STORE` | `$AO_HOME/config/vcft/vcft.env` | `none` | whether `watch events` keeps what the containers of the Podman engine it follows use over time: `obsv` writes CPU, memory and processes into the observability store (`aoex obsv write ingest`, the measurement `vcft_container`), `none` keeps nothing; a sample the store does not take is lost and said once |
| `vcft.stats.every` | `AO_VCFT_STATS_EVERY` | `$AO_HOME/config/vcft/vcft.env` | `300` | the seconds between two such samples (0 to 3600; 0 = none) |
| `vcft.events.correlation` | `AO_VCFT_EVENTS_CORRELATION` | `$AO_HOME/config/vcft/vcft.env` | empty: `$AO_HOME/config/vcft/correlation.yaml` where it is there, else the shipped rules | the correlator's rules file for `list events --correlated true` and the notices of `watch events` |
| `vcft.events.file` | `AO_VCFT_EVENTS_FILE` | `$AO_HOME/config/vcft/vcft.env` | `vcft/events.jsonl` | vcft's events (under `$AO_DATA` when relative) |
| `vcft.checkpoints.dir` | `AO_VCFT_CHECKPOINTS_DIR` | `$AO_HOME/config/vcft/vcft.env` | `vcft/checkpoints` | where checkpoint snapshots are kept (under `$AO_DATA` when relative) |
| `vcft.exports.dir` | `AO_VCFT_EXPORTS_DIR` | `$AO_HOME/config/vcft/vcft.env` | `vcft/exports` | where `save image` and `export volume` write when no `--archive` is given (under `$AO_DATA` when relative) |
| `vcft.engines.path` | `AO_VCFT_ENGINES_PATH` | `$AO_HOME/config/vcft/vcft.env` | empty (PATH) | directories searched first for the client programs of the engines beside Podman (nerdctl, crictl, incus, lxc, the lxc-* tools, machinectl, apptainer, wasmtime, curl), `:`-separated |
| `vcft.podman.binary` | `AO_VCFT_PODMAN_BINARY` | `$AO_HOME/config/vcft/vcft.env` | `podman` | the podman command |
| `vcft.images.skopeo` | `AO_VCFT_IMAGES_SKOPEO` | `$AO_HOME/config/vcft/vcft.env` | `skopeo` | the skopeo command `copy image` copies between registries with |
| `vcft.api.timeout` | `AO_VCFT_API_TIMEOUT` | `$AO_HOME/config/vcft/vcft.env` | `30` | seconds a call of a platform's API may take (Docker Engine, Proxmox LXC) |
| `vcft.podman.timeout` | `AO_VCFT_PODMAN_TIMEOUT` | `$AO_HOME/config/vcft/vcft.env` | `60` | seconds a podman call may take |
| `vcft.podman.pull-timeout` | `AO_VCFT_PODMAN_PULL_TIMEOUT` | `$AO_HOME/config/vcft/vcft.env` | `1800` | seconds a pull, build, push, load or save may take |

## The places

- `$AO_HOME/vcft/` — the installed family: `bin/aoex-vcft`, man pages, specs, docs.
- `$AO_HOME/config/vcft/` — its configuration files: `vcft.env` (the settings above), `engines.yaml` (the engine registry), `runs.env`.
- `$AO_DATA/` — its messages, its events (`vcft/events.jsonl`), its checkpoint archives (`vcft/checkpoints/`), its exports (`vcft/exports/`) and the REST server's run records (`$AO_DATA/state/vcft/rest/runs/`).
- The engines' own stores are the engines' (Podman: `~/.local/share/containers` rootless, `/var/lib/containers` rootful, or what `CONTAINERS_STORAGE_CONF` names).

## The ports

- The GUI port of vcft is the next free one of the estate's port map (`guip-ports.map`), appended at the install.
- The REST port of `aoex vcft serve` is the GUI port + 100.
- vcft listens on nothing else, so it declares no `specs/deploy/host/ports.yaml`.

## Connections

- A Podman engine is reached by its URI: the caller's own (`podman:///user`), the system socket (`podman:///system`), a remote host through ssh (`podman://h1`, `?url=` its connection URL); ssh never asks for a password (keys or an agent).
- A registry's credentials are the engine's (`REGISTRY_AUTH_FILE`, `podman login`), never on a command line.
- The other platforms will be reached through a provider connection (prvd connection types) with their secrets by reference (`_file`, `_env`, `_ref`) — never inline, never on a command line (target).

<!-- GENERATED by ao-ao/scripts/build/gen-firewall-docs.py — do not edit; source: specs/deploy/host/ports.yaml -->
## Firewall configuration

The ports the vcft family listens on, and what opens them.
The zone, the GUI and REST port blocks, the services `ao-gui` and `ao-api`, and opening or checking a port by hand are the same for every family: [the fleet's firewall](../../../ao/docs/md/firewall.md).

| port | proto | what | binds by default | opened by |
|---|---|---|---|---|
| 7870 | tcp | the GUI (its port P in `$AO_DATA/ao/guip-ports.map`) | 127.0.0.1 (`AO_GUIP_HOST`) | service `ao-gui` |
| 7970 | tcp | the REST API, `aoex vcft serve` (P + 100) | 127.0.0.1 (`--listen`) | service `ao-api` |

- 7870 is the reference host's value of P.
<!-- END GENERATED firewall -->
