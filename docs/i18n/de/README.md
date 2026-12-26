---
translated_from: {source: ../README.md, sha256: 371accff877aea0b09959715062216df7c06335ec20c540fa52bb2e01543e1a2, lang: de}
---

# prbl — das Problem-Substrat

**Jedes Problem an einem Ort: die Vorkommen, die jede Quelle öffnet und löst, ihre Gruppen, was wiederkehrt, und das Journal jeder Änderung.**

- Von der Observability-Seite her gebaut; die ITIL-Praxis ist einer seiner Nutzer.
- Ausgelöst heute von moni, von den fehlgeschlagenen Läufen von wfen und von fremden Ereignisquellen (`aoex prbl raise`); sie zu erklären (obsv) und in der ITIL-Praxis zu bearbeiten (icsf, icsm) ist entworfen, nicht gebaut.
- Das Design: [ao docs/md/problem-substrate.md](../ao/docs/md/problem-substrate.md).

## Was hier liegt

| Crate | Was es hält |
|---|---|
| `prbl-lib-core` | das Vokabular: `Problem`, `Severity`, `HealthState` und die `Transition`, die ein Problem öffnet oder schließt, `AssetRow` (die Abhängigkeiten, die die Topologie-Unterdrückung liest), `MaintenanceWindow`; die eigene Faltung des Problems — `apply_transition` (öffnen und lösen aus einer Transition), `acknowledge` |
| `prbl-lib-store` | wo Probleme gehalten werden: die offenen Vorkommen und Gruppen einer Quelle (`problems.json`), die Bestätigungen (`acks.jsonl`) und das Journal jeder Änderung (`ledger.jsonl`: geöffnet, gelöst, bestätigt, notiert, unterdrückt, gruppiert, zugeordnet, Nachweis — wer und wann, wieder in die Vorkommen abspielbar) unter `$AO_DATA/state/prbl/<source>/<scope>`; `raise` — wie eine Familie oder eine fremde Quelle ein Vorkommen öffnet und löst (Webhooks des Alertmanagers und JSONL werden gelesen); Wiederkehr — Öffnungen pro Fingerabdruck mit Wiederöffnungen, und pro Tag als Trend; die erste Nutzung kopiert die alten Bestätigungen der Quelle einmal |
| `prbl-lib-escalate` | was mit einem offenen Problem getan wird (Closed Source, prbl.enterprise): Eskalationsstufen nach Verzögerung, Wartungs- und Topologie-Unterdrückung, Gruppierung über den Korrelator von msgh, das Problem als msgh-Ereignis; exportiert die Faltung des Kerns erneut |
| `aoex-prbl` | die eigenen Kommandos des Substrats, `aoex prbl`: `list occurrences`, `show occurrence`, `list groups`, `show group`, `show ledger`, `list recurring` lesen den einen Speicher aller Quellen und ändern nichts; `raise occurrence` und `raise occurrences` öffnen und lösen ein Vorkommen für eine Familie oder eine fremde Ereignisquelle, jedes mit einem Probelauf; `get`, `set` und `delete policy` halten die gespeicherten Parameter-Richtlinien; `--json true` ist die Form, die ein Programm liest; `aoex prbl serve` beantwortet sie über HTTP |

- moni exportiert den Kern und die Eskalation erneut (`moni-lib-core`, `moni-lib-engine-escalate`), für seine eigenen Aufrufer.
- `cargo test --workspace` führt die Tests aus.
- Die Kommandos: [`docs/md/commands.md`](docs/md/commands.md); ihre Tests: [`docs/md/tests.md`](docs/md/tests.md); die Skripte: [`docs/md/scripts.md`](docs/md/scripts.md).

## Die Kommandos

```sh
aoex prbl list occurrences --state all                 # what is wrong, and what was, from every source
aoex prbl show occurrence --source moni --key disk-full --asset db1
aoex prbl list recurring --days 90 --min 3             # what went wrong more than once
aoex prbl raise occurrences --source alertmanager --file webhook.json --dry-run true
```

## Noch nicht hier

- Die GUI liest die offenen Probleme und Bestätigungen von moni aus diesem Speicher; der Zustand, die Verfügbarkeit und das eigene Journal der Überwachung, die sie zeigt, kommen aus dem Überwachungszustand von moni (`$AO_DATA/moni/watch/state.json`).
- Die Problemdefinitionen, die Probleme hinter den Vorkommen und die bekannten Fehler; die Problem-Praxis von icsf hält ihre eigenen Datensätze und ihre eigene Datenbank bekannter Fehler, ohne Verbindung zu den Vorkommen.
- Ein eigenes GUI-Fenster von prbl: die Vorkommen jeder Quelle in einem Fenster und im Fenster der Familie, die sie ausgelöst hat.
- Auslösen: moni (jedes Öffnen und Lösen, in das Journal) und wfen (ein fehlgeschlagener Lauf öffnet `wfen:<card>`, der nächste erfolgreiche Lauf löst es); die anderen Familien als Nächstes.

## Diagramme

- Jedes Bild unten erzeugt `aoex diag` aus einer Quelle, die AO hält — nie von Hand gezeichnet; `aoex diag export --docs` auf dieser Seite zeichnet sie neu, und die Gate-Prüfung check-doc-diagrams der Flotte schlägt bei einem veralteten Bild fehl.
- Die Begriffe: Ein DAG (gerichteter azyklischer Graph) hat Pfeile in eine Richtung und keinen Pfad, der zurückführt — eine Karte, eine Build-Reihenfolge, eine Kette; ein DG (gerichteter Graph) darf einen haben — die Abhängigkeiten der Familien, ein Netzwerk, ein Zustandsautomat.

- Als UML-Komponente: was sie nutzt, wer sie nutzt, die Daemons, die sie mitbringt.

<!-- diag:view uml_component_prbl -->
![UML: prbl — Komponenten](docs/diagrams/types/uml_component_prbl.svg)
