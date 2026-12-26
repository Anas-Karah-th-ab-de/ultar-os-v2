# Entscheidungen

Stand: 26.12.2026 · Grundlage: `main` bca20d3b8 und PR #238 · Für: alle, die wissen wollen, warum etwas so gebaut ist

Neue Entscheidungen kommen oben in die passende Tabelle. Eine überholte Entscheidung bleibt stehen und nennt ihre Nachfolgerin.

## Technik

| Nr | Datum | Entscheidung | Grund | Folge und Preis |
|---|---|---|---|---|
| E-12 | 25.12.2026 | In der Zelle eines Linux-, Windows- oder Android-Programms dürfen seine Prozesse einander Signale schicken, wie unter Linux | Wine beendet und weckt so die Fäden von Windows-Programmen; ohne das konnte kein Windows-Programm ein anderes beenden, und Wines Server brach beim Beenden ab | Gilt nur in dieser Zelle und nur bei gleicher Kennung, nicht für den ersten Prozess der Zelle; einschalten kann es nur der Starter, bevor dort ein Programm läuft. Das Programm bekommt kein Recht. Für Store-Apps und Dienste bleibt es dabei: nur eigene Kinder. Entscheidung der Sitzung, vom Inhaber änderbar. [Kern](technik/kern.md) |
| E-11 | 25.12.2026 | Eine App legt in ihren eigenen Daten Verknüpfungen auf der Platte an, und nur sie folgt ihnen | Windows-Programme und Browser brauchen sie; ein Dienst darf nie einer Spur folgen, die eine App gelegt hat | für jeden anderen endet der Pfad dort mit `EACCES`. Entscheidung der Sitzung, vom Inhaber änderbar. [Mehr](archiv/integration/zell-chown.md) |
| E-10 | 25.12.2026 | Ein Fenster, um das gerade niemand gebeten hat, geht hinter dem benutzten auf | niemand soll in ein Fenster tippen, das von selbst kam | wer im Auftrag der Person startet, muss das Zeichen mitgeben; die Leiste zeigt wartende Fenster. Entscheidung der Sitzung, vom Inhaber änderbar. [Mehr](archiv/integration/ultar-compositor.md) |
| E-09 | 24.12.2026 | Den Schlüssel eines Herausgebers wechselt nur eine Übergabe, die der alte Schlüssel unterschrieben hat | eine fremde App soll nie als Update einer anderen gelten | geht der alte Schlüssel verloren, ist es eine andere App. Entscheidung der Sitzung, vom Inhaber änderbar |
| E-01 | 30.11.2026 | Hybrid-Kern mit einzelnen Rechten statt Neubau als Mikrokern | Linux-Programme sollen laufen, der privilegierte Teil soll trotzdem schrumpfen | Treiber ziehen einzeln aus dem Kern; bis dahin bleiben große Teile privilegiert. [Mehr](archiv/ARCHITECTURE-DECISION-SECURITY.md) |
| E-02 | 13.12.2026 | Treiber als eigene Prozesse hinter der IOMMU | ein Treiberfehler soll nicht das System übernehmen | Neustart möglich; Startplatte und Intel-Grafik zuletzt. [Mehr](archiv/architecture/adr-treiber-benutzermodus.md) |
| E-03 | 05.12.2026 | Warten je Objekt statt eines Zählers für das ganze System | Kerne waren im Leerlauf zu 86 % beschäftigt | Leerlauf am Gerät rund 97 %; jede Quelle muss ihre Änderung melden. [Mehr](archiv/architecture/adr-warten-je-objekt.md) |
| E-04 | 02.12.2026 | Dienste starten durch Aufruf und enden nach Ruhe | nichts bereithalten, was niemand braucht | Dienste müssen ihren Zustand sichern. [Mehr](archiv/architecture/adr-wecken-und-ruhe.md) |
| E-05 | 13.12.2026 | Sprachmodelle nur als signierte Pakete ohne Programme | Modelle aus fremden Quellen sind sonst ungeprüft | eigener Lieferweg nötig. [Mehr](archiv/architecture/adr-modellpakete.md) |
| E-06 | 05.12.2026 | Installer und Konsole aus dem Kern entfernt | weniger privilegierter Code | Prüfungen brauchen einen eigenen Testkern. [Mehr](archiv/architecture/kern-altlast-3.7.md) |
| E-07 | 21.12.2026 | `/data` mit Prüfsumme je Block | Verschlüsselung allein erkennt Veränderungen nicht | 5,9 % Platz; alte Installationen brauchen einen Umstieg |
| E-08 | 21.12.2026 | WPE WebKit als einzige Browser-Engine, Servo aufgegeben | nur eine Engine pflegen | große Fremdkomponente |

