# Eine Version herausbringen – auf einer Seite

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../README.md)

Stand: 24.12.2026 · geprüft gegen `main` d4c4d61d8 (Zweig `offen/w4-kette`) · Art: Einleitung · Gilt: ja

Für den Inhaber. Einzelheiten: `integration/release.md`, `integration/delivery.md`. `X.Y.Z` ist die neue Nummer, `N` die Nummer des Versuchs (1, 2, …).

| # | Was | Wie | Gut, wenn |
|---|---|---|---|
| 1 | Alles proben, nichts wird veröffentlicht | auf einem Bau-Rechner im Ordner des Projekts: `python3 tools/release/trockenlauf.py` | letzte Zeile `TROCKENLAUF: ALLES OK`. Steht dort `OFFEN (tor)`: das prüft Schritt 3 |
| 2 | Nummer setzen (nur bei einer neuen Version) | `python3 tools/release/versionen.py --set X.Y.Z`, dann als Pull Request auf `main` | `CI result` ist grün |
| 3 | Darf dieser Stand hinaus? | `python3 tools/release/release-tor.py stand` (benutzt die Anmeldung von `gh`) | `Stufe vorab: erreicht` für einen Versuch, `Stufe produktion: erreicht` für eine fertige Version |
| 4 | Marke setzen | `git tag -a vX.Y.Z-rcN -m 'Ultar OS vX.Y.Z-rcN' && git push origin vX.Y.Z-rcN` (fertige Version: ohne `-rcN`). Den genauen Befehl druckt Schritt 1 | GitHub → Actions → „Release“ ist grün; unter Releases steht die Version als „Pre-release“ |
| 5 | Abbild für den Stick bauen und signieren | Dienst der Schlüssel auf dem Signierrechner öffnen, dann GitHub → Actions → „Delivery“ → „Run workflow“: `kind` = `os`, `channel` = `beta` | der Lauf ist grün; seine Zusammenfassung nennt offene Lizenzpflichten |
| 6 | Update für vorhandene Geräte | dasselbe mit `kind` = `update` (Apps: `apps`) | grün |
| 7 | Prüfen wie ein Kunde | Dateien aus dem Lieferungs-Repository laden, dann `python3 tools/release/pruefe-lieferung.py <Ordner> --signierer tools/release/keys/ultar-allowed-signers` | `LIEFERUNG: ALLES OK` |
| 8 | Am Gerät | Stick starten, installieren, anmelden; danach ein Update einspielen | das Gerät startet, die Dateien sind da |

**Zurückziehen:** im Lieferungs-Repository das Release als „Pre-release“ markieren – das Portal bietet nach höchstens einer Minute wieder das vorige an.
Ein Fehler, der schon auf Geräten ist: neue Version mit höherer Nummer (`integration/release.md`, „Recall of a release“).

**Bleibt etwas rot**, ist nichts veröffentlicht. Der Lauf nennt den Schritt; steht dort „Umgebung, nicht der Code“, war es der Rechner oder das Netz: noch
einmal starten. Beim Trockenlauf liegt alles in `out/trockenlauf/`.

**Nur der Inhaber kann:** Schritt 4 bis 6 und 8, die Schlüssel (`release.md`, „Key ceremony of the start chain“) und die offenen Lizenzpflichten.
