# Stand je Punkt (Welle 4) – eine Datei je Bereich: <bereich>.tsv

Je Zeile, durch Tabulator getrennt: `Nr<TAB>Stand<TAB>Satz<TAB>Beleg`

- `Nr` genau wie in docs/OFFEN-PLAN.md, Abschnitt A (jede Nummer kommt in genau einer Datei vor).
- `Stand`: E erledigt · G Gerätetest fehlt (Code fertig, gemischter Stand) · C Code fehlt noch · I Inhaber (Schlüssel, Server, Preis, Freigabe) ·
  H Hardware fehlt · Z zurückgestellt (nach 1.0) oder braucht Zeit (Nächte, 20 CI-Läufe)
- `Satz`: ein bis zwei Sätze für den Inhaber, in Alltagsdeutsch: was jetzt geht und – falls nicht E – was genau noch fehlt.
- `Beleg`: Belegstufe und Datum (Linux / QEMU / QEMU/KVM / Gerät, 25.12.2026) und Commit oder Tor. Ohne Beleg kein E.
- Ein Punkt mit Rest am Gerät ist G, nicht E. Entschieden gestrichen ist E mit Beleg „Entscheidung der Sitzung, änderbar“.

Wird bis zum Schluss gepflegt; der Baum bekommt den Text am Ende daraus erzeugt.
