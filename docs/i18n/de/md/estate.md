---
kind: architecture
topic: estate
translated_from: {source: md/estate.md, sha256: ed52d6abbe5a1982e9fb0333c8c8bfa2ceb4d378e48b25e0cb6a1f804c57a906, lang: de}
---

# vcft in einem Bestand aus mehreren Knoten

## Ein Plattformregister, das Podman jedes Knotens eine Plattform, eine Tabelle der Container auf jedem Knoten

*Zielgruppe: Betreiber eines Bestands aus mehreren Knoten, Ingenieure, technische Gutachter*

*Begleitdokumente: [architecture.md](architecture.md) · [providers.md](providers.md) · [commands.md](commands.md) · [configs.md](configs.md) · op/vvft `docs/md/estate.md` (der Speicher, die Knoten, der Knotenschlüssel) · op/guip `docs/md/architecture.md` (die Knoten-API)*

## 1 · Was es ist

- vcft ist wie vvft unabhängig von einem Knoten: `aoex vcft list containers` und das GUI-Fenster Containers:Inventory zeigen die Container des Bestands, auf jedem Knoten gleich, gleich welcher Knoten die GUI bedient.
- Der Bestand hat EIN Register der Container-Plattformen; `add platform`, `remove platform`, `list platforms` lesen und ändern es für jeden Knoten.
- Das eigene Podman jedes Knotens ist von selbst eine Plattform, und zwar zweimal: seine Rootful-Engine `podman+node://<node>/system` und die eigene Rootless-Engine des Kontos der Daemons `podman+node://<node>/user?account=<account>`.
- Eine Plattform, die nur ein Knoten erreicht, trägt `reach: <node>`; Kommandos zu ihr laufen auf diesem Knoten.
- Ein Kommando zur Plattform eines anderen Knotens wird an den GUI-Daemon dieses Knotens übergeben, der es dort ausführt.
- Ein einzelner Knoten ohne Bestandsspeicher ist sein eigener Bestand: Das Register ist `$AO_DATA/estm/platforms.yaml`, und nichts wird übergeben.

## 2 · Der Speicher, die Knoten und der Knotenschlüssel gehören vvft

- Der Bestandsspeicher und das Plattformregister gehören dem Bestandsinventar (Familie estm); vcft liest und schreibt sie über die Bibliothek von estm, hält kein eigenes Register, schreibt keinen Knoten und erzeugt keinen Schlüssel.
- Die Einstellung `estm.estate.store` (Umgebung `AO_ESTM_ESTATE_STORE`) nennt den Speicher; leer = `AO_ESTATE_STORE`, sonst der Speicher, in den dieser Knoten geschrieben wurde (`$AO_DATA/estm/estate-store`; die frühere Notiz von vvft, `$AO_DATA/vvft/estate-store`, daneben), sonst `$AO_DATA/cephfs/estate`, wo dieses Verzeichnis vorhanden ist, sonst keiner; `none` = kein Speicher.
- Die alte Einstellung `vcft.estate.store` (`AO_VCFT_ESTATE_STORE`) wird nur in diesem Release als `estm.estate.store` gelesen, mit `VCFT1093W`; das nächste Release liest nur `estm.estate.store`.
- Ein genannter oder vermerkter Speicher, der nicht vorhanden ist (das gemeinsame Dateisystem nicht eingehängt), wird bei jedem Kommando gemeldet, das das Register liest (VCFT1044E, Exit 1); vcft beginnt nie ein eigenes Register auf der lokalen Platte.
- Die Knoten sind `nodes/<node>.yaml` des Speichers, geschrieben von `aoex vvft add node`; ihre Adressen sind dort, wo ihre GUI-Daemons ihren Peers antworten.
- Der Knotenschlüssel ist `node.key` des Speichers (0600), erzeugt vom ersten `add node` von vvft; ein Schlüssel, den andere lesen dürfen, wird abgewiesen.

