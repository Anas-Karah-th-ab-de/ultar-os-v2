# Ultar OS v2 – was offen ist (die eine Liste)

Stand 02.12.2026 · `main` 7e5cba7 · KM Code Craft

Diese Datei ist die **einzige** Liste offener Punkte. Andere Dokumente beschreiben, wie etwas gebaut ist; was dort
noch „offen“ heißt, gilt nur, wenn es auch hier steht. Erledigtes steht nicht hier (Verlauf: `docs/STATUS.md`, Git).
Wer etwas abschließt, streicht die Zeile hier; wer etwas Neues offen lässt, trägt es hier ein.

Woher die Zeile stammt: **[C]** am 02.12. im Code nachgesehen · **[G]** am Gerät oder in der CI beobachtet ·
**[D]** aus dem genannten Fachdokument übernommen, am 02.12. nicht nachgeprüft.

Beim Abgleich am 02.12. als **erledigt gestrichen** (stand in alten Listen noch offen, ist im Code vorhanden):
TLB-Abgleich bei `mprotect`/`munmap`, `SCM_CREDENTIALS`, AHCI-Flush bei `fsync`, Hardware-Wachhund (TCO,
`wachhund.rs`), Updater im Dienst-Rahmen, Bus-Grenzen je Kennung, devd-Index-Nummer, `settings://`, BT-Tastaturen nach
Erzeuger, WLAN WPA3 / 802.11n / Wiederverbinden, HDA-Wiedergabe am Gerät, Kamera (UVC), Fernansicht
(`screend`), Anrufe/Ton/Benachrichtigungen zwischen Geräten, Zwischenablage im Verbund, Sprache des Helfers
(`voiced`), Cloud-Modell, alte Branches.

## 1. Vor Release 1 – sperrt oder ist halb fertig

| # | Was | Stand | Quelle |
|---|---|---|---|
| R-1 | **CI ganz grün** auf dem aktuellen `main` | bis SETTINGS grün (73 Prüfungen, `8829054`); SETTINGS-Test korrigiert (`201f5cf`), Lauf dazu und alles **nach** SETTINGS steht aus | G |
| R-2 | **Am Gerät prüfen** (server3, neues Abbild): Dienste wecken/schlafen (`ocrd`, `calendard`, `captured`, `llmcloud`), Kamera-App am Bildschirm, Texterkennung, Themenpaket wählen, Helfer-Blatt (Reiter, Esc, Inkognito), zwei Netze + Kabel ziehen, Ton-Ausgabe wechseln | gebaut, nur in Tests/QEMU gelaufen | G |
| R-3 | **Administrator-Einstellungen in der App**: Zeitfenster für Kinder, automatische Anmeldung, Gastkonto, SSH-Freigabe, Fernsteuerung sind in Einstellungen für jeden gesperrt – es fehlt „Administrator bestätigt im Systemdialog, dann setzen“ | fehlt | C |
| R-4 | **WLAN-Beitritt** schlägt in etwa 4 von 48 Versuchen fehl (in `netd`, vor dem Versuch im Kern); Ursache unbekannt | offen | G |
| R-5 | **Installationstest in VMware** durch den Inhaber (`UltarOS-v2-installer.zip`) | wartet auf den Inhaber | D `integration/vmware.md` |
| R-6 | **Schnitt für Release 1** bestätigen, dann Webseite und Veröffentlichung | Entscheidung des Inhabers | – |
| R-7 | Arabische Texte von einem Muttersprachler gegenlesen | nie geschehen | D |
| R-8 | Aufräumen der Testgeräte: Test-AP auf .8 (`/root/ap.sh stop`), server3: `/root/hw-sperre`, Testnetz in `netd` | offen | G |
| R-9 | **Vor Produktion**: Fernsteuerung einschränken und das `ferntest`-Merkmal entfernen (noch in 8 Dateien); Entwickler-Schalter `kern-schreiben`/`wlan-start` nur über die Entwickler-Einstellung | offen | C |
| R-10 | Zweige klären: `release/1.0`, `feat/android-kern`, `claude/agenten-plan` liegen neben `main` auf GitHub – was davon gilt, was wird gelöscht | Entscheidung des Inhabers | C |

