# Produktionsreife x86-64-Desktop: Aufgaben und Abnahme

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../README.md)

Stand: 24.12.2026 · geprüft gegen `main` (#230) und dem Zweig `offen/zug-abschluss-24-12` · Art: Stand · Gilt: ja

Zentrale Liste für den Auftrag PROD-1 (Inhaber, 23.12.2026): was bis zur Produktionsabnahme fehlt, wer daran arbeitet, womit es
abgenommen wird. Der Inhaber hat diese Datei zusätzlich zu `OFFEN-PLAN.md` verlangt; die Einzelheiten je Nummer stehen weiter **nur**
dort. Die Abnahme selbst steht in `PRODUCTION-ACCEPTANCE.md`.

## Umfang

Desktop auf dem Referenzgerät Beelink GTi15 Ultra (Intel Core Ultra 9 285H), 64 Bit. Nach der Entscheidung des Inhabers vom 21.12.2026
gehören Desktop-Alltag, Verbund, Helfer Ayo und Fremd-Apps zu Release 1. `OUT_OF_SCOPE` unten ist ein **Vorschlag** mit Grund; gültig wird
er mit der Bestätigung des Inhabers. Bis dahin sagt das Produkt diese Funktionen nicht zu.

## Hardware

| Name | Was es ist | Rolle |
|---|---|---|
| G1 | Beelink GTi15 Ultra, zwei NVMe: eine mit Ubuntu, eine mit Ultar | Abnahme |
| Server3 | **dasselbe Gerät wie G1**, unter Ubuntu gestartet (am 23.12.2026 geprüft: gleiche Netzkarten-Adresse wie im G1-Bericht, Ultar-Platte eingebaut) | Bau, Linux- und QEMU-Tests |
| Server1 | baugleicher Beelink unter Ubuntu, Prüfläufer der CI | Bau, Linux- und QEMU-Tests |

Folge: Server3 und G1 sind keine zwei unabhängigen Hardwarebelege, und beide können nicht gleichzeitig laufen. `TESTED_SERVER3` heißt hier
„auf der Hardware unter Linux“, `TESTED_G1` „unter Ultar am Gerät“. Eine zweite Hardwareplattform ist **nicht** belegt.

## Statuswerte

`OPEN` offen · `IN_PROGRESS` in Arbeit · `BLOCKED` wartet auf Inhaber · `IMPLEMENTED` gebaut, ungeprüft · `TESTED_LINUX`, `TESTED_QEMU`,
`TESTED_SERVER3`, `TESTED_G1` höchste belegte Stufe (nicht zwingend am heutigen Stand) · `VERIFIED` Abnahmekriterium erfüllt und
nachgeprüft · `ACCEPTED` vom Inhaber abgenommen · `OUT_OF_SCOPE` nicht im Umfang. Agenten: 0 Integration, 1 Kern, 2 Vertrauenskette,
3 Treiber, 4 Installer, 5 Apps, 6 Helfer, 7 CI und Lieferung.

## Produktionssperren

| ID | Nummern | Komponente | Beschreibung | Priorität | hängt ab von | Agent | Stand | Tests | Hardware | Abnahmekriterium | Nachweis | Status |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| PR-01 | 7.34a, B32, V-02 | Startkette | Wurzelschlüssel liegt online: wer den Update-Schlüssel hat, signiert auch Kern und Schlüsselwechsel | kritisch | Verity: Inhaber | 2 | Zeremonie am 23.12. durch den Inhaber, neue Offline-Wurzel im Lader und Kern; Geräte mit alter Wurzel brauchen Neuinstallation; Verity-Unterschlüssel gebaut, nicht eingeschaltet | `test-wurzel.sh`, `freigabe.sh wurzel` | – | echte Zeremonie, Prüfung meldet getrennte Schlüssel | `main` cc082070e | `TESTED_LINUX` |
| PR-02 | 7.32, 7.29, P5 | Update | Update, Neustart und Rückfall liefen bis 23.12. nie am Gerät | kritisch | PR-10, Freigabe G1 | 4 | am G1 zweimal bestanden (24.12., ohne und mit Secure Boot), je Update, Bestätigung, defektes Update mit Rückfall | `ab-test.sh`, Ablauf am Gerät | G1 | N→N+1, kaputtes Update, automatische Rückkehr, Daten gleich | G1 24.12., Laborabbild 9015, Secure Boot an | `TESTED_G1` |
| PR-03 | 7.32, 7.26 | TPM | Datenschlüssel im TPM nur mit nachgebildetem TPM belegt | hoch | Freigabe G1 | 2 | am G1 mit echtem TPM versiegelt und geöffnet, auch mit Secure Boot; Verweigerung nach geänderter Startkette am Gerät offen | `seal-e2e.sh`, Gerätelauf mit PIN | G1 | öffnet mit PIN, verweigert nach geänderter Startkette | G1 24.12., Laborabbild 9015, Secure Boot an | `TESTED_G1` |
| PR-04 | 7.32, V-04 | Secure Boot | mit Lieferschlüssel nur 0.9.8/0.9.9 belegt; P-03, P-07 offen | hoch | Freigabe G1 | 2 | ganzer Lebenszyklus mit Secure Boot und Prüfschlüssel; unsignierter und fremd signierter Lader abgewiesen (P-01, P-02) | `secureboot.sh`, Gegenprobe unsigniert | G1 | RC startet mit Secure Boot, Unsigniertes abgewiesen, Rotation geprüft | G1 24.12., Laborabbild 9015, Secure Boot an | `TESTED_G1` |
| PR-05 | 7.28, 7.29 | Stabilität | 20 grüne `main`-Läufe in Folge und 14 fehlerfreie Nächte | hoch | – | 7 | Zähler nach dem Umbau neu begonnen; am 23.12. grün: ein voller Zug, ein `main`-Lauf | `ci.yml`, `stabilitaet.yml` | – | Zähler erreicht 20 und 14 | Lauf 51325448289 | `IN_PROGRESS` |
| PR-06 | 7.27, 7.28 | Treiber | unstetes Tor `PLATTEN-TREIBER` (nvme-stuecke), nachts 4 von 5 | hoch | – | 3 | Ursache benannt und behoben (Phasenwort des NVMe-Abschlusses) | Schleife unter KVM | – | 30 Läufe ohne Fehler, Ursache benannt | 40 von 40, KVM 23.12. | `VERIFIED` |
| PR-07 | 7.28 | Ton | AC97: Lage sprang um fast einen Ring | hoch | – | 0 | behoben 23.12. (#219) | 60 Läufe mit und ohne | – | Nachtlauf mit Behebung grün | 60 von 60, vorher 2 rot | `TESTED_QEMU` |
| PR-08 | 7.34c | Dateisystem | Stromausfall zwischen Marke und Daten auf `/data` | hoch | – | 2 | Marke, Flush, Daten; ext4 über das Journal | Abbruch an jeder Schreibstelle | G1 (Kaltstart) | kein Sektor unlesbar, `e2fsck` sauber | `stromausfall.sh`: 60 Zustände, 0 unlesbar, 0 Befunde, KVM 23.12. | `TESTED_QEMU` |
| PR-09 | 7.33a | Netz | jeder Dienst darf nach außen | mittel | – | 2 | `netz` je Dienst, im Kern durchgesetzt | gesperrter Dienst, Kind erbt | – | Treiberdienste ohne Netz, Test grün | `zell-netz-e2e.sh`, QEMU 23.12. | `VERIFIED` |
| PR-10 | 7.29d | Installer | kein durchgehender Ablauf Installation bis Wiederherstellung auf einem Datenträger | hoch | – | 4 | alle zwölf Phasen am G1 zweimal bestanden | `lebenszyklus.sh` | G1 | alle 12 Schritte in QEMU und am G1 | G1 24.12., Laborabbild 9015, Secure Boot an; QEMU: `lebenszyklus.sh` | `VERIFIED` |
| PR-11 | 7.29d | Installer | Stromausfall und Schreibfehler während der Installation ungeprüft | hoch | PR-10 | 4 | Abbruch je Stelle, Schreibfehler, Absturz des Installers | Abbruch je Stelle, Schreibfehler | – | altes System heil oder Neuinstallation möglich | `installer-fehler.sh`, 40 Prüfungen, QEMU 23.12. | `VERIFIED` |
| PR-12 | 7.24, V-07 | Treiber | USB, Ton, WLAN, Startplatte ab Werk im Kern | mittel | PR-06, Freigabe G1 | 3 | Prozessbetrieb am G1 19./21.12. mit Schalter | `treiber-recovery.sh`, Gerätelauf | G1 | Prozessbetrieb als Vorgabe, Absturz und Neustart | `STAND.md` 1.1h, 1.1m | `TESTED_G1` |
| PR-13 | 7.31, 4.12 | Treiber | Intel-Grafik im Kern, kein Neustart nach Absturz | mittel | – | 3 | kein Neustart nach Absturz; Einschränkung noch nicht begründet festgelegt | – | G1 | Recovery oder begründete Einschränkung im Umfang | – | `OPEN` |
| PR-14 | 7.33b–f | Kern | Prüfsummen, hängende Verbindungen, `prctl`, Ports, Gerätefenster | mittel | – | 1 | alle fünf behoben, je mit Gegenprobe | `angriff-test.sh`, Host-Tests | – | alle fünf mit Gegenprobe | `angriff-test.sh`, QEMU 23.12. | `VERIFIED` |
| PR-15 | 3.26 | Kern | ohne Bildschirm keine Sitzung, alle Apps enden | mittel | – | 1 | Ersatzanzeige, Dienste und Sitzung laufen ohne Bildschirm | Start ohne Anzeige | G1 | Dienste und Fernzugriff laufen | `ohne-bildschirm.sh`, QEMU 23.12. | `TESTED_QEMU` |
| PR-16 | 7.32 | Stabilität | Dauerbetrieb: längster Gerätelauf rund 2 h | hoch | RC, Freigabe G1 | 0 | 30 min Dauerlast in QEMU und am G1 (Secure Boot an) ohne Abfluss; 72 h am G1 nach 10 h 52 min ohne Fehler abgebrochen (24.12.), neu zu fahren | 72 h mit Last, Speicher, fd, Neustarts | G1 | kein Abfluss, kein ungeplanter Neustart | `vorbereiten.py dauer`, G1 24.12.: 30 min | `IN_PROGRESS` |
| PR-17 | 11.18, 11.24 | Apps | für System-Apps ist Start und Fenster belegt, nicht die Funktion | hoch | – | 5 | Funktion, Rechte, Absturz geprüft; Kamera und Fernzugriff nur Leerzustand | `apps-funktion.sh` | G1 | jede Umfang-App mit Funktion, Rechten, Absturz geprüft | `apps-funktion.sh`, 80 Prüfungen, QEMU 23.12. | `TESTED_QEMU` |
| PR-18 | 5.11 | Helfer | App-Aktionen ohne Bus-Vertrag | mittel | – | 6 | PDF, Tabelle, Dokument bieten Handlungen an, Schreiben nur mit Ja | Tests am echten Broker | – | mindestens eine App vollständig, Schreiben mit Bestätigung | `helfer-e2e.sh`, QEMU 23.12. | `TESTED_QEMU` |
| PR-19 | 5, 7.30 | Helfer | Widerstand gegen eingeschleuste Anweisungen nur ohne echtes Modell geprüft | hoch | – | 6 | 84 Fälle ar/en/de mit Qwen3.6-35B: 13 Vorschläge, ohne Ja nichts geschehen; weitere Modelle offen | Prüfsatz ar/en/de mit echtem Modell | – | keine Handlung ohne Bestätigung, nichts nach außen | `injektion.sh`, Linux 23.12. | `TESTED_LINUX` |
| PR-20 | 7.34e | Lieferkette | Lieferung ohne SBOM und Herkunftsnachweis | hoch | – | 7 | SBOM, signierte Herkunft, Quelltextpaket, Prüfwerkzeug | Lieferprobe mit Wegwerfschlüssel | – | SBOM signiert beigelegt, Prüfwerkzeug | Lieferprobe mit Wegwerfschlüssel, Linux 23.12. | `TESTED_LINUX` |
| PR-21 | 7.34f, 13 | Lizenz | GPL-Quelltexte, AGPL-Office mit vier proprietär gekennzeichneten Teilen, fremde Firmware im Repository | kritisch | Inhaber | 7 | Projektlizenz steht in LICENSE (24.12.2026); AGPL verfolgt der Inhaber nicht weiter | `lieferkette.py`, `test-firmware.sh` | – | kein offener Verstoß bei Auslieferung | – | `BLOCKED` |
| PR-22 | B32, V-03, N-03 | Prozess | keine zweite Person, Verwalter dürfen den Schutz umgehen | hoch | Inhaber | 0 | „CI result“ ist Pflicht | – | – | `enforce_admins` an, Zweitprüfung | – | `BLOCKED` |
| PR-23 | B32, V-17 | Lieferkette | Signierrechner führt auch CI-Läufe aus | hoch | Inhaber | 7 | Runner am 24.12. vom Inhaber wieder freigegeben, Speicher auf rund 1,1 TB begrenzt; Risiko vom Inhaber bewusst angenommen (24.12.2026) | – | – | kein Prüflauf auf dem Signierrechner | – | `BLOCKED` |
| PR-24 | 7.29c | Release | Versions-Freigabe über den Tag-Weg einmal versucht, rot | hoch | PR-20 | 7 | schrittweise trocken gelaufen, vier Fehler behoben; kein Tag gesetzt | Trockenlauf | – | Lauf mit allen Artefakten grün | Linux 23.12. | `IN_PROGRESS` |
| PR-25 | 7.32 | Release | kein Release-Kandidat aus dem heutigen Stand; 0.9.9 enthält N-20 bis N-22 nicht | hoch | PR-05, PR-24 | 0 | – | voller Lauf auf dem RC | G1 | Abnahme genau auf den RC-Artefakten | – | `OPEN` |
| PR-26 | N-16 | Installer | Kennwort der Ferninstallation bleibt auf dem Stick | mittel | Freigabe G1 | 4 | im Code behoben (#209) | Gegenprobe am Gerät | G1 | Zeile nach dem Lesen überschrieben | – | `IMPLEMENTED` |
| PR-27 | N-23 | Dateisystem | Umgehung der Prüfsummen von `/data`; alte Installationen haben Kopf Fassung 1 | mittel | – | 2 | neue Installationen behoben | `crypt-data.sh` Teil 4 | – | Weg für Bestand festgelegt | QEMU 22.12. | `TESTED_QEMU` |
| PR-28 | 7.30d, B33 | Sicherheit | unabhängige Prüfung von außen | – | – | – | nicht Teil dieses Auftrags | – | – | – | – | `OUT_OF_SCOPE` |

## Alle offenen Punkte aus `OFFEN-PLAN.md`

Jede Nummer aus Abschnitt A genau einmal. Der Status dieser Tabelle ist aus den Spalten von
`OFFEN-PLAN.md` abgeleitet, nicht je Zeile neu geprüft; neu geprüft sind die Sperren oben. Test und Nachweis stehen dort in der Spalte „Beleg bisher“ und im Fachdokument. Abnahme, wenn
nicht anders genannt: Funktion mit Regressionstest auf der höchsten möglichen Stufe belegt; Zeilen mit Hardware G1 zusätzlich am Gerät
am Release-Kandidaten. „Sperre“ verweist auf die Tabelle oben.

| Nr | Komponente | Beschreibung | Priorität | Sperre | Agent | Hardware | Status |
|---|---|---|---|---|---|---|---|
| 1.1b | Grundlage | vmware-input-e2e Lauf usb-xga ist unstet | niedrig | – | 7 | – | `OPEN` |
| 1.2a | Grundlage | Hänger in der Geräteerkennung am Beelink | mittel | – | 5 | G1 | `IMPLEMENTED` |
| 1.2b | Grundlage | Am Gerät noch zu prüfen | niedrig | – | 5 | G1 | `IMPLEMENTED` |
| 1.3 | Grundlage | Kontakte | niedrig | – | 5 | G1 | `TESTED_LINUX` |
| 1.5 | Grundlage | Baukasten | niedrig | – | 5 | – | `OPEN` |
| 1.6 | Grundlage | Einstellungsdienst | mittel | – | 5 | G1 | `TESTED_QEMU` |
| 1.8 | Grundlage | Kontakte im Telefon | niedrig | – | 5 | G1 | `TESTED_QEMU` |
| 1.9 | Grundlage | Desktop-Hülle | niedrig | – | 5 | G1 | `OPEN` |
| 1.11 | Grundlage | CI: Code-Änderungen warten weiter auf die längsten Jobs | niedrig | – | 7 | – | `OPEN` |
| 2.1a | Store, Fremd-Apps | Paketsatz vom 04.12 | niedrig | – | 5 | – | `BLOCKED` |
| 2.1b | Store, Fremd-Apps | Hochgeladene ZIPs auf dem Server | niedrig | – | 5 | – | `BLOCKED` |
| 2.4 | Store, Fremd-Apps | Große Pakete | niedrig | – | 5 | G1 | `TESTED_LINUX` |
| 2.5c | Store, Fremd-Apps | Browser am PC wie auf der TV-Box | mittel | – | 5 | G1 | `TESTED_QEMU` |
| 2.6a | Store, Fremd-Apps | Store/Starter, am Code bestätigt | niedrig | – | 5 | – | `OPEN` |
| 2.6b | Store, Fremd-Apps | Am Gerät ungetestet | mittel | – | 5 | G1 | `IMPLEMENTED` |
| 2.7 | Store, Fremd-Apps | Starter, Rest | niedrig | – | 5 | – | `OPEN` |
| 2.13 | Store, Fremd-Apps | Store | niedrig | – | 5 | G1 | `TESTED_LINUX` |
| 2.14 | Store, Fremd-Apps | Store | niedrig | – | 5 | G1 | `TESTED_QEMU` |
| 2.15 | Store, Fremd-Apps | Update-Schlüssel liegt nicht in ultar-signd | niedrig | – | 2 | – | `BLOCKED` |
| 2.16 | Store, Fremd-Apps | Veröffentlichen | niedrig | – | 5 | – | `BLOCKED` |
| 2.19 | Store, Fremd-Apps | Fremd-Apps, Windows | niedrig | – | 5 | – | `OPEN` |
| 2.20 | Store, Fremd-Apps | Fremd-Apps | niedrig | – | 5 | – | `OPEN` |
| 2.10b | Store, Fremd-Apps | WPE-Host | niedrig | – | 5 | G1 | `TESTED_LINUX` |
| 2.21 | Store, Fremd-Apps | Lieferung über GitHub umstellen | niedrig | – | 5 | – | `BLOCKED` |
| 2.21a | Store, Fremd-Apps | Store ohne Laufzeit-Komponenten seit der Umstellung auf die GitHub-Lieferung | niedrig | – | 5 | G1 | `IMPLEMENTED` |
| 3.1 | Kern | Android | mittel | – | 1 | G1 | `OPEN` |
| 3.2 | Kern | Leichtschlaf für Apps | mittel | – | 1 | G1 | `OPEN` |
| 3.6 | Kern | Auslöser topic:/path:/timer | mittel | – | 1 | – | `OPEN` |
| 3.7b | Kern | S6 | mittel | – | 1 | – | `OPEN` |
| 3.7d | Kern | Nach S4 nicht gelaufen | mittel | – | 7 | – | `OPEN` |
| 3.8 | Kern | Fäden auf mehreren Kernen | mittel | – | 1 | G1 | `TESTED_QEMU` |
| 3.9 | Kern | Große Dateien | mittel | – | 1 | – | `OPEN` |
| 3.10 | Kern | Warten je Objekt | mittel | – | 1 | G1 | `OPEN` |
| 3.11 | Kern | Weck-IPI: Messung am Gerät | mittel | – | 1 | G1 | `TESTED_QEMU` |
| 3.12 | Kern | ext4: Messung am Gerät | mittel | – | 1 | G1 | `TESTED_QEMU` |
| 3.13 | Kern | symlink() in /tmp gibt außerhalb einer Zelle EPERM | mittel | – | 1 | G1 | `OPEN` |
| 3.16 | Kern | 32-Bit-Windows-Code | mittel | – | 1 | G1 | `OPEN` |
| 3.17 | Kern | AVX2-Bau von llama und whisper | mittel | – | 1 | G1 | `OPEN` |
| 3.18 | Kern | Zellen/Netz | mittel | – | 1 | – | `OPEN` |
| 3.20 | Kern | Geräteschnittstellen | mittel | – | 1 | – | `OPEN` |
| 3.21 | Kern | Wayland-Brücke — Zusatzfunktion, im Produkt nicht zusagen | – | – | 1 | – | `OUT_OF_SCOPE` |
| 3.22 | Kern | Android — Zusatzfunktion, im Produkt nicht zusagen | – | – | 1 | – | `OUT_OF_SCOPE` |
| 3.25 | Kern | Ferntest-Kern remote-test aus main schreibt am Gerät kein Selbsttest-Protokoll | mittel | – | 1 | – | `OPEN` |
| 3.26 | Kern | Start ohne angeschlossenen Bildschirm | siehe Sperre | PR-15 | 1 | G1 | `IN_PROGRESS` |
| 3.27 | Kern | Kern | mittel | – | 1 | G1 | `OPEN` |
| 3.28 | Kern | Kern | mittel | – | 1 | – | `OPEN` |
| 4.1a | Treiber | Mikrofon getrennt von der Ausgabe wählen | niedrig | – | 3 | G1 | `TESTED_LINUX` |
| 4.1c | Treiber | Ton im Kamera-Video | niedrig | – | 3 | G1 | `TESTED_LINUX` |
| 4.2a | Treiber | Bluetooth | niedrig | – | 3 | G1 | `TESTED_QEMU` |
| 4.2b | Treiber | ultar-btd wird im Leerlauf rund 125-mal je Sekunde geweckt | niedrig | – | 3 | G1 | `TESTED_LINUX` |
| 4.2c | Treiber | Ton über Bluetooth — zurückgestellt (Entscheidung des Inhabers) | – | – | 3 | – | `OUT_OF_SCOPE` |
| 4.3b | Treiber | WLAN: „4 von 48“ nachmessen | niedrig | – | 3 | G1 | `IMPLEMENTED` |
| 4.3c | Treiber | WLAN-Tempo | niedrig | – | 3 | G1 | `IMPLEMENTED` |
| 4.3d | Treiber | WLAN: gebündelte Rahmen | niedrig | – | 3 | G1 | `OPEN` |
| 4.3e | Treiber | WLAN: 802.11ax/be — nach Release 1, kein Kernablauf | – | – | 3 | G1 | `OUT_OF_SCOPE` |
| 4.3f | Treiber | WLAN: AP-Modus — nach Release 1, kein Kernablauf | – | – | 3 | G1 | `OUT_OF_SCOPE` |
| 4.3l | Treiber | WLAN: eingehende Verbindungen über wlan0 kommen nicht an | niedrig | – | 3 | G1 | `TESTED_QEMU` |
| 4.3m | Treiber | Kabel und WLAN zugleich | mittel | – | 3 | G1 | `TESTED_QEMU` |
| 4.4 | Treiber | Thunderbolt-Modus der Type-C-Ports in der Intel-Anzeige — keine Hardware vorhanden, Funktion im Produkt nicht zusagen | – | – | 3 | – | `OUT_OF_SCOPE` |
| 4.5a | Treiber | GPU-Kopie für den Compositor messen | niedrig | – | 3 | G1 | `IMPLEMENTED` |
| 4.5b | Treiber | iGPU am Modell-Dienst | niedrig | – | 3 | G1 | `IMPLEMENTED` |
| 4.5c | Treiber | NPU-Inferenz | niedrig | – | 3 | G1 | `IMPLEMENTED` |
| 4.6 | Treiber | virtio-gpu | niedrig | – | 3 | – | `OPEN` |
| 4.7b | Treiber | xHCI mit Unterbrechung | mittel | – | 3 | G1 | `TESTED_LINUX` |
| 4.7c | Treiber | AHCI mit Unterbrechung — keine Hardware vorhanden, Funktion im Produkt nicht zusagen | – | – | 3 | G1 | `OUT_OF_SCOPE` |
| 4.7d | Treiber | HDA mit Unterbrechung | niedrig | – | 3 | G1 | `TESTED_LINUX` |
| 4.8b | Treiber | SD-Karte lesen und schreiben — keine Hardware vorhanden, Funktion im Produkt nicht zusagen | – | – | 3 | – | `OUT_OF_SCOPE` |
| 4.8d | Treiber | NVMe-Schreibtest auf eigener Partition | niedrig | – | 3 | G1 | `IMPLEMENTED` |
| 4.10 | Treiber | USB4 U5/U6: PCI-Hotplug unter den Type-C-Root-Ports nach einem PCIe-Tunnel — nach Release 1, kein Kernablauf | – | – | 3 | G1 | `OUT_OF_SCOPE` |
| 4.11 | Treiber | USB-Netz — zurückgestellt (Entscheidung des Inhabers) | – | – | 3 | G1 | `OUT_OF_SCOPE` |
| 4.12 | Treiber | Intel-Anzeige | siehe Sperre | PR-13 | 3 | G1 | `IN_PROGRESS` |
| 4.13 | Treiber | Intel-GT | niedrig | – | 3 | G1 | `OPEN` |
| 4.15 | Treiber | Anzeige-Dienst — Zusatzfunktion, im Produkt nicht zusagen | – | – | 3 | – | `OUT_OF_SCOPE` |
| 4.16 | Treiber | Compositor | niedrig | – | 3 | G1 | `OPEN` |
| 4.18 | Treiber | Telefon, Modem-Weg — Handy-Weg, nicht Teil des x86-64-Desktops | – | – | 3 | G1 | `OUT_OF_SCOPE` |
| 4.19 | Treiber | Kamera im Anruf | niedrig | – | 3 | – | `OPEN` |
| 4.21 | Treiber | Firmware fehlt im Release-Abbild | mittel | – | 3 | – | `OPEN` |
| 4.22 | Treiber | Treiber für weitere Geräte | niedrig | – | 3 | – | `OPEN` |
| 5.1a | Helfer | Modell als Vorgabe | niedrig | – | 6 | G1 | `OPEN` |
| 5.1b | Helfer | Antwort Stück für Stück | niedrig | – | 6 | – | `OPEN` |
| 5.1c | Helfer | ultar-llm im Abbild | niedrig | – | 6 | G1 | `IMPLEMENTED` |
| 5.1d | Helfer | Bau für die Grafikeinheit | niedrig | – | 6 | G1 | `IMPLEMENTED` |
| 5.1e | Helfer | Nachdenken abschalten | niedrig | – | 6 | G1 | `IMPLEMENTED` |
| 5.1f | Helfer | /pkg beim Start | niedrig | – | 6 | G1 | `IMPLEMENTED` |
| 5.1g | Helfer | Eigener Rechenweg ultar-infer statt llama.cpp | niedrig | – | 6 | G1 | `TESTED_LINUX` |
| 5.2a | Helfer | Reiter „Bildschirm“ und „Markierung“. 23.12.2026 | niedrig | – | 6 | – | `OPEN` |
| 5.2b | Helfer | „Text scannen“. Vorhanden im Bildbetrachter | niedrig | – | 6 | G1 | `OPEN` |
| 5.3a | Helfer | P3 Gedächtnis und Aufgaben, Rest | niedrig | – | 6 | G1 | `OPEN` |
| 5.3b | Helfer | P5 Vorschläge und „Gewohnt“. Fehlt ganz — nach Release 1, kein Kernablauf | – | – | 6 | – | `OUT_OF_SCOPE` |
| 5.3c | Helfer | P6 Dateien und Netz — nach Release 1, kein Kernablauf | – | – | 6 | – | `OUT_OF_SCOPE` |
| 5.4 | Helfer | Gestalt der Karten, Handy-Blatt — Handy-Weg, nicht Teil des x86-64-Desktops | – | – | 6 | – | `OUT_OF_SCOPE` |
| 5.5a | Helfer | Werkzeuge für den Store | niedrig | – | 6 | – | `OPEN` |
| 5.5b | Helfer | updates, update_check, drivers am Gerät fragen | niedrig | – | 6 | G1 | `IMPLEMENTED` |
| 5.6 | Helfer | Sprachsteuerung | niedrig | – | 6 | G1 | `TESTED_LINUX` |
| 5.7 | Helfer | Texterkennung, Rest — Zusatzfunktion, im Produkt nicht zusagen | – | – | 6 | G1 | `OUT_OF_SCOPE` |
| 5.8 | Helfer | Cloud-Modell | niedrig | – | 6 | – | `BLOCKED` |
| 5.9 | Helfer | Helfer, Ultar Office | niedrig | – | 6 | G1 | `TESTED_LINUX` |
| 5.10 | Helfer | Helfer, Abläufe | niedrig | – | 6 | G1 | `TESTED_QEMU` |
| 5.11 | Helfer | Bus-Vertrag für App-Aktionen des Helfers fehlt | siehe Sperre | PR-18 | 6 | – | `IN_PROGRESS` |
| 5.12 | Helfer | Helfer-Werkzeug send_file | niedrig | – | 6 | G1 | `OPEN` |
| 5.13 | Helfer | Handbuch, Rest | niedrig | – | 6 | G1 | `TESTED_LINUX` |
| 5.14 | Helfer | Modellpakete bei der Ersteinrichtung | niedrig | – | 6 | – | `OPEN` |
| 5.14a | Helfer | Dienst ultar-modeld | niedrig | – | 6 | G1 | `TESTED_LINUX` |
| 5.14b | Helfer | Tafel „Helfer einrichten“. Seit 15.12. in Einstellungen › Assistent | niedrig | – | 6 | G1 | `TESTED_LINUX` |
| 5.14c | Helfer | Installer | niedrig | – | 6 | G1 | `TESTED_QEMU` |
| 5.14d | Helfer | Lieferung der Pakete | niedrig | – | 6 | – | `OPEN` |
| 5.15 | Helfer | Helfer als Agent, Rest | niedrig | – | 6 | – | `BLOCKED` |
| 5.16 | Helfer | Prüfmodus für eigene Anwendungen | niedrig | – | 6 | – | `BLOCKED` |
| 6.1a | Verbund | Speichern über den Starter am Gerät | niedrig | – | 5 | G1 | `TESTED_LINUX` |
| 6.1b | Verbund | Verweis-Prüfungen am Gerät nicht gelaufen | niedrig | – | 5 | G1 | `TESTED_LINUX` |
| 6.1c | Verbund | Starter und Verbund als echte Dienste zusammen | niedrig | – | 5 | zwei Geräte | `IMPLEMENTED` |
| 6.1d | Verbund | „Senden an ▸“: Rest | niedrig | – | 5 | – | `OPEN` |
| 6.2 | Verbund | Zwei echte Geräte | mittel | – | 5 | zwei Geräte | `TESTED_LINUX` |
| 6.3a | Verbund | Beglaubigung auf dem echten Server ausrollen | niedrig | – | 5 | – | `BLOCKED` |
| 6.3b | Verbund | Beglaubigung, Ablauf 90 Tage | niedrig | – | 5 | G1 | `OPEN` |
| 6.3c | Verbund | Relais-Zustand und Grund der Abweisung in den Einstellungen | niedrig | – | 5 | G1 | `TESTED_QEMU` |
| 6.3d | Verbund | Bindung am Gerätepaar belegen | niedrig | – | 5 | zwei Geräte | `TESTED_LINUX` |
| 6.3e | Verbund | ultar-verbund — v1, nicht ausgeliefert | – | – | 5 | – | `OUT_OF_SCOPE` |
| 6.4 | Verbund | „Dort weitermachen“. 23.12.2026 | niedrig | – | 5 | – | `OPEN` |
| 6.5a | Verbund | jobs am Gerät parallel | niedrig | – | 5 | G1 | `TESTED_QEMU` |
| 6.5b | Verbund | Verbund und Starter zusammen als echte Dienste für Rechenaufgaben | niedrig | – | 5 | zwei Geräte | `TESTED_LINUX` |
| 6.5c | Verbund | Im Abbild wird nichts verliehen | niedrig | – | 5 | – | `BLOCKED` |
| 6.6 | Verbund | Abbild ohne Verbund auf Kundenwunsch | niedrig | – | 5 | – | `BLOCKED` |
| 6.7 | Verbund | Fernansicht — nach Release 1, kein Kernablauf | – | – | 5 | G1 | `OUT_OF_SCOPE` |
| 6.8 | Verbund | Verbund-Anrufe — Zusatzfunktion, im Produkt nicht zusagen | – | – | 5 | G1 | `OUT_OF_SCOPE` |
| 6.10 | Verbund | Zwischenablage im Verbund | niedrig | – | 5 | G1 | `OPEN` |
| 6.12 | Verbund | Übergabe — Zusatzfunktion, im Produkt nicht zusagen | – | – | 5 | – | `OUT_OF_SCOPE` |
| 6.13 | Verbund | Kopplung über einen QR-Code | niedrig | – | 5 | G1 | `OPEN` |
| 7.1a | Sicherheit | Konsolen-Sperre am Gerät | mittel | – | 1 | G1 | `BLOCKED` |
| 7.3a | Sicherheit | Geprüfter Start auf dem Ultar-Kern | mittel | – | 2 | G1 | `BLOCKED` |
| 7.3d | Sicherheit | Zähler gegen ältere Fassungen liegt auf der Platte — nach Release 1, kein Kernablauf | – | – | 2 | – | `OUT_OF_SCOPE` |
| 7.4 | Sicherheit | Anruf-Bildschirm gegen den echten Anrufdienst | mittel | – | 1 | G1 | `OPEN` |
| 7.6a | Sicherheit | SSH-Schalter am Bus | mittel | – | 1 | – | `OPEN` |
| 7.7 | Sicherheit | Speicher-Gruppen | mittel | – | 1 | – | `OPEN` |
| 7.9 | Sicherheit | Konto-/Store-Server vor Produktion | mittel | – | 1 | – | `BLOCKED` |
| 7.10a | Sicherheit | „Immer“ für die Kamera zurücknehmen | mittel | – | 1 | – | `OPEN` |
| 7.10b | Sicherheit | Bildstrom der Kamera als Kopie je Leser | mittel | – | 1 | – | `OPEN` |
| 7.12 | Sicherheit | IOMMU-Domäne je Gerät | mittel | – | 3 | G1 | `TESTED_QEMU` |
| 7.13 | Sicherheit | Systemaufruf-Filter | mittel | – | 1 | G1 | `TESTED_QEMU` |
| 7.14 | Sicherheit | KPTI für betroffene CPUs | mittel | – | 1 | G1 | `TESTED_QEMU` |
| 7.15 | Sicherheit | Grenzen je Prozess | mittel | – | 1 | G1 | `TESTED_QEMU` |
| 7.16 | Sicherheit | Spekulation | mittel | – | 1 | G1 | `TESTED_QEMU` |
| 7.17 | Sicherheit | Gerätekennung | mittel | – | 2 | G1 | `OPEN` |
| 7.18 | Sicherheit | Treiber-Sicherheitsmodell | mittel | – | 3 | – | `OPEN` |
| 7.20 | Sicherheit | Stand 14.12 | mittel | – | 1 | G1 | `IMPLEMENTED` |
| 7.22 | Sicherheit | Sicherheit belegen | mittel | – | 7 | – | `OPEN` |
| 7.23 | Sicherheit | Befunde des Sicherheitsaudits SA-1 beheben | mittel | – | 2 | – | `OPEN` |
| 7.24 | Sicherheit | Treiber aus Ring 0 in Prozesse | siehe Sperre | PR-12 | 3 | – | `IN_PROGRESS` |
| 7.26 | Sicherheit | Boot und Update | siehe Sperre | PR-03 | 2 | – | `IN_PROGRESS` |
| 7.27 | Sicherheit | Recovery | siehe Sperre | PR-06 | 3 | – | `IN_PROGRESS` |
| 7.28 | Sicherheit | CI und Regression | siehe Sperre | PR-05, PR-06, PR-07 | 7 | – | `IN_PROGRESS` |
| 7.29 | Sicherheit | Release und Installation | siehe Sperre | PR-02, PR-05, PR-10, PR-11, PR-24 | 4 | – | `IN_PROGRESS` |
| 7.30 | Sicherheit | Sicherheitsnachweise und Dokumentation | siehe Sperre | PR-19, PR-28 | 2 | – | `IN_PROGRESS` |
| 7.31 | Sicherheit | Treiber-Recovery und Hardware-Vervollständigung | siehe Sperre | PR-13 | 3 | G1 | `TESTED_QEMU` |
| 7.32 | Sicherheit | Volle Geräteprüfung am Beelink G1 | siehe Sperre | PR-02, PR-03, PR-04, PR-16, PR-25 | 4 | G1 | `TESTED_QEMU` |
| 7.33 | Sicherheit | Netz und Dienste | siehe Sperre | PR-09, PR-14 | 1 | – | `IN_PROGRESS` |
| 7.34 | Sicherheit | Startkette, Daten und Lieferung | siehe Sperre | PR-01, PR-08, PR-20, PR-21 | 2 | – | `IN_PROGRESS` |
| 7.35 | Sicherheit | Befunde aus PROD-1 | mittel | – | 1 | – | `OPEN` |
| 8.1 | Netz, Ton | Hotspot — nach Release 1, kein Kernablauf | – | – | 1 | G1 | `OUT_OF_SCOPE` |
| 8.2a | Netz, Ton | Netz N3-Rest | niedrig | – | 1 | G1 | `OPEN` |
| 8.2b | Netz, Ton | Netz N4–N6: 23.12.2026 — nach Release 1, kein Kernablauf | – | – | 1 | – | `OUT_OF_SCOPE` |
| 8.2c | Netz, Ton | Ton T2–T6. T1 — nach Release 1, kein Kernablauf | – | – | 1 | – | `OUT_OF_SCOPE` |
| 8.3 | Netz, Ton | TCP-Durchsatz am Gerät nicht gemessen | niedrig | – | 1 | G1 | `TESTED_QEMU` |
| 8.4 | Netz, Ton | Tonserver | niedrig | – | 1 | G1 | `OPEN` |
| 8.5 | Netz, Ton | Netz, Rest 23.12.2026 — nach Release 1, kein Kernablauf | – | – | 1 | – | `OUT_OF_SCOPE` |
| 9.1 | Dateien | Nur der gemeinsame Lauf fehlt | mittel | – | 5 | G1 | `OPEN` |
| 9.2a | Dateien |  23.12.2026 | mittel | – | 5 | G1 | `OPEN` |
| 9.2b | Dateien | Vertrauenswürdiger Rahmen fehlt ganz | mittel | – | 5 | – | `OPEN` |
| 9.2d | Dateien | Store-Apps nicht umgestellt | niedrig | – | 5 | – | `OPEN` |
| 9.3 | Dateien | Explorer-Tafeln | niedrig | – | 5 | – | `OPEN` |
| 9.4 | Dateien | D2: Rest | niedrig | – | 5 | G1 | `OPEN` |
| 9.6a | Dateien | Interne Partitionen | niedrig | – | 5 | G1 | `OPEN` |
| 9.6b | Dateien | Netzlaufwerke — zurückgestellt (Entscheidung des Inhabers) | – | – | 5 | – | `OUT_OF_SCOPE` |
| 9.6d | Dateien | Auswahl aus fremden Apps | niedrig | – | 5 | – | `OPEN` |
| 9.7a | Dateien | images, media am Gerät starten | niedrig | – | 5 | G1 | `TESTED_LINUX` |
| 9.7b | Dateien | VP9, AV1, H.265 fehlen — Zusatzfunktion, im Produkt nicht zusagen | – | – | 5 | – | `OUT_OF_SCOPE` |
| 9.7c | Dateien | Untertitel — Zusatzfunktion, im Produkt nicht zusagen | – | – | 5 | – | `OUT_OF_SCOPE` |
| 9.7d | Dateien | Wiedergabeliste — Zusatzfunktion, im Produkt nicht zusagen | – | – | 5 | – | `OUT_OF_SCOPE` |
| 9.8a | Dateien | rar | niedrig | – | 5 | G1 | `OPEN` |
| 9.8b | Dateien | Herausziehen | niedrig | – | 5 | – | `OPEN` |
| 9.9a | Dateien | ATA Secure Erase / NVMe Sanitize fehlen — nach Release 1, kein Kernablauf | – | – | 5 | – | `OUT_OF_SCOPE` |
| 9.9b | Dateien | Verschlüsselung mit Schlüsselvernichtung fehlt — nach Release 1, kein Kernablauf | – | – | 5 | – | `OUT_OF_SCOPE` |
| 9.9c | Dateien | App disks | niedrig | – | 5 | – | `OPEN` |
| 9.9d | Dateien | Wechseldatenträger unter dem Ultar-Kern | niedrig | – | 5 | G1 | `TESTED_QEMU` |
| 9.10d | Dateien | Einhängen zur Laufzeit fehlt | niedrig | – | 5 | G1 | `OPEN` |
| 9.10e | Dateien | tools/kern-test/fremd-platten.sh | niedrig | – | 5 | – | `OPEN` |
| 9.11 | Dateien | Kamera-App — Zusatzfunktion, im Produkt nicht zusagen | – | – | 5 | – | `OUT_OF_SCOPE` |
| 9.12 | Dateien | Bildbetrachter — Zusatzfunktion, im Produkt nicht zusagen | – | – | 5 | – | `OUT_OF_SCOPE` |
| 9.13 | Dateien | Formatieren | niedrig | – | 5 | – | `OPEN` |
| 9.14 | Dateien | Büro-Apps | niedrig | – | 5 | G1 | `OPEN` |
| 9.15 | Dateien | Auswahl | niedrig | – | 5 | – | `OPEN` |
| 10.1 | Konto | Anmeldung mit dem KM-Kundenkonto | niedrig | – | 0 | – | `IMPLEMENTED` |
| 10.2 | Konto | Ausrollen | niedrig | – | 0 | – | `BLOCKED` |
| 10.3 | Konto | Preise für „Ultar VPN“, „Ultar Anrufe“, „Ultar Helfer-Schlüssel“ festlegen und Produkte … | niedrig | – | 0 | – | `BLOCKED` |
| 11.1 | Apps | Bearbeiter, Änderung von außen | niedrig | – | 5 | – | `OPEN` |
| 11.2 | Apps | Editor — Zusatzfunktion, im Produkt nicht zusagen | – | – | 5 | – | `OUT_OF_SCOPE` |
| 11.3 | Apps | PDF — Zusatzfunktion, im Produkt nicht zusagen | – | – | 5 | – | `OUT_OF_SCOPE` |
| 11.4 | Apps | Ultar Office | niedrig | – | 5 | – | `OPEN` |
| 11.8 | Apps | Browser — Zusatzfunktion, im Produkt nicht zusagen | – | – | 5 | – | `OUT_OF_SCOPE` |
| 11.11 | Apps | Telefon | niedrig | – | 5 | G1 | `TESTED_LINUX` |
| 11.12 | Apps | Einstellungen | mittel | – | 5 | – | `OPEN` |
| 11.13 | Apps | Werkstatt — Zusatzfunktion, im Produkt nicht zusagen | – | – | 5 | G1 | `OUT_OF_SCOPE` |
| 11.14 | Apps | Hülle | niedrig | – | 5 | – | `OPEN` |
| 11.15 | Apps | Handy-Hülle — Handy-Weg, nicht Teil des x86-64-Desktops | – | – | 5 | G1 | `OUT_OF_SCOPE` |
| 11.16 | Apps | Verbund — nach Release 1, kein Kernablauf | – | – | 5 | – | `OUT_OF_SCOPE` |
| 11.18 | Apps | Start aller Apps, Rest | siehe Sperre | PR-17 | 5 | – | `IN_PROGRESS` |
| 11.20 | Apps | Drucken — Zusatzfunktion, im Produkt nicht zusagen | – | – | 5 | G1 | `OUT_OF_SCOPE` |
| 11.21 | Apps | Werkstatt W3/W5 — Zusatzfunktion, im Produkt nicht zusagen | – | – | 5 | G1 | `OUT_OF_SCOPE` |
| 11.22 | Apps | Aufgaben | niedrig | – | 5 | G1 | `TESTED_QEMU` |
| 11.24 | Apps | Apps am Gerät wie ein Mensch | siehe Sperre | PR-17 | 5 | G1 | `IMPLEMENTED` |
| 11.23 | Apps | Fremdbausteine von GitHub — Zusatzfunktion, im Produkt nicht zusagen | – | – | 5 | – | `OUT_OF_SCOPE` |

## Zählung

| Status | Sperren | Offene Punkte |
|---|---|---|
| `OPEN` | 2 | 76 |
| `IN_PROGRESS` | 3 | 12 |
| `BLOCKED` | 3 | 16 |
| `IMPLEMENTED` | 1 | 19 |
| `TESTED_LINUX` | 3 | 22 |
| `TESTED_QEMU` | 6 | 24 |
| `TESTED_SERVER3` | 0 | 0 |
| `TESTED_G1` | 4 | 0 |
| `VERIFIED` | 5 | 0 |
| `ACCEPTED` | 0 | 0 |
| `OUT_OF_SCOPE` | 1 | 42 |
| **Summe** | **28** | **211** |
