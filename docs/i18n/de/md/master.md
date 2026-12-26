---
kind: overview
translated_from: {source: md/master.md, sha256: c10f2653f42e5e4476c8b51ec5cc4e383fe00ace5eba728a2e713c53193ff4e0, lang: de}
---

# VCFT-Master

## AO FT Container-Virtualisierung — Containerverwaltung: OCI-Container und Pods, Systemcontainer, Sandbox- und HPC-Container, Wasm-Module, Images und Registries.

*Zielgruppe: Produktmanagement, Sales Engineering, Operatoren, Ingenieure, die neu bei vcft sind*

## Was es ist

- vcft verwaltet die Container des Kunden: OCI-Container und Pods (Podman, Docker, containerd, CRI-O), Systemcontainer (LXC, Incus, LXD, systemd-nspawn, OpenVZ/Virtuozzo), Sandbox-Laufzeiten (Kata, gVisor, firecracker-containerd), HPC-Container-Images und -Instanzen (Apptainer, Enroot, Charliecloud, Sarus, Shifter) und Wasm-Module (wasmtime, WasmEdge, Wasmer, runwasi).
- Es verwaltet die Images und Registries, aus denen sie kommen: Build, Pull, Push, Kopie, Signieren, Prüfen, Scannen, SBOM.
- Es ist DER Client je Container-Engine: wlen (die eigene Aufgabenisolierung von AO) und prot (Restore-Drills) nutzen seine Provider statt eines eigenen Clients.
- Es ist ein Mitglied der Suite vift, die die verwalteten Hosts und die gemeinsame Bestandsansicht hält.
- Es ist in jeder Produkt- und Suite-Installation enthalten: AO nutzt es selbst — die Provider führen ihre Container darüber aus.
- Ein Container ist hier immer ein OCI-, System-, Sandbox- oder HPC-Container; die Archivcontainer in einem Paket gehören pkct.
- Die eigenen Workloads von AO (die Aufgaben von wlen, die Drills von prot) werden nur lesend mit ihrem Eigentümer gelistet; Batch-HPC-Jobs gehören wlen.

| Einordnung | Produkt · Anwendung · Mitglied von vift · Container |
|---|---|
| Kommando | `aoex vcft` (Binary `aoex-vcft`) |
| Meldungen | `VCFT<NNNN><severity>` (`specs/msgs/messages.yaml`) |
| REST-API | `aoex vcft serve` — `/api/v1/vcft` |
| GUI | die Fenster der Familie in der Gruppe Estate operations: Containers, Images, Volumes, Networks, Pods, Events, die Konsole |
| Suite | vift (Verwaltung von VMs und Containern) |

## Wo es steht

- Die erste Live-Scheibe von vcft ist auf Podman gebaut: Container (der ganze Lebenszyklus, Logs, exec, top, stats, Aktualisierung auf ein anderes Image und Rollback, Commit), Stacks, Images (Pull per Digest geprüft, Build, Tag, Push, Load, Save, Prune, der Katalog der Basis-Images, `create image` aus fünf Quellen), Volumes, Netzwerke, Pods, Snapshots (Commit; Checkpoint auf einer rootful Engine), das Engine-Register und die Ereignisse von vcft.
- Die GUI hat die Ansichten Containers, Stacks, Images, Volumes, Networks, Pods und Events von vcft, die Container-Konsole (ein Terminal, das Log, die Power-Aktionen, Vollbild) und den Image-Assistenten.
- [`image-rules.md`](image-rules.md) — welche Images signiert sein müssen, bevor ein Container aus ihnen startet.
- [`image-scans.md`](image-scans.md) — die bekannten Schwachstellen eines Images und eine Grenze.
- Die Kommandos sind Aktion zuerst (`aoex vcft start container`); die andere Reihenfolge ist dasselbe Kommando.
- Ein nicht gebautes Kommando antwortet `VCFT1001E` „not built yet (phase Pn …)“ und endet mit 2; es gibt nie vor, etwas getan zu haben; eine Engine, deren Provider nicht gebaut ist, antwortet `VCFT1015E`.
- `aoex vcft info` listet jedes Kommando und ob es gebaut ist.