| Im Speicher | Was | Modus |
|---|---|---|
| `estm/platforms.yaml` | das Plattformregister des Bestands — gehört dem Bestandsinventar (Familie estm): Die Plattformen von vcft sind seine Zeilen der Art `container`, jede mit ihrem Engine-Typ (`oci`, `orchestrator`, `system`, `hpc`, `sandboxed`, `wasm`, `non-linux`); die VM-Plattformen von vvft sind seine Zeilen der Art `vm` | das Konto der Daemons |
| `estm/platforms.yaml.lock` | gehalten für eine Änderung des Registers (`flock`), von vcft und vvft gleichermaßen | das Konto der Daemons |
| `vcft/platforms.yaml` | das Register, das vcft vorher hielt: so gelesen, wie es ist, bis `aoex estm import registry --from vcft` es übernimmt (oder die erste Änderung durch vcft es überträgt); nie wieder geschrieben | das Konto der Daemons |
| `vcft/credentials/<platform>.env` | die Zugangsdaten einer über ihre API erreichten Plattform, die TLS-Dateien daneben | 0600, das Verzeichnis 0700 |
| `vcft/credentials/<scheme>/…` | das Client-Zertifikat einer Engine, die über ihren eigenen Client erreicht wird (Incus, LXD) | 0600 |
| `nodes/<node>.yaml`, `node.key` | die Knoten (die Datensätze des Bestandsinventars, geschrieben von `aoex vvft add node`) und der Knotenschlüssel des Bestands | — |

## 3 · Die Plattformen

| Plattform | URI | Erreicht |
|---|---|---|
| das Rootful-Podman eines Knotens | `podman+node://<node>/system` | auf diesem Knoten: über `sudo -n podman` (`estm.collect.system-podman` = `sudo`, der Standard) oder `/run/podman/podman.sock` (`socket`, `off`); für jeden Knoten von selbst vorhanden |
| das eigene Podman des Kontos der Daemons auf einem Knoten | `podman+node://<node>/user?account=<account>` | auf diesem Knoten, als genau dieses Konto (§ 5); für jeden Knoten von selbst vorhanden |
| ein Kubernetes-Cluster | `kubernetes://<api-server>:<port>` (auch `k8s://`, `openshift://`, `okd://`, `k3s://`) | von dem Knoten, auf dem das Kommando läuft, oder von dem, den `--reach` nennt |
| ein Incus- oder LXD-Daemon | `incus://<host>:<port>` | ebenso |
| eine Docker Engine, Proxmox LXC, eine andere Engine | ihre URI ([providers.md](providers.md)) | ebenso |

- `<account>` ist die Einstellung `vcft.estate.account`; `self` = das Konto, als das das Kommando läuft (auf den Knoten das Konto der Daemons, aoadm).
- Das eigene Podman eines Knotens wird nicht registriert und kann nicht entfernt werden; `add platform --platform podman+node://<node>/system --class infra --label …` gibt ihm eine Klasse und Labels.
- `--reach` nennt einen im Speicher eingetragenen Knoten; ein anderer Name wird abgewiesen.
- `TOKEN_FILE` oder `KUBECONFIG` einer Kubernetes-Plattform wird dort gelesen, wo die Datei liegt: In einem Bestand liegt sie im Speicher oder unter demselben Pfad auf jedem Knoten, der die Plattform erreicht.

## 4 · Ein Kommando, das an einen anderen Knoten übergeben wird

