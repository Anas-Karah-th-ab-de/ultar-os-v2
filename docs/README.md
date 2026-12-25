# Dokumentation von Ultar OS

Stand: 25.12.2026 · Grundlage: `main` bca20d3b8 · Für: alle

Hier beginnt jeder. Der Satz ist bewusst klein: Jede Tatsache steht an genau einer Stelle.

## Wo anfangen?

| Ich bin … | Reihenfolge |
|---|---|
| Investor, Partner, Kunde | [Überblick](UEBERBLICK.md) ([English](UEBERBLICK.en.md), [العربية](UEBERBLICK.ar.md)) → [Stand](STAND.md) → [Übergabe und Prüfung](UEBERGABE.md) |
| Übernehmendes Unternehmen | [Übergabe](UEBERGABE.md) → [Architektur](ARCHITEKTUR.md) → [Entwicklung](ENTWICKLUNG.md) → [Lieferung](LIEFERUNG.md) |
| Sicherheitsprüfer | [Sicherheit](SICHERHEIT.md) → [Nachweise](referenz/NACHWEISE.md) → [technik/kern.md](technik/kern.md) |
| Anwender, Administrator | [Hardware](HARDWARE.md) → [Installation](INSTALLATION.md) → Handbuch im System |
| Entwickler, KI-Agent | Regeln unten → [Offene Punkte](OFFEN-PLAN.md) → [Entwicklung](ENTWICKLUNG.md) → Kapitel unter `technik/` |

## Alle Dokumente

| Datei | Beantwortet |
|---|---|
| [`UEBERBLICK.md`](UEBERBLICK.md), [`UEBERBLICK.en.md`](UEBERBLICK.en.md), [`UEBERBLICK.ar.md`](UEBERBLICK.ar.md) | Was ist Ultar OS, für wen, wie reif? |
| [`UEBERGABE.md`](UEBERGABE.md) | Was gehört dazu, welche Rechte und Risiken gibt es? |
| [`STAND.md`](STAND.md) | Was ist heute womit belegt? |
| [`OFFEN-PLAN.md`](OFFEN-PLAN.md) | Was ist offen, wer arbeitet woran? |
| [`ARCHITEKTUR.md`](ARCHITEKTUR.md) | Wie ist das System aufgebaut? |
| [`SICHERHEIT.md`](SICHERHEIT.md) | Wogegen schützt es, was bleibt offen? |
| [`HARDWARE.md`](HARDWARE.md) | Auf welchen Geräten läuft es? |
| [`INSTALLATION.md`](INSTALLATION.md) | Wie installiere, aktualisiere und rette ich ein Gerät? |
| [`ENTWICKLUNG.md`](ENTWICKLUNG.md) | Wie baue, prüfe und ändere ich etwas? |
| [`LIEFERUNG.md`](LIEFERUNG.md) | Wie kommt eine Version signiert aufs Gerät, wie rufe ich sie zurück? |
| [`ENTSCHEIDUNGEN.md`](ENTSCHEIDUNGEN.md) | Warum ist es so gebaut? |
| [`GLOSSAR.md`](GLOSSAR.md) | Was bedeutet ein Begriff? |

| Technik | Thema |
|---|---|
| [`technik/kern.md`](technik/kern.md) | Ultar-Kern |
| [`technik/start-und-update.md`](technik/start-und-update.md) | Startkette, Slots, Secure Boot |
| [`technik/treiber.md`](technik/treiber.md) | Treiber und Geräte-Handle |
| [`technik/laufwerke.md`](technik/laufwerke.md) | Sticks, Platten, Verschlüsselung |
| [`technik/dienste-und-bus.md`](technik/dienste-und-bus.md) | Dienste und Systembus |
| [`technik/oberflaeche.md`](technik/oberflaeche.md) | Compositor, Desktop, Baukasten |
| [`technik/apps.md`](technik/apps.md) | Apps und Programme anderer Systeme |
| [`technik/browser.md`](technik/browser.md) | Browser: Heimnetz, Zertifikate, Tracking-Schutz |
| [`technik/helfer.md`](technik/helfer.md) | Helfer und lokale KI |
| [`technik/verbund.md`](technik/verbund.md) | Geräteverbund |
| [`technik/server.md`](technik/server.md) | Konto, Store, Relais |

