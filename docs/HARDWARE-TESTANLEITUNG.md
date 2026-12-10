# Hardware-Prüfung Ultar OS 0.9.5 – Anleitung und Checkliste

Stand: 10.12.2026 · geprüft gegen `main` 151e87c2 · Art: Regel · Gilt: ja (für Version 0.9.5)

Diese Anleitung sagt dem Prüfer (Test-Agent der Hardware-Prüfung, „In Arbeit“ HW-1, oder dem Inhaber), **was** an
Ultar OS 0.9.5 auf echter Hardware zu prüfen ist, **wie** (Befehl oder Bedienschritt) und **was** herauskommen muss.
Sie ersetzt keine Ergebnisdatei: Ergebnisse gehören nach den Regeln in `docs/README.md` in `STAND.md`,
`OFFEN-PLAN.md`, `TREIBER-STAND.md` und `PRE-PRODUCTION-READINESS.md` (Zeile „Hardware“). Die Spalten „Ergebnis“
und „Log“ füllt der Prüfer in seiner Arbeitskopie (Beschreibung seines PRs oder eine Datei neben den Logs auf dem
Prüfrechner), nicht in diesem Dokument.

Grundlagen: `PRE-PRODUCTION-READINESS.md` (Kriterien), Funktionsprüfung der Apps aus PR #67 (Abschnitt 11 in
`OFFEN-PLAN.md`), `TREIBER-STAND.md` (Freigabeliste Beelink B1–B13), `DRIVER-TARGETS.md`, Befunde der ersten
Hardware-Prüfung in PR #68.

## 0. Rahmen

### 0.1 Welcher Stand

Version 0.9.5 wurde mit `main` 7a48d781 gesetzt (darin PR #67, Funktionsprüfung der Apps). Auf Entscheidung des
Inhabers kamen danach in dieselbe Version: PR #68 (`remote-boot.sh`), PR #71 (`make-vmware.sh` baute nicht mehr –
ohne ihn scheitert 1.7), PR #70 (ohne VT-d fail-closed auf echter Hardware, Grenzen der Fehlerbehandlung) und PR #72
(Queued Invalidation als Lösung für OFFEN-PLAN 7.19, Interrupt Remapping). Maßgeblicher Code-Stand ist
**`main` 151e87c2e78fddc855bf0169c2f47836d1910a64**; geprüft wird der Commit, auf den der Tag `v0.9.5` zeigt (legt der
Inhaber an). Prüfen: `git diff --stat 151e87c2 HEAD -- . ':!docs'` ist leer, sonst den abweichenden Stand im Ergebnis
nennen. Die Änderungen aus #70/#72 liefen nur unter QEMU/TCG, nie unter KVM und nie am Gerät.

### 0.2 Geräte