- Der Knoten, von dem aus ein Ziel erreicht wird, ist der Knoten seiner `podman+node://`-URI, sonst das `reach` seiner registrierten Plattform; kein solcher Knoten = das Kommando läuft dort, wo es aufgerufen wurde.
- Ist das ein anderer Knoten, übergibt vcft ihm das ganze Kommando: `POST /api/v1/node/vcft/run` am GUI-Daemon dieses Knotens — die Knoten-API, die der Daemon von vvft bedient, dieselbe Routenfamilie, derselbe Schlüssel und dieselben Prüfungen wie `/api/v1/node/vvft/run`.
- Der Daemon führt dort `aoex vcft <the same words>` aus, mit `AO_VCFT_FORWARDED` (der aufrufende Knoten) und `AO_VCFT_BY` (das Konto, das gefragt hat); der aufrufende Knoten gibt Exit-Code, Ausgabe und Meldungen als seine eigenen aus.
- Eine Liste ohne Ziel fragt alle anderen Knoten gleichzeitig nach dem Teil ihrer Plattformen und fügt die Antworten zusammen; ein Knoten, der nicht antwortet, wird in `unreached` mit dem Grund genannt (VCFT1047W), nie stillschweigend weggelassen.
- Jeder Aufruf ist mit dem Knotenschlüssel des Bestands signiert: HMAC-SHA256 über den Namen des aufrufenden Knotens, die Zeit, eine Nonce, die Methode, den Pfad und den SHA-256 des Körpers, in `X-AO-Node`, `X-AO-Node-Time`, `X-AO-Node-Nonce`, `X-AO-Node-Sig`; der empfangende Daemon weist einen Aufruf ab (401), der älter als 90 s ist, von einem Knoten kommt, den der Speicher nicht nennt, eine schon gesehene Nonce trägt oder nicht mit dem Schlüssel signiert ist.
- Die Berechtigung der Person wird auf dem Knoten geprüft, an dem sie arbeitet; auf dem besitzenden Knoten läuft das Kommando für `<account>@<node>`, was die Ereignisse von vcft festhalten.
- Das eigene Podman eines Knotens wird nie von einem anderen Knoten aus erreicht: Ein Kommando dazu, das nicht übergeben wird, wird abgewiesen (VCFT1078E, Exit 2).

| Übergeben | Nicht übergeben (Exit 2, VCFT1078E: auf dem Knoten ausführen) |
|---|---|
| `list` containers, pods, images, volumes, networks, snapshots, workloads, stacks, software; `show` container, pod, image, volume, network, engine, snapshot; `status`, `logs`, `top`, `stats container`; `stats engine`; `verify platform`, `verify engine`, `probe engine` | `create container`, `run container` (das dort gezogene Image, die Dateien der Kommandozeile) |
| `start`, `stop`, `restart`, `kill`, `pause`, `unpause`, `delete`, `update container`; `start`, `stop`, `restart pod`; `restart workload`, `scale workload`; `rollback container`; `migrate container`, `migrate pod` und `receive container` (ein Schritt eines Umzugs, [migration.md](migration.md)); `update`, `rollback` pod und workload; `detect software`; `update`, `rollback`, `down`, `delete stack` | `apply stack` (seine Datei ist die des aufrufenden Knotens); `exec container`, `attach container` (ein Terminal dieses Knotens) |
| `create`, `revert`, `delete snapshot` | `build`, `load`, `save`, `pull image`; `export`, `import volume` (Dateien des aufrufenden Knotens) |

## 5 · Die eigene Podman-Sitzung des Kontos

