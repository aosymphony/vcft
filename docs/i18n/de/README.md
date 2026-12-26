---
translated_from: {source: ../README.md, sha256: 20335b60c177f312f132632195d533be4684332d42a0d0a93092408edd399288, lang: de}
---

# vcft — FT Container-Virtualisierung

**Die Container des Kunden — OCI-Container und Pods, Systemcontainer, Sandbox- und HPC-Container, Wasm-Module — und die Images und Registries, aus denen sie kommen.** vcft ist DER Client je Container-Engine: wlen und prot nutzen seine Provider. Ein Container ist hier nie der Archivcontainer eines Pakets (das ist pkct).

> **Produkt · Anwendung · Mitglied von vift · Container** · Oberflächen: **CLI** (`aoex vcft`) · **REST** (`aoex vcft serve`, `/api/v1/vcft`) · **GUI** (Gruppe Estate operations)

- Ein Mitglied der Suite [vift](../vift/README.md), die die verwalteten Hosts und die gemeinsame Bestandsansicht hält.
- In jeder Produkt- und Suite-Installation enthalten: AO nutzt es selbst — die Provider führen ihre Container darüber aus.

## Wo es steht

- Die erste Live-Scheibe ist auf Podman gebaut (`lib/podman`): Container, Images (Pull per Digest geprüft, Build, Commit, Load, Save, der Katalog der Basis-Images), Volumes, Netzwerke, Pods, Snapshots (Commit; CRIU-Checkpoint auf einer rootful Engine), das Engine-Register und die Ereignisse von vcft.
- Plattformen: `add|verify|remove platform` stellt eine Container-Engine mit ihren Zugangsdaten unter Verwaltung (0600, von vcft geschrieben); Docker Engine (`lib/docker`: die Engine-API über einen Unix-Socket, TCP mit TLS oder ssh) und Proxmox LXC (`lib/proxmox`: die Proxmox-VE-API) listen ihre Container, starten, stoppen und starten sie neu und öffnen eine Sitzung darin; jede andere Engine der Provider-Tabelle wird mit ihrer Phase angeboten.
- Die Engines neben Podman haben ihre Clients in `lib/engines`: containerd (und sein CRI), CRI-O, Incus, LXD, LXC, systemd-nspawn, Apptainer, Enroot, podman-hpc, Charliecloud, Sarus und wasmtime — Container gelistet, gestartet, gestoppt und neu gestartet, wo die Engine die Handlung hat, ihre Logs gelesen, die auditierte Sitzung geöffnet; OpenVZ / Virtuozzo ist deklariert und antwortet, warum ([`docs/md/providers.md`](docs/md/providers.md)).
- 131 von 135 Kommandos sind gebaut; die vier Kommandos der Laufzeitklassen antworten `VCFT1001E` „not built yet (phase Pn …)“ und enden mit 2.
- `aoex vcft info` listet jedes Kommando und ob es gebaut ist; [`docs/md/commands.md`](docs/md/commands.md) ist dieselbe Tabelle.
- Die GUI hat die Ansichten Containers, Stacks, Images, Volumes, Networks, Pods und Events, die Container-Konsole und den Image-Assistenten.

## Das Kommando

- Aktion zuerst, das Objekt danach; die andere Reihenfolge (`aoex vcft container start`) ist dasselbe Kommando.

```
aoex vcft list containers|pods|images|base-images|volumes|networks|platforms|engines|snapshots|events
aoex vcft show container|pod|image|volume|network|engine|snapshot
aoex vcft create container|pod|image|volume|network|snapshot
aoex vcft run container
aoex vcft start|stop|restart container|pod
aoex vcft kill|pause|unpause|logs|exec|attach|top|status|update|commit container
aoex vcft stats container|engine
aoex vcft delete container|pod|image|volume|network|snapshot
aoex vcft revert snapshot
aoex vcft pull|build|tag|push|load|save image
aoex vcft prune images
aoex vcft export|import volume
aoex vcft add|verify|remove platform                # an engine under management, with its credentials
aoex vcft add|remove|verify|probe engine
aoex vcft backup|restore container|volume|pod        # through prot; verify backup tests one
aoex vcft info | docs | config | check
aoex vcft set|get policy
aoex vcft serve
```

