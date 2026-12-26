# Sicherheit

Stand: 25.12.2026 · Grundlage: `main` bca20d3b8 und PR #238 · Für: Sicherheitsverantwortliche, Prüfer, Käufer

**Kurz:** Ultar OS erlaubt im Grundzustand nichts und gibt Rechte einzeln frei. Die Schutzmechanismen sind im Emulator umfangreich
und am Referenzgerät teilweise belegt. Eine unabhängige Prüfung gab es bisher nicht. Niemand sollte daraus „100 % sicher“ ableiten.

## Schutzschichten

| Schicht | Schutz | Belegstufe |
|---|---|---|
| Start | Secure Boot mit eigenen Schlüsseln, signierter Lader und Kern, Systempartition blockweise geprüft (Verity), Messung ins TPM | Gerät (Prüfschlüssel, 24. und 25.12.2026) |
| Update | signiert, zweiter Slot, Probestart, automatischer Rückfall, ältere Fassungen abgelehnt | Gerät (Laborabbild, 24.12.2026) |
| Daten | `/data` immer verschlüsselt und mit Prüfsumme je Block; Schlüssel im TPM mit PIN oder über Passphrase | Gerät (25.12.2026); Abweisen veränderter Blöcke QEMU |
| Kern | ASLR, KASLR, W^X, SMEP/SMAP, KPTI bei Bedarf, Schutzseite unter jedem Stapel, Systemaufruf-Filter für jeden Dienst. In Programmen wirkte die Schutzseite unter Fadenstapeln bis zum 25.12.2026 nicht (N-150), und der Code kleiner Bibliotheken bleibt noch beschreibbar (N-163) | Gerät (`schutztest`, 25.12.2026) und QEMU |
| Geräte | jedes Gerät erreicht per DMA nur seinen eigenen Speicher (VT-d, AMD-Vi); ohne IOMMU bleiben DMA-Geräte gesperrt | Gerät (VT-d, 25.12.2026: 31 Bereiche, kein Verstoß), QEMU (AMD-Vi) |
| Anschlüsse nach außen | ein Gerät an USB4 bekommt PCIe erst nach einem Ja zu genau diesem Gerät | QEMU (25.12.2026); ein Dock fehlt |
| Dienste | eigene Benutzerkennung, nur erklärte Rechte, Netz je Dienst abschaltbar | QEMU |
| Apps | eigene Zelle und Kennung, Rechte aus signiertem Manifest, Nachfrage im Systemfenster, Dateien nur über das Auswahlfenster | QEMU (25.12.2026: 17 Angriffe aus einer Zelle, 16 abgewehrt; viele Prozesse starten darf sie bis zu ihrer Grenze) |
| Seiten im Browser | eine Seite aus dem Internet erreicht weder dieses Gerät noch das Heimnetz, auch wenn die Person dort eine Adresse geöffnet hat: Die hat ein eigenes Tor, das nur zu ihr führt | QEMU (25.12.2026), am Gerät offen |
| Personen | Dateien, App-Daten und Rechte je Person getrennt; ohne Anmeldung startet keine App. Eine eigene Verschlüsselung je Person gibt es nicht | Gerät (Trennung, 25.12.2026), QEMU |
| Mikrofon | läuft nur, solange jemand aufnimmt | QEMU (25.12.2026) |
| Wechsellaufwerke | auf Wunsch verschlüsselt (LUKS2); das Kennwort sieht keine App | QEMU (25.12.2026) |
| Netz | eingehend alles zu außer dem Verbund-Port, solange der Verbund an ist; ausgehend erlaubt, solange keine Regel sperrt; IPv6 ist aus | Gerät (Portscan, 21.12.2026) |
| VPN | WireGuard; ein voller Tunnel sperrt im Kern alles, was an ihm vorbei will, auch nach einem Absturz des Dienstes und schon ab dem Einschalten | QEMU (25.12.2026) |
| Helfer | feste Werkzeugliste, Gefährliches nur mit Bestätigung, Inhalte gelten nie als Auftrag | Linux (84 Fälle, ein Modell) |
| Fernzugang | SSH aus; eingeschaltet nur mit Schlüssel und eigener Kennung, jede Verbindung in einem Prozess ohne Kernrechte | Gerät; Prozess je Verbindung QEMU (24.12.2026) |

Rechte und Netz je Dienst: [referenz/DIENSTE.md](referenz/DIENSTE.md). Prüfbare Kriterien mit Tor: [referenz/NACHWEISE.md](referenz/NACHWEISE.md).

## Angreifer und was gegen sie steht

