# Offene Punkte

Stand: 24.12.2026 · Grundlage: `main` 2fa720c9 · Für: alle, die am Projekt arbeiten oder es übernehmen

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
| PROD-1 | Produktionsreife des x86-64-Desktops; 72-Stunden-Lauf | PROD-1 23.12. | `offen/prod-1` | 23.12.2026 |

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
| PR-16 | 72 Stunden Dauerlauf am Gerät | Technik | 7.32 |
| PR-21 | Lizenzfragen vor Weitergabe | Inhaber | 7.34 |
| PR-22 | Zweite Person, Pflicht-Review, `enforce_admins` | Inhaber | B32 |
| PR-23 | Keine Prüfläufe auf dem Signierrechner | Inhaber | B32 |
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
| 1.1b | Eingabetest `usb-xga` unstet; fünf Wiederholungen fahren und Ursache benennen | niedrig | offen | – |
| 1.2a | Hänger bei der Geräteerkennung; mehrere Kaltstarts mit Protokoll am Gerät | mittel | gebaut | Gerät |
| 1.2b | Sammelprüfung: Dienste wecken, Kamera, Texterkennung, zwei Netze, Ton | niedrig | gebaut | Gerät |
| 1.3 | Kontaktdienst einmal am Gerät laufen lassen | niedrig | Linux | Gerät |
| 1.5 | Emoji-Schrift und Anschluss für Bildschirmleser im Baukasten | niedrig | offen | – |
| 1.6 | Einstellungen je Person am Gerät prüfen | mittel | QEMU | Gerät |
| 1.8 | Kontakte in der Telefon-App am Gerät prüfen | niedrig | QEMU | Gerät |
| 1.9 | Desktop-Hülle mit gemerkten Leisten-Apps, großer Schrift und hohem Kontrast am Gerät prüfen | niedrig | offen | Gerät |
| 1.11 | Änderungen am Code warten auf die längsten CI-Jobs | niedrig | offen | – |

### 2. Store und Programme anderer Systeme

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 2.1a | Paketsatz vom 04.12.: Veröffentlichung belegen oder streichen | niedrig | wartet auf Inhaber | – |
| 2.1b | Aufräumen hochgeladener Dateien auf dem Server einspielen | niedrig | wartet auf Inhaber | – |
| 2.4 | Installation großer Pakete am Gerät | niedrig | Linux | Gerät |
| 2.5c | Browser WPE: Lauf und Speicherbedarf am Gerät | mittel | QEMU | Gerät |
| 2.6a | Cache-Ordner je App | niedrig | offen | – |
| 2.6b | Laden, Abbrechen und volles Gerät am Gerät prüfen | mittel | gebaut | Gerät |
| 2.7 | Schlüsselwechsel eines Herausgebers; `noexec` auf dem Kern prüfen | niedrig | offen | – |
| 2.10b | Dialoge und Dateifelder des Browsers am Gerät | niedrig | Linux | Gerät |
| 2.13 | App aktualisieren und zurückrollen am Gerät | niedrig | Linux | Gerät |
| 2.14 | Kleine Reste des Stores am Gerät | niedrig | QEMU | Gerät |
| 2.15 | Update-Schlüssel liegt nicht im Dienst `ultar-signd`; entfällt mit 2.21 | niedrig | wartet auf Inhaber | – |
| 2.16 | App über das Portal entfernen: Lauf auf GitHub | niedrig | wartet auf Inhaber | – |
| 2.19 | Wine: gemeinsame Vorlage, Lauf mit echter Fensterbrücke, `wineboot` | niedrig | offen | – |
| 2.20 | Programme anderer Systeme im lokalen Netz; Test der Ordnerbereiche | niedrig | offen | – |
| 2.21 | Umstellung auf die Lieferung über GitHub abschließen, alten Weg abbauen | niedrig | wartet auf Inhaber | – |
| 2.21a | Laufzeiten für Linux, Windows und Android am Gerät installieren | niedrig | gebaut | Gerät |

