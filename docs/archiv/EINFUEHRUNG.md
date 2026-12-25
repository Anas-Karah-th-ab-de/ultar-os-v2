# Ultar OS – Einführung in das System

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../README.md)

Stand: 22.12.2026 (Reife und Lieferung in Abschnitt 1 und 8 gegen `main` 7801fe52; übriges 19.12.2026) · geprüft gegen `main` 31a11e150 · Art: Einleitung · Gilt: ja

Diese Einführung erklärt Ultar OS von Grund auf: was es ist, wie es aufgebaut ist, wie es startet, wie man es
bedient und wo die wichtigen Dateien liegen. Sie ist für alle gedacht, die neu dazukommen – Nutzer, Prüfer und
Entwickler, Mensch oder Agent. Sie ersetzt kein anderes Dokument: Was läuft und womit es belegt ist, steht nur in
[`STAND.md`](STAND.md), alles Offene nur in [`OFFEN-PLAN.md`](OFFEN-PLAN.md), die Bedienung im Einzelnen im
Handbuch ([`rootfs/usr/share/ultar/handbuch/de.md`](../../rootfs/usr/share/ultar/handbuch/de.md)). Wo diese
Einführung eine Fähigkeit nennt, verweist sie auf die Stelle, die den Beleg führt.

Diese Einführung gibt es in drei Sprachen mit gleichem Inhalt und Bildern in der jeweiligen Sprache:
Deutsch (diese Datei), [English](EINFUEHRUNG.en.md), [العربية](EINFUEHRUNG.ar.md).

**Zu den Bildern.** Die Bilder zeigen keinen nachgestellten Entwurf: Sie sind vom echten Code der Oberfläche
gezeichnet (Desktop-Hülle, Einstellungen, Dateien), so wie ihn die Oberflächentests unter Linux zeichnen, mit
deutscher Oberfläche und hellem Aussehen – Belegstufe **Linux**. Die Testdaten (Benutzer „أنس“, arabische
Dateinamen, die Fragen an den Helfer) sind die der Tests. Wie das laufende System aussieht, zeigt das QEMU-Bild in
Abschnitt 5.9. Die roten Nummern mit Pfeil gehören zur Tabelle unter dem Bild; erzeugt werden die Bilder mit
`tools/doku-bilder/einfuehrung.py` (Abschnitt 11).

## Inhalt