- Ein Rootless-Podman braucht die Sitzung des Kontos, als das es läuft: sein Home, sein Laufzeitverzeichnis (`/run/user/<uid>`, vorhanden, solange das Konto angemeldet ist oder Linger hat), ein Arbeitsverzeichnis, das es betreten darf.
- Ein Kommando, das als Konto der Daemons über `sudo -u` aus der Shell eines Betreibers läuft, erbt davon nichts richtig: das Arbeitsverzeichnis des Betreibers (der Rootless-Re-Exec von podman meldet dann „cannot chdir to /home/<operator>“), kein `XDG_RUNTIME_DIR` (podman hält seinen Zustand dann unter /tmp und sieht die Container nicht, die seine systemd-Benutzersitzung betreibt).
- Vor jedem podman-Aufruf gibt vcft ihm die eigene Sitzung des Kontos: `HOME` = das Home des Kontos, wo das übergebene nicht sein eigenes ist, `XDG_RUNTIME_DIR` = `/run/user/<uid>`, wo es dem Konto gehört (sonst nicht gesetzt), `DBUS_SESSION_BUS_ADDRESS` = der Bus dieses Verzeichnisses, das Arbeitsverzeichnis = sein Home (sonst `/`), wo das übergebene nicht betreten werden darf.
- Es werden nur die eigenen Verzeichnisse des Kontos genannt; die Sitzung eines anderen Kontos wird nie erreicht.
- `podman+node://<node>/user?account=<account>` wird nur als genau dieses Konto erreicht; das eines anderen Kontos wird abgewiesen (VCFT1080E, Exit 2) — dieselbe Regel wie bei den Benutzersitzungen von vvft (VVFT1065E).

## 6 · Die Container-Tabelle

| Spalte (`list containers`) | Feld einer Zeile | Aus |
|---|---|---|
| NODE | `node` | eigenes Podman eines Knotens: dieser Knoten; ein Kubernetes-Pod: sein Cluster-Knoten; ein Proxmox-Container: sein PVE-Knoten; eine Engine dieses Hosts (`…:///…`): dieser Knoten; sonst der Host der Engine |
| ENGINE | `platform_name` (`platform`, `engine`: die URI) | das Register: `<node>-system`, `<node>-<account>` für das eigene eines Knotens |
| CONTAINER | `name` (`container`: der Container allein) | die Engine; ein Kubernetes-Container ist `<pod>/<container>` |
| IMAGE, DIGEST | `image`, `digest` (12 Zeichen), `image_digest` | die Engine; Podmans Inspect |
| STATE, UPTIME | `state`, `uptime_s` | die Engine; der Start eines laufenden Podman-Containers |
| PORTS | `ports` | die Engine |
| CPU, MEM | `cpu_percent`, `mem_bytes` (Verbrauch); `cpus`, `memory_bytes` (Grenzen) | Podman: ein `container inspect` der Container einer Engine, ein `stats --no-stream` der laufenden (`vcft.containers.usage`); Proxmox LXC: seine Grenzen |
| POD/WORKLOAD | `pod`, `workload` | die Engine; der Eigentümer eines Kubernetes-Pods |
| CLASS | `class`, `acts` | § 7 |
| OWNER | `lab_owner`, sonst `owner` (die AO-Familie, `ao.owner`) | die Labels |
| LABELS | `labels` | die Engine (die eigenen `io.*`, `org.*`, `com.*` der Engine und `PODMAN_SYSTEMD_UNIT` im Text weggelassen) |

- `reached_by` nennt den Knoten des Bestands, der die Plattform der Zeile erreicht (`any` = jeder Knoten).
- `--node`, `--class`, `--engine` (URI oder Kurzname), `--state` (`stopped` = jeder Zustand außer laufend und pausiert) und `--owner` behalten die Zeilen ihrer Spalte; `--class none` und `--owner none` die Zeilen ohne Wert.
- Das GUI-Fenster Containers:Inventory hat dieselben Spalten; Knoten, Engine, Zustand, Klasse und Eigentümer sind seine Spaltenfilter.
- Das GUI-Fenster Containers:Platforms nennt für jede Plattform den Knoten, der sie erreicht, und ihre Klasse.

## 7 · Die Klassen von Containern