### 3. Kern

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 3.1 | Test mit einer echten Android-App | mittel | offen | Gerät |
| 3.2 | Leichtschlaf für Apps; heute ausgeschaltet | mittel | offen | Gerät |
| 3.6 | Auslöser `topic:`, `path:`, `timer:` nutzt noch kein Dienst | mittel | offen | – |
| 3.7b | 37 Prüfskripte von der Kernkonsole lösen | mittel | offen | – |
| 3.7d | Start des Abbilds in VMware Workstation selbst | mittel | offen | – |
| 3.8 | Rechenfäden auf mehreren Kernen am Gerät nachmessen | mittel | QEMU | Gerät |
| 3.9 | Dateien mit Lücken ab 64 MiB; Gerät | mittel | offen | – |
| 3.10 | Restliche feste Fristen beim Warten entfernen | mittel | offen | Gerät |
| 3.11 | Rate der Weckunterbrechungen am Gerät messen | mittel | QEMU | Gerät |
| 3.12 | Zwischenspeicher von ext4 am Gerät messen | mittel | QEMU | Gerät |
| 3.13 | `symlink()` in `/tmp` am Gerät bestätigen | mittel | offen | Gerät |
| 3.16 | 32-Bit-Windows-Programme: weitere Läufe und Gerät | mittel | offen | Gerät |
| 3.17 | llama und whisper mit AVX2 bauen und messen | mittel | offen | Gerät |
| 3.18 | IPv6, Schalter für das lokale Netz, weitere Kennungen in Namensräumen | mittel | offen | – |
| 3.20 | Abbau der Treiber für xHCI, Grafik, NPU, WLAN; Hotplug; ACPI-Aufzählung | mittel | offen | – |
| 3.25 | Prüfkern schreibt am Gerät kein Selbsttest-Protokoll | mittel | offen | – |
| 3.26 | Start ohne Bildschirm am Gerät | hoch | in Arbeit | Gerät |
| 3.27 | Besitzer in `/proc` und Gerätenummern am Gerät bestätigen | mittel | offen | Gerät |
| 3.28 | Abgewiesene Speicherfreigabe mit 16 Kernen; zuletzt nicht mehr nachstellbar | mittel | offen | – |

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
| 4.6 | virtio-gpu: Unterbrechungen, Schadbereiche, zweiter Bildschirm | niedrig | offen | – |
| 4.7b | USB-Controller mit Unterbrechung: langer Lauf, dann einschalten | mittel | Linux | Gerät |
| 4.7d | HDA-Unterbrechung bei Wiedergabe belegen | niedrig | Linux | Gerät |
| 4.8d | NVMe-Schreibtest auf eigener Partition | niedrig | gebaut | Gerät |
| 4.12 | Intel-Anzeige: zweiter Bildschirm, HDMI-Ton, 4K60, eDP | hoch | in Arbeit | Gerät |
| 4.13 | Intel-Grafik: Lesefehler in 2 von 17 Läufen klären | niedrig | offen | Gerät |
| 4.16 | Compositor: Zeit von Eingabe bis Bild messen | niedrig | offen | Gerät |
| 4.19 | Weitere Kameraformate im Anruf | niedrig | offen | – |
| 4.21 | Firmware im Release-Abbild vollständig belegen | mittel | offen | – |
| 4.22 | Treiber für weitere Geräte an echten Karten prüfen; Realtek 2,5 GbE | niedrig | offen | – |

