# Ultar OS – Überblick

Stand: 26.12.2026 · Grundlage: `main` bca20d3b8 und PR #238 · Für: Investoren, Partner, Kunden, neue Mitarbeitende

Auch auf [Englisch](UEBERBLICK.en.md) und [Arabisch](UEBERBLICK.ar.md). Kein Vorwissen nötig, Fachwörter erklärt das [Glossar](GLOSSAR.md).

## In drei Sätzen

Ultar OS ist ein eigenständiges Betriebssystem von KM Code Craft mit einem eigenen Kern in Rust. Es ist kein Linux mit neuer
Oberfläche. Es richtet sich an Betreiber, die Schlüssel, Updates und Daten selbst kontrollieren wollen, und es behandelt Arabisch
als erste Sprache.

## Welches Problem es löst

| Problem heute | Antwort von Ultar OS |
|---|---|
| Der Hersteller des Systems entscheidet über Vertrauen und Updates | Startkette, Secure Boot und Updates hängen an eigenen Schlüsseln des Betreibers |
| Programme sehen mehr, als sie müssen | Jede App läuft in einer eigenen Zelle und bekommt nur einzeln erlaubte Rechte |
| Ein fehlerhafter Treiber gefährdet das ganze System | Treiber ziehen schrittweise aus dem Kern in eigene Prozesse; Geräte erreichen nur ihren eigenen Speicher |
| KI-Assistenten schicken Daten in die Cloud | Der Helfer rechnet mit einem Modell auf dem Gerät und handelt nur über eine feste Werkzeugliste |
| Arabisch ist oft nur nachträglich übersetzt | Texte, Schreibrichtung, Suche und Kalender sind für Arabisch zuerst gebaut |

## Für wen

Behörden und Unternehmen mit hohem Kontrollbedarf, Betreiber lokaler KI, Entwickler und technische Entscheider. Zielplattform ist
der PC mit x86-64: Desktop, Server und Workstation für lokale KI. Handy und ARM gehören nicht zum heutigen Produkt.

![Einstellungen im laufenden Ultar OS, arabische Oberfläche](../tools/release/site/img/shots/qemu-settings-ar.webp)

*Das laufende System im Emulator, Version 0.9.9, aufgenommen am 20.12.2026. Die Oberfläche ist arabisch und von rechts nach links aufgebaut.*

## Was heute funktioniert

„Gerät“ heißt: auf dem Referenzrechner Beelink GTi15 Ultra gelaufen. „QEMU“ heißt: im Emulator, automatisch geprüft.

| Fähigkeit | Höchster Beleg |
|---|---|
| Installation, Update, automatischer Rückfall, Rettung und Reparatur mit erhaltenen Daten | Gerät, 24.12.2026 (Laborabbild) |
| Start mit Secure Boot und eigenen Schlüsseln, Datenschlüssel im TPM | Gerät, 25.12.2026 (Prüfschlüssel) |
| Desktop mit 17 System-Apps | Gerät: 15 starteten am 11.12.2026, Kalender und Datensicherung liefen am 25.12.2026; bedient ist dort erst ein Teil der Funktionen, der Rest in QEMU oder unter Linux |
| Mehrere Personen an einem Gerät, jede mit eigenen Dateien | Gerät, 25.12.2026; ein Fehler beim Wechsel ist seitdem behoben, dort aber nicht wiederholt |
| Kabelnetz, WLAN, USB, Ton, Kamera, Bluetooth-Tastatur, NVMe | Gerät, zum Teil mit einem selbst gebauten Prüfgerät als Gegenstück |
| Word-, Excel- und PowerPoint-Dateien in Ultar Office öffnen, ändern, speichern | Gerät, 25.12.2026, mit eigenen Prüfdateien |
| Helfer mit lokalem Sprachmodell | Gerät, 25.12.2026 (liest eigene Dokumente, ändert eine Tabelle nach Rückfrage); Schutz vor eingeschleusten Anweisungen unter Linux geprüft |
| Linux- und Windows-Programme in Zellen, mit Fenster | QEMU, einzelne Programme, 25.12.2026; am Gerät ist nur der Baustein für Linux eingebaut |
| Android-Programme | QEMU, 25.12.2026: eine eigene Prüf-App mit der echten Laufzeit; fremde Apps und der Lauf am Gerät stehen aus |
| Verbund mehrerer Geräte | QEMU mit zwei Installationen, 25.12.2026; zwischen zwei echten Geräten nicht belegt |
| Verschlüsselte Datensicherung auf ein Laufwerk | Gerät, 25.12.2026 |

Die vollständige Liste steht in [STAND.md](STAND.md).

## Wie reif es ist

**Geeignet** für Vorführung, technische Bewertung und beaufsichtigten Pilotbetrieb auf dem Referenzgerät. **Nicht geeignet** für
unersetzliche Daten, unbeaufsichtigten Dauerbetrieb oder Umgebungen, die eine Zertifizierung verlangen.

Ausgeliefert ist Release 1 als Version 0.9.9 (20.12.2026). Das Projekt bewertet sich selbst mit 5 von 10 Punkten Produktionsreife.
Bis zur Freigabe fehlen vor allem:

1. ein signierter Release-Kandidat und seine Abnahme am Gerät,
2. 20 fehlerfreie Prüfläufe und 14 fehlerfreie Nächte in Folge,
3. ein Dauerlauf über 72 Stunden,
4. eine zweite Person für Freigaben,
5. eine Prüfung durch eine unabhängige Stelle.

## Was es besonders macht

- **Eigener Kern.** Rund 107 000 Zeilen Rust im Kern, dazu eigene Treiber. Der gesamte Quelltext umfasst rund 1,3 Millionen Zeilen Rust.
- **Prüfbarkeit.** Jede Aussage nennt ihre Belegstufe. Rund 11 800 Testfunktionen und automatische Läufe im Emulator sichern sie ab.
- **Kleines System.** Das Installationsabbild 0.9.9 ist komprimiert 221 MB groß.
- **Offene Grenzen.** Was nicht geht, steht in denselben Dokumenten wie das, was geht.

## Risiken, offen benannt

| Risiko | Lage |
|---|---|
| Abhängigkeit von einer Person | Der Inhaber ist alleiniger Verantwortlicher; eine Vertretung gibt es nicht |
| Nur ein Gerätetyp belegt | Andere PCs können starten, sind aber nicht freigegeben |
| Keine externe Prüfung | Alle Sicherheitsaudits sind intern. Die eigenen Durchsichten vom 24. und 25.12.2026 fanden noch 146 Fehler, 37 davon hoch; die Behebungen kommen erst mit der nächsten Ausgabe |
| Junges Projekt | Dieses Repository besteht seit dem 22.11.2026 und baut auf einem Vorgänger auf |
| Lizenz von Ultar Office | Die Komponente baut auf ibisOffice (AGPL-3.0) auf; betroffen ist nur diese Komponente |

Einzelheiten für eine Prüfung vor Übernahme oder Beteiligung: [UEBERGABE.md](UEBERGABE.md).

## Nächste Schritte im Projekt

Die Reihenfolge steht in [OFFEN-PLAN.md](OFFEN-PLAN.md): zuerst Stabilität und Release-Kandidat, dann Pilotbetrieb, danach weitere
Hardware und Funktionen.

## Kontakt

KM Code Craft · <https://code-craft.tech> · <info@code-craft.tech> · entwickelt von Mohamad Anas Kara Mohamad (محمد أنس قرة محمد)
