---
kind: analysis
translated_from: {source: md/gap-analysis.md, sha256: c105a4ff593376288d34645a1a214c114a188b8f186b4c11b8ae7853f6de8201, lang: de}
---

# VCFT-Lückenanalyse

## AO FT Container virtualisation im Vergleich mit 7 Produkten

*Zielgruppe: Produktmanagement und Sales Engineering für vcft, die Autoren von why-we-win.md für vcft*

## 1. Umfang und Methode

### 1.1 Die Umfangsregel

- Ein Wettbewerber wird nur dort verglichen, wo sein Umfang passt; eine Zeile außerhalb des Umfangs eines Produkts ist entfällt, mit dem Grund.
- Eine Zeile wird nur bewertet, wo der Umfang des Produkts sie abdeckt.
- Proxmox VE und Incus UI werden nur bei System-Containern verglichen.
- Cockpit verwaltet einen Host zur Zeit; seine Zeilen für mehrere Hosts sind entfällt.
- Portainer wird für Docker, Podman und Swarm vollständig verglichen; seine Kubernetes-Zeilen sind entfällt.
- Rancher, OpenShift und Morpheus werden nur bei den Container-Zeilen auf Knotenebene verglichen: Die Verwaltung von Kubernetes-Clustern liegt außerhalb des Umfangs von AO.
- VMware vCenter und Nutanix Prism haben hier keine Container-Zeilen (ihre Kubernetes-Produkte liegen außerhalb des Umfangs).

### 1.2 Wie die Zellen gefüllt werden

- Bewertungen: voll, voll†, teilweise, fehlt, zu prüfen.
- Die Spalte vcft sagt, was gebaut ist; eine nicht gebaute Zeile wird mit fehlt bewertet; eine nur für Podman gebaute Zeile mit teilweise.
- Die Zellen der Wettbewerber sind zu prüfen: Die Recherche mit Quellen je Produkt ist nicht gemacht; eine Zelle wird nur mit einer Quelle gefüllt.
- Die Lizenzstufe, von der eine Zelle abhängt, wird in der Zelle genannt (eine Community- oder Business-Edition).

## 2. Funktionsmatrix

### 2.1 Die eigenen Zeilen von vcft

