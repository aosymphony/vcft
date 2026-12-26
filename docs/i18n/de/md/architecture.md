---
kind: architecture
translated_from: {source: md/architecture.md, sha256: 094e2306b5e07efd5af62a817287bb708bd05ee6700b21469054a67e232a3221, lang: de}
---

# vcft-Architektur

## AO FT Container-Virtualisierung — der Platz in der Suite, die Crates, die Objekte, die Grenzen

*Zielgruppe: Ingenieure, Architekten, technische Prüfer*

## Der Platz in der Suite

- Die Suite vift hält, was ihre Mitglieder teilen: die verwalteten Hosts, das Modell und die Endpunkt-URIs, die gemeinsame Bestandsansicht, die mitgliederübergreifenden Kommandos.
- vvft hält die Clients der VM-Plattformen, VM-Vorlagen, VM-Plattenabbilder, VM-Snapshots und eigenständige MicroVMs.
- vcft hält die Clients der Engines für OCI, Systemcontainer, HPC und Wasm, die Laufzeitklassen, Images, Registries, Signieren, Scannen und Stacks.
- Die Suite installiert ihre Mitglieder (`DEP_FAMILIES`) und ruft ihre Kommandos auf.
- Eine Plattform, die beide Mitglieder bedient: Proxmox LXC nutzt Transport und Anmeldung von vvft (`vvft-remote`); der Incus-Client von vcft ist ein eigener, für die Container, und der von vvft ein eigener, für die virtuellen Maschinen.

## Die Crates

| Crate | Pfad | Was |
|---|---|---|
| `vcft-lib-core` | `lib/core` | die Kommandotabelle (`surface.rs`: jedes Kommando, Aktion zuerst, seine Hilfe, Flags und Phase; die veröffentlichten Formen umbenannt), die Provider (`providers.rs`) und die Kommandos, die jede VIFT-Familie teilt — `info`, `docs`, `config`, `check` und die katalogisierte Antwort eines noch nicht gebauten Kommandos |
| `vcft-podman` | `lib/podman` | der Podman-Provider: die Engine, erreicht über `podman` (rootless, rootful, remote), ihre Container, Pods, Images, Volumes, Netzwerke, Statistiken und Checkpoints, aus ihren JSON-Antworten gelesen; die Aufrufe, die eine Änderung macht, getrennt gebaut, damit ein Probelauf sie zeigt; der Katalog der Basis-Images |
| `vcft-wire` | `lib/wire` | die Leitung zur API einer Engine: ein Bytestrom dorthin (ein Unix-Socket, TCP, TLS über `openssl s_client`, ssh), HTTP/1.1 über diesem Strom mit gestreamten Bodies und dem Upgrade auf einen rohen Strom, ein WebSocket-Client |
| `vcft-docker` | `lib/docker` | der Docker-Engine-Provider: die Engine-API — Version, Container, Images, die Power-Aktionen, das Log, exec (ein Kommando oder eine Shell in einem Terminal); Docker Swarm: Services, Tasks, Knoten, Stacks |
| `vcft-proxmox` | `lib/proxmox` | der Proxmox-LXC-Provider: die Container eines Proxmox-VE-Clusters über seine API mit Transport und Anmeldung von vvft (`vvft-remote`) — Liste, Zustand, die Power-Aufgaben, die Konsole (termproxy) |
| `vcft-kube` | `lib/kube` | der Kubernetes-Provider (Kubernetes, OpenShift / OKD, K3s): Namespaces, Pods, Workloads, das Log, das exec-Terminal, die Rechte der Zugangsdaten |
| `vcft-nomad` | `lib/nomad` | der Nomad-Provider über die HTTP-API des Clusters: Knoten, Jobs, die Tasks der Allocations, die Änderungen eines Jobs |
| `vcft-engines` | `lib/engines` | die Engines neben Podman und Docker, je ein Modul: containerd und das CRI, Incus, LXD, LXC, systemd-nspawn, Apptainer, Enroot, podman-hpc, Charliecloud, Sarus, wasmtime |
| `vcft-types` | `lib/types` | die Sandbox-, WebAssembly-, HPC- und Nicht-Linux-Engines: gVisor, Kata Containers, Firecracker, WasmEdge, Spin, Shifter, FreeBSD-Jails, Solaris-/illumos-Zonen, Windows-Container |
| `vcft-images` | `lib/images` | Registries gefragt, Signaturen gelesen, geschrieben und geprüft, die Antwort des Scanners bewertet |
| `aoex-vcft` | `cli` | das Kommando, eine Bibliothek und ihr Binary: der aus der Tabelle gebaute clap-Baum, die zwei Syntaxreihenfolgen (clap `command_spec::syntax_order`), die Zugriffsprüfung (`rights.rs`), das Engine-Register, die Ereignisse von vcft, die Operationen; `serve` über clap `command_spec::rest` |