## Produkt

| Nr | Datum | Entscheidung |
|---|---|---|
| P-07 | 25.12.2026 | 146 von 150 Tafeln der Welle 4 sind freigegeben, 144 davon stehen in `design/boards`. Offen sind 13 (`design/entwuerfe`): `CompactCameraText` soll sich ändern, `BackupSetup` und `TasksPerformance` haben sich nach der Freigabe geändert, `ExplorerLocked`, `HelperGlow` und `SheetBeyond` sind ohne Urteil, und sieben des Browsers sind neu (drei zu Zertifikaten, vier zum schmalen Fenster) |
| P-01 | 21.12.2026 | Release 1 umfasst Desktop-Alltag, Verbund, Helfer und Programme anderer Systeme |
| P-02 | 20.12.2026 | Release 1 heißt 0.9.9, nicht 1.0.0 |
| P-03 | 20.12.2026 | Zielgruppen sind Behörden, Unternehmen, Entwickler und Betreiber lokaler KI; das Handy gehört nicht zur Positionierung |
| P-04 | 14.12.2026 | Das Galaxy A30 wird nicht weiter unterstützt |
| P-05 | 21.12.2026 | Netzlaufwerke und Ton über Bluetooth sind zurückgestellt |
| P-06 | 24.12.2026 | Eigene geschlossene Lizenz für das Projekt; die AGPL-Frage bei Ultar Office wird nicht weiter verfolgt |

## Lieferung

| Nr | Datum | Entscheidung |
|---|---|---|
| L-01 | 12.12.2026 | Geliefert wird nur über GitHub in ein privates Repository; das Portal reicht durch |
| L-02 | 15.12.2026 | Signiert wird auf einem eigenen Rechner, nicht auf GitHub |
| L-03 | 23.12.2026 | Eigene Offline-Wurzel für die Startkette; Geräte mit alter Wurzel werden neu installiert |
| L-04 | 24.12.2026 | Alle früheren Dokumente liegen im Archiv; gepflegt wird nur noch der schlanke Satz unter `docs/` |

## Arbeitssitzung, änderbar

Am 23. und 24.12.2026 hat der Inhaber der Arbeitssitzung Entscheidungen übertragen, damit die Arbeit nicht wartet. Gewählt ist jeweils die
sichere Auslegung, die sich zurücknehmen lässt. **Jede Zeile kann er ändern**, auch E-09 bis E-12 in der Tabelle „Technik“. Alle stammen vom 24.
und 25.12.2026; „Punkt“ ist die Nummer im [Plan](OFFEN-PLAN.md).

### Ab Werk aus

