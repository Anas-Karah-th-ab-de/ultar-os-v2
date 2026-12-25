# Offene Punkte

Stand: 25.12.2026 · Grundlage: `main` 1a8748b6 · Für: alle, die am Projekt arbeiten oder es übernehmen

Die **einzige** Liste offener Arbeit. Was fertig ist, steht in [STAND.md](STAND.md). Nummern sind fest: Code und Commits verweisen
darauf, eine Nummer wird nie neu vergeben. Ausführliche Fassung mit Vorgeschichte: [Archiv](archiv/OFFEN-PLAN.md).

**170 offene Punkte, dazu 42 außerhalb des vorgeschlagenen Umfangs.** Stand und Vorrang stammen aus dem Abgleich vom 24.12.2026.

## In Arbeit

Vor jeder Arbeit hier eintragen, beim Zusammenführen entfernen. Was hier steht, fängt niemand sonst an.

| Nr | Was | Wer | Zweig | seit |
|---|---|---|---|---|
| TV-1 | Minimales Abbild für die TV-Box MXQ Pro 4K 5G | TV-Box 11.12. | `tv-box` | 11.12.2026 |
| DEMO-1 | Vorführgerät G1 für die Kundenübergabe | DEMO-1 19.12. | – (Gerät) | 19.12.2026 |
| HW-13 | Volle Geräteprüfung am G1 | HW-13 20.12. | `offen/hw13-geraet-teil2` | 20.12.2026 |
| PROD-1 | Produktionsreife des x86-64-Desktops; 72-Stunden-Lauf neu fahren | PROD-1 23.12. | `offen/prod-1` | 23.12.2026 |

## Reihenfolge

1. **Stabilität:** 7.28, 7.27, danach keine neuen Funktionen, bis die Zähler erreicht sind.
2. **Freigabe:** 7.29 und 7.32 mit einem signierten Release-Kandidaten, dazu die Aufgaben des Inhabers unten.
3. **Gerätetag:** alle Punkte mit „Braucht: Gerät“ gebündelt am Referenzgerät abarbeiten.
4. **Pilot:** 7.9, 6.2, 7.24.
5. **Danach:** übrige Punkte nach Vorrang.

## Sperren bis zur Produktionsreife

| Nr | Sperre | Zuständig | Punkt |
|---|---|---|---|
| PR-03 | TPM verweigert nach geänderter Startkette – am Gerät zeigen | Technik | 7.32 |
| PR-04 | Secure Boot mit Lieferschlüssel statt Prüfschlüssel | Technik, Inhaber | 7.32 |
| PR-05 | 20 grüne Läufe und 14 Nächte in Folge | Technik | 7.28 |
| PR-12 | USB, Ton, WLAN und Startplatte ab Werk als Prozess | Technik | 7.24 |
| PR-13 | Intel-Grafik: Neustart nach Absturz oder festgelegte Einschränkung | Technik | 7.31 |
| PR-16 | 72 Stunden Dauerlauf am Gerät; der erste Lauf wurde nach 10 h 52 min ohne Fehler abgebrochen | Technik | 7.32 |
| PR-21 | Lizenzfragen vor Weitergabe | Inhaber | 7.34 |
| PR-22 | Zweite Person, Pflicht-Review, `enforce_admins` | Inhaber | B32 |
| PR-23 | Keine Prüfläufe auf dem Signierrechner; vom Inhaber am 24.12.2026 vorerst als Risiko angenommen | Inhaber | B32 |
| PR-24 | Freigabe über den Versions-Tag einmal vollständig | Technik, Inhaber | 7.29 |
| PR-25 | Release-Kandidat und Abnahme genau darauf | Inhaber | 7.29 |
| PR-26 | Kennwortrest auf dem Installationsstick, Gegenprobe | Technik | 7.32 |
| PR-27 | Umstieg für Installationen mit altem Prüfsummenformat | Technik | 7.34 |

## Offene Punkte nach Bereich

**Stand:** offen, in Arbeit, gebaut (kein Lauf), Linux oder QEMU (höchster Beleg), wartet auf Inhaber. **Braucht: Gerät** heißt, der
nächste Schritt ist ein Lauf am Referenzgerät.

