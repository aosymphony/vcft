---
kind: reference
topic: console
translated_from: {source: md/console.md, sha256: 8654be155f6a1410b1f39af8fc218dd4b11de4e6899d3c6e4bee7bc632a088d3, lang: de}
---

# VCFT-Konsole

## Die Container-Konsole in der GUI — ein Terminal in den Container, sein Log, seine Power-Aktionen, Vollbild

*Zielgruppe: Operatoren, Ingenieure, Sicherheitsprüfer*

## Was sie ist

- Das Container-Gegenstück zur VM-Konsole von vvft: ein Fenster der Ansicht Containers von vcft, geöffnet über die Schaltfläche ⧉ console eines laufenden Containers (seine Zeile in der Liste Containers oder das eigene Fenster des Containers); ☰ logs öffnet es auf seinem Tab Logs.
- Drei Teile: die Werkzeugleiste (die Power-Aktionen, die Tabs **Terminal** und **Logs**, Vollbild, der Zustand der Sitzung), die Konsole selbst, eine Hinweiszeile.
- Der Fensterrahmen (das verschiebbare Fenster, seine Werkzeugleiste, der Schleier über einem Bildschirm ohne Sitzung) und die schmale Vollbildleiste sind die der Konsole von vvft, mit demselben Markup und Aussehen; eine gemeinsame Komponente für beide ist der Schritt, nachdem beide zusammengeführt sind.

## Das Terminal

- Eine interaktive Shell im Container: `aoex vcft exec container --container <uri> --tty true` (bash, wo das Image sie hat, sonst sh), ausgeführt vom vcft-Worker des guip-Daemons in einem eigenen Pseudo-Terminal.
- Der Browser zeichnet es mit xterm.js (npm `@xterm/xterm`, eine exakt festgelegte Version, mit der GUI gebündelt — kein CDN); das Fit-Add-on (`@xterm/addon-fit`) passt seine Größe an das Fenster an, und eine Größenänderung erreicht die Shell.
- Die Bytes laufen über einen Websocket, `GET /api/v1/vcft/console` auf dem vcft-Worker: Die erste Nachricht des Browsers nennt den Container und trägt das Token der GUI-Sitzung und die Größe des Terminals (`{"target", "token", "cols", "rows"}` — das Token in der Nachricht, nie in einer URL); die erste Antwort des Daemons ist `{"ok": true, …}` oder der Grund für die Ablehnung; danach sind Binär-Frames die Bytes des Terminals in beide Richtungen, ein Text-Frame `{"resize":[cols,rows]}` setzt die Größe.
- Der Websocket wird nur für eine gültige GUI-Sitzung mit der Berechtigung `operate` geöffnet (die Konsolen-Berechtigung, bis es sie gibt); ohne Konten im Bestand ist die Sperre offen, wie jede Sperre.
- Ein Container, der nicht läuft, hat kein Terminal: Der Tab sagt das und bietet Start an.
- Ein Container einer Engine neben Podman hat dasselbe Terminal: Dasselbe Kommando öffnet die eigene Sitzung der Engine (`nerdctl exec`, `crictl exec`, `incus exec`, `lxc exec`, `lxc-attach`, `machinectl shell`, `apptainer exec instance://…`); ein Wasm-Modul hat keines, und die Antwort sagt warum (`providers.md`).
- Das Schließen des Fensters, des Tabs oder des Browsers schließt die Sitzung: Das Terminal legt auf, und vcft beendet die Shell im Container (HUP, nach einer Sekunde KILL) — eine Exec-Sitzung überlebt in Podman ihren Client (conmon hält sie), deshalb notiert die Shell ihre PID in `/tmp/.vcft-session-<id>` des Containers, und die Datei verschwindet mit der Sitzung.

## Ein Container auf einer Plattform, die über ihre API erreicht wird