### 5. Helfer

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 5.1a | Standardmodell festlegen | niedrig | offen | Gerät |
| 5.1b | Antwort Stück für Stück am Gerät | niedrig | offen | – |
| 5.1c | Modelldienst im Abbild am Gerät | niedrig | gebaut | Gerät |
| 5.1d | Bau für die Grafikeinheit am Gerät | niedrig | gebaut | Gerät |
| 5.1e | Nachdenken abschalten mit einem anderen Modelltyp | niedrig | gebaut | Gerät |
| 5.1f | Paketordner beim Start am Gerät belegen | niedrig | gebaut | Gerät |
| 5.1g | Eigener Rechenweg: Ziel über 50 Token je Sekunde am Gerät | niedrig | Linux | Gerät |
| 5.2a | Sicht auf den Bildschirm mit Schutz von Kennwortfeldern | niedrig | offen | – |
| 5.2b | „Text scannen“ in Kamera, Dateien und PDF | niedrig | offen | Gerät |
| 5.3a | Gedächtnis mit echtem Modell am Gerät | niedrig | offen | Gerät |
| 5.5a | Vertrag des Stores am Bus für Suche und Installation | niedrig | offen | – |
| 5.5b | Fragen zu Updates und Treibern am Gerät | niedrig | gebaut | Gerät |
| 5.6 | Sprachsteuerung: Bestätigung der Person, Gerät | niedrig | Linux | Gerät |
| 5.8 | Cloud-Modell gegen einen echten Anbieter; Zähler für Anfragen | niedrig | wartet auf Inhaber | – |
| 5.9 | Lauf mit echtem Ultar Office | niedrig | Linux | Gerät |
| 5.10 | Abläufe am Gerät; Wachhalten während eines Ablaufs | niedrig | QEMU | Gerät |
| 5.11 | Handlungen in PDF, Tabelle und Dokument am Gerät | hoch | in Arbeit | – |
| 5.12 | Datei senden mit echter Auswahl am Gerät | niedrig | offen | Gerät |
| 5.13 | Handbuch-Antworten mit echtem Modell prüfen | niedrig | Linux | Gerät |
| 5.14 | Modellpakete bei der Ersteinrichtung (gesamt) | niedrig | offen | – |
| 5.14a | Modelldienst: Laden aus dem Netz, Entfernen in der Oberfläche | niedrig | Linux | Gerät |
| 5.14b | Tafel „Helfer einrichten“ am Gerät | niedrig | Linux | Gerät |
| 5.14c | Modellwahl im Installer am Gerät | niedrig | QEMU | Gerät |
| 5.14d | Modellpakete bauen und liefern | niedrig | offen | – |
| 5.15 | Anbindung über MCP, Browser bedienen, Dienst auf Bitte neu starten | niedrig | wartet auf Inhaber | – |
| 5.16 | Prüfmodus für eigene Anwendungen; zuerst Freigabe der Ziele | niedrig | wartet auf Inhaber | – |

### 6. Verbund

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 6.1a | Speichern über den Starter am Gerät | niedrig | Linux | Gerät |
| 6.1b | Prüfungen gegen Verweise am Gerät | niedrig | Linux | Gerät |
| 6.1c | Starter und Verbund als echte Dienste zusammen | niedrig | gebaut | zwei Geräte |
| 6.1d | „Senden an“ mit zwei Geräten | niedrig | offen | – |
| 6.2 | Zwei echte Geräte koppeln und im echten Netz betreiben | mittel | Linux | zwei Geräte |
| 6.3a | Beglaubigung auf dem Server ausrollen; erst Geräte, dann Server | niedrig | wartet auf Inhaber | – |
| 6.3b | Ablauf nach 90 Tagen im Betrieb | niedrig | offen | Gerät |
| 6.3c | Anzeige des Relais-Zustands mit zwei Geräten | niedrig | QEMU | Gerät |
| 6.3d | Bindung am Gerätepaar belegen | niedrig | Linux | zwei Geräte |
| 6.4 | „Dort weitermachen“ für Office und ungespeicherte Änderungen | niedrig | offen | – |
| 6.5a | Rechenaufträge parallel am Gerät (zuletzt 3 von 10) | niedrig | QEMU | Gerät |
| 6.5b | Rechenaufgaben mit echten Diensten | niedrig | Linux | zwei Geräte |
| 6.5c | Entscheiden, ob Rechenleistung verliehen wird | niedrig | wartet auf Inhaber | – |
| 6.6 | Schalter für ein Abbild ohne Verbund | niedrig | wartet auf Inhaber | – |
| 6.10 | Zwischenablage: Rücknahme und Rechte am Gerät | niedrig | offen | Gerät |
| 6.13 | Kopplung über QR-Code bei laufenden Einstellungen | niedrig | offen | Gerät |