### 1. Grundlage

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 1.1b | Eingabetest `usb-xga` war unstet, zuletzt 15 CI-Läufe grün; `REPEAT=5` fahren | niedrig | offen | – |
| 1.2a | Hänger bei der Geräteerkennung; mehrere Kaltstarts am Gerät mit Schalter `\ultar\laut` (zeigt das Protokoll) | mittel | QEMU | Gerät |
| 1.2b | Sammelprüfung: Dienste wecken, Kamera, Texterkennung, zwei Netze, Ton | niedrig | gebaut | Gerät |
| 1.3 | Kontaktdienst einmal am Gerät laufen lassen | niedrig | Linux | Gerät |
| 1.5 | Farbige Emoji-Schrift und Anschluss für Bildschirmleser im Baukasten | niedrig | offen | – |
| 1.6 | Einstellungen je Person am Gerät prüfen | mittel | QEMU | Gerät |
| 1.8 | Kontakte in der Telefon-App am Gerät prüfen | niedrig | QEMU | Gerät |
| 1.9 | Desktop-Hülle mit gemerkten Leisten-Apps, großer Schrift und hohem Kontrast am Gerät prüfen | niedrig | offen | Gerät |
| 1.11 | CI prüft bei einem Pull Request nur betroffene Crates; Dauer messen | niedrig | gebaut | – |

### 2. Store und Programme anderer Systeme

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 2.1a | Paketsatz vom 04.12.: Veröffentlichung belegen oder streichen | niedrig | wartet auf Inhaber | – |
| 2.1b | Aufräumen hochgeladener Dateien auf dem Server einspielen | niedrig | wartet auf Inhaber | – |
| 2.4 | Installation großer Pakete am Gerät | niedrig | Linux | Gerät |
| 2.5c | Browser WPE: Lauf und Speicherbedarf am Gerät | mittel | QEMU | Gerät |
| 2.6a | Cache-Ordner je App, im Store freigebbar; am Gerät mit 2.6b prüfen | niedrig | Linux | Gerät |
| 2.6b | Laden, Abbrechen und volles Gerät am Gerät prüfen | mittel | gebaut | Gerät |
| 2.7 | Schlüsselwechsel eines Herausgebers; Datei in laufender App öffnen für Tabelle, Browser, Einstellungen, PDF, Dokument, Bilder | niedrig | QEMU | – |
| 2.10b | Dialoge, Dateifelder und Einfügen im Browser am Gerät; Zeilenumbrüche beim Einfügen | niedrig | Linux | Gerät |
| 2.13 | App aktualisieren und zurückrollen am Gerät | niedrig | Linux | Gerät |
| 2.14 | Kleine Reste des Stores am Gerät | niedrig | QEMU | Gerät |
| 2.15 | Update-Schlüssel liegt nicht im Dienst `ultar-signd`; entfällt mit 2.21 | niedrig | wartet auf Inhaber | – |
| 2.16 | App oder Laufzeit über das Portal entfernen: Knopf im Portal, echte Lieferung | niedrig | wartet auf Inhaber | – |
| 2.19 | Windows-Programme: Fenster auf dem Ultar-Kern, Gerät | niedrig | QEMU | Gerät |
| 2.20 | Programme anderer Systeme im lokalen Netz: Oberflächen auf dem Ultar-Kern | niedrig | Linux | – |
| 2.21 | Umstellung auf die Lieferung über GitHub abschließen, alten Weg abbauen | niedrig | wartet auf Inhaber | – |
| 2.21a | Laufzeiten für Linux, Windows und Android am Gerät installieren | niedrig | gebaut | Gerät |