- Dasselbe Fenster und dasselbe Kommando bedienen einen Container auf einer Docker-Engine- oder einer Proxmox-LXC-Plattform (`providers.md`, Platforms): `aoex vcft exec container --container <platform-uri>/<container> --tty true`.
- Docker Engine: vcft erzeugt ein Exec im Container, und die Verbindung zur Engine wird zum Terminal; die Fenstergröße wird über das Resize des Exec weitergegeben; eine aufgelegte Sitzung wird im Container über die PID beendet, die ihre Shell notiert hat.
- Proxmox LXC: die eigene Konsole des Containers (`termproxy`, ein Einmal-Ticket, dann ein Websocket mit dem Terminal-Protokoll von Proxmox) — eine Login-Eingabeaufforderung, wie `pct console` sie zeigt; Ctrl-] verlässt sie in einem Terminal, in der GUI das Schließen des Fensters.
- Proxmox VE 8 lehnt API-Tokens am Websocket des Terminals ab: Die Credentials der Plattform tragen dafür `USER` und `PASSWORD`, neben dem Token oder an seiner Stelle.
- Der Tab Logs folgt dem Log eines Docker-Containers; ein Proxmox-Container hält sein Log intern, und der Tab sagt, dass dort keine Logs angeboten werden.
## Das Terminal auf einer Kubernetes-Plattform

- Dasselbe Kommando und dasselbe Fenster: `aoex vcft exec container --container <platform>/<namespace>/<pod>/<container> --tty true`, ausgeführt vom Worker in seinem Pseudo-Terminal; die Seite des Browsers bleibt unverändert.
- vcft öffnet das `exec` des Pods an der API des Clusters und stuft es zu einem Websocket im Subprotokoll `v5.channel.k8s.io` hoch (sonst `v4.channel.k8s.io`, `channel.k8s.io`): Jede Binärnachricht beginnt mit ihrem Kanal — 0 die Eingabe, 1 die Ausgabe des Containers, 2 seine Fehlerausgabe, 3 wie das Kommando endete (sein Exit-Code), 4 die Größe des Terminals (`{"Width":cols,"Height":rows}`).
- Der Strom unter dem Websocket ist TLS mit der CA des Clusters (und dem Client-Zertifikat, wo die Credentials eines sind), geprüft, bevor etwas gesendet wird: Das Zertifikat nennt die Adresse des Clusters als Subject Alternative Name, eines, das sie nur im Common Name trägt, wird abgelehnt; das Token steht in den Headern des Upgrades innerhalb dieses Stroms, nie auf einer Kommandozeile.
- Die Shell ist bash, wo das Image sie hat, sonst sh, mit `TERM=xterm-256color`; die Größe des Terminals wird beim Start und bei jeder Größenänderung gesendet.
- Die Sitzung braucht die Rechte `get` und `create` auf `pods/exec` (`verify engine` fragt sie ab); ohne sie wird die Ablehnung der API gemeldet, und keine Sitzung wird als geöffnet aufgezeichnet.
- Das Schließen des Fensters legt auf: vcft schließt den Websocket und beendet die Shell im Container über ihre PID (HUP, dann KILL), wie bei Podman — die PID-Datei `/tmp/.vcft-session-<id>` verschwindet mit der Sitzung.
- Das Ende der Eingabe (eine Pipe, kein Terminal) ist ein getipptes Ctrl-D; eine Shell, die es nicht annimmt, wird nach zwei Sekunden beendet.
- Start, Stop, Pause und Kill haben für einen Container eines Pods keine Bedeutung und werden abgelehnt; Restart ist der Rollout-Restart der Workload des Pods.

## Das Audit

- Jede Sitzung wird zweimal aufgezeichnet, nur anhängend: in den Ereignissen von vcft (`list events`, `VCFT1070I` geöffnet, `VCFT1071I` geschlossen) und in den Audit-Zeilen des guip-Daemons unter den Meldungen der Familie.
- Ein Datensatz nennt wer (das Konto der GUI-Sitzung, sonst der OS-Benutzer), wann sie geöffnet wurde, den Container, wie sie endete (Exit-Code, vom Browser geschlossen) und wie lange sie dauerte.
- Was getippt wird, wird nie aufgezeichnet: Das Audit gilt der Sitzung, nicht ihren Tastenanschlägen.
- Bei env=prod ist eine Konsolensitzung ein Hinweis (results.md, die Ereignisse der Plattformen).

