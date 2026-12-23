---
kind: reference
topic: plans
translated_from: {source: md/plans.md, sha256: 43a1e530471734d880ce8966da909638ea3f805afa71e9ffbb74f4cb6e0a18b7, lang: de}
---

# VCFT-Pläne

*Was AO FT Container virtualisation ausführen wird und wann — so, wie die Workflow-Engine es plant. VCFT liefert keinen eigenen Plan; seine geplanten Kommandos stehen im Plan der Engine neben denen jeder anderen Familie ([`wfen/docs/md/plans.md`](../../../wfen/docs/md/plans.md)).*

## Der Plan

- `aoex wfen plan`, was ein geplanter Lauf zeigt, und die Plans-Fenster: [der Plan](../../../ao/docs/md/plans.md#the-plan).

## Projekte

- Einen Dienst von einer Engine auf eine andere umzuziehen oder signierte Images auszurollen ist ein Projekt: Seine automatisierten Schritte sind vcft-Kommandos (`copy image`, `apply stack`), seine manuellen Schritte sind `work:`-Schritte, geplant in proj.
- Ein nicht gebautes Kommando kann in einem Plan stehen; es antwortet „not built yet“, wenn es läuft.