| Klasse | Was | Erkannt an (`estm.class.<class>.match`) | Ihre Handlungen (`estm.class.<class>.acts`) |
|---|---|---|---|
| `infra` | die Infrastruktur von AO: die Ceph-Daemons von cephadm, der Anmelde-Cluster (Keycloak, sein PostgreSQL, Pooler, Monitor), Pomerium, RustFS | `ceph-*`, `kc-*`, `keycloak*`, `pomerium*`, `rustfs*`, `pgaf*`; Images `*/ceph/ceph*`, `*/keycloak*`, `*/pomerium*`, `*/rustfs*` | `none`: von vcft nur gelesen |
| `service` | ein Provider, den AO als Container liefert (die Quadlets von sdlc und prvd) | `ao-*` | `all` |
| `lab` | der Lab-Container eines Benutzers | das Label `lab=<owner>`, `env=lab` | `all` |
| `test` | ein Test-Lab eines Providers (ein kind- oder k3s-Knoten, die Scratch-Datenbank eines Gates) | `*-control-plane`, `*-worker`, `*-worker[0-9]*`, `aodb-*` | `all` |

- Die Klasse eines Containers ist sein Label `class=<class>`, sonst die seiner Plattform, sonst `lab` für einen Lab-Container, sonst das, als was sein Name oder Image erkannt wird, sonst keine (`-`); `class=none` sagt keine.
- Ein Muster mit `/` wird mit dem Repository des Images verglichen, eines ohne mit dem Namen des Containers; `*` ist eine beliebige Zeichenfolge, `[0-9]` eine Ziffer.
- Die Klassen werden in der Reihenfolge infra, test, service probiert: Der kind-Knoten eines Rootful-kind-Clusters namens `ao` (`ao-control-plane`) ist ein Test-Container, kein Service.
- `--class infra|service|lab|test` von `add platform` setzt das Label der Plattform.

| Regel für Handlungen | Was vcft mit einem Container der Klasse tut |
|---|---|
| `none` | nichts: Start, Stopp, Neustart, Kill, Pause, Fortsetzen, Löschen, Update, Commit, ein Snapshot, Exec und Attach werden abgewiesen (VCFT1082E, Exit 3, in den Ereignissen von vcft festgehalten) |
| `restart` | nur sein Start und Neustart (eines Containers, eines Pods, einer Workload) |
| `all` | jede Handlung, die seine Engine anbietet |

- Die Regel gilt für eine Handlung an einem Container, an einem Pod (die Klassen seiner Container) und an einer Kubernetes-Workload (die Container ihrer Pods); die strengste Klasse unter ihnen entscheidet.
- Auf den Knoten von AO laufen die Container der Infrastruktur im Rootful-Podman: `ceph-<fsid>-mon|mgr|mds|osd|crash-…` (cephadm), `keycloak-node`, `keycloak-pg`, `keycloak-pooler` und auf einem Knoten `keycloak-pgaf-monitor` (der Anmelde-Cluster, systemd-Units `kc-*.service`); Pomerium und RustFS laufen als Host-Dienste, nicht als Container.
- Ein kind-Cluster namens `ao` im Rootful-Podman eines Knotens (`ao-control-plane`) ist von der Klasse test.
- Das eigene Podman des Kontos der Daemons betreibt die Provider, die AO liefert (`ao-greptime`, `ao-collabora`: Quadlets, `PODMAN_SYSTEMD_UNIT=ao-*.service`) — Klasse `service`.

| Einstellung (je Klasse: `estm.class.<class>.<rule>` — die Klassen des Bestands, Familie estm) | Werte | infra | service | lab | test |
|---|---|---|---|---|---|
| `acts` | `none` · `restart` · `all` | none | all | all | all |
| `match` | Muster (oben) | die Namen und Images der Infrastruktur | `ao-*` | — | kind- und k3s-Knoten, `aodb-*` |
| `nodes` | `all` = jeder Knoten; `node1,node3` = nur diese; `!node2` = alle außer diesem | all | all | all | all |

- Die Klassen gehören dem Bestand (Familie estm): ein Satz für VMs und Container, auch von `aoex estm check classes` geprüft.
- Die alten Einstellungen `vcft.class.<class>.acts`, `.match` und `.nodes` werden nur in diesem Release unter ihren estm-Namen gelesen, mit `VCFT1093W`; das nächste Release liest nur die estm-Namen; ein Wert, den der alte Name von vvft derselben Einstellung gibt (`vvft.class.<class>.nodes`), wird zuerst gelesen.

