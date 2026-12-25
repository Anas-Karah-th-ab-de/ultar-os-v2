# Stand

Stand: 25.12.2026 · Grundlage: `main` 14af5f05 · Für: alle, die wissen wollen, was heute belegt ist

Das **einzige** Dokument über den Stand. Offenes steht in [OFFEN-PLAN.md](OFFEN-PLAN.md). Jede Zeile nennt den höchsten Beleg mit
Datum; die Stufen erklärt [ENTWICKLUNG.md](ENTWICKLUNG.md). Ein Beleg gilt für das genannte Abbild, nicht automatisch für `main`.

## Gesamturteil

**Nicht produktionsreif.** Geeignet für Vorführung, Bewertung und beaufsichtigten Pilotbetrieb auf dem Referenzgerät.

| Bereich | Note (0–10) | Grund |
|---|---|---|
| Architektur | 7 | klare Trennung; Grafik im Kern |
| Kern | 6 | viele Prüfungen; mehrere schwere Fehler erst vom 23. bis 25.12.2026 gefunden und behoben |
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
| Neuinstallation und erster Start mit dem Stand vom 25.12. | bestanden | Labor 9018 (91c1bbad3), Prüfschlüssel, 25.12.2026 |
| Schutz vor fremdem Speicherzugriff der Geräte (IOMMU) | an, 31 Bereiche, jedes Gerät ein eigener, 0 Fehler | Labor 9018, 25.12.2026 |
| Kernprüfungen am Gerät (Fäden, Signale, Schutz, mehrere Kerne, große Dateien) | bestanden | Labor 9018, 25.12.2026 |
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
| Desktop, Sperre, Einstellungen | Gerät | Farben je Bildschirm, Hintergrundbild und Leiste auf weiteren Bildschirmen in Arbeit (11.12) |
| Dateien, Editor, PDF, Bilder, Medien, Terminal, Aufgaben, Datenträger, Handbuch | QEMU, 24.12.2026, 88 Prüfungen (mit Kamera) | am Gerät nur Start und einzelne Bedienung |
| Browser (WPE WebKit) | Gerät, 24.12.2026: zwei echte Seiten | Verwaltung von Lesezeichen, Verlauf und Kennwörtern nur unter Linux geprüft (11.8) |
| Store: laden, abbrechen, installieren, entfernen | Gerät, 24.12.2026 | Zurückrollen am Gerät offen; Aktualisieren und Ablehnen von Fremdem: QEMU, 23.12.2026 |
| Kamera-App | QEMU, 24.12.2026 | am Gerät offen |
| Fernzugriff | QEMU, nur Start und Leerzustand | zweites Gerät fehlt |
| Telefon | QEMU | echter Anruf ungeprüft |
| Drucken | Linux, 25.12.2026: Ersatzdrucker, verschlüsselt, PDF und Raster | echter Drucker ungeprüft (11.20) |
| Ultar Office | Linux, 25.12.2026: echte Laufzeit; am Gerät installiert | Öffnen, Ändern und Speichern am Gerät offen (11.4) |
| Linux-Programme | QEMU, 25.12.2026: Fenster von `nedit` und `mousepad`, Text getippt | Installation aus „Dateien“ auf dem Kern in Arbeit; am Gerät nur Laufzeit angezeigt (2.20) |
| Windows-Programme | QEMU, 25.12.2026: `cmd`, 7-Zip, Installation von Notepad++ | Fenster auf dem Ultar-Kern in Prüfung, bisher nur unter Linux; Gerät offen (2.19) |
| Android-Programme | QEMU, nur Laufzeit | keine echte App |
| Helfer | Gerät, 24.12.2026: antwortet, liest Dokumente mit Quelle, merkt sich Apps | eine Tabelle ändern scheiterte am Gerät, Behebung ungeprüft (5.9) |
| Verbund | QEMU, 24.12.2026: zwei Maschinen gekoppelt, Dateien, Neustart | nie zwischen zwei echten Geräten |
| IPv6 | QEMU, 24.12.2026 | ausgeliefert ausgeschaltet, bis der Gerätelauf da ist (3.18) |
| VPN mit WireGuard und Sperre, IPv6 im Tunnel; Anmeldung am Kabel (802.1X) | QEMU, 24.12.2026 | Gerät offen (8.5) |
| Zugangspunkt („Internet teilen“) | Linux, 25.12.2026: gegen nl80211 von Linux und `wpa_supplicant`, WPA2 und WPA3 | ausgeliefert ausgeschaltet, Gerät offen (4.3f, 8.1) |
| Mehrere Personen an einem Gerät | Gerät, 25.12.2026: anlegen, wechseln, abmelden, getrennte Dateien | kein App-Start vor der Anmeldung und Entfernen mit „Dateien behalten“ am Gerät offen (1.6) |
| Kalender | Linux, 25.12.2026 | am Gerät offen (11.14) |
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