### 7. Sicherheit und Freigabe

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 7.1a | Sperre der Konsole am Gerät: prüfen oder QEMU genügen lassen | mittel | wartet auf Inhaber | Gerät |
| 7.3a | Geprüfter Start: Bestätigung des Inhabers | mittel | wartet auf Inhaber | Gerät |
| 7.4 | Anruf über dem Sperrbildschirm mit echtem Modem | mittel | offen | Gerät |
| 7.6a | Seite für SSH-Schlüssel in den Einstellungen; Gerät | mittel | offen | – |
| 7.7 | CPU-Grenzen je Gruppe; seltenes ENOMEM klären | mittel | offen | – |
| 7.9 | Server: Sicherheitstest, Sicherungen, Überwachung, Lasttest | mittel | wartet auf Inhaber | – |
| 7.10a | Kamera-Freigabe zurücknehmen am Gerät | mittel | offen | – |
| 7.10b | Kamerabilder ohne Kopie je Leser; Vorschlag: zurückstellen | mittel | offen | – |
| 7.12 | Speicherdomäne je Gerät: Fehlerfälle am Gerät | mittel | QEMU | Gerät |
| 7.13 | Systemaufruf-Filter am Gerät | mittel | QEMU | Gerät |
| 7.14 | KPTI auf einem betroffenen Prozessor | mittel | QEMU | Gerät |
| 7.15 | Grenzen je Prozess am Gerät | mittel | QEMU | Gerät |
| 7.16 | Schutz gegen Spekulation am Gerät | mittel | QEMU | Gerät |
| 7.17 | Gerätekennung im TPM; Herstellernummer | mittel | offen | Gerät |
| 7.18 | Sicherheitsmodell für die übrigen Kerntreiber | mittel | offen | – |
| 7.20 | Tor bleibt bei 8 % stehen; Netzweg messen | mittel | gebaut | Gerät |
| 7.22 | Angriffsvergleich mit Fremd-App und Ubuntu Desktop | mittel | offen | – |
| 7.23 | SSH vor der Anmeldung trennen; Rechte des Starters trennen; Retpoline | mittel | offen | – |
| 7.24 | USB, Ton, WLAN, Startplatte und Grafik aus dem Kern | hoch | in Arbeit | – |
| 7.26 | Schlüsselwechsel in der Firmware; Grenze des Laders bei Abbruch | hoch | in Arbeit | – |
| 7.27 | Fehlerfälle: e1000e nach DMA-Fehlern, RTL8139, Absturzschleife | hoch | in Arbeit | – |
| 7.28 | 20 grüne Läufe und 14 Nächte in Folge | hoch | in Arbeit | – |
| 7.29 | Release-Kandidat setzen und Abnahme darauf wiederholen | hoch | in Arbeit | – |
| 7.30 | Unabhängige Prüfung vorbereiten und beauftragen | hoch | in Arbeit | – |
| 7.31 | Treiber-Neustart: Grafik, fehlerhafte Antworten echter Geräte | hoch | QEMU | Gerät |
| 7.32 | Geräteprüfung: Lieferschlüssel, TPM-Verweigerung, 72 Stunden | hoch | QEMU | Gerät |
| 7.33 | WebKit gegen die neuen `prctl`-Antworten prüfen | hoch | in Arbeit | – |
| 7.34 | Eigener Verity-Schlüssel; erste Lieferung mit Stückliste; Umstieg alter Prüfsummen | hoch | in Arbeit | – |
| 7.35 | `wineboot` endet mit Fehler; `nettest` hängt am Namensdienst; Messungen am Gerät | mittel | offen | – |

### 8. Netz und Ton

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 8.2a | Getaktete Netze erkennen und einstellen | niedrig | offen | Gerät |
| 8.3 | TCP-Durchsatz über WLAN und 10 Gbit/s messen | niedrig | QEMU | Gerät |
| 8.4 | Ton aus der Browser-Zelle; Echo-Unterdrückung am Gerät | niedrig | offen | Gerät |

