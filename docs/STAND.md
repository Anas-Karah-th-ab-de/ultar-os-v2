# Stand

Stand: 26.12.2026 · Grundlage: `main` bca20d3b8 und PR #238 · Für: alle, die wissen wollen, was heute belegt ist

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
| Sicherheit | 6 | keine Prüfung von außen; die eigene Arbeit fand am 24. und 25.12.2026 noch 146 Fehler, 37 davon hoch |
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
| Neuinstallation auf derselben, schon benutzten Platte | bestanden | Labor 9018 (2426825d9), 26.12.2026 |
| Schutz vor fremdem Speicherzugriff der Geräte (IOMMU) | an, 31 Bereiche, jedes Gerät ein eigener, 0 Fehler | Labor 9018, 25.12.2026 |
| Kernprüfungen am Gerät (Fäden, Signale, Schutz, mehrere Kerne, große Dateien) | bestanden | Labor 9018, 25.12.2026 |
| Grenzen je Programm für Speicher und Rechenzeit (`grenztest`) | zwei Prüfungen **rot**, die übrigen bestanden; beide berichtigt, am Gerät zu wiederholen (OFFEN-PLAN 7.7) | Labor 9018, 25.12.2026 |
| Untergrenze gegen ältere Versionen im TPM | nach der Installation richtig gelesen (9018) | Labor 9018, 25.12.2026 |
| Ruhe | Dienste wachen 138-mal je Sekunde auf (Ziel 150), die Prozessoren wecken einander 161-mal statt 12 000- bis 16 000-mal; acht Dienste schlafen, bis sie jemand braucht | 24. und 25.12.2026 |
| Sperre nach Ruhe | sperrt nach rund zehn Minuten von selbst | Labor 9018, 25.12.2026 |
| Dauerlast 30 Minuten | bestanden, kein Speicherverlust | Labor 9016, 24.12.2026 |
| Dauerlast 72 Stunden | **nicht erfüllt**; nach 10 h 52 min ohne Fehler abgebrochen, neu zu fahren | Labor 9016, 24.12.2026 |
| Gut vier Stunden Betrieb mit allen Abläufen | kein Dienst abgestürzt (Protokoll) | Labor 9018 (4c2f39bb1), 26.12.2026 |
| Netzangriffe, alle TCP-Ports | nur eingeschaltetes SSH erreichbar | Labor 9014, 21.12.2026 |
| Absturz und Neustart der Treiberprozesse | bestanden für Netz, WLAN, USB, Ton | Labor 9014, 21.12.2026 |
| Treiber im Betrieb ab- und wieder anmelden | bestanden für KI-Einheit, USB4 und WLAN, je zehn Runden | Labor 9018 (4c2f39bb1), 26.12.2026 |
| Start aller System-Apps | bestanden | 11.12.2026 |
| Secure Boot mit Lieferschlüssel | Version 0.9.8 startet | 19.12.2026 |

Am Gerät offen: TPM-Verweigerung nach geänderter Startkette, WLAN mit 5 GHz auf dem heutigen Stand, Drucken, Docks, ein zweiter
Bildschirm und was unten in der Spalte „Zweiter Lauf“ offen ist.

### Läufe in der Nacht zum 26.12.2026

