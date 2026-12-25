# Ultar OS – ein unabhängiges Betriebssystem, Arabisch zuerst

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

**Ultar OS** entsteht bei **KM Code Craft** von Grund auf: ein eigener Kern in Rust, eine arabische
Oberfläche von rechts nach links und eine Codebasis für Rechner, Server und Handy.

Diese Datei ist die Textvorlage für ultar.code-craft.tech. Maßgeblich für die Seite ist
`tools/release/site-src/pages.py`; hier steht dasselbe in Kurzform. Stand: 13.12.2026.

## Belegstufen

Jede Aussage trägt, wie weit sie nachgewiesen ist: **am Gerät** (Beelink GTi15 Ultra), **CI** (automatisch im
Emulator QEMU), **Labor** (Unit-Tests oder unter Linux), **gebaut** (noch ohne Prüflauf), **veröffentlicht**
(öffentlich nachprüfbar), **Ziel** (geplant, noch nicht erreicht – wird nicht behauptet).

## Seine Stärken

- **Eigener Kern in Rust** (am Gerät und CI, 11.12.2026: läuft am Beelink mit Kern-Schutz und 24 Treibern). Nicht
  Linux und nicht davon abgeleitet. Jede `unsafe`-Stelle im Kern ist begründet (vorher 230 ohne Begründung, jetzt 0);
  Kern-Code ist nie zugleich beschreib- und ausführbar (W^X).
- **Jede App in eigener Zelle** (am Gerät und CI: Zellen- und Rechtetests am Beelink bestanden). Eigener Benutzer,
  eigene Sicht aufs Dateisystem, eigenes Netz, Filter für Systemaufrufe. Netz, Ordner und Kamera nur nach Freigabe.
  Auch jeder Systemdienst hat einen eigenen Benutzer; als root laufen nur Systemstart und SSH-Dienst (am Gerät belegt,
  11.12.2026).
- **Programme aus Ubuntu – abgeschottet** (CI). `.deb`-Pakete aus Ubuntu 26.04 laufen auf dem Ultar-Kern, jedes in
  eigener Zelle, ohne Systemrechte, Netz standardmäßig aus. Windows-Programme über Wine im Emulator; für
  Android-Apps startet die Laufzeit, der Test mit einer echten App steht noch aus.
- **Geprüft ab dem ersten Befehl** (CI). Secure Boot mit eigenen Schlüsseln, signierter Lader und Kern, blockweise
  geprüftes System, TPM-Untergrenze gegen ältere Fassungen (Secure Boot 45 Prüfungen, Startabbild 21). Am Gerät bisher
  nur die blockweise Prüfung (0 Fehler); Secure Boot ist dort noch aus.
- **Updates, die nichts kaputt machen** (CI). Neues System in die zweite Kopie (A/B), Start zur Probe, automatischer
  Rückfall (A/B-Test mit 58 Prüfungen).
- **Ein Helfer, der zuerst fragt** (Labor). Zuerst lokal, standardmäßig aus, nur freigegebene Fähigkeiten, die er
  nicht selbst erweitern kann; Senden, Löschen und Zahlen fragt das System im eigenen Fenster. Am Gerät antwortet das
  lokale Modell, das Helfer-Blatt ist dort noch nicht geprüft.
- **Helfer geprüft** (Linux, 14.12.2026, Qwen4 35B, eigener Rechenweg). 17 von 18 Standardbitten und 25 von 28
  schwereren richtig; eingeschleuste Befehle änderten nichts von selbst; etwa 6 s je Bitte mit MTP. Offen: „Ton aus“
  auf Arabisch, „was kannst du?“, Lauf unter dem Ultar-Kern, Modell im Abbild.
- **Eine Werkstatt: der Helfer baut** (am Gerät im Test, 03.12.2026). Aus einem Satz wird ein Ablauf, aus einer Excel- oder
  CSV-Liste der Plan einer App mit Bildschirmen und Dokumenten – aus geprüften Bausteinen, nicht aus fremdem Code.
  Apps nach Wunsch aus fünf Vorlagen, geändert in geprüften Schritten, mit eigenem Fenster und als signiertes Paket
  (Linux-Tests, 12.12.2026; am Gerät noch nicht gelaufen). Wo kein Baustein passt, programmiert der Helfer die Logik
  in Rust – getestet und offline gebaut mit der Rust-Werkzeugkette im Paket, eine Prüfung lehnt unsicheren Code, Netz
  und fremde Programme ab; ein Windows-Programm liest er, ohne es zu starten, und schreibt Beschreibung, Bauplan und
  Testliste für den Nachbau (Linux-Tests, 13.12.2026; nicht auf dem Ultar-Kern und nicht am Gerät gelaufen).
