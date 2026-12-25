# Stand

Stand: 25.12.2026 · Grundlage: `main` 1a8748b6 und PR #236 · Für: alle, die wissen wollen, was heute belegt ist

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
| Sicherheit | 6 | keine Prüfung von außen; die eigene Arbeit fand am 24. und 25.12.2026 noch 130 Fehler, 35 davon hoch |
| Startkette und Schlüssel | 7 | Offline-Wurzel; am Gerät mit Prüfschlüssel |
| Datensicherheit | 7 | 60 Stromausfälle ohne Verlust in QEMU |
| Stabilität | 4 | 72 Stunden und Nachtläufe fehlen |
| Apps und Oberfläche | 6 | Funktionen geprüft, Teile ungeprüft |
| Helfer | 6 | nichts ohne Ja; Schutz vor eingeschleusten Anweisungen nur mit einem Modell geprüft |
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
| Untergrenze gegen ältere Versionen im TPM | nach der Installation richtig gelesen (9018) | Labor 9018, 25.12.2026 |
| Ruhe | Dienste wachen 138-mal je Sekunde auf (Ziel 150), die Prozessoren wecken einander 161-mal statt 12 000- bis 16 000-mal | 24. und 25.12.2026 |
| Sperre nach Ruhe | sperrt nach rund zehn Minuten von selbst | Labor 9018, 25.12.2026 |
| Dauerlast 30 Minuten | bestanden, kein Speicherverlust | Labor 9016, 24.12.2026 |
| Dauerlast 72 Stunden | **nicht erfüllt**; nach 10 h 52 min ohne Fehler abgebrochen, neu zu fahren | Labor 9016, 24.12.2026 |
| Netzangriffe, alle TCP-Ports | nur eingeschaltetes SSH erreichbar | Labor 9014, 21.12.2026 |
| Absturz und Neustart der Treiberprozesse | bestanden für Netz, WLAN, USB, Ton | Labor 9014, 21.12.2026 |
| Start aller System-Apps | bestanden | 11.12.2026 |
| Secure Boot mit Lieferschlüssel | Version 0.9.8 startet | 19.12.2026 |