Zweimal lief das Gerät am Schreibtisch, erst mit Paket 9018 aus 4c2f39bb1, dann mit den Behebungen, Paket 9018 aus 2426825d9. Bedient hat es
`tools/geraet-oberflaeche/bedienen.py`: Es klickt nach Text, den die Texterkennung des Geräts liest, tippt und urteilt je Schritt. Wo hier ein Gerät
fehlt (Kamera, Headset, Bluetooth-Tastatur, WLAN), sprang das selbst gebaute [Prüfgerät](HARDWARE.md#selbst-gebautes-prüfgerät) ein. Was bestand, steht
unten bei den Funktionen. **Rot war im ersten Lauf:**

| Befund am Gerät | Nummer | Zweiter Lauf |
|---|---|---|
| Die Datenpartition nahm nach 32 768 Dateien und Ordnern nichts Neues mehr an; daran scheiterte der Baustein für Android-Programme | N-157 | Installation auf derselben, gebrauchten Platte bestanden; mehr als 32 768 Dateien offen |
| Der Wechsel zu einer anderen Person, nachdem Ultar Office gelaufen war | N-158 | offen |
| Die Datensicherung bot auch die nur lesbaren Platten eines anderen Systems an und wählte dessen Startpartition vor | N-159 | offen |
| Der Helfer speicherte einen Ablauf, der nichts tut | N-160 | offen |
| „Machen“ in der Liste der Vorschläge startete nichts | 5.3b | offen |
| Ultar Office: Zur Ablehnung einer Datei kam eine zweite, falsche Meldung | N-161 | offen |
| Kabel und WLAN zugleich: Seiten kamen über das WLAN, obwohl das Kabel vorgeht | N-164 | offen |
| Ein Zugangspunkt startete still neu: 65 s lang kam nichts durch, und das Gerät galt als verbunden | N-165 | offen |
| Musik, die ins Headset umzog, war dort zu 55 bis 78 % still | N-166 | nach dem Umzug nicht mehr still; die Messung über zehn Sekunden ist offen |
| In der Liste der WLAN-Netze traf ein Klick die falsche Zeile | N-167 | offen |
| Programme ließen sich nicht anhalten (`SIGSTOP`) | N-168 | noch nicht behoben |
| Kein RAR-Archiv ging auf | N-169 | offen |
| „Dateien“: Ein offenes Kontextmenü schloss sich, sobald eine Mitteilung endete | 9.8b | offen |
| Eine Freigabe an ein Gerät überlebte „Kopplung aufheben“ | 9.21 | noch nicht behoben |
| Browser, zweiter Tab mit einem Gerät im Heimnetz: Die Anfrage kam in der falschen Form an | 2.27 | offen |
| Das eingebaute Mikrofon lieferte nur Stille | 4.1a | **wieder rot:** nur Nullen, auch mit aufgehobener Stummschaltung |
| Der Bluetooth-Dienst wachte in Ruhe 22-mal je Sekunde auf | 4.2b | 16-mal in der Minute |
| Die Bildkopie durch die Grafikeinheit fand den Bildspeicher nicht (ab Werk aus) | 4.5a | offen |
| Ton am Bildschirm: Der Anschluss erschien nicht (ab Werk aus) | 4.12 | offen |

`N-` führt das [Register](archiv/security/VULNERABILITY-REGISTER.md), die übrigen Nummern der [Plan](OFFEN-PLAN.md). „Offen“ heißt: behoben, am Gerät noch
nicht wiederholt.

## Funktionen

„Gerätepaket“ heißt: In QEMU/KVM lief dasselbe Paket, das auf das Referenzgerät kommt (9018 aus f4ae4f40f oder 0515f0fa4, 25.12.2026), bedient wie von einer
Person. Es ersetzt den Lauf am Gerät nicht. „Gerät, 25.12.2026“ und „Gerät, 26.12.2026“ sind hier diese zwei Läufe; „mit dem Prüfgerät“ heißt: Statt eines Geräts aus dem
Handel war das selbst gebaute angeschlossen.

| Funktion | Höchster Beleg | Grenze |
|---|---|---|
| Desktop, Sperre, Einstellungen | Gerät, 25.12.2026: Leiste, Hintergrundbild, Andocken, große Schrift, hoher Kontrast, Verlauf der Zwischenablage, Fenstermenü | mehrere Bildschirme und die Mitteilung nach dem Absturz einer App nur in QEMU (11.12) |
| Editor, Bilder, Medien, Aufgaben | Gerät, 25.12.2026: fremde Änderungen und Schreibschutz im Editor; Bild zuschneiden, speichern, Diaschau, Hintergrund; Film mit Ton und Untertiteln; Last je Kern und Platte als Kurven | Fremde Bilder und PDFs liest seit PR #238 ein eigener Prozess; am Gerät offen (9.20) |
| Dateien, Auswahlfenster | Gerät, 26.12.2026: Einstellungen wählen einen Ordner, Editor und Ultar Office bekommen nur die gewählte Datei; ankreuzen, von Fenster zu Fenster ziehen, Änderungen von außen; ZIP packen und entpacken; einen Ordner für ein gekoppeltes Gerät freigeben und beenden; verborgene Zeichen in Namen stehen sichtbar da | rot: RAR (N-169), offenes Menü (9.8b), Freigaben nach dem Entkoppeln (9.21); 7z mit Kennwort und tar.zst sind dort gepackt, aber noch nicht entpackt (9.8b) |
| PDF, Terminal, Datenträger, Handbuch | QEMU, 25.12.2026, große Teile mit dem Gerätepaket | am Gerät nur Start und einzelne Bedienung |
| Browser (WPE WebKit) | Gerät, 25.12.2026: Seiten aus dem Internet; Probeseite mit Fragen, Auswahl, zwei Dateien, Rechtsklick und Einfügen; Lesezeichen, Verlauf, Kennwörter | Tracking-Schutz und Seiten im Heimnetz: Gerätepaket, Zertifikate und Formulare: Linux mit dem echten WebKit; am Gerät offen (2.25 bis 2.27). Die Filterlisten im Bündel sind vom 25.12.2026 und für jede Lieferung neu zu laden |
| Store: laden, abbrechen, installieren, entfernen, auf die vorige Fassung zurückgehen, aus der Mitteilung aktualisieren | Gerät, 24. und 25.12.2026; 18 Apps im öffentlichen Store geprüft, 25.12.2026 | volle Platte und „Platz freigeben“ am Gerät offen (2.6a, 2.6b) |
| Bausteine für Linux-, Windows- und Android-Programme | Gerät, 25.12.2026: der für Linux aus dem Store, 253 MiB in 48 s ausgepackt; die anderen: Gerätepaket | der für Android scheiterte am Gerät (N-157), der für Windows fehlt dort (2.21a) |
| Kamera-App | Gerät mit dem Prüfgerät, 25.12.2026: Foto mit Zoom und Selbstauslöser, Video mit Ton, Codes, Erlaubnis geben und zurücknehmen | eine Kamera aus dem Handel |
| USB-Headset: Ausgabe je App, Mikrofon, abziehen und anstecken | Gerät mit dem Prüfgerät, 25.12.2026 | rot: Musik, die im Spielen umzog, war dort zum größten Teil still (N-166); ein Gespräch darüber braucht ein Modem (8.2c) |
| Bluetooth-Tastatur und -Maus | Gerät mit dem Prüfgerät, 25.12.2026: koppeln, tippen, zeigen, trennen und verbinden | nach einem Neustart nur in QEMU mit der echten Karte; Geräte aus dem Handel fehlen |
| WLAN | Gerät mit dem Prüfgerät, 25.12.2026: beitreten in den Einstellungen und über einen Code vor der Kamera, 48 von 48 Beitritten hintereinander, WPA2 und WPA3, 72 Mbit/s bei 2,4 GHz, Verbindungen von außen, Regeln je Netz | 5 GHz zuletzt am 18.12.2026 (4.3c), Wechsel zwischen zwei Zugangspunkten (4.3d); rot N-164, N-165, N-167 |
| Fernansicht | Gerätepaket, zwei Installationen: fragen, sehen, tippen, beenden, nur ein Fenster zeigen | zwei echte Geräte fehlen (11.18, 6.7) |
| Telefon | QEMU | echter Anruf ungeprüft (7.4) |
| Drucken | Gerätepaket mit einem Ersatzdrucker als Programm | echter Drucker ungeprüft (11.20) |
| Ultar Office | Gerät, 25.12.2026: Word-, Excel- und PowerPoint-Dateien öffnen, ändern und speichern; eine Ablehnung nennt den Grund | nur mit eigenen Prüfdateien |
| Linux-Programme | QEMU, 25.12.2026: aus „Dateien“ einbauen, bedienen, entfernen; auch ältere mit X11 | Programme mit Qt 6 blieben stehen; der Kern ist berichtigt (N-144), der Lauf damit steht aus; Gerät offen (2.20, 3.21) |
| Windows-Programme | QEMU, 25.12.2026: Notepad++, 7-Zip und Wines Editor mit Fenster, Tippen, Größe ändern | mit dem Gerätepaket ließ sich Notepad++ einbauen, endete aber beim Start; Klärung und Gerät offen (2.19) |
| Android-Programme | Gerätepaket: eine eigene Prüf-App mit der echten Laufzeit aus dem Store, mit Fenster, vier Rechtefragen und Mitteilung | fremde Android-Apps ungeprüft, Start dauert rund 25 s (2.23); am Gerät fehlt der Baustein (3.1, N-157) |
| Helfer | Gerät, 25.12.2026: liest Dokumente, PDF und Tabellen mit Quelle, ändert eine Tabelle und einen Brief nach Rückfrage, liest Fenster nach Zustimmung (Kennwörter nie), stellt gemerkte Apps wieder an ihren Platz, prüft eigene Webanwendungen; 296 Token je Sekunde einlesen, 23,5 schreiben | rot: Abläufe (N-160) und Vorschläge (5.3b); Suche im Netz (5.3c), fremde Stimmen (5.6) und Bild-Modell (5.2a) am Gerät offen |
| Verbund | Gerätepaket, zwei Installationen: koppeln und aufheben, Neustart, Dateien, freigegebene Ordner, Zwischenablage, Weitermachen, Anruf und Videoanruf; Gerät mit einem Programm als Gegenstelle, 25.12.2026: koppeln, Zwischenablage, Datei annehmen, Grund einer Abweisung | nie zwischen zwei echten Geräten (6.2); Echo im Raum ungeprüft (6.8) |
| IPv6 | QEMU, 25.12.2026; Gerät, 25.12.2026: nur ein- und ausgeschaltet, mit eigener Adresse im Haus | ausgeliefert ausgeschaltet; ein Anschluss mit IPv6 fehlt (3.18) |
| VPN mit WireGuard und Sperre, IPv6 im Tunnel; Anmeldung am Kabel (802.1X) | QEMU, 25.12.2026 | Gerät offen (8.5) |
| Internet teilen | über WLAN: Gerät mit dem Prüfgerät, 25.12.2026: Der Gast holt eine Seite und kommt weder ins eigene Netz noch auf das Gerät; über ein zweites Kabel: QEMU, 25.12.2026 | über WLAN ab Werk aus; ein Gast aus dem Handel fehlt |
| Eigenes WLAN | Gerät mit dem Prüfgerät, 25.12.2026, zweimal: Gast mit WPA3, Daten in beide Richtungen; WPA2 unter Linux | ausgeliefert ausgeschaltet |
| Mehrere Personen an einem Gerät | Gerät, 25.12.2026: anlegen, wechseln, abmelden, getrennte Dateien, Konto entfernen mit „Dateien behalten“; ohne Anmeldung startet keine App | rot: der Wechsel, nachdem Ultar Office gelaufen war (N-158, 1.6) |
| Datensicherung auf ein Laufwerk | Gerät, 25.12.2026: einrichten, sichern, zurückholen, prüfen; Abbruch mitten im Lauf: QEMU, 25.12.2026 | die neue Wahl des Laufwerks am Gerät offen (N-159, 11.23) |
| Kalender | Gerät, 25.12.2026: Termin anlegen, Erinnerung zur Minute | Serien und Einladungen nur in QEMU und unter Linux |
| Selbst gebaute Apps | Gerät, 25.12.2026: eine App aus der Vorlage nach dem Ja eines Verwalters einbauen, Tabelle einlesen, mit der Kamera scannen (Prüfgerät), als Tabelle ablegen | dass der Helfer eine schreibt, lief nur in QEMU (11.21) |
| Text aus Bildern, Schwärzen | Text lesen: Gerät, 25. und 26.12.2026, in „Bilder“, aus einem nachgestellten Foto und einer eingescannten Seite, neun Seiten mit 1,1 s je Seite; Schwärzen: Linux mit den echten Modellen, 25.12.2026 | echte Fotos, Speicherbedarf und Schwärzen am Gerät offen (5.2b, 5.7) |
| Laufwerke: Kennwort, Formatieren, Partitionen, sicher löschen | QEMU, 25.12.2026; am Gerät nur auswerfen (24.12.2026) und die eingebauten Platten ansehen (26.12.2026) | Kennwort, Formatieren, Abziehen und Partitionen am Gerät offen (9.9b, 9.9d, 9.10d, 9.13) |
| Bildschirmleser und Sprachausgabe | Gerät, 25.12.2026, gemessen: Er spricht und schweigt danach; Arabisch, Deutsch und Englisch: QEMU, 25.12.2026 | gehört hat ihn am Gerät noch niemand |
| Helligkeit und Nachtlicht am Monitor | Gerät, 25.12.2026 | nur ein Monitor |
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
| Grüne Läufe auf `main` in Folge | 20 | 1 (bca20d3b8, PR #236); die längste Serie waren sechs |
| Fehlerfreie Nächte in Folge | 14 | 0; alle sechs bisherigen Nachtläufe rot |

Letzte bekannte Ursachen: Reste abgebrochener Läufe auf eigenen Läufern (Behebung mit PR #233) und unstete Prüfungen für Ton und Platten, für die
Behebungen auf `main` sind.

## Eintrag ergänzen

Zeile ändern statt anhängen: höchster Beleg, Datum, Abbild. Protokolle gehören als Artefakt an den CI-Lauf oder zum Commit, nicht in
dieses Dokument.
