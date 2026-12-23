---
kind: manifesto
area: common
translated_from: {source: md/manifesto.md, sha256: 9ded5f96a960e242280b4f14117ef70419391aa9979c1ad3cae7e86aca2347cd, lang: de}
---

# Das Manifest der AO-Containerverwaltung

*Container, geführt wie alles andere.*

`vcft` ist ein Produkt der Suite vift: die Container des Kunden — OCI-Container und Pods, Systemcontainer, Sandbox- und HPC-Container, Wasm-Module — und die Images und Registries, aus denen sie kommen; der eine Client je Container-Engine, den die anderen Familien nutzen. Es steht unter dem AO-Manifest und dem Produkt-Credo. Bei dieser Arbeit haben wir zu schätzen gelernt:

- **Einen Weg über alle Engines** mehr als ein Werkzeug je Runtime
- **Das nachgewiesene Image** mehr als das gezogene Image
- **Einen Client je Engine** mehr als einen Client in jeder Familie
- **Den festgehaltenen Container** mehr als den Container, der gerade gestartet wurde

## Thesen

- **1** Ein Container ist eine Workload wie jede andere: gestartet, gestoppt, untersucht, wiederhergestellt und außer Betrieb genommen als Aktivität von AO.
  - **1.1** Jede Aktion hat ihre Parameter aufgeschrieben, ihre Rechte geprüft und ihren Lauf aufbewahrt.
- **2** Jede Art von Container wird mit denselben Worten geführt.
  - **2.1** OCI, System, Sandbox, HPC und Wasm unterscheiden sich in ihren Runtimes, nicht darin, wie sie geführt werden.
- **3** vcft ist der eine Client jeder Container-Engine.
  - **3.1** wlen und prot erreichen eine Engine über die Provider von vcft, nicht über eigene.
- **4** Ein Image ist bekannt, bevor es läuft: woher es kam, wer es signiert hat, was darin ist.
  - **4.1** Signatur, Scan und Stückliste sollen Tore sein, keine Berichte, die man hinterher liest.
- **5** Eine Registry ist Teil des Bestands und wird mit ihm geführt.
- **6** Jeder Container hat einen Eigentümer.
  - **6.1** Die eigenen Workloads von AO werden mit ihrem Eigentümer gezeigt und nicht aus vcft heraus geändert.
  - **6.2** Batch-HPC-Jobs gehören wlen. Die Archiv-Container in einem Paket gehören ctnr.
- **7** Ein noch nicht gebautes Kommando sagt das, mit seiner Phase, und endet; es gibt nie vor, etwas getan zu haben.

## Maximen

1. *Ein von Hand gestarteter Container ist ein Server, der niemandem gehört.*
2. *Dem Image, das niemand zurückverfolgen kann, vertraut jeder, der es ausführt.*