Am Gerät offen: TPM-Verweigerung nach geänderter Startkette, WLAN-Verbindung mit dem heutigen Stand, Drucken, Docks, zweiter
Bildschirm und die Behebungen der Durchsicht vom 25.12.2026 ([SICHERHEIT.md](SICHERHEIT.md#offene-befunde)).

## Funktionen

„Gerätepaket“ heißt: In QEMU/KVM lief dasselbe Paket, das auf das Referenzgerät kommt (9018 aus f4ae4f40f oder 0515f0fa4, 25.12.2026), bedient wie von einer
Person. Es ersetzt den Lauf am Gerät nicht.

| Funktion | Höchster Beleg | Grenze |
|---|---|---|
| Desktop, Sperre, Einstellungen | Gerät, 25.12.2026 | mehrere Bildschirme mit eigener Leiste, Farbe und eigenem Hintergrund nur in QEMU (11.12) |
| Dateien, Editor, PDF, Bilder, Medien, Terminal, Aufgaben, Datenträger, Handbuch | QEMU, 25.12.2026, große Teile mit dem Gerätepaket | am Gerät nur Start und einzelne Bedienung |
| Browser (WPE WebKit) | Gerät, 24.12.2026: zwei echte Seiten | Lesezeichen, Verlauf, Kennwörter, Tracking-Schutz und Seiten im Heimnetz: Gerätepaket, am Gerät offen (11.8, 2.10b). Die Filterlisten im Bündel sind vom 25.12.2026 und für jede Lieferung neu zu laden |
| Store: laden, abbrechen, installieren, entfernen | Gerät, 24.12.2026; 18 Apps im öffentlichen Store geprüft, 25.12.2026 | Zurückgehen auf die vorige Fassung: Gerätepaket, am Gerät offen (2.13) |
| Bausteine für Linux-, Windows- und Android-Programme | Angebot am Gerät, 25.12.2026; Einbau aus dem Store: Gerätepaket | Einbau am Gerät offen (2.21a) |
| Kamera-App | QEMU mit dem selbst gebauten Prüfgerät, 25.12.2026: Foto, Video mit Ton, Codes | am Gerät offen (9.11) |
| USB-Headset: Musik, Sprachausgabe, Mikrofon, abziehen und anstecken | QEMU mit dem selbst gebauten Prüfgerät, 25.12.2026 | am Gerät offen; ein Gespräch darüber braucht ein Modem (4.1a, 8.2c) |
| Fernansicht | Gerätepaket, zwei Installationen: fragen, sehen, tippen, beenden, nur ein Fenster zeigen | zwei echte Geräte fehlen (11.18, 6.7) |
| Telefon | QEMU | echter Anruf ungeprüft (7.4) |
| Drucken | Gerätepaket mit einem Ersatzdrucker als Programm | echter Drucker ungeprüft (11.20) |
| Ultar Office | Linux, 25.12.2026: echte Laufzeit; am Gerät installiert | Öffnen, Ändern und Speichern am Gerät offen (11.4) |
| Linux-Programme | QEMU, 25.12.2026: aus „Dateien“ einbauen, bedienen, entfernen; auch ältere mit X11 | Programme mit Qt 6 blieben stehen; der Kern ist berichtigt (N-144), der Lauf damit steht aus; Gerät offen (2.20, 3.21) |
| Windows-Programme | QEMU, 25.12.2026: Notepad++, 7-Zip und Wines Editor mit Fenster, Tippen, Größe ändern | mit dem Gerätepaket ließ sich Notepad++ einbauen, endete aber beim Start; Klärung und Gerät offen (2.19) |
| Android-Programme | Gerätepaket: eine eigene Prüf-App mit der echten Laufzeit aus dem Store, mit Fenster, vier Rechtefragen und Mitteilung | fremde Android-Apps ungeprüft, Start dauert rund 25 s, Gerät offen (3.1, 2.23) |
| Helfer | Gerät, 24.12.2026: antwortet, liest Dokumente mit Quelle, merkt sich Apps | eine Tabelle ändern scheiterte am Gerät; die Behebung ist in QEMU/KVM mit einem kleinen Modell geprüft (5.9) |
| Verbund | Gerätepaket, zwei Installationen: koppeln, Neustart, Dateien, freigegebene Ordner, Zwischenablage, Weitermachen, Anruf und Videoanruf | nie zwischen zwei echten Geräten (6.2); Aufheben der Kopplung dort noch nicht bestanden (6.3d), Echo im Raum ungeprüft (6.8) |
| IPv6 | QEMU, 25.12.2026 | ausgeliefert ausgeschaltet, bis der Gerätelauf da ist (3.18) |
| VPN mit WireGuard und Sperre, IPv6 im Tunnel; Anmeldung am Kabel (802.1X) | QEMU, 25.12.2026 | Gerät offen (8.5) |
| Internet teilen über Kabel | QEMU, 25.12.2026 | ein echter Gast fehlt (8.1) |
| Eigenes WLAN | Linux, 25.12.2026: gegen nl80211 von Linux und `wpa_supplicant`, WPA2 und WPA3 | ausgeliefert ausgeschaltet, Gerät offen (4.3f) |
| Mehrere Personen an einem Gerät | Gerät, 25.12.2026: anlegen, wechseln, abmelden, getrennte Dateien | kein App-Start vor der Anmeldung und Entfernen mit „Dateien behalten“: Gerätepaket (1.6) |
| Datensicherung auf ein Laufwerk | Gerätepaket: sichern, zurückholen, prüfen; Abbruch mitten im Lauf: QEMU, 25.12.2026 | am Gerät offen (11.23) |
| Kalender | Gerätepaket | am Gerät offen (11.14) |
| Selbst gebaute Apps | Gerätepaket: eine App aus der Vorlage einbauen, Tabelle einlesen und ablegen | am Gerät ging der Einbau bis zum 25.12.2026 nie; Behebung dort offen (11.13) |
| Text aus Bildern, Schwärzen | Linux mit den echten Modellen, 25.12.2026 | am Gerät offen (5.2b, 5.7) |
| Laufwerke: Kennwort, Formatieren, Partitionen, sicher löschen | QEMU, 25.12.2026; Auswerfen am Gerät, 24.12.2026 | Formatieren und Abziehen am Gerät offen (9.9d, 9.10d) |
| Bildschirmleser und Sprachausgabe | QEMU, 25.12.2026: er spricht Arabisch, Deutsch und Englisch | gehört hat ihn am Gerät noch niemand (1.5) |
| Kundenkonto | gebaut | nicht ausgerollt (7.9) |
| Webseite, neue Texte und Film | öffentlich, 25.12.2026, Chromium | Safari, Firefox und echtes Handy ungeprüft; drei Aussagen gelten erst mit der nächsten Ausgabe (B35) |

Hardware im Einzelnen: [HARDWARE.md](HARDWARE.md). Sicherheit je Kriterium: [referenz/NACHWEISE.md](referenz/NACHWEISE.md).

## CI

Die aktuellen Zähler zeigt nur das Werkzeug, damit hier nichts veraltet:

```bash
python3 tools/release/release-tor.py stand
```

| Messgröße | Ziel | Lage am 25.12.2026 |
|---|---|---|
| Grüne Läufe auf `main` in Folge | 20 | 0; die längste Serie waren sechs |
| Fehlerfreie Nächte in Folge | 14 | 0; alle sechs bisherigen Nachtläufe rot |

Letzte bekannte Ursachen: Reste abgebrochener Läufe auf eigenen Läufern (Behebung mit PR #233) und unstete Prüfungen für Ton und Platten, für die
Behebungen auf `main` sind.

## Eintrag ergänzen

Zeile ändern statt anhängen: höchster Beleg, Datum, Abbild. Protokolle gehören als Artefakt an den CI-Lauf oder zum Commit, nicht in
dieses Dokument.
