---
kind: architecture
topic: failover
translated_from: {source: md/failover.md, sha256: 246b8e3924cf69ee964d5e1a5ad92cec7cb0de337cba2f3c24e972a107f80cb3, lang: de}
---

# Container-Failover

## Ein Host fällt aus: Seine Container, Pods und Stacks werden auf einem anderen Host gestartet, aus ihrer Definition, und laufen nie doppelt

*Zielgruppe: Betreiber eines Bestands aus mehreren Knoten, Architekten, Auditoren*

*Begleitdokumente: op/vvft `docs/md/failover.md` (VM-Failover: dasselbe Modell, derselbe Kern) · [estate.md](estate.md) (Knoten, der Speicher, das eigene Podman des Knotens) · [commands.md](commands.md) · [configs.md](configs.md) · [backups.md](backups.md) (derselbe Datensatz eines Containers) · [migration.md](migration.md) (ein geplanter Umzug: Beide Hosts sind da)*

## 1 · Was es ist

- Eine VM mit Failover wird auf einem anderen Host neu gestartet: Sie bootet dort erneut. Ein Container mit Failover wird auf einem anderen Host gestartet: Er startet dort erneut. Beides ist ein Neustart.
- Container-Failover ist das Modell und die Begriffe des VM-Failovers, auf dem Kern des VM-Failovers: ein Failover-Zustand des Bestands, ein Speicher, ein Satz Regeln, ein Fencing je Host.
- Ein Container, ein Pod oder ein Stack (Compose, Quadlets, ein Kube-YAML) wird mit `add failover` deklariert; seine Definition wird im Bestandsspeicher gehalten.
- Der Failover-Zustand liegt in einem Verzeichnis, das jeder Knoten einhängt: `vcft.failover.store`, dasselbe wie `vvft.failover.store` der Host-Überwachung; leer = der Bestandsspeicher. Ein Speicher auf der eigenen Platte jedes Knotens wird abgewiesen.
- Wenn sein Host ausfällt und das Fencing bestätigt ist, platziert der Bestand ihn auf einem überlebenden Host, und die Container-Überwachung dieses Hosts erzeugt ihn neu aus der Definition und startet ihn.
- Gehalten wird die Definition, nie der Zustand des toten Hosts: Der Container wird neu erzeugt.

| Nach einem Failover | |
|---|---|
| erhalten | alles, was er auf gemeinsamen Speicher geschrieben hat und was der Speicher bestätigt hat (CephFS, NFS, ein Volume darauf) |
| erhalten | sein Image (per Digest), seine Einstellungen, seine Variablen, seine Ports, seine Netzwerke, seine Labels |
| verloren | sein Speicherinhalt im RAM, seine offenen Verbindungen: Die Clients verbinden sich neu |
| verloren | was er in seine eigene Schicht, in ein Volume auf der Platte des Hosts geschrieben hat (außer `--starts-empty` sagt, dass das so gewollt ist) |

## 2 · Ein Kern für VMs und Container

| Teil | Wo | Geteilt |
|---|---|---|
| der Failover-Zustand des Bestands: welcher Host welche VM und welchen Container betreiben darf, welcher Host gefenct ist | op/vvft `lib/failover` (Crate `vvft-failover`): `vvft/failover/state/<n>.json` im Bestandsspeicher | ja: ein Dokument, VMs unter `vms`, Container unter `containers` |
| eine Änderung des Zustands: gelesen, geändert, als nächste Nummer per Hardlink angelegt | dasselbe Crate (`change_at`) | ja |
| die Regeln: das Gate, die Mehrheit, Beginn, Bestätigung und Fehlschlag des Fencings, was platziert werden darf, wer wieder hereingelassen wird | dasselbe Crate (`decide`) | ja: eine Workload ist der Datensatz einer VM oder eines Containers |
| die Prüfungen auf Wiederherstellung über das Netzwerk (`tcp:`, `http(s)://`) | dasselbe Crate (`ready`) | ja; eine VM fügt `agent:` hinzu, ein Container `exec:` |
| einen Host für ausgefallen erklären, ihn fencen (sein BMC über IPMI oder Redfish, Ceph), seine Workloads platzieren | die Host-Überwachung von vvft (`aoex vvft watch hosts`), `aoex vvft recover host` | ja: ein Fencing eines Hosts gibt seine VMs und seine Container frei; eine Anfrage an den Workload-Manager platziert beide |
| die Definitionen der Container, was Failover haben darf, sie neu erzeugen, das Gate von `start container` | vcft (`cli/src/failover.rs`), `vcft/failover/` im Bestandsspeicher | gehört vcft |