### 9. Dateien

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 9.1 | Ordnerauswahl der Einstellungen am Gerät | mittel | offen | Gerät |
| 9.2a | Dateiauswahl für Apps am Gerät | mittel | offen | Gerät |
| 9.2b | Sicherheitsrahmen der Auswahl am Handy | mittel | offen | – |
| 9.2d | Auswahl für Store-Apps und Ultar Office | niedrig | offen | – |
| 9.3 | Eigene Entwürfe für „Freigegebene Ordner“ und „Freigeben für“ | niedrig | offen | – |
| 9.4 | Ankreuzfelder; „Im Ordner zeigen“ für zuletzt benutzte Dateien | niedrig | offen | Gerät |
| 9.6a | Verschlüsselte Partitionen, SD-Karte | niedrig | offen | Gerät |
| 9.6d | Dateiauswahl aus Programmen anderer Systeme | niedrig | offen | – |
| 9.7a | Bilder und Medien am Gerät starten | niedrig | Linux | Gerät |
| 9.8a | RAR: Teilarchive und Speichergrenzen | niedrig | offen | Gerät |
| 9.8b | Packen in weiteren Formaten außer zip | niedrig | offen | – |
| 9.9c | Partitionieren und Zustand von Laufwerken | niedrig | offen | – |
| 9.9d | Formatieren unter dem Ultar-Kern | niedrig | QEMU | Gerät |
| 9.10d | Einhängen im Betrieb hinter Treiberprozessen; Gerät | niedrig | offen | Gerät |
| 9.10e | Prüfung fremder Platten in der CI wirklich ausführen | niedrig | offen | – |
| 9.13 | Formatieren am Gerät; Partitionieren | niedrig | offen | – |
| 9.14 | Büro-Apps gegen Excel und Word prüfen | niedrig | offen | Gerät |
| 9.15 | Speichern blockiert das Fenster bis zu zehn Sekunden | niedrig | offen | – |

### 10. Konto

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 10.1 | Anmeldung mit Kundenkonto: gebaut, Lauf im Betrieb | niedrig | gebaut | – |
| 10.2 | Server und Portal einspielen | niedrig | wartet auf Inhaber | – |
| 10.3 | Preise festlegen | niedrig | wartet auf Inhaber | – |

### 11. Apps

| Nr | Offen | Vorrang | Stand | Braucht |
|---|---|---|---|---|
| 11.1 | Änderung einer Datei von außen: Lauf über den Starter | niedrig | offen | – |
| 11.4 | Ultar Office mit echter Laufzeit im Abbild | niedrig | offen | – |
| 11.11 | Vibration beim Klingeln am Gerät | niedrig | Linux | Gerät |
| 11.12 | Schalter `privacy.sensors` und `search.file_places` ohne Wirkung | mittel | offen | – |
| 11.14 | Kalender-App zum Anlegen und Ändern von Terminen | niedrig | offen | – |
| 11.18 | Kamera, Fernzugriff, Downloads und Ton in der Funktionsprüfung | hoch | in Arbeit | – |
| 11.22 | Aufgaben-App am Gerät | niedrig | QEMU | Gerät |
| 11.24 | Erste Frage an den Helfer nach dem Einschalten bleibt unbeantwortet | hoch | gebaut | Gerät |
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
| B35 | Frage | Den Umfang unten bestätigen. Android (3.22), Verbund-Anrufe (6.8) und Übergabe (6.12) stehen dort, obwohl Release 1 laut P-01 Verbund und Fremd-Apps umfasst |

## Außerhalb des vorgeschlagenen Umfangs

Diese Punkte sagt das Produkt nicht zu, bis der Inhaber anders entscheidet (B35).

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
| 5.3b | Vorschläge aus Gewohnheiten |
| 5.3c | Dateiindex und Websuche |
| 5.4 | Figur und Karten am Handy |
| 5.7 | Texterkennung als Tabelle, Schwärzen |
| 6.3e | alter Verbunddienst |
| 6.7 | Fernansicht |
| 6.8 | Verbund-Anrufe |
| 6.12 | Übergabe, Maße der Karten |
| 7.3d | Versionszähler ohne Lader |
| 8.1 | Hotspot |
| 8.2b | Regeln je Netz |
| 8.2c | Mehrere Tonausgaben |
| 8.5 | 802.1X, VPN-Grundlage |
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
| DOKU-2 | Dokumentation neu aufgebaut, Früheres im Archiv | 24.12.2026, `tools/doku-check.py` ohne Befund |