## Open Source und Closed Source

- Open Source: Podman, Docker, Kubernetes (OpenShift, OKD, K3s — ein Cluster als Container-Plattform), containerd, CRI-O (Lesen), runc/crun/youki, LXC, Incus, LXD, systemd-nspawn, Apptainer, wasmtime; Images (Build, Pull, Push, Kopie), OCI-Registries, Stacks (compose, quadlet, kube).
- Closed Source (`vcft.enterprise`): Governance der Sandbox-Laufzeiten (Kata, gVisor, firecracker-containerd), Durchsetzung von Signaturen und Attestierung, Scan-Sperren und SBOM-Berichte, Registry-APIs der Hersteller (Projekte, Robots, Replikation von Harbor, Quay, Artifactory), OpenVZ/Virtuozzo, Enroot, Sarus, Shifter.
- Die Lizenzen: [`LICENSE`](LICENSE).

## Bauen und Testen

```sh
cargo build
cargo test
AO_VCFT_LIVE=1 CONTAINERS_STORAGE_CONF=… CONTAINERS_CONF=… cargo test -p aoex-vcft --test podman_real   # the real podman, in a store of its own
AO_VCFT_LIVE_ENGINES=<engine-dirs> cargo test -p aoex-vcft --test engines_real   # the real engines beside Podman: the directories of nerdctl, crictl, apptainer, wasmtime
scripts/aoex.sh vcft generate specs-cli     # specs/run/cli/cli.yaml from the command table
scripts/aoex.sh vcft generate man           # cli/man
```

- Die Kommandotabelle ist `lib/core/src/surface.rs`, der Podman-Provider `lib/podman`, die Clients der anderen Engines `lib/engines`, die Operationen `cli/src`; nach einer Änderung die Spec, die Man-Pages und die atomaren Karten neu erzeugen (`ao/scripts/build/gen-atomic-cards.py`, `gen-wf-scripts.py`).
- Die lokale gemeinsame Entwicklung baut über ein von Git ignoriertes `[patch]` in `.cargo/config.toml` gegen die Geschwister-Checkouts.

## Dokumente

- [`docs/md/master.md`](docs/md/master.md)
- [`docs/md/architecture.md`](docs/md/architecture.md)
- [`docs/md/processing.md`](docs/md/processing.md)
- [`docs/md/assets.md`](docs/md/assets.md)
- [`docs/md/commands.md`](docs/md/commands.md)
- [`docs/md/configs.md`](docs/md/configs.md)
- [`docs/md/policies.md`](docs/md/policies.md)
- [`docs/md/providers.md`](docs/md/providers.md)
- [`docs/md/container-types.md`](docs/md/container-types.md)
- [`docs/md/images.md`](docs/md/images.md)
- [`docs/md/image-rules.md`](docs/md/image-rules.md)
- [`docs/md/image-scans.md`](docs/md/image-scans.md)
- [`docs/md/migration.md`](docs/md/migration.md)
- [`docs/md/snapshots.md`](docs/md/snapshots.md)
- [`docs/md/console.md`](docs/md/console.md)
- [`docs/md/backups.md`](docs/md/backups.md)
- [`docs/md/plans.md`](docs/md/plans.md)
- [`docs/md/schedules.md`](docs/md/schedules.md)
- [`docs/md/results.md`](docs/md/results.md)
- [`docs/md/scripts.md`](docs/md/scripts.md)
- [`docs/md/gap-analysis.md`](docs/md/gap-analysis.md)
- [`docs/md/container-parameters.md`](docs/md/container-parameters.md)
- [`docs/md/why-we-win.md`](docs/md/why-we-win.md)