| Nr | Punkt | Was aus bleibt | Bis wann oder warum |
|---|---|---|---|
| A-01 | 3.18 | IPv6 | bis es am Gerät an einem Anschluss mit IPv6 gelaufen ist; am 25.12.2026 ließ es sich dort nur ein- und ausschalten |
| A-02 | 4.3f, 8.1 | eigenes WLAN für „Internet teilen“ | bis die echte Karte es einmal gesendet hat: am 25.12.2026 geschehen, mit einem Gast. Ob es jetzt ab Werk angeht, ist noch zu entscheiden |
| A-03 | 4.7b | USB meldet sich selbst, statt abgefragt zu werden | bis ein zweiter Gerätelauf keine verpasste Meldung zählt |
| A-04 | 3.2 | Schlafzustand des Rechners (S3, S0ix); Schlaf von Apps ohne Fenster | den ersten kann der Kern nicht; der zweite spart am Referenzgerät nur 0,1 von 16 Watt |
| A-05 | 6.5c | Rechenleistung an andere Geräte verleihen | – |
| A-06 | 7.24 | Treiber als eigener Prozess: Vorgabe wird eine Klasse erst nach ihrem Gerätelauf, zuerst WLAN, dann Ton | bis die Klasse 24 Stunden am Gerät in Gebrauch war |
| A-41 | 4.5a, 4.12 | Bildkopie durch die Grafikeinheit und Ton über den Bildschirm | bis beides am Gerät belegt ist; am 26.12.2026 scheiterte es dort, die Ursachen sind behoben |

### Erst nach 1.0

| Nr | Punkt | Was | Grund |
|---|---|---|---|
| A-07 | 4.3n | Senden mit 802.11ax | die Befehle der Karte dafür sind nicht aufgezeichnet, geratene lassen ihre Firmware abstürzen |
| A-08 | 4.12, 4.13 | Mauszeiger als eigene Bildebene, Intel-Grafik bis 2020, Videodekodierung in der Grafikeinheit | – |
| A-09 | 4.22 | Realtek mit 2,5 und 5 Gbit/s, IDE mit DMA | – |
| A-10 | 4.2c | Ton über Bluetooth; bis dahin zeigt Ultar „kein Ton“ an | siehe P-05 |
| A-11 | 9.6b | Netzlaufwerke, zuerst SFTP | dieser Teil ist im System schon da; siehe P-05 |
| A-12 | 9.7b, 9.12 | AV1 und AVIF. VP9, H.265 und HEIC kommen gar nicht | H.265 bräuchte eine Patentlizenz (Frage B8) |

### Sicherheit

| Nr | Punkt | Entscheidung | Grund oder Folge |
|---|---|---|---|
| A-13 | 8.5 | Ein voller VPN-Tunnel sperrt immer; einen Schalter „ohne Sperre“ gibt es nicht | wer etwas daran vorbei braucht, nimmt einen Teiltunnel |
| A-14 | 7.3a | Der geprüfte Start der Systempartition bleibt Pflicht | – |
| A-15 | 5.5a, 5.15 | Der Helfer bekommt in der ersten Fassung keine weiteren Rechte und installiert nichts; er öffnet die Seite im Store | installieren tut immer die Person |
| A-16 | 2.7 | Schlüsselwechsel eines Herausgebers | steht oben als E-09 |
| A-17 | 9.2d | Eine App mit sichtbarem Fenster darf nach einer Datei fragen, wenn ihr Manifest es anmeldet | sie bekommt nur die gewählte, der Rahmen nennt die App |
| A-18 | 2.19 | Verknüpfungen in den eigenen Daten einer App | steht oben als E-11 |
| A-19 | 9.9a, 9.9b | Ganze Platten löscht nur ein Verwalter nach dem Systemdialog, nie die Startplatte oder eine mit `/data`. Verschlüsselte Sticks sind LUKS2 | Linux kann sie öffnen, Windows und macOS nicht |
| A-20 | 11.20 | Gedruckt wird verschlüsselt mit dem gemerkten Schlüssel des Druckers; ändert er sich, wird gefragt | unverschlüsselt nur, wenn der Drucker nichts anderes kann, mit Hinweis |
| A-21 | 11.3 | Für Unterschriften ist kein Anbieter von Zeitstempeln voreingestellt; jede Person trägt ihren ein. Eine Adresse mit `http://` geht, mit Hinweis | viele Anbieter haben keine andere |
| A-22 | 7.17 | USB, SD-Karten und virtuelle Platten zählen nicht zur Gerätekennung | sie wandern von Gerät zu Gerät |
| A-23 | 9.7d | Eine Wiedergabeliste reicht nie über ihren Ordner hinaus | – |
| A-24 | – | `chrono` und `chrono-tz` bleiben, obwohl niemand sie mehr betreut | keine Lücke bekannt, keine neuere Fassung (Befund N-52) |
| A-35 | 2.19 | Signale in der Zelle fremder Programme | steht oben als E-12 |
| A-36 | 11.13 | Der Schlüssel eines selbst gebauten Pakets gilt nur für dieses eine Paket. Es heißt `local.*`, und ein Verwalter bestätigt den Einbau | danach vertraut ihm niemand mehr |
| A-37 | 11.13 | Store-Apps anderer Herausgeber bekommen die Kamera nicht; eine auf diesem Gerät gebaute App (`local.*`) darf danach fragen | das System fragt die Person und nennt die App „auf diesem Gerät gebaut“ |
| A-38 | 11.23 | Die Datensicherung ist eine eigene App, verschlüsselt immer und schreibt nur auf Laufwerke. Gesichert werden Dateien, nicht App-Daten, Programme und Einstellungen | so sieht sie nur die Dateien der Person, die vorn ist; Netzfreigabe und Konto fehlen als Ziel |
| A-39 | 2.10b | „Immer erlauben“ für eine Adresse im Heimnetz gilt für die Adresse, nicht für das Netz. Ein selbst ausgestelltes Zertifikat gilt nur, wo die IP-Adresse selbst steht | in einem fremden WLAN öffnet sich dieselbe Adresse, wenn man sie eintippt, ohne neue Frage |