### 3. Kern

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 3.1 | Test mit einer echten Android-App | mittel | offen | Gerät |
| 3.2 | Leichtschlaf für Apps, ausgeliefert aus; Rest (c) bis (f), Messung, Einschalten | mittel | QEMU | Gerät |
| 3.6 | Auslöser `topic:`, `path:`, `timer:` nutzt noch kein Dienst; `updated` ist vorbereitet | mittel | offen | – |
| 3.7b | 37 Prüfskripte von der Konsole des Testkerns lösen; Vorschlag: schließen, der ausgelieferte Kern hat keine | mittel | wartet auf Inhaber | – |
| 3.7d | Start des Abbilds in VMware Workstation selbst | mittel | offen | – |
| 3.8 | Rechenfäden auf mehreren Kernen am Gerät nachmessen | mittel | QEMU | Gerät |
| 3.9 | Große Dateien mit Lücken am Gerät; Dateien ohne Extents | mittel | QEMU | Gerät |
| 3.10 | Weckungen in Ruhe am Gerät nachmessen (`geraet-kern.sh`); zuletzt 210 je Sekunde, danach wurde die Nachschau verlängert | mittel | QEMU | Gerät |
| 3.11 | Rate der Weckunterbrechungen am Gerät messen | mittel | QEMU | Gerät |
| 3.12 | Zwischenspeicher von ext4 am Gerät messen | mittel | QEMU | Gerät |
| 3.13 | `symlink()` in `/tmp` am Gerät bestätigen | mittel | offen | Gerät |
| 3.16 | 32-Bit-Windows-Programme: `fork` ohne sofortige Kopie, Platz unter 4 GiB, Gerät | mittel | QEMU | Gerät |
| 3.17 | AVX2-Bau für `ultar-llm` und `whisper` am Gerät messen; `avxtest` | mittel | Linux | Gerät |
| 3.18 | IPv6 am Gerät prüfen und über das Einschalten entscheiden; DHCPv6; Schalter für das lokale Netz; weitere Kennungen in Namensräumen | mittel | QEMU | Gerät |
| 3.20 | Abbau der Treiber für Intel-Grafik, NPU, `ixgbe`, WLAN; Hotplug; ACPI-Aufzählung | mittel | QEMU | – |
| 3.25 | Prüfkern schreibt am Gerät kein Selbsttest-Protokoll | mittel | offen | – |
| 3.26 | Start ohne Bildschirm und Anstecken im Betrieb am Gerät | hoch | in Arbeit | Gerät |
| 3.27 | Besitzer in `/proc` und Gerätenummern am Gerät bestätigen | mittel | offen | Gerät |
| 3.28 | Abgewiesene Speicherfreigabe mit 16 Kernen: nicht mehr nachstellbar; Vorschlag: schließen, der Zähler bleibt als Tor | mittel | wartet auf Inhaber | – |

### 4. Treiber

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 4.1a | Mikrofon getrennt wählen: Aufnahme am Gerät bestätigen | niedrig | Linux | Gerät |
| 4.1c | Ton im Kameravideo am Gerät | niedrig | Linux | Gerät |
| 4.2a | Bluetooth-Tastatur und -Maus koppeln und benutzen | niedrig | QEMU | Gerät |
| 4.2b | Bluetooth-Dienst weckt im Leerlauf noch zu oft | niedrig | Linux | Gerät |
| 4.3b | Fehlgeschlagene WLAN-Anmeldungen nachmessen | niedrig | gebaut | Gerät |
| 4.3c | WLAN-Tempo mit 80 MHz messen | niedrig | gebaut | Gerät |
| 4.3d | Gebündelte WLAN-Rahmen vervollständigen | niedrig | offen | Gerät |
| 4.3l | Eingehende Verbindungen über WLAN | niedrig | QEMU | Gerät |
| 4.3m | Kabel und WLAN gleichzeitig ohne Störung | mittel | QEMU | Gerät |
| 4.5a | Grafikkopie für den Compositor messen | niedrig | gebaut | Gerät |
| 4.5b | Grafikeinheit im Modelldienst belegen | niedrig | gebaut | Gerät |
| 4.5c | NPU mit ganzem Dienst und geliefertem Modellpaket | niedrig | gebaut | Gerät |
| 4.6 | virtio-gpu: Unterbrechungen, zweiter Bildschirm | niedrig | QEMU | – |
| 4.7b | USB-Controller mit Unterbrechung (`xhci-irq`, ab Werk aus): Lauf am Gerät, dann einschalten | mittel | QEMU | Gerät |
| 4.7d | HDA-Unterbrechung bei Wiedergabe belegen | niedrig | Linux | Gerät |
| 4.8d | NVMe-Schreibtest auf eigener Partition | niedrig | gebaut | Gerät |
| 4.12 | Intel-Anzeige: zweiter Bildschirm, HDMI am Gerät, HDMI-Ton, 4K60, eDP | hoch | in Arbeit | Gerät |
| 4.13 | Intel-Grafik: Lesefehler in 2 von 17 Läufen klären | niedrig | offen | Gerät |
| 4.16 | Compositor: Zeit von Eingabe bis Bild am Gerät messen (QEMU: im Mittel 23,4 ms) | niedrig | QEMU | Gerät |
| 4.19 | Kamera im Anruf: Rohbild (YUY2), echte Kamera mit Bulk-Endpunkt | niedrig | QEMU | – |
| 4.21 | Firmware im Release-Abbild vollständig belegen | mittel | offen | – |
| 4.22 | Treiber für weitere Geräte an echten Karten prüfen; Realtek 2,5 GbE | niedrig | offen | – |

