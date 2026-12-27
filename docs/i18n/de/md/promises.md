---
kind: analysis
topic: promises
area: common
translated_from: {source: md/promises.md, sha256: ab07f35beea71a95bcee94db57797f30b0f7285f34b73e9034c407c4db85d3e4, lang: de}
---

# AO-Containerverwaltung — das Register der Versprechen

Jeder Wert, jede These und jede Maxime des vcft-Manifests, gegenübergestellt dem Code von vcft und der Familien, denen es dient.

| Nr. | Versprechen | Stand | Nachweis | die Arbeit, die es hält |
|---|---|---|---|---|
| V1 | Einen Weg über alle Engines mehr als ein Werkzeug je Runtime | **teilweise gehalten** | eine Kommandotabelle für jede Engine, die Engine benannt durch ihre Endpunkt-URI (`lib/core/src/surface.rs`); die Engines aus [providers.md](providers.md) sind gebaut — Container werden nur auf Podman angelegt, die anderen werden gelistet, geschaltet und betreten | Lückenanalyse C4–C8 |
| V2 | Das nachgewiesene Image mehr als das gezogene Image | **gehalten** | Pulls werden per Digest geprüft (`cli/src/image.rs`); Signaturen und Scans werden vor einem Start geprüft (`cli/src/checks.rs`, `scan.rs`): Der Closed-Source-Build weist ab, der Open-Source-Build warnt | — |
| V3 | Einen Client je Engine mehr als einen Client in jeder Familie | **teilweise gehalten** | vcft hat den Podman-Client (`lib/podman`); wlen und prot steuern podman noch selbst (`wlen/lib/core/src/isolate.rs`) | wlen und prot auf vcft-podman umgestellt |
| V4 | Den festgehaltenen Container mehr als den Container, der gerade gestartet wurde | **teilweise gehalten** | jede Änderung und jede Konsolensitzung ist ein Ereignis (`cli/src/events.rs`, `$AO_DATA/vcft/events.jsonl`); kein Asset-Datensatz | Lückenanalyse C18; die Übernahme in asim (nicht gebaut) |
| 1 | Ein Container ist eine Workload wie jede andere: gestartet, gestoppt, untersucht, wiederhergestellt und außer Betrieb genommen als Aktivität von AO | **teilweise gehalten** | der Lebenszyklus ist auf Podman gebaut (`cli/src/container.rs`), Snapshots und ihr Zurücksetzen (`cli/src/snapshot.rs`); Backup und Wiederherstellung von Containern, Volumes und Pods über prot (`backup container`, `restore container`, `verify backup`; `cli/src/backup.rs`) | Lückenanalyse C14 (System-Container haben keinen Snapshot) |
| 1.1 | Jede Aktion hat ihre Parameter aufgeschrieben, ihre Rechte geprüft und ihren Lauf aufbewahrt | **gehalten** | jedes Kommando hat eine generierte atomare Karte mit allen seinen Parametern (`specs/run/wf/atomic/*.yaml`); eine Berechtigung je Operation (`cli/src/rights.rs`); jede Änderung ist ein Ereignis | — |
| 2 | Jede Art von Container wird mit denselben Worten geführt | **teilweise gehalten** | eine Kommandotabelle für jede Art, kein `--kind`, das URI-Schema nennt die Engine (`lib/core/src/surface.rs`, Moduldokumentation); System-, Sandbox-, HPC- und Wasm-Container werden gelistet, geschaltet und betreten, nicht angelegt | Lückenanalyse C1, C5, C7, C8 |
| 2.1 | OCI, System, Sandbox, HPC und Wasm unterscheiden sich in ihren Runtimes, nicht darin, wie sie geführt werden | **teilweise gehalten** | die Container einer Sandbox-, HPC- oder Wasm-Runtime werden über ihre Engine geführt (providers.md); die Kommandos der Runtime-Klassen (`list runtimes`, `show runtime`, `add runtime`, `remove runtime`) sind für das Podman eines Hosts gebaut (`cli/src/runtimes.rs`); ein System-, HPC- oder Wasm-Container wird nicht angelegt | Lückenanalyse C5–C8 |
| 3 | vcft ist der eine Client jeder Container-Engine | **teilweise gehalten** | die Clients der Engines aus providers.md sind in vcft (`lib/podman`, `cli/src/engines.rs`); OpenVZ / Virtuozzo ist nur deklariert; wlen und prot steuern podman noch selbst (Versprechen 3.1) | Lückenanalyse C4 |
| 3.1 | wlen und prot erreichen eine Engine über die Provider von vcft, nicht über eigene | **noch nicht gehalten** | keine Familie hängt von vcft ab; wlen führt podman selbst aus (`wlen/lib/core/src/isolate.rs`) | die vcft-Provider, dann wlen und prot auf sie umgestellt |
| 4 | Ein Image ist bekannt, bevor es läuft: woher es kam, wer es signiert hat, was darin ist | **gehalten** | woher ein Image kam und sein Digest werden beim Pull geprüft und festgehalten (`cli/src/image.rs`); `sign image`, `verify image`, `scan image`, `show sbom` (`cli/src/checks.rs`, `scan.rs`) | — |
| 4.1 | Signatur, Scan und Stückliste sollen Tore sein, keine Berichte, die man hinterher liest | **gehalten** | Image-Regeln (`create image-rule`) prüfen eine Signatur und einen Scan, bevor ein Container startet: Der Closed-Source-Build weist ab, der Open-Source-Build warnt (`cli/src/checks.rs`) | — |
| 5 | Eine Registry ist Teil des Bestands und wird mit ihm geführt | **gehalten** | die Registries werden im Bestandsspeicher gehalten (`registries.yaml` in seinem Verzeichnis `vcft/`) und geführt durch `add registry`, `update registry`, `remove registry`, `list registries`, `show registry`, `list repositories`, `list tags` (`cli/src/registries.rs`) | — |
| 6 | Jeder Container hat einen Eigentümer | **gehalten** | jeder Container wird mit seinem Eigentümer gelistet (`list containers`: das Label ao.owner, sonst der des Kunden) | — |
| 6.1 | Die eigenen Workloads von AO werden mit ihrem Eigentümer gezeigt und nicht aus vcft heraus geändert | **gehalten** | ein Container mit dem Label ao.owner wird mit seinem Eigentümer gelistet und jedem anderen Aufrufer verweigert (`cli/src/ops.rs: not_owned`, VCFT1028E; Test `ops_stub.rs: an_ao_workload_is_refused_and_a_dry_run_changes_nothing`) | — |
| 6.2 | Batch-HPC-Jobs gehören wlen. Die Archiv-Container in einem Paket gehören pkct | **gehalten** | die Tabelle von vcft hält kein Batch-Job- und kein Archiv-Kommando (`lib/core/src/surface.rs: COMMANDS`); wlen führt die Batch-Arbeit aus, und pkct hält die Archiv-Container | — |
| 7 | Jedes Kommando der Tabelle ist gebaut; eines, das es nicht wäre, würde das sagen, mit seiner Phase, und enden — nie vorgeben, etwas getan zu haben | **gehalten** | `lib/core/src/lib.rs: fn refuse_unbuilt`; Test `cli/tests/cli.rs: info_lists_every_command_with_its_phase` | — |
| M1 | Ein von Hand gestarteter Container ist ein Server, der niemandem gehört | **teilweise gehalten** | ein von vcft angelegter Container ist ein Ereignis mit dem, der ihn angelegt hat; ein von Hand auf der Engine gestarteter Container wird gelistet, gehört aber niemandem | Lückenanalyse C16, C18 |
| M2 | Dem Image, das niemand zurückverfolgen kann, vertraut jeder, der es ausführt | **gehalten** | ein Pull wird per Digest geprüft und festgehalten; Signaturen (`sign image`, `verify image`), Scans (`scan image`) und die Stückliste (`show sbom`) werden je Image gehalten; schlüssellose Signaturen werden nicht gelesen | — |

gehalten 10 · teilweise gehalten 8 · noch nicht gehalten 1
