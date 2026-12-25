# Stand

Stand: 25.12.2026 · Grundlage: `main` 1a8748b6 · Für: alle, die wissen wollen, was heute belegt ist

Das **einzige** Dokument über den Stand. Offenes steht in [OFFEN-PLAN.md](OFFEN-PLAN.md). Jede Zeile nennt den höchsten Beleg mit
Datum; die Stufen erklärt [ENTWICKLUNG.md](ENTWICKLUNG.md). Ein Beleg gilt für das genannte Abbild, nicht automatisch für `main`.

## Gesamturteil

**Nicht produktionsreif.** Geeignet für Vorführung, Bewertung und beaufsichtigten Pilotbetrieb auf dem Referenzgerät.

| Bereich | Note (0–10) | Grund |
|---|---|---|
| Architektur | 7 | klare Trennung; Grafik im Kern |
| Kern | 6 | viele Prüfungen; drei schwere Fehler erst am 23.12.2026 gefunden |
| Hardware und Treiber | 5 | ein Gerätetyp |
| Installation, Update, Wiederherstellung | 7 | am Gerät zweimal vollständig bestanden |
| Sicherheit | 6 | keine Prüfung von außen |
| Startkette und Schlüssel | 7 | Offline-Wurzel; am Gerät mit Prüfschlüssel |
| Datensicherheit | 7 | 60 Stromausfälle ohne Verlust in QEMU |
| Stabilität | 4 | 72 Stunden und Nachtläufe fehlen |
| Apps und Oberfläche | 6 | Funktionen geprüft, Teile ungeprüft |
| Helfer | 6 | nichts ohne Ja; ein Modell geprüft |
| CI und Lieferkette | 6 | bitgleiche Abbilder; Läufe teils unstet |
| Betrieb und Recht | 3 | eine Person, kein Release-Kandidat |
| **Gesamt** | **5** | die Abnahme am Gerät entscheidet, nicht der Mittelwert |

Die Noten sind die Selbsteinschätzung des Projekts vom 24.12.2026, keine Messung.

## Versionen

| Was | Version | Datum |
|---|---|---|
| Ausgeliefert | 0.9.9, Kanal `stable` | 20.12.2026 |
| Auf `main` | 0.9.10 (`tools/release/VERSION`) | 24.12.2026 |
| Release-Kandidat | keiner | – |

## Referenzgerät

| Prüfung | Ergebnis | Abbild, Datum |
|---|---|---|
| Installation, erster Start, Update, defektes Update, Rückfall, Rettung, Reparatur, Datenvergleich | bestanden, 64 Prüfungen in zwölf Phasen | Labor 9014/9015, Secure Boot aus, 24.12.2026 |
| Derselbe Ablauf mit Secure Boot | bestanden, 64 Prüfungen, jede im ersten Anlauf | Labor 9015, Prüfschlüssel, 24.12.2026 |
| Unsignierter und fremd signierter Lader | von der Firmware abgewiesen | 24.12.2026 |
| Dauerlast 30 Minuten | bestanden, kein Speicherverlust | Labor 9016, 24.12.2026 |
| Dauerlast 72 Stunden | **nicht erfüllt**; nach 10 h 52 min ohne Fehler abgebrochen, neu zu fahren | Labor 9016, 24.12.2026 |
| Netzangriffe, alle TCP-Ports | nur eingeschaltetes SSH erreichbar | Labor 9014, 21.12.2026 |
| Absturz und Neustart der Treiberprozesse | bestanden für Netz, WLAN, USB, Ton | Labor 9014, 21.12.2026 |
| Start aller System-Apps | bestanden | 11.12.2026 |
| Secure Boot mit Lieferschlüssel | Version 0.9.8 startet | 19.12.2026 |

Am Gerät offen: TPM-Verweigerung nach geänderter Startkette, WLAN-Verbindung mit dem heutigen Stand, Drucken, Docks, zweiter
Bildschirm.

## Funktionen

| Funktion | Höchster Beleg | Grenze |
|---|---|---|
| Desktop, Sperre, Einstellungen | Gerät | einzelne Schalter ohne Wirkung (11.12) |
| Dateien, Editor, PDF, Bilder, Medien, Terminal, Aufgaben, Datenträger, Handbuch | QEMU, 24.12.2026, 88 Prüfungen (mit Kamera) | am Gerät nur Start und einzelne Bedienung |
| Browser (WPE WebKit) | Gerät, 16.12.2026 | Kennwörter speichern fehlt |
| Store: installieren, aktualisieren, entfernen, Fremdes ablehnen | QEMU, 23.12.2026 | Zurückrollen am Gerät offen |
| Kamera-App | QEMU, 24.12.2026 | am Gerät offen |
| Fernzugriff | QEMU, nur Start und Leerzustand | zweites Gerät fehlt |
| Telefon | QEMU | echter Anruf ungeprüft |
| Drucken | Linux | echter Drucker ungeprüft |
| Ultar Office | gebaut | Lauf mit echter Laufzeit offen |
| Linux-Programme | QEMU | am Gerät nur Laufzeit angezeigt |
| Windows-Programme | QEMU, 24.12.2026: `cmd`, 7-Zip, Installation von Notepad++ | Fenster nur unter Linux; `foreign-e2e.sh` rot, weil `wineboot -i` mit Fehler endet (7.35) |
| Android-Programme | QEMU, nur Laufzeit | keine echte App |
| Helfer | Gerät (antwortet) | Handlungen am Gerät offen |
| Verbund | QEMU, 24.12.2026: zwei Maschinen gekoppelt, Dateien, Neustart | nie zwischen zwei echten Geräten |
| IPv6 | QEMU, 24.12.2026 | ausgeliefert ausgeschaltet (3.18) |
| VPN mit WireGuard und Sperre | QEMU, 24.12.2026 | nur IPv4 im Tunnel, Gerät offen (8.5) |
| Kundenkonto | gebaut | nicht ausgerollt |
| Webseite, neue Texte und Film | öffentlich, 25.12.2026, Chromium | Safari, Firefox und echtes Handy ungeprüft; drei Aussagen gelten erst mit der nächsten Ausgabe (B35) |

Hardware im Einzelnen: [HARDWARE.md](HARDWARE.md). Sicherheit je Kriterium: [referenz/NACHWEISE.md](referenz/NACHWEISE.md).

## CI

Die aktuellen Zähler zeigt nur das Werkzeug, damit hier nichts veraltet:

```bash
python3 tools/release/release-tor.py stand
```

| Messgröße | Ziel | Lage am 24.12.2026 |
|---|---|---|
| Grüne Läufe auf `main` in Folge | 20 | Serie nach sechs grünen Läufen gebrochen, danach neu begonnen |
| Fehlerfreie Nächte in Folge | 14 | 0; alle fünf bisherigen Nachtläufe rot |

Letzte bekannte Ursachen: Reste abgebrochener Läufe auf eigenen Läufern (Behebung mit PR #233) und unstete Prüfungen für Ton und Platten, für die
Behebungen auf `main` sind.

## Eintrag ergänzen

Zeile ändern statt anhängen: höchster Beleg, Datum, Abbild. Protokolle gehören als Artefakt an den CI-Lauf oder zum Commit, nicht in
dieses Dokument.