## 2. Angefangen, nicht vollendet

### Oberfläche und Apps
| # | Was | Quelle |
|---|---|---|
| A-1 | **Texterkennung, Oberfläche**: „Text scannen“ in Kamera (Dokument) und Bildschirmfoto – auswählen, alles kopieren, als Tabelle kopieren, schnell maskieren; Textauswahl am Bildschirm wie Android; `ocr.read` für Apps; durchsuchbares PDF. Dienst und `capture.text` sind fertig | C |
| A-2 | **Kamera**: Video ohne Ton (hängt an T-1); QR-Code öffnen / WLAN beitreten; Kamera-Anzeige („Kamera läuft“) | C |
| A-3 | **Einstellungen**: Zeilen mit „wirkt noch nicht“ (Schlüssel geprüfter Seiten, die kein Dienst befolgt – `apps/ultar-settings/src/wired.rs`), u. a. Hintergrundbild, Energie-Zeiten, Fensterregeln/Arbeitsflächen, Benachrichtigungs-Zeitplan, Regionsformate, Datenschutz-Schalter (`integration/settings-wiring.md` §2); Einfügen von Dateien auf dem Schreibtisch; Verbund: Zeile „Empfangsordner“, verbleibende Versuche im Dialog | C / D |
| A-4 | **Themenpakete**: Paketart im Store, `mobile_nav`, Dichte, Radien/Schriften/Hintergrund, Sperrbildschirm | C |
| A-5 | **Helfer (Ayo)**: P2–P6 (Sicht-Reiter, Gedächtnis/Aufgaben, Vorschläge, Dateien/Web), Gestalt der Karten, Handy-Blatt; Antwort Stück für Stück; mit echtem kleinen Modell ungeprüft | D `HELFER-AYO-PLAN.md` |
| A-6 | **Android-Apps**: Laufzeit (ART) startet auf dem Ultar-Kern noch nicht – zwei Ursachen gefunden (Platz unter 2 GiB, JIT-Codebereich), Commit `414d980`; Anrufliste/SMS bleiben gesperrt | D `FREMD-APPS.md` |
| A-7 | **Windows-Programme**: `waitid` fehlt im Kern (Wine wartet auf Kinder) | D `integration/ultar-foreign.md` |
| A-8 | **Dateien-App**: `--select` („Im Ordner zeigen“ des Browsers) fehlt | C |
| A-9 | **Handy-Hülle**: Blätter „Weitergeben“/„Annehmen?“ mit Geste; Compositor ohne Wischgesten; auf keinem echten Handy gestartet | D `MOBILE.md` |
| A-10 | Büro-Apps und Browser melden dem Verbund nicht, was offen ist (kein „dort weitermachen“ mit Stelle) | D |
| A-11 | **Browser (Servo)**: Bündel unsigniert, Paketart `runtime` im Store ungeprüft, Start der Engine durch den Browser auf dem Kern ungeprüft; Medien (GStreamer) und CJK/Thai-Schriften fehlen; `getrusage` fehlt im Kern (ohne Folge) | D `integration/servo-*.md` |
| A-12 | Büro: kein Bus-Kanal für App-Aktionen; Cloud-Modell: Tafeln nicht freigegeben, Handy-Seite fehlt | D `integration/ultar-doc.md`, `ultar-llm-cloud.md` |