| Zeile | Fähigkeit | vcft | Proxmox VE (LXC) | Cockpit (cockpit-podman) | Incus UI | Portainer | Rancher | OpenShift console | HPE Morpheus |
|---|---|---|---|---|---|---|---|---|---|
| C1 | Lebenszyklus von OCI-Containern: create, run, start, stop, restart, kill, pause, delete, update | **voll** — Podman (rootless, rootful, remote), Update auf ein anderes Image mit dem Weg zurück; andere Engines listen ihre Container, schalten sie und öffnen Sitzungen darin (C4) | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| C2 | Logs, Stats, Top, Exec und Attach (Exec und Attach auditiert) | **voll** — Podman; Exec und Attach auditiert (Ereignisse: geöffnet, geschlossen) | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| C3 | Pods | **teilweise** — Podman-Pods: list, show, create, start, stop, restart, update, rollback, delete | entfällt — außerhalb seines Umfangs | zu prüfen | entfällt — außerhalb seines Umfangs | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| C4 | Engines: Podman (rootful und rootless), Docker, containerd, CRI-O (lesend) | **voll** — Podman (rootless, rootful, remote: alles); Docker Engine über ihre API (list, power, logs, exec — live: Docker Engine 29 über ihren Unix-Socket; create, Images, Volumes und Netzwerke dort nicht gebaut); Docker Swarm über einen seiner Manager (live: Knoten, Services, Tasks; scale, restart, update, rollback, delete, die Verfügbarkeit eines Knotens); Nomad über seine HTTP-API (live: dasselbe für seine Jobs); containerd über nerdctl (live: rootless containerd 2.4); die CRI von containerd (live für die Listen) und von CRI-O (nur Aufzeichnungen): lesen, starten und stoppen ([container-types.md](container-types.md)) | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| C5 | System-Container: LXC, Incus, LXD, systemd-nspawn, Proxmox LXC, OpenVZ | **teilweise** — list, power, logs und eine Sitzung bei Incus (live für das Lesen, Incus 6.0; power auf Aufzeichnungen), LXD und LXC (nur Aufzeichnungen), systemd-nspawn (live für verify und die Liste), Proxmox LXC (live: Proxmox VE 8.4); OpenVZ / Virtuozzo nur deklariert; kein create, keine Images, keine Snapshots eines System-Containers | zu prüfen | zu prüfen | zu prüfen | entfällt — außerhalb seines Umfangs | zu prüfen | zu prüfen | zu prüfen |
| C6 | Sandboxed Runtimes: Kata, gVisor, firecracker-containerd als Runtime-Klassen | **teilweise** — die Container einer Host-Engine, deren Runtime gVisor (live unter rootless Podman) oder Kata ist, Firecracker-MicroVMs an ihren API-Sockets (live), firecracker-containerd geschrieben, nicht gelaufen; die Runtime-Klassen des Podman eines Hosts werden gelistet, mit ihren Prüfungen gezeigt, hinzugefügt und entfernt (`list runtimes`, `show runtime`, `add runtime`, `remove runtime`; Szenario `runtimes`, eine Stellvertreter-Runtime) | entfällt — außerhalb seines Umfangs | zu prüfen | entfällt — außerhalb seines Umfangs | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| C7 | HPC-Container: Apptainer, SingularityCE, podman-hpc, Enroot, Charliecloud, Sarus, Shifter | **teilweise** — Instanzen von Apptainer / SingularityCE: list, start, stop, exec, logs (live: Apptainer 1.5, unprivilegiert); podman-hpc: list, start, stop, restart, delete, exec, logs (live: 1.2, rootless); Enroot: Root-Dateisysteme und was darauf läuft, exec, delete (live: 4.2, unprivilegiert); `convert image` von OCI nach SIF und in ein Enroot-squashfs (live); Jobs in allen über wlen; Charliecloud: Images, eine Sitzung, delete (live: 0.45, unprivilegiert); Shifter und Sarus gebaut, nicht gelaufen | entfällt — außerhalb seines Umfangs | zu prüfen | entfällt — außerhalb seines Umfangs | entfällt — außerhalb seines Umfangs | zu prüfen | zu prüfen | zu prüfen |
| C8 | Wasm-Module: wasmtime, WasmEdge, Wasmer, runwasi | **teilweise** — wasmtime-Module als Prozesse, die vcft hält (live: wasmtime 51), WasmEdge und Spin (live für gehaltene Module und Anwendungen; ihre containerd-Shims geschrieben, nicht gelaufen); Wasmer und runwasi nicht gebaut | entfällt — außerhalb seines Umfangs | zu prüfen | entfällt — außerhalb seines Umfangs | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| C9 | Images: pull, build, tag, push, copy, prune | **voll** — pull (per Digest geprüft), build, tag, push, load, save, prune, der Katalog der Basis-Images auf Podman; `copy image` von Registry zu Registry über skopeo, jede Plattform, fertig, wenn das Ziel den Digest der Quelle nennt (live: quay.io in eine Distribution-Registry und weiter in eine zweite) | entfällt — außerhalb seines Umfangs | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| C10 | Registries als Verbindungen: Katalog, Tags | **voll** — `add registry`, `update registry`, `remove registry`, `list registries`, `show registry` (erreicht, wie sie gefragt werden will, ob die Anmeldung angenommen ist, Harbor / Quay / die Distribution-API), `list repositories` (der Katalog), `list tags`, Seite für Seite; die Anmeldung per Referenz (`safe://`) oder die eigene der Engine — live gegen Distribution-Registries und quay.io; eine Anmeldung aus safe, der Katalog einer Token-Registry, Harbor und Quay erkannt: nur auf geschriebenen Antworten getestet | entfällt — außerhalb seines Umfangs | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| C11 | Signieren und Prüfen von Images als Richtlinie | **voll** — Podman, Docker Engine: eine Signatur eines gegebenen Schlüssels vor einem Start, abweisen, warnen oder erlauben; schlüssellose Signaturen werden nicht gelesen | entfällt — außerhalb seines Umfangs | zu prüfen | entfällt — außerhalb seines Umfangs | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| C12 | Schwachstellenscan mit einem Schweregrad-Gate, SBOM | **voll** — Podman-Images, durch Trivy; das Datum seiner Datenbank in jedem Ergebnis | entfällt — außerhalb seines Umfangs | zu prüfen | entfällt — außerhalb seines Umfangs | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| C13 | Stacks: compose, quadlet, kube play | **voll** — Podman: apply, update, rollback, down, delete | entfällt — außerhalb seines Umfangs | zu prüfen | entfällt — außerhalb seines Umfangs | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| C14 | Checkpoint und Restore (CRIU); Snapshots von System-Containern | **teilweise** — Commit-Snapshots auf jeder Engine; CRIU-Checkpoints auf einer Rootful-Engine; System-Container haben keinen Snapshot (nicht gebaut) | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| C15 | Rechte je Operation und Geltungsbereich, gleich in CLI, REST und GUI | **voll** — eine Berechtigung je Operation in CLI, REST und GUI (`rights.rs`) | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| C16 | Die eigenen Container von AO als nur lesbar markiert, mit ihrem Eigentümer | **voll** — Label ao.owner: mit seinem Eigentümer gelistet, nur von seinem Eigentümer geändert | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| C17 | REST-API, abgeleitet aus der CLI | **voll** | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| C18 | Live-Zustand und Ereignisse aus den Engines | **teilweise** — Live-Zustand durch Abfragen jeder Engine; der Ereignisstrom einer Podman-Engine verfolgt und festgehalten (`watch events`: ein unerwartet beendeter Container, wegen Speicher beendet, ungesund, die Engine verloren — live auf rootless Podman; jedes über ntfr gemeldet als `vcft.engine.container-unexpected` oder `vcft.engine.lost`); die Ereignisströme der anderen Engines und von Kubernetes werden nicht gelesen; die Ereignisse werden nicht an die GUI gepusht | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| C19 | Einen Container oder einen Pod auf einen anderen Host umziehen | **teilweise** — Podman: `migrate container`, `migrate pod` (dort aus seiner Definition erzeugt, seine Volumes kopiert, zurückgenommen, wenn er dort nicht läuft); ein Stopp und ein Start, nicht mit seinem Speicherinhalt; Docker und System-Container nicht | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |

### 2.2 Die Standard-Zeilengruppen

- Die Gruppen und ihre IDs: [`ao/docs/md/gap-analysis-standard-rows.md`](../../../ao/docs/md/gap-analysis-standard-rows.md).
- Ziele für Benachrichtigungen (N1–N26): Die Meldungen von vcft sind die eines Laufs, seiner Engine-Überwachung und seines Failovers (`vcft.engine.container-unexpected`, `vcft.engine.lost`, über ntfr) — die Bewertung ist die des Benachrichtigers ntfr für das Ziel: voll, wo ntfr den typisierten Kanal hat, teilweise, wo ein Lauf gegen den echten Dienst fehlt.
- User Exits (UX1–UX9): die Exit-Punkte des gemeinsamen Parsers.
- Laufbeschränkungen (RC1–RC6): Jedes Kommando läuft unter wlen wie das jeder Familie; bewertet als die gemeinsame Schicht der Flotte.
- Ereigniskorrelation (EC1–EC6): vcft hält seine Ereignisse fest (`list events`, `watch events`) und zeigt wiederholte als eines (`list events --dedup true`, EC1); es gruppiert sie nicht nach Regel oder Topologie (EC2–EC6).
- Lernen und Erfüllung (LF): Werte, keine Bewertungen; zu füllen, wenn die Tätigkeiten gebaut sind.