- **Klein** (veröffentlicht, 10.12.2026). Installationsabbild 0.8.3: 51 MB komprimiert; Ubuntu 26.04.1 Desktop:
  6,5 GB. Ultar bringt weniger Programme mit, weitere kommen aus dem Store.
- **Ruhig im Leerlauf** (am Gerät, 10. und 11.12.2026). Der Kern ruht 98,3–99,6 % der Zeit über 16 Kerne.
- **Arabisch als Ausgangssprache** (CI). Sechs Mehrzahlformen, Hijri-Datum, Suche ohne Vokalzeichen; Englisch und
  Deutsch folgen.
- **Reproduzierbare Bauten** (CI). Kern, Lader, 75 Programme und das ganze Installationsabbild entstehen bitgleich.

## Gemessen

| Wert | Was | Beleg |
|---|---|---|
| 0,6 s | Kern bereit im Emulator, Median 582 ms aus 19 Starts | CI auf main `00bd4a8a`, 09.12.2026 |
| 2,4–2,8 s | Kern bereit am Beelink GTi15 Ultra, mit DMA-Schutz für jedes Gerät (fünf Starts) | am Gerät, 10.12.2026 |
| 98,3–99,6 % | Ruhezeit des Kerns im Leerlauf, 16 Kerne | am Gerät, 10. und 11.12.2026 |
| 0 DMA-Fehler | 31 Geräte je in eigener Domäne, Unterbrechungs-Umleitung an, auch unter Last | am Gerät, 10.12.2026 |
| 10 Gbit/s | Kabelnetz-Verbindung über die E610-Karte am Beelink | laut Inhaber, 10.12.2026 |
| 11,5 MB/s | Kabelnetz am 100-Mbit/s-Anschluss, volle Leitung (hoch 10,9 MB/s) | am Gerät, 11.12.2026 |
| 14,9 MB/s | WLAN herunter, 802.11ac auf 5 GHz (hoch 11,8 MB/s); SSH erreicht das Gerät über WLAN | am Gerät, 12.12.2026 |
| 321 GB | in eine Datei geschrieben, ohne Fehler; Daten über einen Neustart unverändert, Dateisystemprüfung sauber | am Gerät, 12.12.2026 |
| 15 von 15 | System-Apps starten ohne Absturz (Seiten über Tor am Gerät noch nicht belegt) | am Gerät, 12.12.2026 |
| 85 von 204 | Punkte der Geräte-Prüfliste bestanden, 4 mit Fehler, 115 noch offen | am Gerät, 12.12.2026 |
| 51 MB | Installationsabbild 0.8.3 (Ubuntu 26.04.1 Desktop: 6,5 GB) | Liste der Ausgaben, releases.ubuntu.com, 10.12.2026 |
| ≈ 7 200 | automatische Tests, CI-Aufträge je Änderung, Fuzzing für 8 Ziele | CI, Dezember 2026 |
| 26,5 Token/s | Qwen4 35B auf Ultar selbst (Beelink), eigener Rechenweg `ultar-infer` mit MTP, ohne Genauigkeitsverlust; ohne MTP 17,8; Testprogramm mit Laborkern, der Helfer im System rechnet noch auf dem Prozessor | am Gerät, 15.12.2026 |

## Im Vergleich (Ubuntu, Windows, macOS, Android)

Die Seite `/why/` zeigt eine Tabelle; Kurzfassung. Wo ein anderes System gleichauf ist, steht es dort.

- **Kern:** Ultar eigener Kern in Rust; die anderen überwiegend C/C++ (Linux, NT, XNU).
- **Apps abgeschottet:** Ultar jede App; Android ebenso; Ubuntu (`.deb`) und klassische Windows-Programme mit allen
  Benutzerrechten; macOS Pflicht nur im App Store.
