---
kind: positioning
translated_from: {source: md/why-we-win.md, sha256: f480a8ca073ef54813a0f92ca417175b6c9c136e438b86bc9672a9dab2590234, lang: de}
---

# VCFT — Warum wir gewinnen

*Containerverwaltung: OCI-Container und Pods, Systemcontainer, Sandbox- und HPC-Container, Wasm-Module, Images und Registries. Die Positionierung; die Gap-Analyse sagt für jede Aussage, was gebaut ist und was nicht.*

*Begleitdokument zu [gap-analysis.md](./gap-analysis.md).*

- *Zielgruppen: Vertrieb, Sales Engineering, Partner, Produktmanagement.*

## Die Aussagen

- OCI-, System-, Sandbox- und HPC-Container und Wasm-Module unter einem Kommando — das Schema der URI ist die Art.
- Image-Vertrauen als Regel, vor jedem Start geprüft: Signaturen und der Schweregrad, den ein Scan finden darf; der Closed-Source-Build lehnt den Start ab, der offene warnt.
- Die eigenen Container von AO sind sichtbar und geschützt, nie versteckt und nie von einer Berechtigung eines Kunden berührt.

## Wo es steht

- Jedes Kommando der Tabelle ist gebaut (`aoex vcft info`).
- Container werden auf Podman angelegt; auf den anderen Engines aus [providers.md](providers.md) werden Container gelistet, geschaltet und betreten, soweit die Engine die Handlung hat.
- Image-Vertrauen: Image-Regeln, Signaturen, Scans und die Stückliste ([image-rules.md](image-rules.md), [image-scans.md](image-scans.md)).
- Die eigenen Workloads von AO werden mit ihrem Eigentümer aufgelistet und jedem anderen Aufrufer verweigert ([promises.md](promises.md) 6.1).