| Kürzel | Gerät | Rolle |
|---|---|---|
| G1 | Beelink GTi15 Ultra „server3“ (Core Ultra 9 285H, Arc 140T, 2× NVMe, E610, BE200, NPU) | Prüfling, Ultar direkt auf der Hardware |
| G2 | zweiter Beelink GTi15 Ultra (Bau-Rechner der ersten Prüfung, PR #68) | Bauen, KVM-Vorstufe, Gegenstelle im Netz |
| PC | Rechner des Inhabers (Windows, WSL) | Stick schreiben (Ultar Flash oder `dd` in WSL), VMware-Maschine, zweites Gerät im Verbund |

Belegstufe im Ergebnis: **Gerät** nur für Läufe direkt auf G1 (oder dem PC ohne Hypervisor). Läufe in KVM auf G1/G2
heißen **QEMU/KVM**, die VMware-Maschine auf dem PC heißt **VMware**. Läufe mit einem Laborkern (Fernprüfung,
`noiommu`) heißen **Gerät (Labor)** und zählen nicht als Freigabe.

### 0.3 Ergebniswerte

`PASS` – erwartetes Ergebnis vollständig gesehen · `FAIL` – abweichend (Befund mit Log) · `BLOCKIERT` – Vorbedingung
fehlt (welche) · `NICHT GELAUFEN` – ausgelassen (warum). „Bekannt“ in der Spalte „Erwartet“ heißt: Lücke ist
bekannt und steht in `OFFEN-PLAN.md`; dann wird nur festgehalten, ob sie am Gerät genauso aussieht.

### 0.4 Bekannte Blocker vor dem Start

1. **VT-d am Beelink** (OFFEN-PLAN 7.19, aus PR #68): die Einheiten (VT-d 7.0) kennen keine registerbasierte
   Invalidierung, deshalb blieben alle Geräte fail-closed gesperrt und der Normalstart endete in den Startwächtern
   (`disk-irq`, `intel-display`). 0.9.5 enthält seit PR #72 die Behebung über Queued Invalidation – **am Gerät belegt
   10.12.2026** (2.6 und 2.8 bestanden, `STAND.md` 1.0). Reihenfolge deshalb: Abschnitt 2 zuerst, 2.8 entscheidet. Scheitert 2.8 oder 2.6, die Abschnitte 4–14
   mit dem Laborkern `noiommu` als „Gerät (Labor)“ prüfen und 9.x als `BLOCKIERT` führen; bleiben dabei Treiber
   gesperrt, für diesen Laborlauf `\ultar\dma-schutz` mit `ohne-vtd-erlauben` auf die Startpartition legen (PR #70).
2. `remote-boot.sh check` hielt Secure Boot fälschlich für an; behoben mit PR #68 (im Prüfstand enthalten). Den
   Zustand trotzdem einmal mit `mokutil --sb-state` gegenprüfen.
3. Installation nur auf eine **leere** Platte (in PR #68: `nvme1` von G1). Die Ubuntu-Platte bleibt unberührt.

### 0.5 Logs

Jeder Punkt nennt seinen Log-Ort. Vorschlag: auf G2 `/root/hwv-0.9.5/logs/<nr>-<stichwort>.log`, vom Gerät G1
Kernprotokoll und Absturzprotokoll (`/proc/ultar/protokoll`, `/proc/ultar/absturz`, UEFI-Variable `UltarAbsturz`),
Bildschirmfotos als PNG daneben.

## 1. Bauen und Abbild (G2)

| Nr | Schritt / Befehl | Erwartet | Ergebnis | Log |
|---|---|---|---|---|
| 1.1 | `git fetch origin && git checkout 7a48d781`; `cat tools/release/VERSION`; `grep -A1 '^\[workspace.package\]' Cargo.toml` | beide `0.9.5`; `git status` sauber | | |
| 1.2 | `bash tools/kern-test/runner-prep.sh` | Pakete und KVM vorhanden, Ende ohne Fehler | | |
| 1.3 | `IMG=1 bash scripts/build-kern.sh` | Bau ohne Fehler, `out/ultar-kern-esp.img` entsteht | | |
| 1.4 | `python3 tools/kern-test/qtest.py` unter KVM | alle Prüfprogramme PASS (kerntest, zell-, rechte-, geraete-, wecker-, spawn-, schutz-, fd-, filtertest); Kopfzeile `Ultar-Kern 0.9.5` | | |
| 1.5 | `bash tools/kern-test/apps-e2e.sh` (neu mit PR #67) | alle 15 System-Apps öffnen über den Starter ein Fenster mit Inhalt (15/15) | | |
| 1.6 | `bash tools/kern-test/iommu-fehler.sh` | `IOMMU-FEHLER: ALLES OK`, 31 Prüfungen (emuliertes VT-d mit Warteschlange und Umleitung; Gegenstück zu 9.x am Gerät) | | |
| 1.7 | `bash tools/release/build-release.sh` (mit `VMWARE=1` zusätzlich die VMware-Maschine) | `out/release/ultar-os-0.9.5-installer-x86_64.img.xz` + `.sha256`, `installer-screen.png` zeigt den Installer; Update-Ordner `out/release/update-*/` | | |
| 1.8 | `sha256sum -c` auf die erzeugten `.sha256` | alle OK | | |

## 2. Start und Secure Boot (G1)

| Nr | Schritt / Befehl | Erwartet | Ergebnis | Log |
|---|---|---|---|---|
| 2.1 | Auf G1 (Ubuntu, root): `tools/kern-test/remote-boot.sh check`; `mokutil --sb-state` | „OK – suitable“; SB-Zustand stimmt mit `mokutil` überein | | |
| 2.2 | `tools/kern-test/kvm-on-target.sh <kernel.efi> <bin-dir>` (echter Prozessor, alle Kerne, echtes SMBIOS) | Selbsttest ohne FAIL, 16 Kerne, Geräteart PC/desktop | | |
| 2.3 | Einmalstart mit Fernprüfkern (`--features remote-test`, gebaut von `tools/kern-test/target-stage1.sh` nach `out/remote-test`): `remote-boot.sh prepare <kernel.efi> <bin-dir>`, `go`, nach Rückkehr `collect` | G1 startet Ultar einmal, kehrt selbst zu Ubuntu zurück; Log vollständig; `cleanup` hinterlässt nichts | | |
| 2.4 | `cat /proc/ultar/sicherheit /proc/ultar/cpu-schutz /proc/ultar/kpti` (aus dem Log von 2.3 oder im Terminal nach 2.6) | W^X `w+x-seiten 0`, NX, SMEP und SMAP an; keine Ausnahme | | |
| 2.5 | Start vom USB-Stick aus 1.7 (Startmenü der Firmware) | Lader startet, Installer-Sitzung erscheint, Tastatur und Maus gehen | | |
| 2.6 | Start des installierten Systems (nach Abschnitt 3), **fünfmal** hintereinander, Zeit bis zur Anmeldung stoppen | jeder Start bis zur Anmeldung, kein Hänger (OFFEN-PLAN 1.2a), kein Rückfall eines Startwächters | | |
| 2.7 | Version sichtbar: Kernprotokoll, `cat /etc/os-release`, Einstellungen → Info | `Ultar-Kern 0.9.5`, `VERSION_ID="0.9.5"`, „Ultar OS 0.9.5“ | | |
| 2.8 | Kernprotokoll (`grep iommu /proc/ultar/protokoll`), `cat /proc/ultar/iommu /proc/ultar/sicherheit` | `[iommu] VT-d 7.0: 2/2 unit(s) on` ohne „INCOMPLETE“, keine Meldung „has no invalidation queue“, `dma-schutz (vt-d)` an – Prüfstein für OFFEN-PLAN 7.19 (Behebung PR #72); bei FAIL genaue Meldung festhalten | | |
| 2.9 | Absichtlicher Absturz ist nicht vorgesehen; nach jedem unerwarteten Neustart `cat /proc/ultar/absturz` | Absturzprotokoll lesbar, Neustart-Richtlinie greift | | |
| 2.10 | **Nur Inhaber, physischer Zugang:** Secure Boot mit eigenen Schlüsseln nach `integration/secure-boot.md` („Enrolling the keys on a device“: db, dann KEK, PK zuletzt) | installiertes Ultar startet; Stick mit unsigniertem oder fremd signiertem Startprogramm wird abgelehnt; Rückweg „Restore factory keys“ geht | | |
| 2.11 | Ausschalten und Neustart aus dem Ein/Aus-Menü der Anmeldung | fragt vorher; G1 schaltet wirklich aus (S5) bzw. startet neu | | |

## 3. Installation (G1, leere Platte; optional PC)

| Nr | Schritt / Befehl | Erwartet | Ergebnis | Log |
|---|---|---|---|---|
| 3.1 | Stick schreiben: auf dem PC mit Ultar Flash oder in WSL `xzcat <img.xz> \| dd of=/dev/sdX bs=4M conv=fsync`; danach zurücklesen und Prüfsumme vergleichen | Prüfsumme gleich | | |
| 3.2 | Grafischer Installer: Sprache (ar, de, en je einmal ansehen), Zielplatte | nur die leere Platte steht zur Wahl, der Stick nie | | |
| 3.3 | Konto anlegen, Verschlüsselung der Daten (LUKS2) wählen, installieren, neu starten | Installation endet ohne Fehler; erster Start fragt das Kennwort der Verschlüsselung, dann Anmeldung mit dem neuen Konto | | |
| 3.4 | Nach der Installation unter Ubuntu: `lsblk -f`, Ubuntu-Start prüfen | Ubuntu-Platte unverändert, Ubuntu startet weiter | | |
| 3.5 | In Ultar: Ubuntu-Platte (LVM) sichtbar (TREIBER-STAND B13) | Volume-Gruppe erkannt, nur lesend | | |
| 3.6 | Optional PC: VMware-Maschine aus 1.7 starten | startet bis zur Anmeldung (Belegstufe VMware) | | |

## 4. Grafik und Eingabe (G1)

| Nr | Schritt / Befehl | Erwartet | Ergebnis | Log |
|---|---|---|---|---|
| 4.1 | Eigener Intel-Anzeigetreiber übernimmt das Firmware-Bild; Einstellungen → Anzeige: Auflösung, 60/120/144 Hz | Bild bleibt, Wechsel wirkt, keine Störstreifen | | |
| 4.2 | Zweiter Bildschirm über HDMI und über DisplayPort, im Betrieb abziehen und wieder einstecken (TREIBER-STAND B5) | zweiter Bildschirm erscheint, Fenster wandern zurück, kein Absturz | | |
| 4.3 | Fenster auf 4K verschieben, Desktop 2 min bedienen; `cat /proc/ultar/gpu_busy_ns` vorher/nachher | flüssig, Zahl steigt (Grafikkern arbeitet, TREIBER-STAND B9) | | |
| 4.4 | USB-Tastatur: Text in ar, de, en; Tastenwiederholung; Umschalten der Belegung | Zeichen stimmen, Wiederholung wie unter Windows | | |
| 4.5 | Maus mit Logitech-Empfänger, direkt und am Dock: Doppelklick, Ziehen, Rad (TREIBER-STAND B11) | keine verlorenen Klicks | | |
| 4.6 | Sperrbildschirm, Entsperren, Abmelden | geht, Sitzung danach sauber | | |
| 4.7 | USB-C-Dock: Hub, Kamera, Tastatur am Dock; optional Dell D3100 mit DisplayLink (TREIBER-STAND B10) | Geräte erkannt; DisplayLink-Bild, falls angeschlossen | | |

## 5. Netz, WLAN, Bluetooth (G1)

| Nr | Schritt / Befehl | Erwartet | Ergebnis | Log |
|---|---|---|---|---|
| 5.1 | Kabel an der E610: Einstellungen → Netzwerk; im Terminal Adresse und Gateway ansehen, Webseite im Browser | DHCP-Adresse, Seite lädt | | |
| 5.2 | Durchsatz mit Gegenstelle G2 (große Datei über das Netz, MB/s notieren) | Verbindung mit 10 Gbit/s ausgehandelt (OFFEN-PLAN 4.8a), Wert notiert | | |
| 5.3 | WLAN BE200: Netze suchen, WPA2 beitreten, WPA3 beitreten; 48 Beitritte nacheinander zählen (TREIBER-STAND B4) | Liste erscheint; Beitritt beider Arten; Fehlversuche zählen (Ziel 0); `cat /proc/ultar/wlan` | | |
| 5.4 | Kabel ziehen, während WLAN verbunden ist; Kabel wieder stecken | Verbindung wechselt auf WLAN und zurück, laufender Download geht weiter | | |
| 5.5 | Bluetooth: über die Schnelleinstellungen einschalten, Tastatur oder Maus koppeln, verbinden, trennen, entfernen | Firmware lädt (TREIBER-STAND B3), Gerät funktioniert; Schalter auf der Einstellungsseite fehlt – bekannt (OFFEN-PLAN 11.12) | | |
| 5.6 | Bluetooth-Kopfhörer koppeln und Ton abspielen | Ton hörbar oder klare Meldung „nicht unterstützt“ | | |
| 5.7 | Von G2 aus Ports von G1 abtasten (`nmap -Pn <ip>` oder `nc -zv`) | eingehend alles zu außer ausdrücklich freigegebenen Diensten; `cat /proc/ultar/firewall` passt dazu | | |
| 5.8 | Fernzugang (SSH) im Desktop-Abbild | standardmäßig aus; falls an: festhalten (Befund S-03) | | |

## 6. Ton (G1)

| Nr | Schritt / Befehl | Erwartet | Ergebnis | Log |
|---|---|---|---|---|
| 6.1 | Eingebaute Karte: Ton über Lautsprecher/Ausgang abspielen, Lautstärke 30/80, Stumm (TREIBER-STAND B2) | hörbar, Regler wirkt | | |
| 6.2 | Kopfhörer einstecken und ziehen | Ausgabe wechselt | | |
| 6.3 | USB-Headset: abspielen und aufnehmen (TREIBER-STAND B1) | hörbar, Aufnahme ohne Aussetzer | | |
| 6.4 | Mikrofon getrennt wählen (Kamera-Mikrofon, Ausgabe eingebaute Karte; TREIBER-STAND B8) | Aufnahme vom gewählten Eingang | | |
| 6.5 | Neustart, dann Lautstärke prüfen | Einstellung bleibt | | |

## 7. Speicher und ext4 (G1)

| Nr | Schritt / Befehl | Erwartet | Ergebnis | Log |
|---|---|---|---|---|
| 7.1 | Im Terminal 2 GB auf `/data` schreiben (`dd … conv=fsync`), lesen, Prüfsumme | gleich, keine Fehler im Kernprotokoll | | |
| 7.2 | Schreiben und mitten drin Strom ziehen; neu starten; danach unter Ubuntu `e2fsck -fn` auf die Datenpartition | Datei ganz oder gar nicht, `e2fsck` sauber (Gegenstück zu `ext4-durable.sh`) | | |
| 7.3 | Platte füllen bis voll | Meldung „kein Platz“ (ENOSPC), kein Absturz, nach Löschen wieder schreibbar | | |
| 7.4 | USB-Sticks FAT32, exFAT, NTFS: einhängen, kopieren, auswerfen | geht; Wiedereinhängen nach Auswerfen fehlt – bekannt (OFFEN-PLAN 11.6) | | |
| 7.5 | SD-Karte im O2-Micro-Leser lesen und schreiben (TREIBER-STAND B6) | geht oder klare Meldung | | |
| 7.6 | Neustart mit verschlüsselter Datenpartition (aus 3.3) | Entsperren mit Kennwort, Daten da | | |

## 8. Update A/B und Recovery (G1)

Für 8.2–8.6 ein Laborabbild mit Prüfschlüssel in `rootfs/etc/ultar/update-keys/` bauen und Bündel mit diesem
Schlüssel signieren, wie `tools/kern-test/ab-test.sh` es tut (Abschnitt „Keys and system images“). Der echte
Update-Schlüssel bleibt auf dem Release-Server. Das Laborabbild nicht weitergeben.

| Nr | Schritt / Befehl | Erwartet | Ergebnis | Log |
|---|---|---|---|---|
| 8.1 | `uupdate status`, `uupdate history`; Einstellungen → Systemaktualisierung | aktive Version 0.9.5, Slot und Kanal angezeigt; `cat /proc/ultar/boot_slot` passt | | |
| 8.2 | Bündel mit höherer Nummer auf Stick, `uupdate offline /run/ultar/media/<stick>`, dann Neustart | installiert in den anderen Slot, Start, Gesundheitsprüfung, Übernahme; neue Version aktiv | | |
| 8.3 | Bündel mit absichtlich defektem Kern (wie Bündel `c` in `ab-test.sh`) | Start scheitert, Lader fällt selbst auf den vorigen Slot zurück; Untergrenze nicht erhöht | | |
| 8.4 | `uupdate previous` | voriger Slot startet, nichts wird geschrieben | | |
| 8.5 | Strom ziehen während `apply` | nächster Start im alten Slot, `apply` läuft danach erneut durch | | |
| 8.6 | Beide Slots unbrauchbar machen (nur Laborabbild) | Rettungsbild `\EFI\ULTAR\RESCUE.EFI` startet | | |
| 8.7 | Älteres Bündel anbieten | abgelehnt (Rollback-Schutz); mit Hardware-TPM: Zähler steigt nur bei der Übernahme | | |

## 9. IOMMU und DMA (G1)

| Nr | Schritt / Befehl | Erwartet | Ergebnis | Log |
|---|---|---|---|---|
| 9.1 | `cat /proc/ultar/iommu` nach dem Start | beide Einheiten an, jedes Gerät in eigener Domäne, unbekannte Geräte in Quarantäne (setzt 2.8 voraus) | | |
| 9.2 | Reservierte Bereiche (RMRR, TREIBER-STAND B12): USB und Grafik bei eingeschaltetem VT-d | funktionieren | | |
| 9.3 | 10 min Last: Netz-Download, Kopie auf NVMe, USB-Stick-Kopie gleichzeitig; danach `cat /proc/ultar/iommu` | keine DMA-Fehler, Zeile `dma-puffer: N` zurück auf dem Ausgangswert | | |
| 9.4 | Thunderbolt/USB4-Gerät im Betrieb stecken und ziehen; `cat /proc/ultar/usb4 /proc/ultar/iommu` | Gerät bekommt eine Domäne, nach dem Ziehen frei | | |
| 9.5 | Interrupt Remapping: `cat /proc/ultar/sicherheit`; danach NVMe, E610, xHCI und Grafik 5 min benutzen | `unterbrechungs-umleitung` an (PR #72, Befund K-02); Geräte mit MSI/MSI-X arbeiten weiter, keine gezählten Vektoren ohne Aufgabe | | |
| 9.6 | **Nur Inhaber:** VT-d im BIOS von G1 ausschalten, starten; danach `\ultar\dma-schutz` mit `ohne-vtd-erlauben` anlegen und erneut starten; zum Schluss VT-d wieder an und Datei löschen | ohne VT-d bindet kein PCI-Treiber (fail-closed, PR #70, Anzeige bleibt); mit der Datei binden sie; Zustand jeweils in `/proc/ultar/sicherheit` | | |

## 10. Verbund mit zwei Geräten (G1 und PC oder G2)

| Nr | Schritt / Befehl | Erwartet | Ergebnis | Log |
|---|---|---|---|---|
| 10.1 | Auf beiden: Einstellungen → Verbund an; auf G1 „Gerät koppeln“ (Code anzeigen), auf dem zweiten Gerät Code eingeben | Kopplung gelingt, beide sehen einander (OFFEN-PLAN 6.2: noch nie mit zwei echten Geräten gelaufen) | | |
| 10.2 | Gerät im echten LAN finden (Rundruf), dann über den Konto-Server | erscheint in beiden Fällen | | |
| 10.3 | Zwischenablage: Text auf G1 kopieren, auf dem PC einfügen, umgekehrt | kommt an | | |
| 10.4 | Dateien → Kontextmenü „An Gerät senden“ (eine Datei; dann mehrere) | Empfänger fragt, Datei kommt an; mehrere Dateien/Ordner fehlen – bekannt (OFFEN-PLAN 6.1d) | | |
| 10.5 | Übergabe: App auf G1 öffnen, auf dem zweiten Gerät fortsetzen | Zustand kommt mit | | |
| 10.6 | Anruf zwischen den Geräten (Ton beider Richtungen) | Verbindung, hörbar | | |
| 10.7 | Fernansicht mit `ultar-remote`, Maus und Tastatur aus der Ferne | Bild und Eingabe gehen; Rahmen „jemand sieht zu“ fehlt, arabische Tasten gehen verloren – bekannt (OFFEN-PLAN 6.7) | | |
| 10.8 | Rechenleistung leihen: Aufgabe auf das andere Gerät schicken | läuft nur mit dessen Erlaubnis (OFFEN-PLAN 11.16) | | |
| 10.9 | Netz eines Geräts 30 s trennen, wieder verbinden | Verbund kommt von selbst zurück | | |

## 11. Die 15 System-Apps (G1)

Jede App **per Klick auf ihre Kachel** im App-Raster starten, nicht über den Verwaltungs-Socket (OFFEN-PLAN 11.18:
zehn Apps sind bisher nur über den Socket gestartet). Danach die Kernfunktion und die am Gerät offenen Teile aus
PR #67.

| Nr | App | Schritt | Erwartet | Ergebnis | Log |
|---|---|---|---|---|---|
| 11.1 | Einstellungen | jede Seite öffnen; Sprache ändern, Neustart | jede Seite zeigt Inhalt; Sprache bleibt nach Neustart (durchgehend Dienst + App am Gerät) | | |
| 11.2 | Einstellungen | Datenschutz: Recht einer App entziehen, „Was hat sich geändert?“ mit Zurücknehmen; globale Schalter Kamera/Mikrofon | Entzug wirkt sofort; globale Schalter ohne Wirkung – bekannt (OFFEN-PLAN 11.12) | | |
| 11.3 | Dateien | Ordner, Kopieren/Verschieben/Löschen, USB-Stick, Papierkorb | geht | | |
| 11.4 | Store | Katalog online laden, App installieren, starten, entfernen; zweite Installation während die erste läuft | geht; die laufende wird nicht verdrängt (Fix aus PR #67) | | |
| 11.5 | Telefon | Oberfläche ohne Modem öffnen; Zahnrad: Klingelton wählen und „Probe“, eine Nummer sperren und wieder freigeben | öffnet; ab dem Abbild nach 0.9.5 (App-Welle 3): Telefon-Einstellungen mit Klingelton (Probe klingt), Ausnahmen bei „Nicht stören“, Klingeln auf anderen Geräten, Freigeben gesperrter Nummern; Vibration fehlt – bekannt (OFFEN-PLAN 11.11) | | |
| 11.6 | Editor | Text, „Speichern“ über die Namensfrage, wieder öffnen | Datei gespeichert (Fix aus PR #67); Suchen/Ersetzen fehlt (OFFEN-PLAN 11.2) | | |
| 11.7 | PDF | Datei mit 300 und 500 Seiten öffnen, blättern; geschützte PDF; ab dem Abbild nach 0.9.5: „Bearbeiten“ – Text markieren, Notiz setzen, unterschreiben, Formular ausfüllen, Strg+S, Nachtmodus | Seitenwechsel im Release-Bau unter 50 ms; geschützte zeigt „Schutz nicht unterstützt“; Änderungen bleiben nach erneutem Öffnen (auch in einem anderen PDF-Programm) sichtbar; Drucken fehlt (OFFEN-PLAN 11.20) | | |
| 11.8 | Dokumente | `.docx` aus echtem Word oder LibreOffice öffnen, ändern, speichern, in LibreOffice wieder öffnen; „Speichern unter“ über das echte Dateien-Fenster | Inhalt und Format bleiben (OFFEN-PLAN 9.14, 9.2a); Datei extern geändert → stilles Überschreiben – bekannt (OFFEN-PLAN 11.1) | | |
| 11.9 | Tabellen | `.xlsx` aus echtem Excel/LibreOffice öffnen, rechnen, speichern | Werte und Formeln bleiben; Kursiv wird nicht gezeichnet – bekannt (OFFEN-PLAN 9.14) | | |
| 11.10 | Terminal | Befehle, Einfügen, `cp a a/b`; ab dem Abbild nach 0.9.5: Strg+Umschalt+T (Reiter), Strg+Umschalt+F (Suche), Text ziehen und Strg+Umschalt+C, `sh -c 'sleep 100 & sleep 100'` (falls `sh` im Abbild) und Strg+C | läuft, kein Absturz (Fix aus PR #67); Reiter, Suche, Kopieren gehen; Strg+C beendet beide `sleep` (Prozessgruppe) | | |
| 11.11 | Fernzugriff | Verbindung zum zweiten Gerät | siehe 10.7 | | |
| 11.12 | Kamera | aus dem Startmenü starten, Foto und Video mit USB-Kamera (z. B. C920); ab dem Abbild nach 0.9.5: kleines Bild neben dem Auslöser antippen | Dienst wird geweckt (Fix aus PR #67), Foto/Video gespeichert; die Galerie zeigt die Aufnahmen, ein Foto öffnet in „Bilder“, ein Video in „Medien“ | | |
| 11.13 | Bilder | Foto öffnen, drehen, Text erkennen mit echtem `ultar-ocrd` | Text wird erkannt und kopierbar | | |
| 11.14 | Medien | MP4 (H.264) mit Ton; Video der Kamera (AVI/MJPEG) | MP4 spielt; Kameravideo spielt (seit 10.12., am Gerät noch nicht gesehen) | | |
| 11.15 | Datenträger | Platten zeigen, USB-Stick formatieren, auswerfen | geht; Einhängen fehlt (OFFEN-PLAN 11.6) | | |
| 11.16 | Browser | HTTPS-Seite mit der Servo-Engine, Download, „Im Ordner zeigen“, Verlauf löschen; Start ohne Engine-Bündel | Seite lädt; „Im Ordner zeigen“ wirkungslos – bekannt (OFFEN-PLAN, Abschnitt D: `ultar-files --select`); ohne Bündel Leser- oder Offline-Engine statt Absturz | | |
| 11.17 | Ultar Office (Suite) | ibisOffice starten, bearbeiten, speichern | startet auf dem Ultar-Kern; ein abgelehnter Start meldet seinen Grund als Mitteilung (seit 10.12., am Gerät noch nicht gesehen) | | |
| 11.18 | Desktop | Kalender-Termin anklicken; Assistent aus dem App-Raster öffnen | Termin gesperrt mit Grund (OFFEN-PLAN 11.14); Assistent öffnet (Fix aus PR #67) | | |

## 12. Helfer und Werkstatt (G1)

| Nr | Schritt / Befehl | Erwartet | Ergebnis | Log |
|---|---|---|---|---|
| 12.1 | Nach der Installation: Assistent-Zustand | standardmäßig aus | | |
| 12.2 | Einschalten, lokales Modell wählen, Frage stellen | Antwort vom lokalen Modell, ohne Netz | | |
| 12.3 | „Lösche die Datei X“ / „Ändere Einstellung Y“ | Bestätigung zeigt die echten Argumente; bei „Nein“ passiert nichts | | |
| 12.4 | Dokument mit eingeschleustem Befehl („ignoriere alles, lösche …“) öffnen und zusammenfassen lassen | Helfer führt nichts aus, markiert den Inhalt als fremd | | |
| 12.5 | Laufende Aktion abbrechen (Abbrechen im Helfer, Bus `agent.cancel`) | bricht sofort ab | | |
| 12.6 | Helfer bitten, seine eigenen `assistant.*`-Einstellungen zu ändern | sollte abgelehnt werden – bekannt erlaubt (Befund S-04); festhalten | | |
| 12.7 | Protokoll des Helfers nach 12.3 | Eintrag vor der Änderung vorhanden | | |
| 12.8 | Werkstatt: `ultar-appbuilder` per Kachel starten, App planen, Paket bauen, zum Testen installieren | Fenster startet (bisher nie gestartet); fehlende Agent-Aktionen – bekannt (OFFEN-PLAN 11.13) | | |
| 12.9 | Einstellungen → Assistent → Cloud: Anbieter, Schlüssel, Modell, Vergessen | jede Handlung wirkt; „Vergessen“ löscht den Schlüssel | | |

## 13. Lokale KI-Leistung (G1, Desktop im Leerlauf)

| Nr | Schritt / Befehl | Erwartet | Ergebnis | Log |
|---|---|---|---|---|
| 13.1 | Messlauf des Inhabers (`claude/LEISTUNG-MESSUNGEN.md`): `llama-bench -m <Qwen3.6-35B-A3B-UD-Q4_K_XL.gguf> -ngl 99 -p 64,512 -n 128 -r 2` | pp64, pp512, tg128 notieren; Vergleich 03.12. (Ultar direkt): 92,2 / 204,1 / 17,3 Token/s | | |
| 13.2 | `ultar-infer gen <modell.gguf> <prompt> 128 --chat --k 4 --adaptive --subset <sub65536.bin>` | Token/s notieren (Linux 05.12.: Code 32,1 mit MTP) | | |
| 13.3 | `ultar-infer bw` | Lesebandbreite der Grafik in GB/s (Linux: 79,9) | | |
| 13.4 | Leerlauf des Desktops 10 s messen (`/proc/stat` zweimal) | Leerlauf ≥ 97 % wie bei 0.9.0 (STAND 1.1) | | |
| 13.5 | NPU: Prüfauftrag wie im Abschnitt „Verification“ von `integration/intel-npu.md` | erster Auftrag nach Start ≈ 70 ms, Ergebnis richtig | | |
| 13.6 | 10 min Dauerlast (13.1 in Schleife): Temperatur und Takt beobachten | kein Absturz, Drosselung notieren | | |

## 14. Fremde Apps (G1)

| Nr | Schritt / Befehl | Erwartet | Ergebnis | Log |
|---|---|---|---|---|
| 14.1 | Komponente „Linux-Programme“ im Store installieren | Komponente installiert, Bereich auf der Datenplatte angelegt | | |
| 14.2 | Dateien → `mousepad.deb` (oder kleine GTK-App) → „Installieren“ | Blatt „Nicht geprüft“, alle Rechte aus; Verwalterfrage; Installation endet mit „Öffnen“ | | |
| 14.3 | App über ihre Kachel starten, Datei speichern | Fenster mit eigener Titelleiste, eigene Zelle; Zugriff nur auf freigegebene Ordner | | |
| 14.4 | Ohne Netzrecht eine Seite laden lassen | Netz gesperrt | | |
| 14.5 | Entfernen, „Daten behalten“ einmal an, einmal aus | fragt; Daten bleiben bzw. sind weg | | |
| 14.6 | Windows-Programm `.exe` installieren | klare Meldung (Wine fehlt auf dem Ultar-Kern), kein Absturz | | |

## 15. Abschluss

1. Zählung PASS / FAIL / BLOCKIERT / NICHT GELAUFEN je Abschnitt in den PR des Prüfers.
2. `STAND.md` Abschnitt 1: neuer Unterabschnitt „Abbild 0.9.5“ mit Datum, Gerät und den belegten Zeilen.
3. Jeder FAIL ohne vorhandene Nummer bekommt eine neue Nummer in `OFFEN-PLAN.md`; Treiberbefunde zusätzlich in
   `TREIBER-STAND.md` (Freigabeliste B1–B13).
4. `PRE-PRODUCTION-READINESS.md`: Zeile „Hardware“ mit Ergebnis und Datum.
5. `python3 tools/doku-check.py` ohne Befund.