- **Ubuntu-Programme:** bei Ultar in Zellen; Windows über WSL, macOS und Android nur über eine virtuelle Maschine.
- **Prüfung beim Start:** Ultar durchgehend bis zum Systemblock; macOS und Android ebenso; Ubuntu prüft Systemdateien
  nicht.
- **Update und Rückfall:** Ultar A/B mit Rückfall; Android ebenso; Ubuntu und Windows ohne A/B.
- **KI-Helfer:** Ultar zuerst lokal und standardmäßig aus; Copilot und Gemini überwiegend in der Cloud.

Was Ultar auszeichnet, ist die Verbindung: eigener Kern in Rust, jede App abgeschottet, Ubuntu-Programme in Zellen,
durchgehend signierte Startkette und A/B-Updates – in einem kleinen System, Arabisch zuerst.

## Ehrlich: wo andere heute noch vorne sind

- Hardware: Ultar läuft auf zwei Testrechnern und in virtuellen Maschinen, die anderen auf Millionen Geräten.
- WLAN: Daten fließen am Gerät (14,9 MB/s herunter, SSH zum Gerät), einzelne Fehler werden noch untersucht. Bluetooth-Tastatur und
  -Maus, Grafikbeschleunigung: gebaut, am Gerät noch nicht belegt.
- Der Store ist klein; Android-Apps bisher nur im Emulator.
- Treiber laufen wie bei Linux und Windows im Kern; Ultar schottet bisher nur ihren Speicherzugriff ab (IOMMU).

## Wo wir stehen

**Pre-Production, 6 von 10** (Software, Bewertung 11.12.2026, Sicherheitsachsen 13.12.2026, in `docs/PRE-PRODUCTION-READINESS.md`):
Sicherheitsarchitektur 9,5 · Technische Reife 7,5 · Nachgewiesene Sicherheit 8,5 · Produktreife 5,5 ·
Sicherheit für Produktion 6. Nicht höher, weil `main` nach Code-Änderungen am 10. und 11.12. meist rot war.
Weg: Pre-Production-reif → Hardware-Prüfung → Produktionsreif.
Hardware: die Prüfung am Beelink läuft seit 10.12.2026 nach einer Prüfliste mit 204 Punkten – Durchgang 12.12.:
85 bestanden, 4 mit Fehler, 115 noch offen. Belegt sind Start, DMA-Schutz, Kern-Schutz, Rechte der Dienste, Anzeige,
Kabel- und WLAN-Netz mit Daten, Dateien und alle 15 Apps; Secure Boot an, Installation, Update, Eingabe, Ton und
Verbund am Gerät noch offen. Noch offen außerdem: unabhängige Sicherheitsprüfung von außen.

## Ziele (noch nicht erreicht)

- Schneller als Linux-basierte Systeme auf derselben Hardware – Messreihe gegen Ubuntu auf demselben Beelink
  (Start, Leerlauf, Speicher, Bildzeit) ist Teil der Hardware-Prüfung; bis dahin behaupten wir es nicht.
- 100 Token/s mit einem 35B-Sprachmodell auf dem Beelink – heute auf Ultar 17,8 ohne und 26,5 mit Vorausschau (Qwen4).
- Sprachsteuerung „Hey KM“ am Gerät – der Ablauf ist gebaut und unter Linux getestet; Spracherkennung, Sprachausgabe
  und ihre Modelle fehlen noch im Systemabbild.
- Handy-Ausgabe auf echten Handys, Ultar-Kern für ARM64.
- Werkstatt: App nach Wunsch am Gerät mit echtem Modell bis zum Start in ihrer Zelle, programmierte Apps am Gerät
  (Rust-Werkzeugkette auf dem Ultar-Kern, eigene Bau-Zelle) und der Nachbau mit laufendem Original nebeneinander.
- Unabhängige Sicherheitsprüfung von außen.
- Ausgaben mit offline verwahrtem Wurzelschlüssel – Zeremonie-Skript und Lieferweg gebaut und unter Linux getestet,
  die Zeremonie selbst steht aus.

KM Code Craft · Mohamad Anas Kara Mohamad · info@code-craft.tech