### 5. Helfer

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 5.1a | Standardmodell festlegen | niedrig | offen | Gerät |
| 5.1b | Antwort Stück für Stück am Gerät | niedrig | offen | – |
| 5.1c | Modelldienst im Abbild am Gerät | niedrig | gebaut | Gerät |
| 5.1d | Bau für die Grafikeinheit am Gerät; die nötige Laufzeit liegt erst seit 24.12.2026 im Abbild | niedrig | gebaut | Gerät |
| 5.1e | Nachdenken abschalten: Lauf mit einem Nicht-Qwen-Modell, das eine Denkphase hat | niedrig | Linux | Gerät |
| 5.1f | Paketordner beim Start am Gerät belegen | niedrig | gebaut | Gerät |
| 5.1g | Eigener Rechenweg: Ziel über 50 Token je Sekunde am Gerät | niedrig | Linux | Gerät |
| 5.2a | Sicht auf den Bildschirm: `sight.tree`, `at`, `region`; Bild-Modell am Gerät | niedrig | Linux | Gerät |
| 5.2b | „Text scannen“ in Kamera, Dateien und PDF | niedrig | offen | Gerät |
| 5.3a | Gedächtnis mit echtem Modell am Gerät | niedrig | offen | Gerät |
| 5.5a | Darf der Helfer selbst installieren? Die Suche im Store-Katalog ist gebaut | niedrig | wartet auf Inhaber | – |
| 5.5b | Fragen zu Updates und Treibern am Gerät | niedrig | gebaut | Gerät |
| 5.6 | Sprachsteuerung: Bestätigung der Person, Gerät | niedrig | Linux | Gerät |
| 5.8 | Cloud-Modell gegen einen echten Anbieter; Grenzen bestätigen (500 Anfragen am Tag, 5 Mio. Token im Monat); Anzeige in den Einstellungen | niedrig | wartet auf Inhaber | – |
| 5.9 | Lauf mit echtem Ultar Office | niedrig | QEMU | Gerät |
| 5.10 | Abläufe am Gerät; Wachhalten während eines Ablaufs | niedrig | QEMU | Gerät |
| 5.11 | Handlungen in PDF, Tabelle und Dokument am Gerät | hoch | in Arbeit | – |
| 5.12 | Datei senden mit echtem Fenster „Dateien“ und am Gerät | niedrig | QEMU | Gerät |
| 5.13 | Handbuch-Antworten mit echtem Modell prüfen | niedrig | Linux | Gerät |
| 5.14 | Modellpakete bei der Ersteinrichtung (gesamt) | niedrig | offen | – |
| 5.14a | Modellpakete aus dem Netz: Portal, Freigabe des Netzrechts, Gerät; ausgeliefert ohne Netz | niedrig | Linux | Gerät |
| 5.14b | Tafel „Helfer einrichten“ am Gerät | niedrig | Linux | Gerät |
| 5.14c | Modellwahl im Installer am Gerät | niedrig | QEMU | Gerät |
| 5.14d | Modellpakete liefern: Quellen festlegen, erster echter Lauf | niedrig | Linux | – |
| 5.15 | Anbindung über MCP, Browser bedienen, Dienst neu starten, Protokollauszug (Recht `log.troubles`) | niedrig | wartet auf Inhaber | – |
| 5.16 | Prüfmodus für eigene Anwendungen: Dienst, Systemdialog, Werkzeuge, Übungsziel; das Tor `ultar-prueffreigabe` ist gebaut | niedrig | wartet auf Inhaber | – |

