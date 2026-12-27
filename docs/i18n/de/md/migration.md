---
kind: architecture
topic: migration
translated_from: {source: md/migration.md, sha256: 6e67e237db4dfc9fbc710ad4bf558373fb27153fcf9719d59b755589a39d76ee, lang: de}
---

# Einen Container umziehen

## Ein Container oder ein Pod geht auf einen anderen Host und startet dort, oder er bleibt, wo er lief

*Zielgruppe: Betreiber eines Bestands aus mehreren Knoten oder aus mehreren Podman-Hosts*

*Begleitdokumente: [failover.md](failover.md) (dieselbe Definition, wenn der Host weg ist) · [estate.md](estate.md) (Knoten, der Speicher, die Knoten-API) · [commands.md](commands.md) · op/vift `docs/md/hosts-and-estates.md` (ein von seinen VMs und Containern geleerter Host)*

## 1 · Was es ist

- `migrate container` und `migrate pod` ziehen einen Container oder einen Pod mit seinen Containern auf einen anderen Podman-Host um.
- Es ist ein Stopp hier und ein Start dort: Seine Prozesse starten neu. Sein Speicherinhalt und seine offenen Verbindungen werden nicht mitgenommen.
- Er wird dort aus der Definition erzeugt, die podman von ihm hält — derselben, aus der ein Failover ihn startet —, und mit der hier verglichen.
- Hier wird er erst entfernt, nachdem er dort läuft und dort gesund ist, wo er einen Health-Check hat.

| Was | Wie es dorthin kommt |
|---|---|
| seine Einstellungen, Variablen, Ports, Labels, Grenzen, Restart-Policy | der eigene Datensatz von podman dazu, wie er erzeugt wurde |
| sein Image | dort per Digest gezogen; eines, das keine Registry hat, wird kopiert (`--copy-storage`) |
| seine Netzwerke | ein Bridge-Netzwerk wird dort mit seinem Subnetz erzeugt, wo es fehlt; eines eines anderen Treibers muss dort vorhanden sein |
| ein Volume auf gemeinsamem Speicher (`type=nfs`, `ceph` …) | dort mit denselben Optionen erzeugt |
| ein Volume auf der Platte dieses Hosts | nach dem Stopp kopiert (`--copy-storage`); das hier bleibt |
| ein Verzeichnis eines gemeinsamen Dateisystems | der andere Host hat es an derselben Stelle eingehängt |
| was er in seine eigene Schicht geschrieben hat | es zieht nicht mit um: abgewiesen, mit Nennung der Pfade, außer mit `--discard-changes` |

## 2 · Die Reihenfolge

1. Hier lesen: woraus er besteht und alles, was gegen den Umzug spricht.
2. Dort fragen, ohne etwas zu ändern: Namen, Ports, Volumes, Secrets, gemeinsame Verzeichnisse, die Architektur.
3. Dort erzeugt, nicht gestartet. Er läuft hier noch.
4. Hier gestoppt; seine Volumes kopiert.
5. Dort gestartet: Er muss innerhalb von `--timeout` laufen und gesund sein.
6. Hier entfernt, zusammen mit dem früheren Container, den ein Update behalten hat.

- `--dry-run` endet nach Schritt 2.
- Was in Schritt 3 fehlschlägt, lässt ihn hier laufen.
- Was in Schritt 4 oder 5 fehlschlägt, nimmt zurück, was dort erzeugt wurde, und startet ihn dann hier wieder.
- Kann das dort Erzeugte nicht zurückgenommen werden, wird er hier nicht gestartet: Zwei Kopien laufen nie. Die Meldung sagt, was dort zu löschen ist.
- Die Antwort nennt, wie lange er nicht lief (`down_seconds`).
- Ein Umzug, der nach Schritt 4 abgebrochen wird (das Kommando beendet), lässt ihn hier gestoppt: `start container` startet ihn hier, `delete container` entfernt den dort erzeugten.

## 3 · Der andere Host

| `--host` | Die Engine |
|---|---|
| `host:<node>` | dieselbe Engine dieses Knotens des Bestands: das Rootful-Podman oder das desselben Kontos |
| `host:<name>` | die registrierte Podman-Engine dieses Hosts oder dieses Namens; bei mehreren nennt die URI die eine |
| `podman://kvm2` | die Engine dieser URI |

- Das eigene Podman eines anderen Knotens wird nie von hier aus erreicht: Dieser Knoten führt seine Schritte selbst aus (`receive container`, über die Knoten-API übergeben, signiert mit dem Knotenschlüssel des Bestands).
- Die Definition und die kopierten Daten gehen über den Bestandsspeicher (`vcft/moves/<move>/`, Modus 0700) und sind mit dem Umzug wieder weg. Der Speicher braucht Platz für die kopierten Volumes.
- Ein Schritt auf dem anderen Knoten endet innerhalb von `vcft.estate.timeout`; ein großes Image wird am besten vorher dort gezogen (`pull image`).
- Ein Verzeichnis des Hosts wird nur auf den Knoten des Bestands verglichen: Für einen Container mit einem solchen muss der andere Host ein Knoten sein.

## 4 · Was nicht umzieht

| Abgewiesen | Was zu tun ist |
|---|---|
| ein Container in einem Pod | `migrate pod` |
| ein Container eines Compose-Projekts | `apply stack` auf dem anderen Host, `delete stack` hier |
| ein Container, den systemd erzeugt (ein Quadlet) | sein Quadlet geht auf den anderen Host |
| einer, der mit `--rm` gestartet wurde, einer, von dem podman keinen Datensatz hat, einer mit einem Gerät dieses Hosts, ein pausierter | mit dem Grund genannt |
| ein Container, dessen Klasse es nicht erlaubt (`estm.class.<class>.acts`, `estm.class.<class>.nodes`) | die Regel des Bestands |
| ein eigener Container einer AO-Familie | seine Familie zieht ihn um |
| ein Container von Kubernetes, OpenShift oder Docker | sein Orchestrator plant ihn neu ein; ein Umzug zwischen Docker-Engines ist nicht gebaut |

## 5 · Ein Container mit Failover

- Der Bestand nennt den einen Host, der ihn betreiben darf. Der Umzug wird dem Bestand gemeldet, bevor dort etwas erzeugt wird, und danach abgeschlossen: Das Gate und die Container-Überwachungen beider Knoten folgen.
- Er geht nur auf einen Knoten, dessen Container-Überwachung läuft (`watch failovers`).
- Fällt sein Host während des Umzugs aus, hat ihn der andere Host.

## 6 · Beispiele

```sh
aoex vcft migrate container --container podman+node://node1/system/web --host host:node2 --dry-run true
aoex vcft migrate container --container podman+node://node1/system/web --host host:node2 --copy-storage true
aoex vcft migrate pod --pod podman://kvm1/pod/shop --host podman://kvm2 --timeout 5m
```