### Was `check` nennt

- `aoex vcft check` führt seinen Selbsttest aus, prüft dann jeden erreichbaren Container des Bestands gegen die Regeln seiner Klasse und nennt jeden Befund (VCFT1083W; `container_findings` in seiner Antwort): ein `lab`- oder `test`-Container ohne Eigentümer, ein Container auf einem Knoten, auf dem seine Klasse nicht laufen darf, ein Infrastruktur-Container, der nicht läuft.
- Die Befunde werden gemeldet, nie als Fehlschlag der Prüfung: Die Container sind, wie sie sind.

## 8 · Kubernetes- und System-Container der Labs

- Ein KubeVirt-Lab (hier `kubevirt-lab`, K3s mit KubeVirt auf node1, seine API unter `kubevirt-lab:16443` für jeden Knoten) ist eine Kubernetes-Plattform: Die Container seiner Pods kommen in die Tabelle, `list workloads` zeigt seine Deployments, StatefulSets und DaemonSets.
- Ein Incus-Lab (hier `incus-lab` auf node1, seine API unter `incus-lab:19110`) ist eine Incus-Plattform: Seine System-Container kommen in die Tabelle (seine virtuellen Maschinen gehören vvft).
- Beide sind von der Klasse `test`, das Lab des Kontos `alice`.

| Auf den Knoten, als Konto der Daemons | Kommando |
|---|---|
| das Verzeichnis des Speichers dort | `aoex vvft list nodes` (derselbe Speicher auf jedem Knoten; es sagt, dass er vorhanden ist) |
| das eigene Register dieses Knotens in das des Bestands (jeder Knoten, einmal) | `aoex vcft import platforms --dry-run true`, dann `aoex vcft import platforms` |
| die Klasse des Rootful-Podman | `aoex vcft add platform --platform podman+node://<node>/system --class infra` (am Namen schon erkannt; das Label macht es ausdrücklich) |
| das Rootful-Podman, erreicht durch das Konto der Daemons (jeder Knoten) | `systemctl edit podman.socket` mit `[Socket]` `SocketGroup=aoadm` und `SocketMode=0660`, dann `systemctl enable --now podman.socket` — oder `estm.collect.system-podman=sudo` (die Vorgabe) mit einer sudoers-Regel für `aoadm`, die `podman ps --all --format json`, `podman container inspect *`, `podman stats --no-stream --format json` nennt |
| das KubeVirt-Lab | eine Zugangsdatendatei eines Lesers `TOKEN_FILE=<store>/vcft/credentials/kubevirt-lab.token`, `CA_FILE=<the lab CA>`; `aoex vcft add platform --platform kubernetes://kubevirt-lab:16443 --name kubevirt-lab --credentials <file> --class test --label lab=alice`; `aoex vcft verify platform --platform kubernetes://kubevirt-lab:16443` |
| das Incus-Lab | das Client-Zertifikat am Ort von vcft für Incus: `<store>/vcft/credentials/incus/client.crt`, `client.key` (das aufgeteilte `secrets/client.pem` des Labs), das des Servers `<store>/vcft/credentials/incus/incus-lab.crt` (das `server.crt` des Labs); `aoex vcft add platform --platform incus://incus-lab:19110 --name incus-lab --class test --label lab=alice --reach node1` |
| die Tabelle | `aoex vcft list containers`, `aoex vcft list containers --class infra`, `aoex vcft check` |

- Das `--reach node1` des Incus-Labs gilt für ein Lab, dessen API nur auf node1 antwortet; lassen Sie es weg, wo `incus-lab` auf jedem Knoten aufgelöst wird und antwortet.
- Die GUI (Containers:Inventory, Containers:Platforms) zeigt dasselbe, nachdem die Daemons den Speicher gelesen haben; kein Neustart ist nötig.