### 6. Verbund

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 6.1a | Speichern über den Starter am Gerät; Ursache im Kern behoben | niedrig | QEMU | Gerät |
| 6.1b | Prüfungen gegen Verweise am Gerät | niedrig | Linux | Gerät |
| 6.1c | Starter und Verbund zusammen auf zwei echten Geräten | niedrig | Linux | zwei Geräte |
| 6.1d | „Senden an“ mit zwei Geräten | niedrig | offen | – |
| 6.2 | Zwei echte Geräte koppeln und im echten Netz betreiben; WLAN, Konto-Server | mittel | QEMU | zwei Geräte |
| 6.3a | Beglaubigung auf dem Server ausrollen; erst Geräte, dann Server | niedrig | wartet auf Inhaber | – |
| 6.3b | Ablauf nach 90 Tagen im Betrieb | niedrig | offen | Gerät |
| 6.3c | Anzeige des Relais-Zustands mit zwei Geräten | niedrig | QEMU | Gerät |
| 6.3d | Bindung am Gerätepaar belegen | niedrig | Linux | zwei Geräte |
| 6.4 | „Dort weitermachen“ für ungespeicherte Änderungen und Ultar Office | niedrig | Linux | – |
| 6.5a | Rechenaufträge parallel am Gerät wiederholen; Ursache waren die Tests selbst | niedrig | QEMU | Gerät |
| 6.5b | Rechenaufgaben mit echten Diensten | niedrig | Linux | zwei Geräte |
| 6.5c | Entscheiden, ob Rechenleistung verliehen wird | niedrig | wartet auf Inhaber | – |
| 6.6 | Abbild ohne Verbund bauen (`OHNE_VERBUND=1`) | niedrig | Linux | – |
| 6.10 | Zwischenablage: Rücknahme und Rechte am Gerät | niedrig | Linux | Gerät |
| 6.13 | Kopplung über QR-Code am Gerät | niedrig | Linux | Gerät |

