---
kind: positioning
translated_from: {source: md/why-we-win.md, sha256: cc9e0c131761062ef5e55a93cc7f7c874f27f7bd615d95662db11343c44173a3, lang: de}
---

# VCFT — Warum wir gewinnen

*Containerverwaltung: OCI-Container und Pods, Systemcontainer, Sandbox- und HPC-Container, Wasm-Module, Images und Registries. Die Positionierung; die Gap-Analyse sagt für jede Aussage, was gebaut ist und was nicht.*

*Begleitdokument zu [gap-analysis.md](./gap-analysis.md).*

- *Zielgruppen: Vertrieb, Sales Engineering, Partner, Produktmanagement.*

## Die Aussagen

- OCI-, System-, Sandbox- und HPC-Container und Wasm-Module unter einem Kommando — das Schema der URI ist die Art.
- Image-Vertrauen als Richtlinie, die immer gilt: erlaubte Registries, Signaturen, der Schweregrad, den ein Scan finden darf.
- Die eigenen Container von AO sind sichtbar und geschützt, nie versteckt und nie von einer Berechtigung eines Kunden berührt.

## Wo es steht

- 131 von 135 Kommandos sind gebaut (`aoex vcft info`); die Kommandos für Runtime-Klassen sind nicht gebaut.
- Container werden auf Podman angelegt; die anderen Engines aus [providers.md](providers.md) listen ihre Container auf, schalten sie ein und aus und öffnen sie.
- Image-Vertrauen: Image-Regeln, Signaturen, Scans und die Stückliste ([image-rules.md](image-rules.md), [image-scans.md](image-scans.md)).
- Die eigenen Workloads von AO werden mit ihrem Eigentümer aufgelistet und jedem anderen Aufrufer verweigert ([promises.md](promises.md) 6.1).
