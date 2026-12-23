---
translated_from: {source: ../README.md, sha256: e4be96bfe679fde52a86dfbf801237f903a08d4ec5b0bbbda8a7f70b97e6838c, lang: de}
---

# prbl — das Problem-Substrat

**Jedes Problem an einem Ort: was eine Bedingung zu einem Problem macht, die Vorkommen, die es öffnet, die Probleme dahinter, die bekannten Fehler und das Journal jeder Änderung.**

- Von der Observability-Seite her gebaut (Benutzer 2026-11-11: „die Observability-Seite ist besser als die ITIL-Seite“); die ITIL-Praxis ist einer seiner Nutzer.
- Ausgelöst von moni und von den eigenen Fehlern jeder Familie; erklärt von obsv; bearbeitet von der ITIL-Praxis (icsf, icsm).
- Das Design: [ao-ao/docs/md/problem-substrate.md](../ao/docs/md/problem-substrate.md).

## Was hier liegt

| Crate | Was es hält |
|---|---|
| `prbl-lib-core` | das Vokabular: `Problem`, `Severity`, `HealthState` und die `Transition`, die ein Problem öffnet oder schließt, `AssetRow` (die Abhängigkeiten, die die Topologie-Unterdrückung liest), `MaintenanceWindow`; die eigene Faltung des Problems — `apply_transition` (öffnen und lösen aus einer Transition), `acknowledge` |
| `prbl-lib-store` | wo Probleme gehalten werden: die offenen Probleme und Gruppen einer Überwachung (`problems.json`) und die Bestätigungen (`acks.jsonl`) unter `$AO_DATA/state/prbl/<source>/<scope>`; die erste Nutzung kopiert die alten Bestätigungen der Quelle einmal |
| `prbl-lib-escalate` | was mit einem offenen Problem getan wird (Closed Source, prbl.enterprise): Eskalationsstufen nach Verzögerung, Wartungs- und Topologie-Unterdrückung, Gruppierung über den Korrelator von msgh, das Problem als msgh-Ereignis; exportiert die Faltung des Kerns erneut |

- Beide kamen unverändert aus moni, mit ihren Tests; moni exportiert sie erneut (`moni-lib-core`, `moni-lib-engine-escalate`), daher haben sich seine Aufrufer nicht geändert.
- `cargo test --workspace` führt die Tests aus.

## Noch nicht hier

- Die Fenster für Zustand und Probleme in der GUI lesen noch den Überwachungszustand von moni (`$AO_DATA/moni/watch/state.json`), der seine eigene Arbeitskopie der offenen Probleme hält.
- Die Problemdefinitionen, die Datenbank der bekannten Fehler und die ITIL-Sicht (die Problem-Praxis von icsf, auf ihrem Arbeitszweig).
- Ein Kommando, ein GUI-Fenster, andere Familien, die Vorkommen auslösen.

## Diagramme

- Jedes Bild unten erzeugt `aoex diag` aus einer Quelle, die AO hält — nie von Hand gezeichnet; `aoex diag export --docs` auf dieser Seite zeichnet sie neu, und die Gate-Prüfung check-doc-diagrams der Flotte schlägt bei einem veralteten Bild fehl.
- Die Begriffe: Ein DAG (gerichteter azyklischer Graph) hat Pfeile in eine Richtung und keinen Pfad, der zurückführt — eine Karte, eine Build-Reihenfolge, eine Kette; ein DG (gerichteter Graph) darf einen haben — die Abhängigkeiten der Familien, ein Netzwerk, ein Zustandsautomat.

- Als UML-Komponente: was sie nutzt, wer sie nutzt, die Daemons, die sie mitbringt.

<!-- diag:view uml_component_prbl -->
![UML: prbl — Komponenten](docs/diagrams/types/uml_component_prbl.svg)