### 7. Sicherheit und Freigabe

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 7.1a | Sperre der Konsole: nur im Testkern vorhanden; Vorschlag: schließen | mittel | wartet auf Inhaber | – |
| 7.3a | Geprüfter Start: Bestätigung des Inhabers | mittel | wartet auf Inhaber | Gerät |
| 7.4 | Anruf über dem Sperrbildschirm mit echtem Modem | mittel | offen | Gerät |
| 7.6a | Seite für SSH-Schlüssel in den Einstellungen; Gerät | mittel | offen | – |
| 7.7 | CPU-Gewicht und -Grenze je Gruppe, `memory.high`, Zurückholen von Speicher | mittel | QEMU | – |
| 7.9 | Server: Sicherung und Überwachung einrichten, Grenzen, Lasttest, Prüfung von außen | mittel | wartet auf Inhaber | – |
| 7.10a | Kamera-Freigabe zurücknehmen am Gerät | mittel | offen | – |
| 7.10b | Kamerabilder ohne Kopie je Leser; Vorschlag: zurückstellen | mittel | offen | – |
| 7.12 | Speicherdomäne je Gerät: Fehlerfälle am Gerät | mittel | QEMU | Gerät |
| 7.13 | Systemaufruf-Filter am Gerät | mittel | QEMU | Gerät |
| 7.14 | KPTI am Gerät ablesen; auf zwei Intel-Prozessoren unter KVM belegt | mittel | QEMU | Gerät |
| 7.15 | Grenzen je Prozess am Gerät | mittel | QEMU | Gerät |
| 7.16 | Schutz gegen Spekulation am Gerät ablesen; AMD | mittel | QEMU | Gerät |
| 7.17 | Gerätekennung im TPM; Herstellernummer | mittel | offen | Gerät |
| 7.18 | Neustart nach Zeitablauf für HDA und Netz, PCIe-Fehlermeldungen (AER), Gerät | mittel | QEMU | – |
| 7.20 | Tor-Browser am Gerät; die Paketgröße im Netzweg ist behoben | mittel | QEMU | Gerät |
| 7.22 | Angriffsvergleich: Lauf mit laufenden Diensten, Fremd-App, Ubuntu Desktop | mittel | offen | – |
| 7.23 | Durchsicht durch eine zweite Person (R-07); V-06, V-14, V-15 am Gerät | mittel | QEMU | – |
| 7.24 | USB, Ton, WLAN, Startplatte und Grafik aus dem Kern | hoch | in Arbeit | – |
| 7.26 | Schlüsselwechsel in der Firmware; Rückfallgrenze mit Intel PTT am Gerät | hoch | in Arbeit | Gerät |
| 7.27 | Fehlerfälle: „falsche Domäne“ | hoch | in Arbeit | – |
| 7.28 | 20 grüne Läufe und 14 Nächte in Folge | hoch | in Arbeit | – |
| 7.29 | Release-Kandidat setzen und Abnahme darauf wiederholen | hoch | in Arbeit | – |
| 7.30 | Unabhängige Prüfung vorbereiten und beauftragen | hoch | in Arbeit | – |
| 7.31 | Treiber-Neustart: Grafik, fehlerhafte Antworten echter Geräte | hoch | QEMU | Gerät |
| 7.32 | Geräteprüfung: Lieferschlüssel, TPM-Verweigerung, 72 Stunden | hoch | QEMU | Gerät |
| 7.33 | WebKit-Bündel mit den neuen `prctl`-Antworten laufen lassen | hoch | in Arbeit | – |
| 7.34 | Eigener Verity-Schlüssel; erste Lieferung mit Stückliste; Umstieg alter Prüfsummen | hoch | in Arbeit | – |
| 7.35 | `wineboot` endet mit Fehler; `nettest` hängt am Namensdienst; Messungen am Gerät | mittel | offen | – |

### 8. Netz und Ton

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 8.2a | Getaktete Netze erkennen und einstellen | niedrig | offen | Gerät |
| 8.3 | TCP-Durchsatz über WLAN und 10 Gbit/s messen | niedrig | QEMU | Gerät |
| 8.4 | Füllstand-Abfrage für Ton; Echo-Unterdrückung im echten Raum | niedrig | QEMU | Gerät |

### 9. Dateien

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 9.1 | Ordnerauswahl der Einstellungen am Gerät | mittel | offen | Gerät |
| 9.2a | Dateiauswahl für Apps am Gerät | mittel | offen | Gerät |
| 9.2b | Sicherheitsrahmen der Auswahl am Handy | mittel | offen | – |
| 9.2d | Auswahl für Store-Apps und Ultar Office | niedrig | offen | – |
| 9.3 | Eigene Entwürfe für „Freigegebene Ordner“ und „Freigeben für“ | niedrig | offen | – |
| 9.4 | Ankreuzfelder; Ziehen zwischen Fenstern | niedrig | Linux | Gerät |
| 9.6a | Verschlüsselte Partitionen, SD-Karte | niedrig | offen | Gerät |
| 9.6d | Dateiauswahl aus Windows- und Android-Programmen; Linux ist gebaut | niedrig | Linux | – |
| 9.7a | Bilder und Medien am Gerät starten | niedrig | Linux | Gerät |
| 9.8a | RAR: großes Wörterbuch gegen die Speichergrenze | niedrig | QEMU | Gerät |
| 9.8b | Packen in weiteren Formaten außer zip | niedrig | offen | – |
| 9.9c | Partitionieren und Zustand von Laufwerken | niedrig | offen | – |
| 9.9d | Formatieren aus dem Fenster und am Gerät | niedrig | QEMU | Gerät |
| 9.10d | Einhängen und Abziehen hinter Treiberprozessen am Gerät | niedrig | QEMU | Gerät |
| 9.10e | Prüfung fremder Platten läuft in der CI; nach einem grünen Lauf auf `main` schließen | niedrig | QEMU | – |
| 9.13 | Formatieren am Gerät; Partitionieren | niedrig | offen | – |
| 9.14 | Büro-Apps mit einer von Excel und einer von Word gespeicherten Datei prüfen | niedrig | Linux | Gerät |
| 9.15 | Anzeige „wird gespeichert“; gespeichert wird im Hintergrund | niedrig | Linux | – |