| Zustand | Was | Kommandos |
|---|---|---|
| gebaut | der Lebenszyklus auf Podman; die Plattformen und Engines aus [`providers.md`](providers.md); Aktualisierungen mit dem Weg zurück, Stacks; Images, Registries, Kopieren und Konvertieren; Image-Regeln, Signaturen, Scans und die Stückliste; Backups über prot | 131 |
| nicht gebaut | die Laufzeitklassen (`list runtimes`, `show runtime`, `add runtime`, `remove runtime`) | 4 |

## Open Source und Closed Source

- Open Source: Podman, Docker, Kubernetes (OpenShift, OKD, K3s — ein Cluster als Container-Plattform), containerd, CRI-O (Lesen), runc/crun/youki, LXC, Incus, LXD, systemd-nspawn, Apptainer, wasmtime; Images (Build, Pull, Push, Kopie), OCI-Registries, Stacks (compose, quadlet, kube).
- Closed Source (`vcft.enterprise`): Governance der Sandbox-Laufzeiten (Kata, gVisor, firecracker-containerd), Durchsetzung von Signaturen und Attestierung, Scan-Sperren und SBOM-Berichte, Registry-APIs der Hersteller (Projekte, Robots, Replikation von Harbor, Quay, Artifactory), OpenVZ/Virtuozzo, Enroot, Sarus, Shifter.

## Die Dokumente

- [`architecture.md`](architecture.md) — der Platz in der Suite, die Crates, die Objekte, die Grenzen.
- [`processing.md`](processing.md) — wie ein Kommando verarbeitet wird, Schritt für Schritt.
- [`assets.md`](assets.md) — was verwaltet wird und was gelesen und geschrieben wird.
- [`commands.md`](commands.md) — jedes Kommando und ob es gebaut ist.
- [`container-parameters.md`](container-parameters.md) — die Parameter eines Containers im Vergleich mit Docker, Podman und Proxmox LXC.
- [`configs.md`](configs.md) — die Einstellungen und die Dateien.
- [`policies.md`](policies.md) — die Parameterrichtlinien — Größen, Vertrauen in Images.
- [`providers.md`](providers.md) — die Plattformen und Engines, ihre Reichweite und ob ihr Client gebaut ist; der Katalog der Basis-Images.
- [`container-types.md`](container-types.md) — die Containertypen Engine für Engine: Liste, Power, Konsole, Logs, wie weit jeder nachgewiesen ist, wie er erreicht wird.
- [`images.md`](images.md) — woher ein Image kommt, der per Digest geprüfte Pull, der Image-Assistent.
- [`migration.md`](migration.md) — ein Container oder ein Pod, auf einen anderen Host verschoben.
- [`snapshots.md`](snapshots.md) — die Zeitpunkte eines Containers: Commit und Checkpoint.
- [`console.md`](console.md) — die Container-Konsole in der GUI: Terminal, Log, Power, Vollbild, das Audit.
- [`backups.md`](backups.md) — Backup und Wiederherstellung von Containern, Volumes und Pods: über prot, und der Wiederherstellungstest.
- [`plans.md`](plans.md) — die Pläne und Projekte, in denen die Kommandos stehen.
- [`schedules.md`](schedules.md) — wann die Kommandos laufen.
- [`results.md`](results.md) — was ein Lauf hinterlässt.
- [`scripts.md`](scripts.md) — der Shell-Einstiegspunkt.
- [`gap-analysis.md`](gap-analysis.md) — der Vergleich mit den Wettbewerbern.
- [`why-we-win.md`](why-we-win.md) — die Positionierung.

## Diagramme

- Das Bild ist eine Ansicht des erzeugten LikeC4-Modells (`aoex diag`), nie eine Zeichnung; die Architekturseite trägt die anderen Ansichten der Familie.

![vcft: Kontext — die Familien, die es braucht und ausführt, seine Engines und seine unterstützenden Produkte](../diagrams/likec4/fam_vcft.svg)