### System
| # | Was | Quelle |
|---|---|---|
| Y-1 | **Dienste bei Bedarf**: Auslöser `topic:`, `path:`, `timer:` (für `screend`, `mediad`, `mesh`, `updated`, `btd`, `volumed`); `sysdialog` bei Bedarf; Halter (`in_use`) in `mediad`, `foreign`, `netd`; **Leichtschlaf für Apps** (Zelle anhalten/fortsetzen, „Daten angekommen“ im Kern – Anruf eines Nachrichten-Programms im Schlaf); Bündel-Ansicht in `init.status`/Einstellungen | C `architecture/adr-wecken-und-ruhe.md` |
| Y-2 | **Kern liefert keine Aufwach-/Rechenzeit je Prozess** (`/proc/<pid>/status`, `stat`); `/proc/meminfo` zeigt den ganzen Rechner statt der Gruppe | G / C |
| Y-3 | **`busd` an der Grenze von 32 Gruppen** – kein weiterer Dienstbenutzer möglich, bis Bündel sich einen Sockel teilen | C |
| Y-4 | **Netz**: N3-Rest (getaktet, Limit, Roaming, Ratenmessung), N4–N6, **N7 Hotspot** (NAT, DHCP-Server, AP-Modus im iwl-Treiber) | D `integration/netz-ton-mehrfach.md` |
| Y-5 | **Ton**: T2–T6 | D ebd. |
| Y-6 | **Verbund**: Dateien im Abbild (B6: Bereiche der Person nur über den Starter erreichbar), Rechenaufgaben in einer Zelle (B7), Schlüssel an die Geräte-Identität binden (C4), Tafeln mittlere Größe/hoher Kontrast (C6), Dialog „weitermachen“ nach Tafel 7 (A5); gegen den echten Konto-Server und im echten Netz ungeprüft | D (Liste vom 25.11.) |
| Y-7 | **Kern-Altlast**: `install.rs`, `startseite.rs`, `shell.rs` stecken noch im Kern neben `apps/ultar-installer-ui` | C |
| Y-8 | **Alte Hülle `ultar-shell`**: greift direkt auf `/sys`/`/dev` zu (24 Dateien), unbenutzter Code markiert (`OFFEN-WARNUNGEN.md`); `ultar-wm` (Altpaket) mit TODO-Markern | C |
| Y-9 | **`ultar-sprache`** noch neben `ultar-i18n` (15 Stellen); deutsche Bezeichner (`ultar-verbund`, `ultar-zellen`, …) nicht umbenannt | C |
| Y-10 | Start: kein Zähler gegen ältere Fassung in einer EFI-Variable (K6); `stage0`: Signatur `verity.sig` wird am Gerät noch nicht geprüft (Marker im Code) | C |
| Y-11 | Kern, Rest Speichermangel: einige große Kern-Puffer ohne Rückweg; kein Prozessor-Anteil je Gruppe | D `integration/kernel-memory-groups.md` |

### Sicherheit
| # | Was | Quelle |
|---|---|---|
| S-1 | **R1 – Dienste ohne eigenen Benutzer**: 20 in `rootfs` (`net`, `seat`, `drivers`, `netzregeln`, `ril`, `modem`, `gnss`, `fingerabdruck`, `firstboot`, `compat-bind`, `llm-compat`, `updated`, `ui`, `verbund`; Verwalter `shell`, `entwickler`; Tests `selftest`, `tontest`, `webtest`, `wifitest`) + 5 in `editions`. Echt aufzuteilen: `net`, `seat`, `drivers`, `netzregeln`, `ril` | C |
| S-2 | Sicherheits-Fahrplan S3–S8: IOMMU-Domäne je Gerät, KPTI, Systemaufruf-Filter je Zelle, wirksames `prlimit`, Secure Boot je Gerät, TPM-Messung | D `ROADMAP-SECURITY.md` |
| S-3 | Anruf-Bildschirm: niemand vergibt die Rolle `ui.call-screen` (der Starter kann sie nicht erteilen) | C |
| S-4 | Einstellungsdienst: Bestätigung „alle“ nennt nicht die einzelne Änderung; Budget für App-Schlüssel; Bildschirm-Kennungen von der Meldereihenfolge abhängig. devd: widerrufener Schlüssel wirkt erst nach Neustart | D `review/OFFENE-BEFUNDE.md` |
| S-5 | Updater: nach fehlgeschlagener Gesundheitsprüfung startet niemand neu; ARM64-Bau braucht TLS ohne C-Bibliothek | D ebd. |