| Zeile | Fähigkeit | vcft | Proxmox VE (LXC) | Cockpit (cockpit-podman) | Incus UI | Portainer | Rancher | OpenShift console | HPE Morpheus |
|---|---|---|---|---|---|---|---|---|---|
| N1 | E-Mail-Benachrichtigungen (SMTP) | **voll** — der typisierte Kanal von ntfr; die Meldungen von vcft gehen über ntfr | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| N2 | Generischer ausgehender Webhook (JSON POST) | **voll** — der typisierte Kanal von ntfr; die Meldungen von vcft gehen über ntfr | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| N3 | Slack | **voll** — der typisierte Kanal von ntfr; die Meldungen von vcft gehen über ntfr | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| N4 | Microsoft Teams | **voll** — der typisierte Kanal von ntfr; die Meldungen von vcft gehen über ntfr | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| N5 | Mattermost | **voll** — der typisierte Kanal von ntfr; die Meldungen von vcft gehen über ntfr | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| N6 | Google Chat | **voll** — der typisierte Kanal von ntfr; die Meldungen von vcft gehen über ntfr (nicht gegen den echten Dienst belegt) | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| N7 | Matrix | **voll** — der typisierte Kanal von ntfr; die Meldungen von vcft gehen über ntfr | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| N8 | Rocket.Chat | **voll** — der typisierte Kanal von ntfr; die Meldungen von vcft gehen über ntfr (nicht gegen den echten Dienst belegt) | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| N9 | Discord | **voll** — der typisierte Kanal von ntfr; die Meldungen von vcft gehen über ntfr (nicht gegen den echten Dienst belegt) | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| N10 | Telegram | **voll** — der typisierte Kanal von ntfr; die Meldungen von vcft gehen über ntfr (nicht gegen den echten Dienst belegt) | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| N11 | PagerDuty | **voll** — der typisierte Kanal von ntfr; die Meldungen von vcft gehen über ntfr | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| N12 | Opsgenie- / Jira-Service-Management-Alarme | **voll** — der typisierte Kanal von ntfr; die Meldungen von vcft gehen über ntfr | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| N13 | Splunk On-Call (VictorOps) | **voll** — der typisierte Kanal von ntfr; die Meldungen von vcft gehen über ntfr (nicht gegen den echten Dienst belegt) | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| N14 | SMS | **voll** — der typisierte Kanal von ntfr; die Meldungen von vcft gehen über ntfr | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| N15 | Mobile Push (ntfy, Gotify, eigene App) | **voll** — der typisierte Kanal von ntfr; die Meldungen von vcft gehen über ntfr | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| N16 | Prometheus Alertmanager | **voll** — der typisierte Kanal von ntfr; die Meldungen von vcft gehen über ntfr | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| N17 | Syslog / CEF | **voll** — der typisierte Kanal von ntfr; die Meldungen von vcft gehen über ntfr | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| N18 | Splunk HEC (HTTP Event Collector) | **voll** — der typisierte Kanal von ntfr; die Meldungen von vcft gehen über ntfr (nicht gegen den echten Dienst belegt) | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| N19 | SNMP-Trap | **voll** — der typisierte Kanal von ntfr (nachgewiesen gegen net-snmp) | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| N20 | ServiceNow-Incident | **teilweise** — das Desk-Ziel von ntfr im geschlossenen Teil; kein festgehaltener Lauf gegen eine echte Instanz | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| N21 | Jira-Issue | **teilweise** — das Desk-Ziel von ntfr im geschlossenen Teil; kein festgehaltener Lauf gegen eine echte Instanz | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| N22 | Eigener Incident-Datensatz (AO: ein icsf-Incident; anderswo: das eigene Incident- oder ITSM-Modul des Produkts) | **voll** — das Desk-Ziel `icsf` von ntfr; die Meldungen von vcft nehmen denselben Weg | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| N23 | Routing je Familie oder Bereich, Ereignis, Schweregrad und Job | **voll** — ntfr leitet je Familie, Ereignis und Schweregrad; die Meldungen von vcft tragen die Familie und den Ereignisnamen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| N24 | Eskalation und Bereitschaft (zeitbasierte Stufen, Bereitschaftspläne) | **voll** — die Bereitschaftspläne von ntfr mit Vertretungen und seine mehrstufige Eskalation bis zur Bestätigung; die Meldungen von vcft werden geleitet wie die jeder Familie | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| N25 | Bestätigen / Auflösen zurück (wechselseitig mit dem Ziel) | **teilweise** — ntfr liest die Bestätigung zurück (PagerDuty, Opsgenie, Splunk On-Call, Alertmanager); kein festgehaltener Lauf gegen die echten Dienste | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| N26 | Drosselung / Deduplizierung von Benachrichtigungen | **voll** — die Unterdrückung von ntfr je Route; vcft setzt einen Dedup-Schlüssel je Objekt und Art | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| UX1 | Benannte, dokumentierte Exit-Punkte zu Zeitpunkten der Operationen des Produkts (davor, danach, bei Fehler) | **teilweise** | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| UX2 | Ein No-Code-Exit: eine vorhandene Operation, ein Job oder Workflow des Produkts, an einen Exit-Punkt gehängt, mit seinen Parametern | **teilweise** | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| UX3 | Bedingungen, wann ein Exit auslöst (Richtlinie oder Job, Ergebnis, Zeitfenster, Felder) | **teilweise** | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| UX4 | Ein `before`-Exit kann die Operation per Veto stoppen, mit einer Meldung, die der Betreiber sieht | **teilweise** | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| UX5 | Der Exit wird wie die Arbeit selbst gesteuert: Rechte zum Anhängen, Genehmigung durch eine zweite Person, ein Audit-Datensatz, ein eigener Laufdatensatz, Wiederholungen, Timeout | **teilweise** | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| UX6 | Skript-Exit (Shell, PowerShell, Python) mit Timeout | **fehlt** | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| UX7 | Skript-Exit isoliert: Sandbox, Ressourcengrenzen, Einschränkungen für Netzwerk und Dateisystem | **fehlt** | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| UX8 | Exits als Daten in Schichten konfiguriert (bestandsweit und je Produkt), über GUI, CLI und API | **teilweise** | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| UX9 | Erweiterung auf Code-Ebene: SDK, Plug-ins, Provider, eigene Knoten- oder Job-Typen | **teilweise** | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| RC1 | Zeitgrenze je Schritt | **teilweise** | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| RC2 | Ressourcengrenzen je Schritt (CPU, Speicher, GPU, Platzierung) | **teilweise** | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| RC3 | Eine Deklaration für Zeit und Ressourcen | **teilweise** | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| RC4 | Eine durchsetzende Instanz für Workflow-Schritte und für Kommandos, die allein laufen | **voll** | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| RC5 | Die Grenzen sichtbar bei der Arbeit | **voll** | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| RC6 | Der Endgrund je Schritt | **voll** | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| EC1 | Deduplizierung: Wiederholte Ereignisse derselben Quelle bzw. desselben Schlüssels werden ein Ereignis, mit Anzahl / erstmals / zuletzt gesehen | **voll** — `list events --dedup true`: Wiederholte Ereignisse mit derselben Quelle, demselben Kommando, Ziel und Ergebnis sind eine Zeile mit Anzahl, erster und letzter Zeit; die Meldungen tragen einen Dedup-Schlüssel je Objekt und Art | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| EC2 | Regelbasierte Gruppierung über Quellen und Assets hinweg (Treffer, Schlüssel, Zeitfenster) | **fehlt** | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| EC3 | Topologiebewusst Ursache / Symptom: Die Ereignisse eines Abhängigen werden unter der Grundursache gruppiert | **fehlt** | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| EC4 | Ständige Korrelation über den Live-Strom (nicht nur ein einmaliges Kommando) | **fehlt** | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| EC5 | Eine Benachrichtigung / ein Ticket je korreliertem Ereignis, nicht je Mitglied | **fehlt** | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| EC6 | Korrelierte Ereignisse mit ihren Mitgliedern sichtbar: CLI- und GUI-Ansicht, Drill-down zu den Mitgliedern | **fehlt** | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| | **Lernen und Erfüllung** (Werte, keine Bewertungen) | |  |  |  |  |  |  |  |
| LF1 | Konzepte vor einem ersten Lauf | **2** (die Tätigkeit, ihre Parameter) | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| LF2.1 | GUI: einen OCI-Container aus einem Image ausführen, das erste Mal | **3** (Images ▸ Create image, Containers ▸ create, Start) | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| LF3.1 | CLI: einen OCI-Container aus einem Image ausführen, das erste Mal | **1** (`aoex vcft run container --container web --image docker.io/library/ubuntu:24.04`) | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| LF4 | Lernzeit: offizielle Schulung bis zum Niveau Operator (Administrator) | noch kein Kurs (acds) | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| LF5 | Vor dem Lauf verhinderte (E1–E8), danach geprüfte Fehler (V) | nicht gemessen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| LF6 | Dieselbe Aktivität auf jeder Oberfläche (CLI · GUI · Workflow-Schritt · REST) | **4 von 4** für die gebauten Kommandos — eine Tabelle, eine Karte | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |
| LF7.1 | Nebenschritte für den ersten Lauf | nicht gemessen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen | zu prüfen |