- Die Tabelle ist die eine Definition: Die Man-Pages (`cli/man`), die CLI-Spec (`specs/run/cli/cli.yaml`) und die atomaren Karten (`specs/run/wf/atomic`) werden aus ihr erzeugt.
- Die Bibliothek ist das Kommando mit seinem Sockel (`ext`): Das offene Binary führt sie ohne Registrierung aus; das Closed-Source-Obermengen-Binary (cl/vcft) registriert die Abweisung eines Starts durch eine Image-Regel und `show sbom`.
- `vcft-lib-core` trägt dieselbe Engine wie `vift-lib-core`; vcft baut mit seiner eigenen Kopie, nicht mit `vift-lib-core`.

## Das Engine-Register und die Ereignisse

- Die Engines, die vcft verwaltet, werden über ihre Endpunkt-URI registriert (`add engine`, `remove engine`) als Zeilen der Art `container` im Plattformregister des Bestandsinventars (Familie estm, `estm/platforms.yaml`, gelesen und geschrieben über `estm-lib` — vcft hält kein eigenes Register), jede mit einem Kurznamen, Labels und ihrem Engine-Typ.
- Eine Liste ohne `--engine` liest jede registrierte Engine; ist keine registriert, das eigene Podman des Aufrufers (`podman:///user`).
- Eine nicht registrierte Engine wird trotzdem erreicht, wenn ein Kommando sie nennt (ad hoc), benannt nach ihrer URI.
- Die Ereignisse von vcft sind die nur anhängbare Aufzeichnung dessen, was es geändert, abgewiesen oder nicht geschafft hat, und jeder Konsolensitzung: `$AO_DATA/vcft/events.jsonl` (`vcft.events.file`), gelesen von `list events`; ein Probelauf zeichnet nichts auf.
- Was an einer Podman-Engine ohne vcft geschieht, wird dort ebenfalls geschrieben, solange `watch events` ihrem Ereignisstrom folgt (`podman events --format json --filter type=container`), markiert mit `source: engine`: Das Ende eines Containers ist `unexpected`, außer vcft selbst hat den Container beendet oder er endete von selbst mit Exit 0; einer, der wegen Speicher beendet wurde, und eine Zustandsprüfung, die auf unhealthy wechselte, sind `unexpected`; das vorzeitige Ende des Stroms ist die Engine `lost`.
- Was `unexpected` oder `lost` ist, ist eine Benachrichtigung an ntfr (`vcft.engine.container-unexpected`, `vcft.engine.lost`, kritisch, eine je Container oder Engine und Art): vcft leitet selbst nichts weiter.
- Der `user` eines Ereignisses ist, wer gefragt hat: das Konto, das die Zugriffsprüfung genannt hat, sonst das Konto, das die Sitzung des Aufrufs nennt (`AO_SESSION`, wie der GUI-Daemon, die API und die Workflow-Engine sie weiterreichen; bei usrm erfragt), sonst der Benutzer des Laufs (`AO_USER`), sonst der Betriebssystembenutzer.
- Ein Container mit dem Label `ao.owner` gehört einer AO-Familie (die Aufgaben von wlen, die Drills von prot): Er wird mit seinem Eigentümer gelistet und nur von seinem Eigentümer geändert (`VCFT1028E`).

## Die Objekte