| Referenz | Inhalt | Pflege |
|---|---|---|
| [`referenz/APP-REGELN.md`](referenz/APP-REGELN.md) | verbindliche Regeln für Apps | von Hand |
| [`referenz/MARKE.md`](referenz/MARKE.md) | Namen, Zeichen, Logo | von Hand |
| [`referenz/NACHWEISE.md`](referenz/NACHWEISE.md) | Kriterien mit automatischem Tor | von Hand, in der CI geprüft |
| [`referenz/WARNUNGEN.md`](referenz/WARNUNGEN.md) | unbenutzter Code | von Hand |
| [`referenz/DIENSTE.md`](referenz/DIENSTE.md), [`referenz/APPS.md`](referenz/APPS.md) | Rechte je Dienst und App | erzeugt: `tools/doku-generieren.py` |
| [`referenz/CLICKS.md`](referenz/CLICKS.md), [`referenz/ICONS.md`](referenz/ICONS.md) | Klicks und Symbole der Entwürfe | erzeugt: `design/boards/` |

`archiv/` enthält alle Dokumente bis zum 24.12.2026 ([Hinweise zum Archiv](archiv/README.md)). Bilder der Oberfläche kommen aus
`tools/release/site/img/shots/`; sie entstehen mit `tools/release/site-src/shots.py`.

## Regeln für alle, die hier arbeiten

Verbindlich für Menschen und KI-Agenten.

1. **Vorher eintragen.** Punkt unter „In Arbeit“ in `OFFEN-PLAN.md` eintragen und diese eine Zeile als ersten Commit auf `main`
   bringen. Was dort steht, fängt niemand sonst an. Eine Zeile, die älter als drei Tage ist und keinen Zweig mit Commits hat, darf weg.
2. **Danach austragen.** Zeile entfernen, Punkt nach „Erledigt“ verschieben oder kürzen, `STAND.md` und das Kapitel des Themas anpassen.
   Code ohne nachgezogene Dokumente gilt als nicht fertig.
3. **Eine Tatsache, eine Stelle.** Stand nur in `STAND.md`, Offenes nur in `OFFEN-PLAN.md`, Entscheidungen nur in
   `ENTSCHEIDUNGEN.md`. Andere Dokumente verweisen dorthin.
4. **Ändern statt anhängen.** Keine Tagebücher, Sitzungsberichte oder Notizdateien. Die Geschichte steht in Git.
5. **Neue Datei nur für ein neues Thema** unter `technik/`, mit Eintrag oben. Reicht ein Archivdokument inhaltlich noch, wird sein
   gültiger Teil beim nächsten Anfassen des Themas in das Kapitel übernommen.
6. **Belegt statt behauptet.** „Läuft“ nur mit Belegstufe und Datum. Widerspricht ein Dokument dem Code, gilt der Code.
7. **Nichts Geheimes.** Keine Schlüssel, Kennwörter oder internen Adressen in den gepflegten Dokumenten.
8. **Das Archiv bleibt, wie es ist.** Ausnahme: das Schwachstellenregister (`archiv/security/VULNERABILITY-REGISTER.md`) wird weitergeführt.

## Wann welches Dokument ändern

| Änderung | Dokument |
|---|---|
| Test am Gerät gelaufen | `STAND.md`, bei Hardware auch `HARDWARE.md` |
| Fehler oder Lücke gefunden | `OFFEN-PLAN.md`, bei Sicherheit auch `SICHERHEIT.md` |
| Dienst, Recht oder App geändert | `python3 tools/doku-generieren.py` |
| Grundsätzliche Entscheidung | `ENTSCHEIDUNGEN.md` |
| Ablauf der Lieferung, Schlüssel | `LIEFERUNG.md` |
| Neue Version ausgeliefert | `STAND.md`, alle drei Fassungen von `UEBERBLICK` |

## Prüfen

```bash
python3 tools/doku-check.py
```

Das Werkzeug läuft in jeder CI. Es prüft Index, Kopfzeile, Verweise, Nummern, Länge, interne Adressen und ob die erzeugten Listen
zum Code passen. Aufbau eines Dokuments: Überschrift, Leerzeile, Kopfzeile `Stand: TT.MM.JJJJ · Grundlage: … · Für: …`, dann das
Wichtigste zuerst. Höchstens 400 Zeilen, `OFFEN-PLAN.md` 600.