- Nichts vom Kern ist kopiert: Die Kommandos von vvft und die von vcft rufen dasselbe Crate.
- Ein Host wird für beide Arten einmal gefenct; die Host-Überwachung fenct einen Host, der eine Failover-VM oder einen Failover-Container hält.
- Die Schreiber des Zustands behalten, was sie nicht kennen (Felder eines späteren Release).

### Die Edition

- Container-Failover gibt es nur in der Enterprise-Edition, wie VM-Failover: die Lizenzfunktion `container-failover`.
- Ein Open-Source-Bestand weist `add failover` und `watch failovers` ab, jeweils mit einem Satz.
- Was dort möglich bleibt: `list failovers`, `status failover`, `verify start`, `remove failover`.

## 3 · Die Regeln

| # | Regel | Wo sie gilt |
|---|---|---|
| 1 | Ein Failover-Container läuft auf dem einen Host, den der Bestand für ihn nennt | der Zustand, gefragt von der Überwachung und von `start container`, `restart container`, `resume container`, `start pod`, `restart pod` |
| 2 | Dieser Host wechselt erst, nachdem das Fencing des alten Hosts bestätigt ist | `decide::assign` des Kerns |
| 3 | Kein bestätigtes Fencing: Nichts startet, ein Alarm wird ausgelöst | die Host-Überwachung (vvft § 7) |
| 4 | Ein Host wird von einer Mehrheit der Knoten des Bestands für ausgefallen erklärt, über eine einstellbare Zeit | die Host-Überwachung (vvft § 6) |
| 5 | Ein Host, der zurückkommt, startet nichts, bevor der Bestand ihn wieder hereingelassen hat; eine Kopie, die einem anderen Host gehört, wird dort gestoppt und entfernt | die Host-Überwachung lässt ihn herein; die Container-Überwachung nimmt die Kopie herunter |
| 6 | Nichts auf dem Host startet einen Failover-Container von selbst: keine Restart-Policy `always` oder `unless-stopped`, kein Quadlet mit `[Install]`, kein Kube-YAML mit `restartPolicy: Always` | `add failover` weist sie ab |

- Regel 6 ist die Container-Form von „Autostart ist aus“ (vvft § 5): Der Restart-Dienst von podman und systemd starten beim Booten, bevor irgendeine Überwachung den Bestand fragen könnte.

## 4 · Welche Container

- Standardmäßig aus: Ein Container, Pod oder Stack wird mit `add failover --container <uri> --priority <n>` hinzugefügt.
- `add failover` läuft auf dem Knoten, der ihn betreibt (es liest den Container dort); das Ziel ist das eigene Podman dieses Knotens: `podman+node://<node>/system/<name>`, `podman+node://<node>/user?account=<account>/<name>`, `…/pod/<name>`, `…/stack/<name>`.
- Sein Name im Bestand ist `<kind>/<engine part>/<name>`: `container/system/web`, `pod/user?account=aoadm/app`, `stack/system/shop`. Derselbe Name auf jedem Knoten.
- Ein abgewiesener wird mit jedem Grund abgewiesen, jeder mit Namen:

| Abgewiesen | Warum | Was zu tun ist |
|---|---|---|
| eine Restart-Policy `always` oder `unless-stopped` | podman startet ihn beim Booten neben der Kopie anderswo | `aoex vcft update container --restart on-failure` (oder `no`) |
| ein Container, den systemd startet (`PODMAN_SYSTEMD_UNIT`) | systemd startet ihn beim Booten | ihn als Stack hochfahren, dessen Quadlet keinen Abschnitt `[Install]` hat, und den Stack mit Failover versehen |
| ein Quadlet mit einem Abschnitt `[Install]` | ebenso | den Abschnitt entfernen |
| ein Kube-YAML, dessen `restartPolicy` `Always` ist (der Standard) | ebenso | `restartPolicy: OnFailure` (oder `Never`) |
| ein Verzeichnis auf der Platte dieses Hosts (ein Bind-Mount) | kein anderer Host hat es | es auf CephFS oder ein anderes gemeinsames Dateisystem legen, das jeder Knoten unter demselben Pfad einhängt |
| ein Volume auf der Platte dieses Hosts | er würde leer starten | `--starts-empty` sagt, dass das so gewollt ist; sonst ein Volume auf gemeinsamem Speicher (`podman volume create --opt type=nfs --opt device=…`) |
| ein Image, das keine Registry hat (`localhost/…`, kein Digest einer Registry) | kein anderer Host zieht es | es in eine Registry pushen, aus der jeder Knoten zieht (arti) |
| ein Gerät des Hosts | es bleibt auf dem Host | es entfernen |
| ein Container, bei dem podman nicht festgehalten hat, wie er erzeugt wurde | er kann nicht neu erzeugt werden | seinen Stack mit Failover versehen (Compose, Quadlets) |
| ein Infrastruktur-Container (Klasse `infra`) | gehört AO selbst: sein eigener Cluster hält ihn | — |
| ein Container eines Orchestrators | sein Orchestrator plant ihn neu ein | nichts: § 5 |

- Ein gemeinsames Dateisystem ist eines von `ceph`, `fuse.ceph`, `fuse.ceph-fuse`, `nfs`, `nfs4`, `gpfs`, `lustre`, `beegfs`, `ocfs2`, `gfs2`, `wekafs` — dieselbe Liste wie beim VM-Failover; der nächste Host muss es an derselben Stelle eingehängt haben (die Funktion `fs.<mount>`).
- Ein Volume mit den Optionen `type=nfs|nfs4|ceph|cifs|smb3` ist gemeinsam: Es wird auf dem nächsten Host mit denselben Optionen neu erzeugt.
- Ein Volume eines anderen Treibers wird gemeldet: Jeder Knoten muss den Treiber haben.
- Ein anderes Netzwerk als das Standardnetzwerk von podman wird auf dem nächsten Host neu erzeugt (eine Bridge mit ihrem Subnetz); eines eines anderen Treibers (macvlan, ipvlan) wird gemeldet: Der nächste Host muss es haben.

### Was der Bestand davon hält

| Im Speicher | Was |
|---|---|
| `vvft/failover/state/<n>.json` | der gemeinsame Zustand: `containers` neben `vms` |
| `vcft/failover/defs/<name>-<hash>.json` | seine Definition (Modus 0600: sie hält Variablen) |
| `vcft/failover/beats/<node>.json` | die Container-Überwachung eines Knotens: die Failover-Container, die dort laufen |

| Die Definition hält | Aus |
|---|---|
| den eigenen Datensatz von podman zu jedem Container (`container inspect`: das Kommando, mit dem er erzeugt wurde, seine Grenzen, Mounts, Ports, Labels) | dem Knoten, der ihn betrieb, bei `add failover` |
| sein Image (`image inspect`) und die Referenz, über die es gezogen wird: `<repository>@sha256:…` | ebenso |
| den Datensatz des Pods (`pod inspect`) | ein Pod |
| die Definition des Stacks, wie vcft sie hält (die gelesene Compose-Datei, die Quadlets, das Kube-YAML) | ein Stack, den vcft hochgefahren hat (`apply stack`) |
| seine Volumes und Netzwerke | um sie dort neu zu erzeugen, wo sie fehlen |