## 3. Lücken — wo vcft im Rückstand ist

- Die eigenen Zeilen von vcft: 19 — 11 voll (C1, C2, C4, C9–C13, C15–C17), 8 teilweise (C3, C5–C8, C14, C18, C19), keine fehlt.
- Im Rückstand: Pods nur auf Podman (C3); System-, Sandboxed-, HPC- und Wasm-Container werden gelistet, geschaltet und betreten, nicht angelegt, und mehrere ihrer Engines sind auf Aufzeichnungen getestet oder nur deklariert (C5–C8); ein System-Container hat keinen Snapshot (C14); nur der Ereignisstrom von Podman wird verfolgt, die anderen Engines werden abgefragt (C18).

## 4. Ausstehende Funktionen (Ziel)

- Ein Tätigkeitsmodell auf jeder Oberfläche: Eine VM- oder Container-Operation ist dasselbe Kommando in der CLI, ein REST-Aufruf, eine GUI-Aktion und ein Workflow-Schritt, geschützt durch dieselbe Berechtigung.
- Ein Client je Plattform, geteilt von den Familien, die ihn brauchen (Datensicherung, Snapshots, Discovery, Extraktion), mit den eigenen Workloads von AO markiert, nicht versteckt.
- Richtlinien als Parametersätze: Größen und Vertrauen in Images sind Richtlinien der Kommandos, keine eigenen Objekte.