### 10. Konto

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 10.1 | Anmeldung mit Kundenkonto: gebaut, Lauf im Betrieb | niedrig | gebaut | – |
| 10.2 | Server und Portal einspielen | niedrig | wartet auf Inhaber | – |
| 10.3 | Preise festlegen | niedrig | wartet auf Inhaber | – |

### 11. Apps

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 11.1 | Änderung einer Datei von außen am Gerät | niedrig | Linux | Gerät |
| 11.4 | Ultar Office mit echter Laufzeit im Abbild | niedrig | offen | – |
| 11.11 | Vibration beim Klingeln am Gerät | niedrig | Linux | Gerät |
| 11.12 | Schalter `privacy.sensors` ohne Wirkung: Es fehlt ein Dienst, der Sensoren herausgibt | mittel | offen | – |
| 11.14 | Kalender-App zum Anlegen und Ändern von Terminen | niedrig | offen | – |
| 11.18 | Fernzugriff mit zweitem Gerät und Download mit WPE in der Funktionsprüfung | hoch | in Arbeit | – |
| 11.22 | Aufgaben-App am Gerät | niedrig | QEMU | Gerät |
| 11.24 | Erste Frage nach dem Einschalten des Modells am Gerät | hoch | Linux | Gerät |
| 11.25 | Browser „Im Ordner zeigen“ ruft `ultar-files --select`; Dateien kennt den Schalter nicht | niedrig | offen | – |

## Fragen und Aufgaben für den Inhaber

| Nr | Art | Was |
|---|---|---|
| B3 | Aufgabe | Installation in VMware Workstation am PC durchklicken und melden |
| B4 | Frage | Dürfen alte WLAN-Testreste auf dem Baurechner gelöscht werden? |
| B5 | Aufgabe | Hardware anschließen: USB4-Dock, zweiter Bildschirm, Netzadapter, 10-GbE-Gegenstelle, SD-Karte |
| B6 | Aufgabe | Arabische Texte gegenlesen |
| B8 | Frage | H.265 aufnehmen? Dafür ist eine Patentlizenz nötig |
| B14 | Frage | Medienleiste im Arabischen spiegeln? |
| B15 | Frage | Weitere Tonstufen ausarbeiten oder streichen? |
| B16 | Aufgabe | Schlüssel eines Cloud-Anbieters für 5.8 |
| B20 | Frage | Update-Manifeste über einen Dienst mit eigener Rolle signieren? |
| B21 | Frage | Gebaute Maße der Gerätekarten freigeben? |
| B22 | Frage | Welche Punkte aus 7.9 müssen vor dem Betrieb fertig sein? |
| B25 | Frage | Nachbau von Apps: erstes Ziel und rechtliche Freigabe |
| B26 | Frage | Nachbau von Apps: Abnahmegrenze und Zeitrahmen |
| B27 | Frage | Nachbau von Apps: Analyse nur auf eigenen Servern? |
| B30 | Aufgabe | Vertrauliche Meldungen in GitHub einschalten; `security.txt` vor dem 30.06.2027 erneuern |
| B31 | Aufgabe | Rest der Lieferung über GitHub: Zertifikat `sb-db` auf Geräten eintragen, alten Weg abbauen |
| B32 | Aufgabe | Zweite Person, `enforce_admins`, Pflicht-Review, Dependabot-Warnungen, Beleg für den Schutz der Signierumgebung, keine Prüfläufe auf dem Signierrechner |
| B33 | Aufgabe | Unabhängige Prüfung beauftragen |
| B35 | Aufgabe | Nächste Ausgabe aus `main` ausliefern: Drei Aussagen der Webseite stimmen erst mit ihr (Store installiert selbst geladene Pakete, Store findet Kataloge auf USB-Sticks, Systemupdate auf verschlüsselten Geräten). Für Kunden fehlt ein Modellpaket (5.14d) |
| B36 | Frage | Den Umfang unten bestätigen. Android (3.22), Verbund-Anrufe (6.8) und Übergabe (6.12) stehen dort, obwohl Release 1 laut P-01 Verbund und Fremd-Apps umfasst |