- Der Datensatz ist derjenige, den ein Backup von einem Container hält ([backups.md](backups.md)): derselbe Weg, einen Container neu zu erzeugen.
- Die Definition ist die vom Zeitpunkt von `add failover`: Nach einer Änderung des Containers hält ein erneutes `add failover` die neue.

### Seine Adresse

| `--address` | Wie seine Clients ihn auf dem nächsten Host finden |
|---|---|
| `host` (Standard) | seine veröffentlichten Ports liegen auf der Adresse des Hosts, auf dem er läuft: Ein Client, der den Host nennt, muss den neuen nennen |
| `route` | der Upstream eines Proxys folgt ihm: Das Ereignis `container-started` nennt den Host, auf dem er jetzt läuft; der Eigentümer des Proxys verlegt die Route (die pa-routes von AO ändert vcft nicht) |

- Eine Floating-Adresse, die mit dem Container umzieht, ist nicht gebaut: mit einem Satz abgewiesen.

## 5 · Orchestrierte Container

- Eine Plattform aus Kubernetes, OpenShift, OKD oder K3s plant ihre Pods von selbst auf einem anderen Knoten neu ein.
- vcft startet nie eine zweite Kopie: `add failover` auf einem solchen Container wird mit diesem Satz abgewiesen.
- `status failover` nennt jede solche Plattform: `orchestrator`.
- Docker Swarm und Nomad sind Provider von vcft (Typ `orchestrator`): Ihre Scheduler starten die Tasks eines verlorenen Knotens von selbst auf einem anderen, daher wird `add failover` auf einem ihrer Container mit demselben Satz abgewiesen.

## 6 · Platzieren und starten

- Die Host-Überwachung übergibt dem Workload-Manager die VMs und die Container des ausgefallenen Hosts zusammen: Kerne und Speicher (die Grenzen eines Containers), was sie brauchen, die Regeln ihrer Klasse, ihre Priorität, den Platz auf jedem Host.
- Ein Container geht nur auf einen Host, dessen Container-Überwachung läuft (die Funktion `vcft`: ihr Herzschlag hat sich innerhalb von `vcft.failover.after` bewegt); eine VM nur auf einen Host, dessen libvirt das Gate fragt (`gate`).
- Die Regeln der Klassen gehören dem Bestand (Familie estm): `estm.class.<class>.nodes`, `estm.class.<class>.spread: nodes` — gleich für VMs und Container; eine Workload der Klasse service wird nie so platziert, dass die ganze Klasse auf einem Host liegt.
- Ein Container ohne CPU- oder Speichergrenze fordert keinen Platz an: bei `add failover` gemeldet.
- Die Host-Überwachung schreibt die Antwort in den Zustand: `host` des Containers ist der neue, `from` der alte, `moved_why` der Grund (`node1 was fenced`).
- Die Container-Überwachung des genannten Hosts erzeugt ihn aus der Definition und startet ihn:

| Art | Erzeugt durch |
|---|---|
| Container | seine Netzwerke und Volumes, wo sie fehlen; sein Image per Digest gezogen und geprüft; das eigene Kommando von podman, mit dem er erzeugt wurde, ergänzt um die Labels `ao.failover=on` und `ao.failover.from=<node>`; gestartet |
| Pod | der Pod mit seinem eigenen Kommando erzeugt, seine Container darin wie oben; der Pod gestartet |
| Stack | so, wie `apply stack` ihn hochfährt, aus der gehaltenen Definition; was nicht hochkommt, wird zurückgenommen; dieser Knoten hält ab dann die Definition |