### Bedienung und Umfang

| Nr | Punkt | Entscheidung | Grund oder Folge |
|---|---|---|---|
| A-25 | 1.6 | Angemeldet ist immer eine Person; gewechselt wird, nebeneinander geht nicht | so lassen sich Dateien und App-Daten trennen; beim Wechsel enden die Apps. [Mehr](archiv/architecture/adr-personen.md) |
| A-26 | 2.19, 2.20 | Fenster ohne Zeichen der Person | steht oben als E-10 |
| A-27 | 1.5 | Sprachausgabe mit `espeak-ng` (GPL) als eigenem Programm, nicht eingebunden; farbige Emoji aus Noto Color Emoji | – |
| A-28 | 3.22 | Android verlangt 4 GiB Speicher; darunter bekommt eine App wenig Platz, und Ultar sagt es | – |
| A-29 | 8.2c | Ton je App und Kommunikationsgerät sind gebaut, die Stufen T3 bis T6 gestrichen | sie waren nirgends beschrieben |
| A-30 | 4.8d | Kein eigener Schreibtest für die SSD | das Schreiben über das Dateisystem ist am Gerät belegt |
| A-31 | 6.12 | Die gebauten Maße der Gerätekarten gelten | die Tafeln folgen ihnen (Frage B21) |
| A-40 | – | Baut eine App ihre Seite von selbst neu, wartet sie damit, solange die Person etwas hält, höchstens 5 s je Druck. Nach einer Systemfrage und in einer nachgerückten Zeile zählt 500 ms lang kein Klick | ein Doppelklick beantwortet nur eine Frage und trifft nur eine Sache (N-131, N-149) |

### Arbeitsweise

| Nr | Punkt | Entscheidung |
|---|---|---|
| A-32 | – | Fehlende Tafeln werden nach dem Designsystem entworfen und gebaut (`design/entwuerfe`); freigeben kann sie nur der Inhaber (P-07) |
| A-33 | 9.14 | Prüfdateien für Office-Formate kommen aus Apache POI |
| A-34 | – | Ein rotes Tor wird nicht zusammengeführt, und eine Prüfung wird nicht gelockert, damit sie grün wird |

## Eine Entscheidung eintragen

Nummer fortlaufend je Tabelle (E Technik, P Produkt, L Lieferung, A Arbeitssitzung), ein Satz je Spalte, Nachteile nennen. Bestätigt der
Inhaber eine Zeile mit A, bekommt sie eine Nummer in der passenden Tabelle. Braucht sie mehr als eine Zeile, kommt die Begründung in das passende
Dokument unter `technik/` und die Zeile verweist darauf.