## 9 · Die eigenen Register der Knoten in das des Bestands übernehmen

Das Register des Bestands gehört dem Bestandsinventar (Familie estm). Ein Bestand, dessen Speicher das Register enthält, das vcft dort hielt (`vcft/platforms.yaml`), übernimmt es einmal:

1. Als Konto der Daemons auf einem beliebigen Knoten: `aoex estm import registry --from vcft --dry-run true`, lesen, was es sagt, dann `aoex estm import registry --from vcft`.
2. Prüfen: `aoex vcft list platforms` nennt dieselben Plattformen wie vorher, ohne `VCFT1094W`; `aoex estm list platforms --kind container` listet sie; ein zweites `aoex estm import registry --from vcft --dry-run true` fügt nichts hinzu.
3. Die alte Datei bleibt, wie sie war; entfernen Sie `vcft/platforms.yaml`, sobald die Prüfung besteht (die Zugangsdaten unter `vcft/credentials/` bleiben).

Das eigene Register eines Knotens aus der Zeit vor dem Bestandsspeicher:

1. Den Speicher auf jedem Knoten prüfen: `aoex vvft list nodes` nennt auf jedem denselben Speicherpfad und sagt, dass er vorhanden ist; die Knoten sind eingetragen (`aoex vvft add node`).
2. Auf jedem Knoten, als Konto der Daemons: `aoex vcft import platforms --dry-run true`, lesen, was es sagt, dann `aoex vcft import platforms`.
3. Der Import schreibt jede Plattform aus `$AO_HOME/config/vcft/engines.yaml` in das Register des Bestands und kopiert ihre Zugangsdaten mit 0600 nach `vcft/credentials` des Speichers.
4. Auf einem beliebigen Knoten: `aoex vcft list platforms`, `aoex vcft verify platform --platform <uri>` für jede importierte Plattform, `aoex vcft list containers`.
5. Die eigenen Dateien der Knoten bleiben; entfernen Sie sie, wenn das Register des Bestands geprüft ist.

| Plattform eines Knotens | Im Register des Bestands |
|---|---|
| `podman:///system`, `podman:///user` ohne Labels | nichts: Das eigene Podman des Knotens ist von selbst eine Plattform |
| `podman:///system`, `podman:///user` mit Labels | `podman+node://<node>/system`, `podman+node://<node>/user?account=<account>` mit diesen |
| eine Plattform auf dem Loopback des Knotens, eine Engine des Knotens selbst (`…:///…`) | dieselbe URI mit `reach: <node>` |
| jede andere Plattform | dieselbe URI, von jedem Knoten erreicht — oder von dem Knoten, den `--reach` nennt |
| ihre Zugangsdatendateien | mit 0600 in den Speicher kopiert |
| eine Plattform, die schon im Register des Bestands ist | übersprungen |
| dieselbe Adresse, von zwei Knoten erreicht | ein Konflikt: Exit 1, nichts davon geschrieben |
| ein Name, den eine andere Plattform belegt | `<name>-<node>` |

## 10 · Nicht vorhanden

- Container-Failover hat eine eigene Seite: [failover.md](failover.md) (ein Knoten fällt aus, seine Failover-Container, Pods und Stacks starten auf einem anderen Knoten, nie doppelt).
- Das Rootful-Podman eines Knotens ohne das Konto der Daemons in der Gruppe seines Sockets oder eine sudoers-Regel: `list containers` nennt es in `unreached` mit dem Grund von podman.
- `create container`, die Image-Kommandos und die Sitzungen (`exec`, `attach`) von einem anderen Knoten aus.
- Das eigene Podman eines anderen Kontos: nie erreicht.
- Die Konsole des Containers eines anderen Knotens in der GUI: abgewiesen (VCFT1078E) — öffnen Sie sie in der GUI des Knotens, der den Container betreibt.