- Ein Container, der auf dem genannten Host nicht startet (drei Versuche), wird zurückgegeben: Er wartet auf einen anderen Host, und dieser Host wird für ihn nicht wieder gefragt.
- Ein Container, der von vorher noch da ist (der Host kam zurück, und der Bestand hat ihn dort belassen), wird gestartet, wie er ist.

### Das Journal des Laufs

| Ereignis (Ereignisse von vcft, ntfr `vcft.failover.<event>`) | Wann |
|---|---|
| `container-failed` | sein Host wurde für ausgefallen erklärt (die Host-Überwachung meldet es: `vvft.failover.container-failed`) |
| `container-started` | er wurde auf diesem Host gestartet; `moved: {from, to, why}`, wenn er von einem anderen kam |
| `container-recovered` | seine Prüfung hat geantwortet |
| `container-not-recovered` | seine Prüfung hat nicht rechtzeitig geantwortet |
| `container-put-down` | eine Kopie, die einem anderen Host gehört, wurde hier gestoppt und entfernt |

- `--ready` sagt, wie ein neu gestarteter Container gefragt wird: `tcp:<host>:<port>`, `http(s)://…`, `exec:<command>` (in seinem Container ausgeführt, Exit 0 = bereit); gefragt bis `--ready-within` (10m).
- Ohne Prüfung heißt er `started`, nie `recovered`.

## 7 · Die Container-Überwachung des Knotens

- `watch failovers` läuft auf jedem Knoten neben der Host-Überwachung.
- Ihre Runde (ein Fünfzehntel von `vcft.failover.after`, eine halbe Sekunde bis fünf Sekunden):

| Schritt | |
|---|---|
| ihr Herzschlag | `vcft/failover/beats/<node>.json`: die Failover-Container, die hier laufen |
| die Host-Überwachung hat die Workloads dieses Knotens heruntergenommen (`$AO_DATA/vvft/failover-down`) | jeder Failover-Container hier wird gestoppt und vorgemerkt |
| der Speicher nennt diesen Host `fenced` | ebenso |
| dieser Host ist `fencing` | nichts startet |
| die Mehrheit ist zurück, dieser Host ist drin | was hier heruntergenommen wurde und noch diesem Host gehört, startet wieder |
| eine Kopie hier, die einem anderen Host gehört | gestoppt und entfernt; eine laufende ist ein Alarm (`double`) |
| was der Zustand diesem Host gibt | erzeugt und gestartet |

- Ein Host, der für die Hälfte von `vcft.failover.after` stillstand, pausiert seine Failover-Container, bis der Speicher sagt, wo dieser Host steht: drin = sie laufen weiter, gefenct = sie werden gestoppt.
- Ein Speicher, der nur hängt, stoppt nichts.
- Die Host-Überwachung schreibt `$AO_DATA/vvft/failover-down`, wann immer sie die VMs dieses Knotens von selbst herunternimmt (keine Mehrheit gehört, gefenct), und entfernt es, wenn die Mehrheit wieder gehört oder der Host hereingelassen wird: Die Container-Überwachung folgt dem.

## 8 · Der Host kommt zurück

1. Seine Failover-Container starten nicht: Keine Restart-Policy, kein `[Install]` startet sie, und `start container` fragt den Zustand.
2. Die Host-Überwachung lässt den Host herein; die Container-Überwachung stoppt und entfernt, was von Containern übrig ist, die jetzt anderswo laufen.
3. Ein Container, der noch auf Platz wartete, kann wieder auf ihm platziert werden.
4. Failback ist ein Kommando des Betreibers, nie von selbst: `aoex vcft migrate container` zieht einen Failover-Container zurück um ([migration.md](migration.md)).

- Nach einem Fencing allein durch Ceph kann der Host nur gehangen haben und mit den Containern im Speicher aufgewacht sein: Sie können nicht auf Ceph schreiben (es weist sie ab), und die Container-Überwachung stoppt sie in ihrer ersten Runde. Für diese Zeit ist die Adresse doppelt da. Mit `bmc` passiert das nicht: Der Host hat keinen Strom.