| Objekt | Identität | Was es trägt |
|---|---|---|
| OCI-Container | `podman:///user/<name>`, `podman:///system/<name>`, `podman://h1/<name>`, `docker://h1/<name>`, `containerd://h1/<ns>/<id>`, `crio://node1/<id>` (nur lesend) | Image, Laufzeit, Zustand, Limits, Mounts, Ports, Labels, Eigentümer |
| Pod | `<engine-uri>/pod/<name>` (`podman:///user/pod/web`) | seine Container und sein Netzwerk |
| Systemcontainer | `incus://h2/<project>/<name>`, `lxc://h3/<name>`, `nspawn://h1/<machine>`, `openvz://h4/<ctid>`, `proxmox://pve1/node1/lxc/201` | dieselben `container`-Kommandos; das Schema ist die Art |
| Laufzeitklasse | `runtime:<engine-uri>#kata|gvisor|runc|crun|youki|wasmtime-shim` | in einer Engine registriert; ein Container nennt sie beim Anlegen |
| HPC-Instanz | `apptainer://h1/instance/<name>`, `enroot://h1/<name>` | nur langlaufend; Batch-Läufe gehören wlen |
| Wasm-Modul | `wasm://h1/<runtime>/<name>` | wasmtime serve, WasmEdge, Wasmer oder OCI über runwasi |
| Image | auf einer Engine `<engine-uri>/image/<reference>`; in einer Registry `oci://registry/repo:tag@digest`; `sif://h1/path.sif` | Digest, Layer, Labels, Signaturen, SBOM, Scan-Ergebnis |
| Snapshot | `<container-uri>` + sein Name | ein Commit-Image oder ein Checkpoint-Archiv (`snapshots.md`) |
| Registry | `oci://registry.example` | Harbor, Quay, Docker Hub, GHCR, Artifactory, Nexus, Zot, distribution, ECR/ACR/GCR |
| Stack | seine Compose-Datei, sein Quadlet-Verzeichnis oder sein Kube-YAML auf einer Engine | die Container, die er hochfährt |
| Netzwerk, Volume | `<engine-uri>/network/<name>`, `<engine-uri>/volume/<name>` | Netzwerke und Volumes der Engine |

- Ein Objektkommando nennt sein Objekt mit dessen eigenem Wort (`--container <uri>`, `--engine <uri>`, `--pod <uri>` …); das Schema der URI ist die Art der Plattform oder Engine, daher hat kein Kommando ein `--kind`.
- Ein bloßer Name (`web`) ist das Objekt auf der Standard-Engine (`vcft.engine.default`).
- Die Kommandos sind Aktion zuerst (`start container`); die andere Reihenfolge (`container start`) ist dasselbe Kommando, normalisiert, bevor die Zugriffsprüfung es liest.
- `--source` erscheint nur, wo ein Kommando eine Richtung hat (eine Vorlage aus einer VM, eine Image-Kopie).

## Ein Provider, mehrere Nutzer

- Die Regel: Der Client eines Providers liegt bei dem Mitglied, dessen Zweck es ist, ihn zu steuern, und andere Familien bauen mit ihm.
- Andere Familien steuern ihre eigenen Teile bei (Wiederherstellungsziele und Drill-Sandboxen von prot, Snapshots von snap, Discoverer von disc, Extraktion von extr, Aufgabenlaufzeiten von wlen); heute steuern sie eine Engine mit einem eigenen Client ([promises.md](promises.md) 3.1).
- Workloads, die AO selbst gehören, sind markiert (`ao.owner=<family>`, `ao.run=<id>`), werden nur lesend mit ihrem Eigentümer gelistet und sind außer Reichweite der Grants auf Workloads der Kunden.

## Rechte

- Jede Operation ist durch eine Berechtigung gesperrt, dieselbe auf CLI, REST und GUI (`cli/src/rights.rs`, die Karte der Zugriffsprüfung).

