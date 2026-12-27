---
kind: architecture
translated_from: {source: md/processing.md, sha256: f09a8c939e476a9cd1655152bf742a21a06410ef428c1039ca541039d0ce0194, lang: de}
---

# VCFT-Verarbeitung

## Wie jedes vcft-Kommando verarbeitet wird, Schritt für Schritt, markiert als gebaut oder Ziel

*Zielgruppe: Ingenieure, Produktmanagement, Gutachter*

## Ein Aufruf (gebaut)

1. `aoex vcft serve …` startet die REST-API (clap `command_spec::rest`) und sonst nichts.
2. Eine veröffentlichte Form, deren Wörter sich geändert haben (`engine check`), läuft als ihre neue Form (`verify engine`) und meldet einmal `VCFT1010W` (nicht innerhalb eines wlen-Jobs).
3. Ein Aufruf in der anderen Reihenfolge (`container start`, `image list`) ist das Kommando (`start container`, `list images`): normalisiert mit den eigenen Argumenten des Prozesses (clap `command_spec::syntax_order`), sodass Zugriffsprüfung, Parser, Meldungen und Ereignisse einen Namen sehen.
4. Ein Aufruf, dessen Wörter ein nicht gebautes Kommando nennen (und der keine Hilfe verlangt), wird sofort beantwortet: Meldung `VCFT1001E` mit der Phase, Exit 2; nichts läuft.
5. Die Zugriffsprüfung liest, was die Operation braucht (`rights.rs`: read, operate, change, configure; Vier-Augen-Prinzip, wo eine Edition eine solche Regel registriert — noch tut es keine), vor dem gemeinsamen Parser, dessen eigene Prüfung dann nichts mehr zu tun hat.
6. Der gemeinsame Parser von clap: die Richtlinien (`set | get policy`, `--policy`), die leeren Werte, der Probelauf.
7. Die Ziel-URI wird aufgelöst: ein bloßer Name auf der Standard-Engine, das Schema der Engine zu ihrem Provider (`VCFT1016E` für ein Schema, das kein Provider hat, `VCFT1015E` Exit 2 für einen nicht gebauten Provider).
8. Die Aufrufe des Providers werden geplant (`vcft-podman`): Mit `--dry-run` werden sie gezeigt (`8121`, `8120`), und nichts ändert sich.
9. Eine Änderung handelt nur aus einem Zustand, in dem sie es kann (einen gestoppten Container starten, einen pausierten fortsetzen); dass nichts zu tun ist, wird gemeldet, nie als Fehler.
10. Ein Container mit dem Label `ao.owner` wird nur von seinem Eigentümer geändert (`VCFT1028E`).
11. Das Ergebnis ist eine katalogisierte Meldung (`VCFT<NNNN>`, stderr und die Meldungsdatei der Familie), die Antwort auf stdout (`--output text|json`) und bei einer Änderung ein Ereignis in `$AO_DATA/vcft/events.jsonl`.

## Eine Konsolensitzung (gebaut)

1. Der vcft-Worker der GUI nimmt einen Websocket an, dessen erste Nachricht den Container nennt und das Token der Sitzung trägt; die Sitzung muss `operate` halten (wo der Bestand Konten hat), und der Container muss laufen.
2. Er führt `aoex vcft exec container --container <uri> --tty true` in einem Pseudo-Terminal aus, mit dem Token der Sitzung (`AO_SESSION`): Die Zugriffsprüfung sieht das Konto.
3. vcft hält die geöffnete Sitzung fest (`VCFT1070I`, ein Ereignis), führt `podman exec -it <container> <shell>` aus und hält sie als geschlossen fest, mit Exit-Code und Dauer (`VCFT1071I`) — auch wenn der Browser sie geschlossen hat (SIGHUP).
4. Der Worker schreibt seine eigene Audit-Zeile in die Meldungen der Familie (wer, wann, der Container, geschlossen).

## Ein per Digest geprüfter Pull (gebaut)

1. Die Referenz wird gelesen; der Index der Registry gibt den Digest für diese Plattform (oder der festgelegte wird genommen).
2. Das Image wird per Digest gezogen; der Digest des gespeicherten Images wird verglichen; ein Unterschied weist ab und entfernt, was gezogen wurde (`VCFT1061E`).
3. Der Tag wird gesetzt; Antwort und Ereignis tragen den Digest und wie er geprüft wurde.

## Die zusammengesetzten Kommandos

| Karte | Schritte | Stand |
|---|---|---|
| `backup container`, `backup volume`, `backup pod` | die Container, die die Volumes nutzen, pausiert → `save image` (ein eigenes Image), `export volume` → sie laufen weiter → `aoex prot backup` | gebaut |
| `restore container`, `restore volume`, `restore pod` | `aoex prot restore` → Volumes erzeugt und gefüllt → Image per Digest → Container erzeugt → gestartet | gebaut |
| `verify backup` | dasselbe ohne Netzwerk, unter einem eigenen Namen → geprüft → wieder entfernt | gebaut |
| `list backups` | `aoex prot list recoveries` | gebaut |
| `container-deploy` | pull image → verify image (Signatur-Richtlinie) → scan image (Schweregrad-Gate) → create container → start container → moni bind | nicht gebaut |
| `image-promote` | copy image von Registry A nach B nach verify, scan und approve | nicht gebaut |
| `image-hygiene` | geplant: prune images, die alten Tags berichten | nicht gebaut |
| `stack-update` | `update stack`, mit `rollback stack`, in einem Wartungsfenster | nicht gebaut |
