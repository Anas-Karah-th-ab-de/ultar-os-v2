# Ultar OS v2 – Einstieg für jede neue Sitzung (Chat), Mensch oder KI

Pflichtschritte beim Start einer Sitzung, in dieser Reihenfolge:

1. `docs/README.md` lesen – die Regeln dort („Regeln für alle, die hier arbeiten“) sind verbindlich.
2. `docs/STAND.md` und `docs/OFFEN-PLAN.md` lesen, insbesondere die Tabelle „In Arbeit“: was dort steht, fängt niemand sonst an.
3. Den eigenen Punkt in „In Arbeit“ eintragen (Wer = kurze Sitzungskennung) und diese eine Zeile als ersten kleinen Commit auf `main` pushen.
4. Im eigenen Zweig arbeiten (`offen/<nr>-<stichwort>`, `fix/<stichwort>`, `doku/<stichwort>`).
5. Am Ende austragen, `OFFEN-PLAN.md`, `STAND.md` und das Fachdokument des Themas nachziehen; `python3 tools/doku-check.py` muss ohne Befund enden.

Dazu gilt, je in einem Satz:

- Bestehende Dokumente pflegen – keine neuen Stand-, Befund-, Prüf-, Plan-, Sitzungs- oder Notizdateien.
- Eine neue Datei nur als technisches Fachdokument unter `docs/integration/` oder als Einleitung/Anleitung/ADR, und nur mit Eintrag im Index von `docs/README.md`.
- Belegt statt behauptet: „läuft“ nur mit Belegstufe und Datum; widerspricht ein Dokument dem Code, gilt der Code.
- Hilfs-Agenten einer Sitzung tragen sich nicht ein; die Sitzung trägt ein.
- Außer der Markierungszeile pusht niemand ohne Auftrag des Inhabers.