| Operationen | Berechtigung |
|---|---|
| list, show, status, logs, top, stats, verify, probe, info, docs, config, check | read |
| start, stop, restart, kill, pause, unpause, exec, attach (die Konsole) | operate (console, bis es sie gibt) |
| create, run, update, delete, commit, revert, pull, build, tag, push, load, save, prune, export, import (Container, Pods, Images, Volumes, Netzwerke, Snapshots) | change |
| add engine, remove engine, add platform, remove platform, import platforms, add registry, update registry, remove registry, create image-rule, delete image-rule | configure |

- Der Geltungsbereich eines Grants ist `ao:vcft:<object-kind>:<uri>`, daher kann ein Grant auf einen Host, eine Engine oder ein Label eingeengt werden.
- Zerstörende Operationen auf Workloads mit dem Label env=prod brauchen die Freigabe einer zweiten Person nur, wo eine Edition diese Regel im Sockel `ext` registriert (`four_eyes`); noch registriert sie keine Edition.
- Nur anhängbare Aufzeichnungen (Ereignisse, Konsolensitzungen, Läufe) haben kein Ändern und kein Löschen.

## Die Grenzen

| Nicht in VIFT | Eigentümer |
|---|---|
| Backup, Wiederherstellung, Recovery, Archiv und Restore-Drills von VMs und Containern (die Backup- und Wiederherstellungskommandos von vcft rufen prot, `backups.md`) | prot |
| Snapshots für Storage-Konsistenz, die während eines pack gehalten werden | snap |
| Discovery-Durchläufe unbekannter Bestände | disc |
| das Asset-Register (Hosts, VMs, Systemcontainer, Registries als Assets) | asum, geschrieben über asim |
| plattformübergreifende Migration (V2V), Re-Platforming von Containern | migr |
| Ausführen der eigenen Workloads von AO, Batch-HPC-Jobs | wlen |
| Patchen und Konfigurieren von Gästen | iclm |
| Zustandsprüfungen, Auslöser, SLA | moni |
| Metriken, Logs, Dashboards | obsv |
| Zustellung von Benachrichtigungen | ntfr |
| Workflows und Zeitpläne | wfen |
| Kubernetes-Clusterverwaltung (Installieren, Aktualisieren, Skalieren der Knoten eines Clusters) | niemand — ein Cluster ist eine Container-Plattform, die vcft über ihre API verwaltet: ihre Pods, deren Container und ihre Workloads (`providers.md`) |
| Archivcontainer in Paketen | pkct |

## Diagramme

- Jedes Bild ist eine Ansicht des erzeugten LikeC4-Modells (`aoex diag`), nie eine Zeichnung: der Kontext aus `REPOS.toml`, `family-deps.yaml` und `supporting-products.yaml`, die Schritte einer Karte aus `specs/run/wf`.
- Auf der Doku-Site ist ein Bild live, und die Schritte einer Karte werden mit Previous und Next unter dem Bild durchlaufen; die Word- und PDF-Zwillinge drucken dieselbe Ansicht.
- Dieselben Ansichten, verbunden mit dem Bestand, den disc entdeckt hat — die Assets, an denen die Familie arbeitet, nach Provider-Klasse —, sind das Fenster „Diagrams“ der GUI (`aoex diag refresh`).

<!-- diag:view fam_vcft -->
![vcft: Kontext — die Familien, die es braucht und ausführt, seine Engines und seine unterstützenden Produkte](../diagrams/likec4/fam_vcft.svg)

![aoex vcft start container: die Schritte der Karte (Ablauf)](../diagrams/likec4/flow_vcft_start_container.svg)

![aoex vcft show container: die Schritte der Karte (Ablauf)](../diagrams/likec4/flow_vcft_show_container.svg)

- Als UML-Komponente: was sie nutzt, wer sie nutzt, die Daemons, die sie mitbringt.

<!-- diag:view uml_component_vcft -->
![UML: vcft — Komponenten](../diagrams/types/uml_component_vcft.svg)

- Eine Karte als BPMN (ein gerichteter azyklischer Graph, DAG: kein Pfad führt zurück).

<!-- diag:view bpmn_vcft_show_container -->
![BPMN: aoex vcft show container](../diagrams/types/bpmn_vcft_show_container.svg)