## Außerhalb des vorgeschlagenen Umfangs

Diese Punkte sagt das Produkt nicht zu, bis der Inhaber anders entscheidet (B36).

| Nr | Was |
|---|---|
| 3.21 | Wayland-Brücke, Zusatzfunktionen |
| 3.22 | Android, Zusatzfunktionen im Kern |
| 4.2c | Ton über Bluetooth |
| 4.3e | WLAN 802.11ax/be |
| 4.3f | WLAN als Zugangspunkt |
| 4.4 | Thunderbolt-Anzeige |
| 4.7c | AHCI mit Unterbrechung |
| 4.8b | SD-Karte schreiben |
| 4.10 | USB4-Hotplug |
| 4.11 | USB-Netz an echtem Adapter |
| 4.15 | HDR, Helligkeit über DDC, Farbprofile |
| 4.18 | Telefonmodem |
| 5.3b | Vorschläge aus Gewohnheiten; „Gewohnt“ ohne Fensterplätze ist gebaut |
| 5.3c | Dateiindex und Websuche |
| 5.4 | Figur und Karten am Handy |
| 5.7 | Texterkennung als Tabelle, Schwärzen |
| 6.3e | alter Verbunddienst |
| 6.7 | Fernansicht |
| 6.8 | Verbund-Anrufe |
| 6.12 | Übergabe, Maße der Karten |
| 7.3d | Versionszähler ohne Lader; Vorschlag: schließen (abgedeckt durch 7.26) |
| 8.1 | Hotspot |
| 8.2b | Regeln je Netz |
| 8.2c | Mehrere Tonausgaben |
| 8.5 | 802.1X; WireGuard am Gerät, IPv6 im Tunnel |
| 9.6b | Netzlaufwerke |
| 9.7b | VP9, AV1, H.265 |
| 9.7c | Bild-Untertitel |
| 9.7d | Wiedergabelisten, Rest |
| 9.9a | Sicheres Löschen durch das Laufwerk |
| 9.9b | Löschen durch Schlüsselvernichtung |
| 9.11 | Kamera-App, Zusatzfunktionen |
| 9.12 | Bildbetrachter, Bearbeiten |
| 11.2 | Editor, Reiter |
| 11.3 | PDF, Anmerkungen verschieben |
| 11.8 | Browser, Kennwörter speichern |
| 11.13 | Werkstatt am Gerät |
| 11.15 | Handy-Hülle |
| 11.16 | Rechenleistung leihen |
| 11.20 | Drucken, Zusatzfunktionen |
| 11.21 | Code-Werkstatt am Gerät |
| 11.23 | Bausteine von GitHub |

## Große Vorhaben nach Release 1

Akku und Thermik (ACPI-AML), Bereitschaft und tiefe Ruhezustände, TPM-Treiber und Attestierung im Kern, ARM64, Videodekodierung auf
der Grafikeinheit, ladbare Kernmodule, Nachbau von Apps mit Dauerlauf.

## Erledigt

Neu Erledigtes kommt mit Datum und Beleg hierher; beim nächsten Release wandert die Liste ins Archiv. Alles bis zum 24.12.2026 steht
im [Archiv](archiv/OFFEN-PLAN.md), Abschnitt „Erledigt“.

| Nr | Was | Beleg |
|---|---|---|
| WEB-12 | Webseite: Texte aller Produktseiten neu, Film auf der Startseite | ausgerollt 25.12.2026, in Chromium geprüft; Safari, Firefox und echtes Handy nicht |
| DOKU-2 | Dokumentation neu aufgebaut, Früheres im Archiv | 24.12.2026, `tools/doku-check.py` ohne Befund |