| Angreifer | Grenze | Restrisiko |
|---|---|---|
| Aus dem Netz | Brandmauer im Kern, keine offenen Ports im Grundzustand | Fehler im Netzstapel oder in Kerntreibern; WLAN-Firmware ungeprüft |
| Lokales Programm ohne Rechte | Kennungen, Rechte-Bits, Filter, Zellen | Kernfehler ohne unabhängige Durchsicht; schwere fand die eigene Prüfung noch am 24. und 25.12.2026 (N-25, N-26, N-58) |
| Kompromittierte App | Zelle und Bus-Regeln; Fenster mit bedientem Kennwortfeld sind in Aufnahmen schwarz | Kern und Starter ohne unabhängige Durchsicht; die eigene fand einen Weg aus der Zelle eingebauter Linux-Programme (N-82, behoben) |
| Kompromittierter Dienst | eigene Kennung, nur erklärte Rechte | Dienste mit `file_admin` oder `raw_device` |
| Kompromittierter Treiber | als Prozess: nur sein Gerät; im Kern: nur die DMA-Grenze | Intel-Grafik und weitere Treiber im Kern (V-07) |
| Präpariertes USB-, USB4- oder Speichergerät | eigener Speicherbereich je Controller (IOMMU), Ja der Person an USB4, Fristen und Grenzen beim Einrichten | Geräte am selben USB-Controller teilen sich seinen Speicherbereich; der USB-Treiber läuft ab Werk im Kern (V-07) |
| Präparierte Datei (Dokument, Archiv, Bild, Film, Kalender) | Leser ohne Kernrechte in der Zelle der App, Grenzen für Zeit und Speicher, 19 Fuzz-Ziele; Bilder und PDF in einem Prozess für sich ([Fremde Dateien](#fremde-dateien)) | bei Filmen und Büro-Dateien beendet ein Absturz die App; Bilder und Filme haben kein Fuzz-Ziel |
| Andere Person am selben Gerät | eigene Dateien, App-Daten und Erlaubnisse; ohne Anmeldung startet keine App | keine eigene Verschlüsselung je Person |
| Gefälschtes Update | Signatur, Rückfallgrenze | wer die Online-Schlüssel besitzt, gilt als Herausgeber (V-02) |
| Person am Gerät | Secure Boot, verschlüsselte Daten, Freigabe für Geräte an USB4 | ohne Firmware-Kennwort lässt sich Secure Boot abschalten (N-13) |
| Betrug in der Lieferkette | gepinnte Abhängigkeiten, Lizenz- und Meldungsprüfung, bitgleiche Abbilder | keine zweite Person, Verwalter umgehen den Schutz (V-03, N-03) |

**Ausnahme bei Signalen:** Ein Prozess ohne das Recht `kill_any` erreicht nur seine eigenen Kinder. In der Zelle eines Linux-, Windows- oder
Android-Programms erreichen sich dessen Prozesse derselben Kennung, wie unter Linux. Andere Zellen, das System und der erste Prozess der Zelle
(er gehört dem Starter) bleiben unerreichbar; nur der Starter schaltet das ein, bevor dort ein Programm läuft (E-12, `zelltest`, QEMU/KVM 25.12.2026).

**Vergleich mit Ubuntu** (QEMU/KVM, 25.12.2026, `tools/angriffstest/vergleich.sh`): Dasselbe Programm mit 17 Angriffen kommt als gewöhnliches
Programm der Person unter Ubuntu Server und Ubuntu Desktop 26.04 je achtmal durch, als Store-App unter Ultar OS nie. Formate mit eigener Sandbox
wie Snap oder Flatpak misst der Vergleich nicht.

**Nicht abgedeckt:** Angriffe auf Firmware und Management-Prozessor, Seitenkanäle außerhalb der bekannten Prozessorlücken, Schadcode
auf Servern Dritter, unaufmerksame Bestätigungen durch die Person.

## Fremde Dateien

Eine Datei, an der ihr Leser abstürzt oder endlos rechnet, soll nur sich selbst kosten. Deshalb startet sich das Programm noch einmal als
Leser ohne Rechte (`system/core/ultar-apart`): Er startet nichts, öffnet keine Datei, hat kein Netz, eine Zeitgrenze und höchstens drei
Viertel des Speichers, den das Programm hat. Lässt sich keiner starten, liest das Programm selbst („Bilder“ und PDF-Leser schreiben das ins
Protokoll).

| Fremde Datei | Wer sie so liest | Was ein Absturz kostet |
|---|---|---|
| Bilder, PDF | „Bilder“, „Dateien“, PDF-Leser ([apps.md](technik/apps.md)) | dieses Bild, diese Seite |
| Bild der Gegenseite im Videoanruf | Telefon (`picture.rs`); der Anrufdienst reicht es ungelesen weiter | dieses Bild; spätestens nach einer halben Sekunde ist das nächste dran |
| Bild in einer Word-Datei | Dokument (`picture.rs`) | im Fenster steht ein Rahmen mit seinem Namen, im Ausdruck fehlt es, in der Datei bleibt es |
| Kontobild | Einstellungen (`portrait.rs`) | „beschädigt“ an der Zeile, gesendet wird nichts |
| Bild einer Webseite in der Reader-Engine | Browser (`engine/reader/images.rs`) | dieses Bild |
| Foto oder Video im Ordner der Kamera | Kamera (`gallery.rs`) | seine Vorschau |
| Symbol eines Linux-, Windows- oder Android-Programms | Dienst `ultar-foreign` (`symbol.rs`) | das Symbol |
| Bild für „Text lesen“ | ohnehin ein eigener Dienst (`ultar-ocrd`) | die Antwort; nach zehn Abstürzen, jeder binnen zehn Sekunden nach seinem Start, bleibt er aus, bis das Gerät neu startet |
| Filme, Musik, Bilder der angeschlossenen Kamera; Word, Excel, Kalender, Archive außer RAR (mit Fuzz-Zielen) | noch die App selbst | die App |

Beleg: Linux, 25.12.2026 (a8b20294a, `cargo test` für `ultar-apart` und die genannten Programme außer `ultar-ocrd`: 1658 Prüfungen grün,
keine rot; je ein Leser, der am ersten Bild stirbt). Auf dem Ultar-Kern in QEMU, 25.12.2026 (`tools/kern-test/apps-funktion.sh`): Bilder,
PDF und die Galerie der Kamera, in der ein Foto liegt, das mehr Speicher braucht, als die App hat; die übrigen dort und alles am Gerät offen.

## Schlüssel

| Schlüssel | Liegt | Signiert |
|---|---|---|
| Wurzel der Startkette | offline beim Inhaber, seit der Zeremonie vom 23.12.2026 | Zertifikate für `boot-kernel` und `boot-rescue` |
| Secure Boot PK, KEK | offline beim Inhaber | Änderungen der Schlüssel auf Geräten |
| `boot-kernel`, `boot-rescue`, `sb-db` | Signierrechner | Startabbilder |
| `update` | Signierrechner | Update-Bündel und Verity-Datensätze |
| `store`, `system`, `os` | Signierrechner | Store-Pakete, System-Apps, Installationsmedien |

Die ausgelieferte Version 0.9.9 hängt noch an der alten Wurzel. Geräte mit alter Wurzel brauchen eine Neuinstallation.
Der Entwicklungsschlüssel `system/core/ultar-secure/keys/verity-dev.secret` liegt absichtlich offen im Repository; ausgelieferte Bauten vertrauen ihm nicht.

## Offene Befunde

Befundnummern sind fest. `V-` stammt aus dem Audit vom 13.12.2026, `N-` aus späteren Durchsichten.

| Befund | Stufe | Offen ist | Nummer im Plan |
|---|---|---|---|
| V-02 | hoch | Verity und Update tragen denselben Online-Schlüssel | 7.34 |
| V-03, N-03 | hoch (Prozess) | keine zweite Person, `enforce_admins` aus | B32 |
| V-17 | mittel (Prozess) | Signierrechner führt auch Prüfläufe aus; Risiko vom Inhaber am 24.12.2026 angenommen. Schutz der Signierumgebung nicht belegt | B32 |
| V-04 | hoch | Schlüsselwechsel in der Firmware, Lauf mit Lieferschlüssel | 7.32, B31 |
| V-05 | mittel | TPM muss nach geänderter Startkette verweigern – am Gerät ungeprüft | 7.32 |
| V-07 | mittel | Treiber im Kern; der Umzug je Klasse ist gebaut, am Gerät fehlt er | 7.24 |
| V-09 | mittel (Prozess) | 20 grüne Läufe und 14 grüne Nächte in Folge | 7.28 |
| V-06, V-14, V-15 | niedrig | in QEMU/KVM behoben (24.12.2026); Durchsicht durch eine zweite Person und Gerät fehlen | 7.23 |
| V-13 | niedrig | Retpoline im ausgelieferten Bau; Ablesen der Maßnahmen am Gerät | 7.16 |
| N-16 | mittel | Kennwortrest auf dem Installationsstick, Gegenprobe am Gerät | 7.32 |
| N-18, N-23 | mittel | Weg für Installationen mit altem Prüfsummenformat | 7.34 |
| N-46 | hoch | Auf dem Konto-Server gilt die Marke eines entfernten Geräts bis zu 30 Tage weiter; behoben im Code, nicht ausgerollt | 7.9 |
| N-148 | niedrig bis mittel | Ein Kennwort aus einer Prüfdatei steht in der Git-Geschichte; war es echt, muss der Inhaber es ändern | B37 |
| N-156 | niedrig bis mittel | Bluetooth lässt sich nicht ausschalten | in Arbeit |
| N-157 | hoch | Auf einer schon benutzten Platte nimmt die Datenpartition nach 32 768 Dateien und Ordnern nichts Neues mehr an | in Arbeit |
| N-158 | hoch | Der Wechsel der Person scheitert, wenn eine App einen Socket in ihren Daten hinterlassen hat, etwa Ultar Office | in Arbeit |
| N-159 | mittel | Der Kern sagt Programmen nicht, dass ein Laufwerk nur lesbar ist | 11.23 |
| N-160 | mittel | Der Helfer speichert einen Ablauf mit einer unbekannten Einstellung, der dann nichts tut | 5.10 |
| N-161 | niedrig | Lehnt Ultar Office eine Datei ab, erscheint neben dem Grund eine zweite, falsche Meldung | 11.4 |
| N-162 | mittel | Ein präpariertes Bild im Videoanruf beendet die ganze Telefonie | in Arbeit |
| N-163 | mittel | Der Code kleiner Bibliotheken ist in Programmen zugleich schreibbar und ausführbar | in Arbeit |

**Behoben, aber noch nicht ausgeliefert.** Die Arbeit vom 24. und 25.12.2026 fand 139 weitere Befunde (N-25 bis N-163), 37 davon stehen als hoch
im Register. 57 stammen aus drei gezielten Durchsichten des neuen Codes durch dieselbe KI, von der der meiste Code stammt; eine Prüfung von außen
ersetzt das nicht. Die schwersten:

- Jedes Programm konnte den Kern anhalten (N-25, N-26), und die Schutzseite unter dem Kernstapel wirkte im Systemaufruf nicht (N-27).
- Eingebaute Linux-Programme bekamen Dateien anderer Apps und Personen in ihre Zelle (N-82).
- „Schwärzen“ im PDF ließ Geschwärztes in der Datei (N-97).
- Die automatische Aktualisierung lief auf ausgelieferten Systemen nie (N-127), und ein unberührtes Gerät sperrte sich nicht (N-123).
- Ein Programm konnte Dateien anderer löschen, indem es im richtigen Augenblick einen Ordner gegen eine präparierte Datei tauschte (N-147).
- Daten aus geteilten Dateiabbildungen gingen verloren (N-32).

Offen ist N-148; in Arbeit sind N-156 bis N-163. N-46 ist behoben, aber nicht ausgerollt; N-52 ist hingenommen. Alle übrigen sind im Code
behoben und in QEMU oder unter Linux geprüft, für die meisten fehlt der Lauf am Gerät.

**Die ausgelieferte Version 0.9.9 enthält keine dieser Behebungen.** Mindestens 48 der Befunde ab N-57 stehen in ihr. Wer sie benutzt, stößt Updates
von Hand an, sperrt den Bildschirm selbst und steckt keine fremden USB-Geräte an.

**Angenommene Restrisiken** (Inhaber, 21.12.2026): V-11 zwei Meldungen zu Abhängigkeiten, N-04 Zufallsquelle von KASLR ohne RDRAND,
N-06 Verfügbarkeit bei verändertem Startmenü, N-13 kein Firmware-Kennwort am Referenzgerät. Für Kundengeräte ist N-13 neu zu entscheiden.
Vorläufig hingenommen (Arbeitssitzung, 25.12.2026, änderbar): N-52, zwei Abhängigkeiten, die niemand mehr betreut.

Behobene Befunde mit Nachweis: [archiv/security/VULNERABILITY-REGISTER.md](archiv/security/VULNERABILITY-REGISTER.md).

## Für eine unabhängige Prüfung

Empfohlener Umfang: Kern und Systemaufrufe, Geräte-Handle und Treiberprozesse, Lader und Update, Lieferweg und Signierdienst.

| Schritt | Befehl |
|---|---|
| Regeln und Tests | `cargo run -p ultar-check -- all`, `cargo test --workspace --exclude ultar-llm` |
| Kern im Emulator mit Angriffs- und Rechtetests | `tools/kern-test/ci.sh` |
| Fuzzing, 19 Ziele | `bash tools/fuzz/run.sh` |
| Jede `unsafe`-Stelle nach Risiko und wer sie gelesen hat (heute niemand außer dem Autor) | `python3 -I tools/ci/unsafe_liste.py liste` |
| Schlägt jedes Tor an, wenn der Fehler eingebaut wird? | `python3 tools/kern-test/gegenprobe.py --lauf` |
| Vergleich gleicher Angriffe mit Ubuntu | `tools/angriffstest/vergleich.sh` |

## Schwachstelle melden

Vertraulich an <info@code-craft.tech>, nicht als öffentliches Ticket. Bitte Version, Schritte und Wirkung nennen. Die maschinenlesbare
Fassung ist `https://ultar.code-craft.tech/.well-known/security.txt`; sie läuft am 30.06.2027 ab.