1. [Was ist Ultar OS?](#1-was-ist-ultar-os)
2. [Das System auf einen Blick](#2-das-system-auf-einen-blick)
3. [Vom Einschalten bis zum Desktop](#3-vom-einschalten-bis-zum-desktop)
4. [Installation in Kürze](#4-installation-in-kürze)
5. [Bedienung mit Bildern](#5-bedienung-mit-bildern)
6. [Die Apps des Systems](#6-die-apps-des-systems)
7. [Sicherheit: wer darf was](#7-sicherheit-wer-darf-was)
8. [Aktualisieren und Retten](#8-aktualisieren-und-retten)
9. [Wichtige Dateien und Pfade](#9-wichtige-dateien-und-pfade)
10. [Für Entwickler: bauen, prüfen, mitarbeiten](#10-für-entwickler-bauen-prüfen-mitarbeiten)
11. [Diese Einführung pflegen](#11-diese-einführung-pflegen)
12. [Begriffe](#12-begriffe)

## 1. Was ist Ultar OS?

Ultar OS ist ein eigenständiges Betriebssystem von **KM Code Craft** mit einem eigenen Kern in Rust (dem
*Ultar-Kern*), Arabisch als erster Sprache (Oberfläche von rechts nach links; Englisch und Deutsch folgen) und einer
Codebasis für PC, Laptop, Handy und Server. Es ist kein Linux mit eigener Oberfläche: Desktop und Server laufen auf
dem Ultar-Kern; Programme aus Linux, Windows und Android laufen in abgeschotteten Zellen darauf.

Die Grundsätze (aus [`README.md`](../../README.md)):

| Grundsatz | Was er bedeutet |
|---|---|
| Eigener Kern zuerst | keine neue Abhängigkeit von Linux; Treiber laufen nach und nach als eigene Prozesse außerhalb des Kerns |
| Arabisch zuerst | jeder Text entsteht zuerst arabisch; alle Texte kommen aus Sprachkatalogen, nie fest im Code |
| Fähigkeiten statt Geräteklassen | das System richtet sich nach dem, was das Gerät kann (Touch, Akku, Modem, zweiter Bildschirm) |
| Sicherheit vor Funktion | jede App in ihrer Zelle, alles Ausgelieferte signiert, Gefährliches bestätigt die Person im Systemfenster |
| Belegt statt behauptet | jede Aussage „läuft“ nennt ihre Belegstufe (Gerät, QEMU, Linux, gebaut, unbelegt) |

**Reife.** Die Version im Arbeitsbereich ist 0.9.10 (`Cargo.toml`, `[workspace.package]`); auf dem Gerät steht
sie unter Einstellungen › Über das System. Ausgeliefert ist Release 1 als 0.9.9 (20.12.2026). Was das Produkt
umfasst, auf welcher Hardware es belegt ist und was es nicht kann, steht in [`README.md`](../../README.md), „Produkt und
Grenzen“. Für den Produktionseinsatz ist es nicht freigegeben: Ziel des Inhabers ist zuerst
*PRE-PRODUCTION-READY* (alle softwareseitigen Anforderungen, automatisch geprüft), danach die Hardware-Prüfung und
erst dann *PRODUCTION-READY* ([`OFFEN-PLAN.md`](OFFEN-PLAN.md), Abschnitt „Meilenstein PRE-PRODUCTION-READY“).
Referenzgerät ist der Beelink GTi15 Ultra; das Lenovo ThinkPad P1 Gen 3 ist zurückgestellt ([`DRIVER-TARGETS.md`](DRIVER-TARGETS.md)).

**Belegstufen**, wie sie in allen Dokumenten stehen:

| Stufe | Bedeutung |
|---|---|
| Gerät | am Testrechner gelaufen (mit Datum und Abbild) – [`STAND.md`](STAND.md) Abschnitt 1 |
| QEMU | in QEMU bzw. der CI gelaufen – Abschnitt 2 |
| Linux | als Test unter Linux gelaufen – Abschnitt 3 |
| gebaut | Code auf `main`, kein Lauf – Abschnitt 4 |
| unbelegt | nicht nachprüfbar |

## 2. Das System auf einen Blick

Ultar OS besteht aus sieben Bereichen; Abhängigkeiten zeigen nur nach unten, das prüft `ultar-check` bei jeder
Änderung ([`integration/ultar-check.md`](integration/ultar-check.md)).

```mermaid
flowchart TB
  subgraph Apps["Apps – jede in ihrer eigenen Zelle"]
    A1["System-Apps<br/>apps/"]
    A2["Fremd-Apps: .deb, .exe/.msi, .apk<br/>external/, ultar-foreign"]
  end
  subgraph Plattform["Plattform – platform/"]
    P1["Compositor<br/>ultar-compositor"]
    P2["Desktop-Hülle<br/>ultar-desktop"]
    P3["Sperre, Systemdialoge,<br/>Tastatur, Eingabe"]
  end
  subgraph Dienste["Systemdienste – system/services/"]
    S1["Netz, Ton, Bluetooth,<br/>Kamera, Druck …"]
    S2["Helfer ultar-agentd,<br/>Sprachmodell ultar-infer"]
    S3["Treiberprozesse<br/>(WLAN, USB, Ton, Platte, NPU …)"]
  end
  subgraph Systemkern["Systemkern – system/core/, system/hal/"]
    C1["ultar-init<br/>(erster Prozess)"]
    C2["Systembus<br/>ultar-bus / ultar-busd"]
    C3["Starter ultar-launcher,<br/>Pakete, Update, Treiberwahl"]
  end
  subgraph Kern["Ultar-Kern – kernel/"]
    K1["Speicher, Prozesse, Systemaufrufe,<br/>ext4, Netz, IOMMU, Geräte-Handle"]
    K2["Lader ultar-loader<br/>(UEFI, A/B, Signatur)"]
  end
  HW["Hardware und Firmware (UEFI, TPM)"]
  Apps --> Plattform --> Dienste --> Systemkern --> Kern --> HW
  D["Treiber – drivers/<br/>signierte Pakete .utr, Depot"] -.-> S3
  D -.-> K1
```

| # | Bereich | Ordner | Was dort liegt | Weiterlesen |
|---|---|---|---|---|
| 1 | Kern | `kernel/ultar-kern`, `kernel/ultar-loader` | Speicher, Prozesse, Systemaufrufe, Dateisysteme (ext4, exFAT, NTFS), Netz und TCP, IOMMU (Intel VT-d, AMD-Vi), UEFI-Lader | [`integration/`](integration/) Gruppe „Kern“ |
| 2 | Treiber | `drivers/` | signierte Treiberpakete `.utr`, Depot für das Installationsmedium, Kerntreiber | [`TREIBER-STAND.md`](TREIBER-STAND.md), [`integration/treiber-sicherheit.md`](integration/treiber-sicherheit.md) |
| 3 | Systemkern | `system/core/`, `system/hal/` | Start (`ultar-init`), Systembus, Starter, Pakete, Update, Sprache (`ultar-i18n`), Geräteprofil, Hardware-Schnittstelle | [`integration/ultar-init.md`](integration/ultar-init.md), [`integration/ultar-bus.md`](integration/ultar-bus.md) |
| 4 | Systemdienste | `system/services/` | 53 Dienste: Netz, Ton, Bluetooth, Kamera, Druck, Konto, Verbund, Helfer, Sprachmodell, Treiberprozesse | [`integration/system-services.md`](integration/system-services.md) |
| 5 | Plattform | `platform/` | Compositor, Desktop-Hülle, Handy-Oberfläche, Sperre, Systemdialoge, Bildschirmtastatur, Baukasten `ultar-ui` | [`COMPOSITOR.md`](COMPOSITOR.md), [`integration/desktop-shell.md`](integration/desktop-shell.md) |
| 6 | System-Apps | `apps/` | Einstellungen, Dateien, Browser, Store, Telefon, Office … (Abschnitt 6) | [`APP-RULES.md`](APP-RULES.md) |
| 7 | Fremd-Apps | `external/` | Pakete für Dienste Dritter, Ultar Office (ibisOffice) | [`FREMD-APPS.md`](FREMD-APPS.md), [`integration/ultar-foreign.md`](integration/ultar-foreign.md) |

**Wie die Teile miteinander reden.** Programme des Systems sprechen nur über den Systembus: typisierte Aufrufe und
Themen über Unix-Sockets, vermittelt von `ultar-busd`, mit einer Regel „alles verboten, was nicht erlaubt ist“ je
Kennung (`/etc/ultar/bus-policy.toml`). Dateien erreichen Apps als einzelne offene Dateideskriptoren, nicht als
Ordnerzugriff. Fenster gehen über den Compositor, der Rollen (Hülle, Sperre, Systemdialog, Tastatur) nur an die
Kennungen vergibt, die seine Rechtedatei nennt (`/etc/ultar/compositor-rights.toml`).

## 3. Vom Einschalten bis zum Desktop

```mermaid
flowchart LR
  F["UEFI-Firmware<br/>Secure Boot"] --> L["ultar-loader<br/>\EFI\BOOT\BOOTX64.EFI"]
  L -->|"Signatur geprüft,<br/>Slot A oder B,<br/>Rückfallgrenze, TPM-Messung"| K["Ultar-Kern"]
  K -->|"Systempartition nur<br/>über Verity (Hash-Baum)"| U["Datenschlüssel:<br/>TPM + PIN oder Passphrase"]
  U --> I["ultar-init<br/>(erster Prozess)"]
  I --> D["Dienste in Reihenfolge,<br/>je mit eigener Kennung"]
  D --> C["Compositor +<br/>Sperrbildschirm"]
  C --> S["Desktop-Hülle"]
  L -.->|"beide Slots kaputt"| R["Rettungssystem<br/>\EFI\ULTAR\RESCUE.EFI"]
```

1. **Lader.** Die Firmware startet `ultar-loader`. Er wählt den Slot (A oder B) aus der Slot-Tabelle, prüft die
   Ed25519-Signatur des Kerns im Speicher vor dem Start, lässt keine ältere Version unter der Rückfallgrenze zu und
   misst in das TPM ([`integration/boot-ab.md`](integration/boot-ab.md),
   [`integration/secure-boot.md`](integration/secure-boot.md)).
2. **Kern.** Der Kern hängt die Systempartition des laufenden Slots nur über ein prüfendes Blockgerät ein: jeder
   gelesene 4-KiB-Block wird gegen den signierten Hash-Baum geprüft ([`integration/verity-start.md`](integration/verity-start.md)).
3. **Daten entsperren.** Die Daten sind immer verschlüsselt. Mit TPM gibt der Chip den Schlüssel nur dem
   unveränderten Ultar-Start mit der PIN heraus; sonst gilt eine Passphrase
   ([`integration/installer-boot.md`](integration/installer-boot.md), Handbuch `first-start`).
4. **Start der Dienste.** `ultar-init` startet jeden Dienst abgeschottet, in Reihenfolge, mit Bereitschaftsmeldung
   und nur mit der Kennung und den Kernrechten seiner Dienstdatei (`/etc/ultar/services/*.toml`); seltene Dienste
   starten bei Bedarf ([`architecture/dienste-bei-bedarf.md`](architecture/dienste-bei-bedarf.md)).
5. **Sperrbildschirm, dann Desktop.** Solange gesperrt ist, erreicht keine Eingabe eine App.

![Sperrbildschirm mit Uhr, Datum und Hidschra-Datum, Benutzer, Entsperren, Mitteilungen, Notfall und Notfall-Ausschalten](einfuehrung/de/07-sperrbildschirm.png)

*Sperrbildschirm.*

| Nr | Was | Hinweis |
|---|---|---|
| 1 | Datum und darunter das Hidschra-Datum | Kalender kommen aus `ultar-i18n` |
| 2 | Person, die sich anmeldet | |
| 3 | „Entsperren“ | öffnet die Kennworteingabe; ein falsches Kennwort wird abgelehnt, nach kurzer Wartezeit nimmt derselbe Bildschirm das richtige |
| 4 | Mitteilungen | nur Zahl und App, der Inhalt bleibt bis zum Entsperren verborgen |
| 5 | „Notfall“ | Notfallkontakt und medizinische Angaben, Notruf, ohne zu entsperren ([`integration/settings-wiring.md`](integration/settings-wiring.md)) |
| 6 | „Notfall-Ausschalten“ | ausschalten, ohne zu entsperren |

## 4. Installation in Kürze

Der Installer folgt dem Ablauf von Ubuntu mit eigenen Schritten (Vorgabe: [`DESKTOP-SPEC.md`](DESKTOP-SPEC.md)
§6, Bedienung: Handbuch `install`, Aufbau: [`integration/installer-boot.md`](integration/installer-boot.md)):

1. Vom Installationsmedium starten; „Ultar OS testen“ ändert nichts, „Ultar OS installieren“ führt weiter.
2. Sprache, Barrierefreiheit, Tastatur, Netz (nicht nötig), Art („Desktop“ oder „Server ohne Oberfläche“).
3. **Hardware und Treiber:** die Treiber des Mediums werden auf dem Gerät erprobt; fehlt einer, geht es trotzdem weiter.
4. Komponenten (Büro, Entwickler, Medien …) – später im Ultar Store änderbar.
5. Datenträger: ganz, neben einem vorhandenen System oder manuell (EFI, Slot A, Slot B, Daten).
6. Verschlüsselung: mit TPM eine PIN (6–16 Zeichen) und ein Wiederherstellungsschlüssel aus 48 Ziffern – getrennt
   vom Gerät aufbewahren; ohne TPM eine Passphrase.
7. Konto, Zeitzone, Zusammenfassung. Erst nach der Bestätigung dort wird geschrieben.

Für Prüfer gibt es eine eigene Anleitung mit Prüfliste A bis Z: [`HARDWARE-TESTANLEITUNG.md`](HARDWARE-TESTANLEITUNG.md).

## 5. Bedienung mit Bildern

### 5.1 Der Desktop

![Desktop mit Leiste, Startknopf, Suche, angehefteten Apps, Papierkorb, Sprache, Status und Uhr](einfuehrung/de/01-desktop.png)

*Desktop.*

| Nr | Was | Bedienung |
|---|---|---|
| 1 | Startknopf (Ultar-Zeichen) | öffnet die Startfläche (Taste Super) – Abschnitt 5.2 |
| 2 | Suche | Apps, Seiten der Einstellungen, Befehle, Rechner, Zeichen (Super+S) |
| 3 | Angeheftete Apps: Dateien, Browser, Terminal, Texteditor, Store, Einstellungen | Klick startet, Mittelklick öffnet ein neues Fenster, Super+1 … 9 |
| 4 | Papierkorb | |
| 5 | Eingabesprache (EN / ع) | Super+Leertaste wechselt |
| 6 | Statusbereich (Netz, Ton, Akku) | öffnet die Schnelleinstellungen – Abschnitt 5.3 |
| 7 | Uhr und Datum | öffnet Kalender und Mitteilungen (Super+N) |
| 8 | Persönlicher Ordner auf dem Schreibtisch | Symbole einstellbar unter Einstellungen › Schreibtisch und Dock; die deutsche Beschriftung ist heute abgeschnitten |

In Arabisch ist alles gespiegelt: Startknopf und Suche rechts, Uhr links (Bild in Abschnitt 5.9).

### 5.2 Die Startfläche

![Startfläche mit Suchfeld, angehefteten Apps, Alle Apps, Zuletzt, Benutzer und Ein/Aus](einfuehrung/de/02-startflaeche.png)

*Startfläche.*

| Nr | Was | Bedienung |
|---|---|---|
| 1 | Suchfeld | einfach lostippen; Arabisch wird tolerant gesucht (mit oder ohne Hamza und Vokalzeichen) |
| 2 | Angeheftet | die festen Apps der Startfläche |
| 3 | Alle Apps | Liste aller installierten Apps (Super+A) |
| 4 | Zuletzt | zuletzt geöffnete Apps, Seiten der Einstellungen und Dateien |
| 5 | Angemeldete Person | |
| 6 | Ein/Aus | Bereitschaft, Neu starten, Ausschalten, Abmelden, Benutzer wechseln |

### 5.3 Schnelleinstellungen

![Schnelleinstellungen mit Kacheln, Pfeil zur Liste, Energiemodus, Helligkeit, Sperren und Ein/Aus](einfuehrung/de/03-schnelleinstellungen.png)

*Schnelleinstellungen. „Dienst gestoppt“ zeigt ehrlich, dass im Test kein Netzdienst läuft.*

| Nr | Was | Bedienung |
|---|---|---|
| 1 | Kachel (hier WLAN) | Klick schaltet ein oder aus |
| 2 | Pfeil der Kachel | öffnet die Liste (WLAN-Netze, Bluetooth-Geräte, Tonausgabe) |
| 3 | Energiemodus | Sparen, Ausgewogen, Leistung |
| 4 | Helligkeit | Regler |
| 5 | Sperren | sperrt sofort |
| 6 | Ein/Aus | wie in der Startfläche |

### 5.4 Die wichtigsten Tastenkürzel

Super ist die Windows-Taste. Vollständige Liste: Handbuch `shortcuts`, Vorgabe [`DESKTOP-SPEC.md`](DESKTOP-SPEC.md) §5.4.

| Kürzel | Wirkung | Kürzel | Wirkung |
|---|---|---|---|
| Super | Startfläche | Super+H | Helfer |
| Super+A | alle Apps | Super+Umschalt+H | Helfer erklärt den Bildschirm |
| Super+S | Suche | Super+I | Einstellungen |
| Super+Tab | Übersicht aller Fenster | Super+E | Dateien |
| Alt+Tab | Fenster wechseln | Super+N | Kalender und Mitteilungen |
| Super+D | Schreibtisch zeigen | Super+P | Anzeigemodus (mehrere Bildschirme) |
| Super+Pfeil | Fenster an Rand oder Ecke legen | Super+K | auf anderem Gerät weitermachen |
| Alt+F4 | Fenster schließen | Druck | Bildschirmfoto in den Ordner Bilder |

Bei gesperrtem Bildschirm wirkt keines davon.

### 5.5 Einstellungen

![Einstellungen mit Suche, Gruppen der Seitenleiste, Karten der Startseite, letzten Änderungen und Alle anzeigen](einfuehrung/de/05-einstellungen.png)

*Startseite der Einstellungen (Super+I).*

| Nr | Was | Hinweis |
|---|---|---|
| 1 | „Einstellungen durchsuchen“ | sucht über alle Seiten |
| 2 | Gruppen der Seitenleiste (hier „Verbindungen“) | 36 Bereiche in sechs Gruppen: Verbindungen, Gerät, Personalisierung, Apps und Konten, Sicherheit und Schutz, System |
| 3 | Karten der Startseite | Zustand des Geräts auf einen Blick, Klick öffnet den Bereich; ein Dienst, der nicht läuft, wird mit Grund genannt |
| 4 | „Letzte Änderungen“ | jede Änderung wirkt sofort und lässt sich hier zurücknehmen |
| 5 | „Alle anzeigen“ | die ganze Liste der Änderungen |

„Problem lösen“ gibt es für WLAN, Netz, Ton, Bluetooth und Bildschirme. Einstellungen, die das System noch nicht
umsetzt, werden nicht gezeigt ([`integration/settings-wiring.md`](integration/settings-wiring.md)).

### 5.6 Dateien

![App Dateien mit Orten, Pfad, Suche, Neu, Ansicht, Papierkorb und Laufwerk](einfuehrung/de/06-dateien.png)

*Dateien (Super+E), Ordner Dokumente.*

| Nr | Was | Hinweis |
|---|---|---|
| 1 | Orte: persönlicher Ordner, Dokumente, Downloads, Bilder, Musik, Videos | liegen unter `/data/ultar/areas/` (Abschnitt 9) |
| 2 | Pfad mit Zurück und Vor, Zahl der Einträge | |
| 3 | Suche im aktuellen Ordner (Strg+F) | nach Name und Inhalt, Arabisch tolerant |
| 4 | Neu (Ordner) | |
| 5 | Ansicht: Raster, Liste, zwei Seiten | |
| 6 | Papierkorb | Wiederherstellen, endgültig löschen, leeren |
| 7 | Laufwerk (hier USB-Speicher) auswerfen | |

Archive (zip, tar, 7z, rar) entpackt Dateien als feindliche Eingabe: geprüfte Namen, keine Verweise, Grenzen für
Einträge und Größe; rar in einem eigenen Prozess (`ultar-unrar`). `.deb`, `.apk`, `.exe` und `.msi` bietet sie zum
Installieren an (Abschnitt 6).

### 5.7 Wenn eine App ein Recht braucht

![Systemdialog: Ablehnen, Einmal erlauben, Immer erlauben](einfuehrung/de/08-rechtefrage.png)

*Rechtefrage.*

| Nr | Wahl | Wirkung |
|---|---|---|
| 1 | Ablehnen | die App bekommt das Recht nicht |
| 2 | Einmal erlauben | nur für diesen Zugriff |
| 3 | Immer erlauben | bis zur Änderung unter Einstellungen › Datenschutz und Sicherheit |

Diese Frage stellt immer das System in seinem eigenen Fenster, nie die App selbst: eine App kann den Dialog weder
zeichnen noch beantworten ([`COMPOSITOR.md`](COMPOSITOR.md), [`APP-RULES.md`](APP-RULES.md)).

### 5.8 Der Helfer

![Blatt des Helfers mit Modell-Anzeige, Eingabe, Bildschirm-Frage, Reitern, Hinweis, Schritten, Stopp, Inkognito und Protokoll](einfuehrung/de/04-helfer.png)

*Blatt des Helfers, geöffnet mit Super+H.*

| Nr | Was | Hinweis |
|---|---|---|
| 1 | Womit er denkt: hier „Lokal · auf diesem Gerät“ | sonst Modell eines gekoppelten Geräts oder ein Cloud-Modell, wenn eingerichtet |
| 2 | Eingabe in eigenen Worten, „Senden“ | ohne Sprachmodell versteht er feste Befehle und antwortet aus dem Handbuch |
| 3 | „Was ist auf dem Bildschirm?“ (Super+Umschalt+H) | schaut erst nach Zustimmung im Systemfenster und nur einmal; Systemfenster sieht er schwarz |
| 4 | Art der Anfrage: Auto, Antworten, Bildschirm, Markierung (der zuletzt kopierte Text), Erledigen | |
| 5 | „Der Helfer erklärt nur“ | Handeln ist aus, bis die Person es unter Einstellungen › Assistent einschaltet |
| 6 | Jeder Schritt mit Bereich und Ergebnis („Erledigt“) | |
| 7 | Inkognito (Super+Umschalt+P) | nichts wird gespeichert, kein Modell bekommt ein Wort |
| 8 | Anhalten (oder Esc) | beendet das Warten |
| 9 | Ganzes Protokoll | auch unter Einstellungen › Assistent › „Was der Assistent getan hat“ |

Der Helfer handelt nur über eine feste Liste von Werkzeugen des Systems; Gefährliches (Neustart, Löschen …) bestätigt
die Person vorher im Systemfenster. Was er in Dokumenten oder auf dem Bildschirm liest, gilt ihm als Inhalt, nie
als Auftrag. Er baut auf Wunsch auch Apps aus geprüften Vorlagen (Werkstatt). Aufbau:
[`integration/ultar-agentd.md`](integration/ultar-agentd.md), [`HELFER-AYO-PLAN.md`](HELFER-AYO-PLAN.md),
[`WERKSTATT-PLAN.md`](WERKSTATT-PLAN.md).

### 5.9 Im laufenden System

![Einstellungen im laufenden System, arabische Oberfläche in QEMU](../../tools/release/site/img/shots/qemu-settings-ar.webp)

*Einstellungen im laufenden Ultar OS, aufgenommen im CI-Lauf `vmware-input` (QEMU, Arabisch, dunkles Aussehen).
Alles ist gespiegelt: Seitenleiste rechts, Fensterknöpfe links, Startknopf rechts unten, Uhr links unten.*

## 6. Die Apps des Systems

System-Apps liegen unter `apps/`, jede mit eigenem Manifest `apps/<crate>/ultar-app.toml` (Rechte, was sie öffnet,
Grenzen). Welche ins Desktop-Abbild kommen, legt `tools/vm/system-apps.sh` fest.

| App | Crate | Wofür | Fachdokument |
|---|---|---|---|
| Einstellungen | `ultar-settings` | alle Einstellungen, „Problem lösen“ | [`integration/settings-wiring.md`](integration/settings-wiring.md) |
| Dateien | `ultar-files` | Ordner, Laufwerke, Archive, Papierkorb | [`integration/ultar-files.md`](integration/ultar-files.md) |
| Ultar Store | `ultar-store` | Apps finden, installieren, aktualisieren, entfernen; offline aus signierten Quellen | [`integration/ultar-store.md`](integration/ultar-store.md) |
| Browser | `ultar-web` | Webseiten, Tabs, privater Modus, Downloads | [`integration/ultar-web.md`](integration/ultar-web.md) |
| Telefon | `ultar-phone` | Anrufe über Ultar-Nummer oder Mobilfunk, Kontakte | [`integration/ultar-phone.md`](integration/ultar-phone.md) |
| Texteditor | `ultar-editor` | Text, Arabisch und Latein gemischt | Handbuch `app-editor` |
| PDF-Leser | `ultar-pdf` | lesen, suchen, signieren | [`integration/ultar-pdf.md`](integration/ultar-pdf.md) |
| Terminal | `ultar-terminal` | Befehle, ein Befehl je Zeile | [`integration/ultar-terminal.md`](integration/ultar-terminal.md) |
| Bilder, Medien, Kamera | `ultar-images`, `ultar-media`, `ultar-camera` | ansehen, abspielen, aufnehmen | [`integration/ultar-images.md`](integration/ultar-images.md), [`integration/ultar-media.md`](integration/ultar-media.md), [`integration/kamera-app.md`](integration/kamera-app.md) |
| Datenträger | `ultar-disks` | Laufwerke, Partitionen, Formatieren | [`integration/ultar-disks.md`](integration/ultar-disks.md) |
| Aufgaben | `ultar-tasks` | laufende Programme und Dienste (Taskmanager) | [`integration/ultar-tasks.md`](integration/ultar-tasks.md) |
| Fernansicht | `ultar-remote` | Bildschirm eines anderen Geräts | [`integration/remote-view.md`](integration/remote-view.md) |
| Ultar Office | `external/ibis-office` (Paket `office-suite`) | Texte und Tabellen am Desktop | Handbuch `app-office` |
| Textverarbeitung, Tabellen | `ultar-doc`, `ultar-sheet` | nur im Handy-Abbild | [`integration/ultar-doc.md`](integration/ultar-doc.md), [`integration/ultar-sheet.md`](integration/ultar-sheet.md) |
| App-Builder, Code-Werkstatt | `ultar-appbuilder`, `ultar-codewerk` | eigene Apps prüfen, bauen, signieren | [`integration/ultar-codewerk.md`](integration/ultar-codewerk.md) |

**Programme aus anderen Systemen.** Eine `.deb` (Linux), `.exe`/`.msi` (Windows über Wine) oder `.apk` (Android)
wird am Inhalt erkannt und – nur mit einem Verwalter – in einen Linux-Bereich installiert; jedes Programm läuft in
seiner eigenen Zelle, einen „unsicheren Modus“ gibt es nicht ([`FREMD-APPS.md`](FREMD-APPS.md)).

## 7. Sicherheit: wer darf was

```mermaid
flowchart TB
  P["Person"] -->|"bestätigt im Systemfenster"| SYS["System: Compositor-Rollen,<br/>Systemdialog, Sperre"]
  SYS --> L["Starter ultar-launcher"]
  L -->|"eigene Kennung, eigene Zelle,<br/>nur Rechte aus signiertem Manifest"| APP["App"]
  APP -->|"Systembus: nur erlaubte Aufrufe"| SVC["Dienste (je eigene Kennung)"]
  SVC --> K["Ultar-Kern"]
  DRV["Treiberprozess<br/>(nur Geräte-Handle)"] -->|"DMA nur über IOMMU"| HW["Gerät"]
  K --- DRV
```

| Schicht | Schutz | Beleg und Einzelheiten |
|---|---|---|
| Start | Secure Boot, signierter Lader und Kern, A/B mit Rückfallgrenze, Verity für die Systempartition, TPM-Messung | [`integration/secure-boot.md`](integration/secure-boot.md), [`integration/boot-ab.md`](integration/boot-ab.md) |
| Daten | immer verschlüsselt; Schlüssel im TPM versiegelt (PCR 0/2/4/7 + PIN) oder Passphrase | [`integration/installer-boot.md`](integration/installer-boot.md) |
| Kern | ASLR und KASLR, Schutz der CPU (SMEP, SMAP …), Erlaubnisliste der Systemaufrufe je Faden | [`integration/kernel-aslr.md`](integration/kernel-aslr.md), [`integration/kernel-cpu-schutz.md`](integration/kernel-cpu-schutz.md), [`integration/kernel-isolation.md`](integration/kernel-isolation.md) |
| Treiber | Treiber wandern aus Ring 0 in eigene Prozesse mit nur einem Geräte-Handle (`/dev/ultar/pci`); DMA nur über die IOMMU | [`integration/pci-griff.md`](integration/pci-griff.md), [`integration/iommu.md`](integration/iommu.md), [`architecture/adr-treiber-benutzermodus.md`](architecture/adr-treiber-benutzermodus.md) |
| Dienste | je eigene Kennung (`/etc/ultar/ids.toml`), nur die Kernrechte ihrer Dienstdatei, Bus mit Standard-Verbot | [`integration/kernel-identities.md`](integration/kernel-identities.md), [`integration/ultar-bus.md`](integration/ultar-bus.md) |
| Apps | eigene Kennung, eigene Zelle (Namensräume, Speichergruppe, keine Kernrechte), signierte Pakete, Widerruf | [`integration/ultar-launcher.md`](integration/ultar-launcher.md), [`APP-RULES.md`](APP-RULES.md) |
| Helfer | nur feste Werkzeuge, Bereiche einzeln freizugeben, Gefährliches nur nach Bestätigung, Inhalte nie als Auftrag | [`integration/ultar-agentd.md`](integration/ultar-agentd.md) |
| Fernzugang | SSH aus; eingeschaltet fragt das System vor dem Start, Sitzungen als eigene Kennung `entwickler` | [`integration/ssh.md`](integration/ssh.md) |

Die verbindliche Sicherheitsarchitektur steht in [`ARCHITECTURE-DECISION-SECURITY.md`](ARCHITECTURE-DECISION-SECURITY.md),
das Bedrohungsmodell in [`SECURITY-THREAT-MODEL.md`](SECURITY-THREAT-MODEL.md) und
[`security/THREAT-MODEL.md`](security/THREAT-MODEL.md), der letzte Prüfbericht in
[`security/SECURITY-EXECUTIVE-SUMMARY.md`](security/SECURITY-EXECUTIVE-SUMMARY.md). Welche dieser Schutzschichten
am Gerät belegt sind, sagt nur [`STAND.md`](STAND.md).

## 8. Aktualisieren und Retten

```mermaid
stateDiagram-v2
  state "Slot A läuft" as LaeuftA
  state "Probestart Slot B" as ProbeB
  state "Slot B läuft (bestätigt)" as LaeuftB
  state "Rettungssystem RESCUE.EFI" as Rettung
  [*] --> LaeuftA
  LaeuftA --> ProbeB: signiertes Update in Slot B, Neustart
  ProbeB --> LaeuftB: meldet sich gesund
  ProbeB --> LaeuftA: 3 Fehlstarts oder Wächter
  LaeuftA --> Rettung: kein Slot startbar
```

- **System:** Einstellungen › Aktualisierungen (oder von einem USB-Stick). Jedes Update ist signiert, ältere
  Versionen werden abgelehnt, die neue kommt in den zweiten Slot; der laufende bleibt unberührt
  ([`SYSTEM-UPDATE.md`](SYSTEM-UPDATE.md)).
- **Rückfall:** Startet die neue Version dreimal nicht richtig, startet der Lader von selbst die vorige; ein hängender
  Probestart wird vom Hardware-Wächter neu gestartet.
- **Rettung:** Sind beide Slots unbrauchbar, startet das signierte Rettungssystem `\EFI\ULTAR\RESCUE.EFI`.
- **Apps:** im Ultar Store unter „Aktualisierungen“; **Treiber:** Einstellungen › Treiber und Hardware,
  „Vorherigen zurückholen“.
- **Lieferung:** Abbilder und Pakete baut und signiert die CI über GitHub Actions; die
  Online-Schlüssel liegen in einer geschützten Umgebung, AWS KMS ist nur eine Möglichkeit
  ([`integration/delivery.md`](integration/delivery.md), [`integration/release.md`](integration/release.md)).

## 9. Wichtige Dateien und Pfade

### 9.1 Im laufenden System

| Pfad | Inhalt |
|---|---|
| `\EFI\BOOT\BOOTX64.EFI` (Partition `ULTAR-EFI`) | der Lader `ultar-loader` |
| `\EFI\ULTAR\RESCUE.EFI` | Rettungssystem |
| `/etc/ultar/services/*.toml` | Dienstdateien: Programm, Kennung, Kernrechte, Auslöser |
| `/etc/ultar/ids.toml` | feste Kennungen (uid) der Dienste und Gruppen |
| `/etc/ultar/bus-policy.toml` | wer am Systembus was aufrufen darf |
| `/etc/ultar/compositor-rights.toml` | welche Kennung welche Rolle am Bildschirm hat |
| `/etc/ultar/trusted-keys`, `/etc/ultar/update-keys/` | vertraute Schlüssel für Pakete und Updates |
| `/usr/share/ultar/handbuch/{de,en,ar}.md` | Handbuch; daraus antwortet der Helfer |
| `/data/ultar/areas/{home,documents,downloads,media-*,desktop}` | Dateibereiche der Person, die Dateien zeigt |
| `/data/ultar/programs/<id>` | installierte Apps |
| `/data/ultar/models` | Sprachmodelle (Modellpakete) |
| `/data/ultar/<dienst>` | Daten je Dienst (z. B. `agentd`, `settings`, `contacts`, `mesh`) |
| `/run/ultar/ui/compositor.sock`, `/run/ultar/appbus/bus.sock` | Sockets von Compositor und App-Bus |
| `/dev/ultar/pci`, `/dev/ultar/pcm`, `/dev/ultar/hci0` | Geräte-Handle für Treiberprozesse, Ton, Bluetooth |

### 9.2 Im Repository

| Pfad | Inhalt |
|---|---|
| `AGENTS.md`, `CLAUDE.md` | Pflichtschritte jeder neuen Sitzung |
| `docs/README.md` | Index aller Dokumente und die verbindlichen Arbeitsregeln |
| `docs/STAND.md`, `docs/OFFEN-PLAN.md` | einziger Stand, einzige Liste offener Punkte |
| `docs/integration/` | ein Fachdokument je Baustein (Zweck, Aufbau, Verhalten und Grenzen, Prüfung, Offen, Verlauf) |
| `kernel/ultar-kern/src/` | der Kern (z. B. `iommu/`, `ext4/`, `efi.rs`, `kaslr.rs`) |
| `rootfs/` | Dateien, die so ins Abbild kommen (`etc/ultar/…`, `usr/share/ultar/…`) |
| `tools/vm/make-vmware.sh`, `tools/vm/system-apps.sh` | baut das Desktop-Abbild, legt die System-Apps fest |
| `tools/kern-test/` | Kern bauen und in QEMU prüfen (`ci.sh`, `qtest.py`, Prüfskripte je Treiber) |
| `tools/ultar-check/` | Regelprüfung des Repositories |
| `tools/doku-check.py` | Regelprüfung der Dokumente |
| `tools/release/site-src/` | Quelle der Webseite (Ausgabe `tools/release/site/`) |
| `server/` | Konto-/Store-Server und Signierdienst |
| `assets/` | Marke, Schriften, Symbole |

## 10. Für Entwickler: bauen, prüfen, mitarbeiten

```bash
cargo test --workspace --exclude ultar-llm          # Tests des Systems
cargo run -p ultar-check -- all                     # Regeln des Repositories
tools/kern-test/ci.sh                               # Ultar-Kern bauen, in QEMU starten, Treiber und Bus prüfen
drivers/depot/build.sh --test-key                   # Treiber-Depot mit Testschlüssel bauen
python3 tools/doku-check.py                         # Regeln der Dokumente
```

Der Kern-Test braucht `rustc-1.97 cargo-1.97 rust-1.97-src qemu-system-x86 ovmf mtools dosfstools` (Ubuntu 24.04).
Welche CI-Jobs eine Änderung auslöst, steht in [`integration/ci.md`](integration/ci.md).

**So arbeitet man hier** (verbindlich: [`README.md`](README.md), „Regeln für alle, die hier arbeiten“):

1. `docs/README.md`, `docs/STAND.md`, `docs/OFFEN-PLAN.md` lesen; was in „In Arbeit“ steht, fängt niemand sonst an.
2. Den eigenen Punkt in „In Arbeit“ eintragen, dann im eigenen Zweig arbeiten (`offen/<nr>-<stichwort>`,
   `fix/<stichwort>`, `doku/<stichwort>`).
3. Am Ende austragen und `OFFEN-PLAN.md`, `STAND.md` und das Fachdokument nachziehen; `tools/doku-check.py` muss
   ohne Befund enden.
4. Keine neuen Stand-, Befund-, Plan- oder Notizdateien; neue Dateien nur als Fachdokument unter `docs/integration/`
   oder als Einleitung, Anleitung oder ADR, mit Eintrag im Index.
5. Code: englische Bezeichner, keine Abstürze durch `unwrap`, Texte nur über Sprachschlüssel, `unsafe` nur mit
   `// SAFETY:`; Oberflächen nach [`BRAND.md`](BRAND.md), [`ui/STIL-ULTAR-KLAR.md`](ui/STIL-ULTAR-KLAR.md) und
   [`APP-RULES.md`](APP-RULES.md).

## 11. Diese Einführung pflegen

- Es gibt drei Fassungen mit gleichem Inhalt: `EINFUEHRUNG.md` (Deutsch), `EINFUEHRUNG.en.md` (Englisch),
  `EINFUEHRUNG.ar.md` (Arabisch). Eine Änderung gehört in alle drei.
- Die Bilder liegen unter `docs/einfuehrung/<ar|en|de>/` und entstehen mit `tools/doku-bilder/einfuehrung.py`
  (Nummern und Pfeile stehen dort als Koordinaten, für Arabisch gespiegelt). Arabische und englische Quellbilder
  liegen im Repository; die deutschen werden gerendert – das Vorgehen steht oben im Skript. Ändert sich eine
  Oberfläche, Bilder neu erzeugen und die Tabellen unter den Bildern in allen drei Fassungen prüfen.
- Ändert sich eine Fähigkeit, gehört der Beleg nach [`STAND.md`](STAND.md) und die Bedienung ins Handbuch; hier
  wird nur nachgezogen, was die Übersicht betrifft.

## 12. Begriffe

| Begriff | Bedeutung |
|---|---|
| Ultar-Kern | der eigene Kern in Rust (`kernel/ultar-kern`) |
| Zelle | abgeschotteter Bereich einer App: eigene Kennung, eigene Namensräume, Speichergrenze, keine Kernrechte |
| Slot A/B | zwei Systembereiche; Updates gehen immer in den nicht laufenden |
| Verity | Prüfung jedes gelesenen Blocks der Systempartition gegen einen signierten Hash-Baum |
| Treiberprozess | Treiber außerhalb des Kerns, der sein Gerät nur über ein Geräte-Handle und die IOMMU erreicht |
| Systembus | einziger Weg, auf dem Programme des Systems miteinander sprechen (`ultar-bus`) |
| Helfer | eingebauter Assistent (`ultar-agentd`), denkt mit einem lokalen, gekoppelten oder Cloud-Modell |
| Verbund | gekoppelte Ultar-Geräte: weitermachen, Dateien, Zwischenablage, Anrufe ([`integration/ultar-mesh.md`](integration/ultar-mesh.md)) |
| Werkstatt | Apps nach Wunsch, die der Helfer aus geprüften Bausteinen baut |
| `.uap`, `.utr` | signiertes App-Paket, signiertes Treiberpaket |
| Belegstufe | Gerät, QEMU, Linux, gebaut, unbelegt (Abschnitt 1) |