### Treiber und Hardware
| # | Was | Quelle |
|---|---|---|
| T-1 | **USB-Audio-Klasse** fehlt: USB-Mikrofone und zweite Tonkarte gehen nicht (nur HDA) | C / G |
| T-2 | **Bluetooth-Firmware** (Intel Secure Send + Reset) wird nicht geladen – BE200 bleibt ohne Funk | C |
| T-3 | **WLAN**: VHT/HE (derzeit 802.11n, 40 MHz, 300 Mbit/s), A-MPDU, AP-Modus; AX201 (ThinkPad) ungeprüft | C / G |
| T-4 | **NPU**: keine Inferenz belegt; iGPU: Anbindung an den Modell-Dienst | D `integration/intel-npu.md`, `intel-gt.md` |
| T-5 | **virtio-gpu** (VMware/QEMU laufen über den Firmware-Bildspeicher bzw. Bochs) | C |
| T-6 | E610: Verbindung mit Gegenstelle + Durchsatz; USB-Netz am echten Dongle (RNDIS in QEMU grün, CDC-ECM in der CI nur „TEILWEISE“); Vendor-Treiber (AX88179/RTL8153) | D / G |
| T-7 | Am Direktstart noch zu belegen: NVMe-Schreibtest, VT-d mit 2 Einheiten, SD mit Karte | D `LIVE-VOLLENDUNG.md` |
| T-8 | **USB4/Thunderbolt**: Test mit Dock oder USB4-Bildschirm (nur Host-Router belegt); Thunderbolt-Modus der Type-C-Ports in der Intel-Anzeige fehlt (ohne ihn kein Bild über DP-Tunnel); PCI-Neuscan nach PCIe-Tunnel; Lane-Bonding, TMU, Bandbreite, MSI-X statt Abfragen, Geräte-Freigabe | C (TBT-Modus) / D `integration/usb4.md` |
| T-9 | **Intel-Anzeige**: zweiter Bildschirm, Hotplug und „Projizieren“ (Super+P) am Gerät belegen; HDMI über 340 MHz (4K60), InfoFrames und Ton über HDMI/DP; stirbt der Compositor bei „Nur zweiter Bildschirm“, bleibt Bildschirm 0 dunkel; ThinkPad (Display 9) | D `integration/intel-display.md` |
| T-10 | **Xe**: GPU-Kopie für den Compositor ist gebaut, am Gerät ungeprüft (Zeit pro Bild, Grenzen von Fast-Copy); Video-Dekodierung (Media-GuC, VA-API) nicht begonnen | D `integration/intel-gt.md` |
| T-11 | Am Gerät prüfen: Energiesparen (S0ix), Lüfter-/Leistungssteuerung, Bildschirm über USB-C | D |

## 3. Nicht begonnen

| # | Was | Quelle |
|---|---|---|
| N-1 | ACPI-AML-Interpreter (Akku, Deckel, Tasten, Thermik, Lüfter) | C |
| N-2 | Energie: C-Zustände, Schlafen S3/s2idle, RAPL-Grenzen (HWP-Ansätze in `power.rs`) | C |
| N-3 | TPM 2.0 (auch: Verschlüsselung ohne Passwort) | C |
| N-4 | Touch und Touchpad über I2C (HID over I2C) | C |
| N-5 | Ladbare Kern-Module (`.uko`) – Treiber sind einkompiliert | C |
| N-6 | ARM64 ausführen (nur gebaut); A30-Abbild; ThinkPad erstmals starten | D |
| N-7 | Installer: Netzwerk im Medium; Startreihenfolge nach „Neu starten“ in VMware | D |
| N-8 | Stufe 4: NVIDIA, DisplayLink, Fingerabdruck | D `DRIVER-TARGETS.md` |

## 4. Entscheidungen des Inhabers

- Schnitt für Release 1 (R-6).
- R-3 (Administrator-Bestätigung in Einstellungen) noch in Release 1?
- Verbund: automatisches Vertrauen zwischen Geräten desselben Kontos (heute immer Code).
- Welcher USB-C-Netz-Dongle (bestimmt den Treiber).
- `docs/FREMD-APPS.md` §5 (offene Entscheidungen zu fremden Apps).

## Regeln

Clean Code, kleine Schritte; vor jedem Merge `ultar-check all` und die betroffenen Tests; gemeinsame Kern-Dateien
nicht parallel ändern; am Gerät nur mit angehaltenen Störern messen; nie auf dem VPS bauen; nichts als „geprüft“
melden, was nicht gelaufen ist.