## 9 · Kommandos

| Kommando | Was |
|---|---|
| `add failover`, `remove failover` | ein Container, Pod oder Stack wird auf einem anderen Host gestartet, wenn sein Host ausfällt, oder nicht mehr |
| `list failovers` | die Failover-Container, -Pods und -Stacks mit ihrem Host, ihrer Priorität, ihrem Zustand (`running`, `starting`, `recovering`, `pending`, `unfenced`, `off`), woher sie kamen und warum |
| `status failover` | die Hosts, ihre Container-Überwachungen, ihre Container; die Orchestratoren |
| `verify start` | darf dieser Container jetzt auf diesem Knoten starten — die Antwort des Gates |
| `watch failovers` | die Container-Überwachung des Knotens |
| `aoex vvft status failover` | ob der Bestand den Verlust jedes Hosts auffängt: VMs und Container zusammen |
| `aoex vvft recover host` | einen Host von Hand fencen und seine VMs und Container platzieren |

## 10 · Nachgewiesen und nicht

| Was | Wie |
|---|---|
| kein bestätigtes Fencing: Kein Container wird anderswo platziert; ein Fencing gibt die VMs und Container eines Hosts frei; nichts Abgegebenes startet auf dem zurückgekehrten Host | die Unit-Tests des Kerns (`decide`) |
| ein Container geht nur dorthin, wo die Container-Überwachung läuft, eine VM nur dorthin, wo das Gate ist; eine Anfrage für beide | der Unit-Test von vvft zur Anfrage |
| was Failover haben darf, jede Abweisung mit Namen | die Unit-Tests von vcft (`failover.rs`) |
| ein Open-Source-Bestand weist es ab; der Container eines Orchestrators wird nie verdoppelt; eine Floating-Adresse wird abgewiesen; `list failovers`, `status failover` und `verify start` lesen den einen Zustand (VMs neben Containern), das Gate antwortet nur auf dem Host mit ja, den der Zustand nennt, und nirgends, solange er gefenct wird | `cli/tests/failover_cli.rs` (keine Engine gefragt) |
| zwei Stellvertreter-Knoten mit dem echten Podman (jeder mit eigenem Speicher, ein Bestandsspeicher aus drei Knoten): Was kein Failover haben darf, wird mit Namen abgewiesen; bevor das Fencing bestätigt ist, wird nichts platziert und nichts startet; danach erzeugt die Container-Überwachung des nächsten Knotens den Container aus seiner Definition (Image per Digest, Labels, Grenzen) und startet ihn, das Journal sagt `moved` (from, to, why), seine Prüfung sagt wiederhergestellt; der gefencte Knoten nimmt seine Kopie herunter, `start container` wird dort abgewiesen, wieder hereingelassen entfernt er die Kopie; das Herunternehmen durch die Host-Überwachung stoppt ihn, und er startet danach wieder | `cli/tests/failover_real.rs` mit `AO_VCFT_LIVE=1` |
| ein Failover auf den Knoten des Bestands, die Zeit, die es braucht | nicht gelaufen: wird mit dem Betreiber eingeschaltet, zuerst im Lab (wie beim VM-Failover) |

## 11 · Nicht vorhanden

- Eine Floating-Adresse, die mit dem Container umzieht.
- Das Verlegen der Route eines Proxys (pa-routes) durch vcft selbst: Das Ereignis sagt, wo der Container läuft.
- Failback von selbst (es ist `migrate container` des Betreibers).
- Eine Definition, die nach einer Änderung des Containers von selbst aktuell bleibt (`add failover` erneut).
- Ein Stack, den vcft nicht hochgefahren hat (ein Compose-Projekt, das ein anderes Programm angelegt hat): Seine Container haben einzeln Failover, oder `apply stack` übernimmt ihn zuerst.
- Ein Container einer anderen Engine als des eigenen Podman eines Knotens (Docker Engine, Incus, Proxmox LXC).