## Die Logs

- Der Tab **Logs** folgt dem Log des Containers: `aoex vcft logs container --container <uri> --follow true --tail 200`, vom Worker als Server-Sent Events gestreamt (`GET /api/v1/vcft/logs?target=<uri>`).
- Pause hält das Scrollen an (die Zeilen kommen weiter); Clear leert die Ansicht; der Strom endet, wenn der Container stoppt, und sagt das.

## Die Werkzeugleiste

- Start · Stop · Restart · Pause oder Unpause · Kill: die Power-Aktionen von `POST /api/v1/vcft/operate/<act>` (die Berechtigung `operate`), jede das vcft-Kommando ihres Namens.
- Eine Schaltfläche ist nur aktiv, wo die Aktion aus dem Zustand des Containers möglich ist (Start für einen gestoppten, Unpause für einen pausierten); Kill fragt vorher nach.
- Der Zustand steht neben dem Namen des Containers und wird nach jeder Aktion neu gelesen.

## Vollbild

- Die Schaltfläche **Full screen** (und F11 im Fenster) legt das Terminal über die Fullscreen-API des Browsers auf den ganzen Bildschirm.
- Im Vollbild sitzt oben in der Mitte eine schmale Leiste: Name und Zustand des Containers, **Exit full screen** und die Power-Aktionen; sie verschwindet nach zwei Sekunden, wenn die Maus nicht nahe am oberen Rand ist, und kommt zurück, wenn die Maus dort ist.
- Esc verlässt das Vollbild (die eigene Taste des Browsers); das Terminal behält seine Sitzung und passt sich wieder an das Fenster an.

## Ein Viewer

Ein Konto, das `read` und `view-sessions`, aber nicht `operate` hat (die Rolle viewer), schaut in einen Container und ändert nichts (op/ao rights-management.md).

| ein Viewer darf | ein Viewer darf nicht |
|---|---|
| `show container`, `status container`, `logs container` (der Tab Logs), `top container`, `stats container`, `show image`, `list files`, `show file` (eine herauskopierte Datei, `--file` in eine neue Datei dieses Hosts) | `exec container` und `attach container` (der Tab Terminal — `operate`), die Power-Aktionen, jede Änderung |

- `list files` und `show file` kopieren den Pfad über die Engine heraus (`podman cp` / `docker cp <container>:<path> -`, ein Tar-Strom, den vcft liest): Im Container läuft nichts. Podman und Docker; die Dateien eines Kubernetes-Containers werden über Exec kopiert und werden nicht angeboten.
- `logs`, `top` und `stats` laufen im aufrufenden Prozess, nicht als wlen-Job (op/clap `wl_launch` LOOKS), deshalb wird ein Viewer nicht nach der Berechtigung `run` gefragt.
- Ein Viewer darf das Terminal eines Operators NUR LESEND BEOBACHTEN (op/vvft console.md "View only": `GET /api/v1/console/sessions`, `GET /api/v1/console/watch`); jeder Blick steht in den Audit-Zeilen des Daemons.
- Belegt durch die CLI-Szenarien `viewer-access` (Konten, die Zugriffsprüfung durchgesetzt: die Lesezugriffe gehen durch, `exec`, `attach`, `stop`, `kill` werden mit Exit 3 abgelehnt, und die Engine wird nie gefragt) und `files`.

## Was hier nicht ist

- Ein grafischer Desktop eines Containers (VNC, RDP) — die Konsole eines Containers ist sein Terminal.
- `attach container` (der eigene Hauptprozess des Containers) nur auf der CLI: Das Terminal der GUI ist immer eine Exec-Sitzung, deshalb stoppt ein geschlossenes Fenster nie den Hauptprozess des Containers.
