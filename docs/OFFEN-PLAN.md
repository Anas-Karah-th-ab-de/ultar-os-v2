# Ultar OS v2 – offene Punkte, nach Wichtigkeit

Stand 05.12.2026 · `main` b9056da5 · KM Code Craft

Die **einzige** Arbeitsliste. Was läuft und womit es belegt ist: `docs/STAND.md`. Einstieg in alle Dokumente:
`docs/README.md`. Einzelheiten (Commits, Messreihen, Testnamen) stehen im genannten Fachdokument, nicht hier.

Belegstufe je Zeile: **Gerät** = am Beelink gelaufen · **QEMU** = nur in QEMU/CI auf .8 gelaufen · **Linux** = nur
als Test unter Linux gelaufen · **gebaut** = Code auf `main`, kein Lauf · **unbelegt** = nicht nachprüfbar.
Wer etwas abschließt, verschiebt es mit einer Zeile nach „Erledigt“ am Ende. Die Nummern bleiben fest (Code und
Dokumente verweisen darauf); eine vergebene Nummer wird nicht neu belegt.

## A. Reihenfolge der Arbeit

### 1. Grundlage
| # | Offen | Beleg bisher | Wo |
|---|---|---|---|
| 1.1 | `cargo test --workspace` in die CI aufnehmen. `vmware-input-e2e usb-xga` meldet „high contrast did not survive a restart“ – Ursache ungeklärt | QEMU: CI-Läufe m23/m24 (04.12.) je 90 Prüfungen ohne Fehler; Unit-Tests auf .8 grün | .8 |
| 1.2 | **Hänger in der Geräteerkennung** am Beelink (Startbild 35 %, nicht bei jedem Start) – Ursache ungeklärt; Verdacht: Unterbrechungen von USB/Ton/NVMe (siehe 4.7). Nächster Schritt: Start mit Protokolltext statt Balken, letzte Zeile festhalten. Am Gerät noch zu prüfen: Dienste wecken/schlafen, Kamera-App, Texterkennung, Helfer-Blatt, Themenpaket, zwei Netze, Ton-Ausgabe | Gerät: Start mit Abbild `1e1526d` belegt | Gerät · Inhaber |

### 2. Store und Startpakete
Signieren und Veröffentlichen läuft über das Firmenportal und den Release-Server (`docs/integration/portal-publish.md`).

| # | Offen | Beleg bisher | Wo |
|---|---|---|---|
| 2.1 | Ob der Paketsatz vom 04.12. (16 Apps, mit `browser`, `phone`, `camera`) veröffentlicht ist und ob `live-check.sh` danach lief: **unbelegt**. Hochgeladene ZIPs werden nach dem Veröffentlichen nicht automatisch gelöscht (ungeprüft, Stand 02.12.) | Über das Portal mit echtem Signierdienst veröffentlicht: Store-Apps 02.12. (store-0.8.0) und 03.12. (store-0.8.2), System-Update 0.9.0 am 03.12., drei Laufzeit-Komponenten am 03.12. | Inhaber |
| 2.2 | Installer bietet Komponenten an, die es nicht gibt – an lieferbare Pakete koppeln | – | Cloud |
| 2.4 | Große Pakete: Spitzenspeicher unter der 64-MiB-Speichergruppe am Gerät messen; `upkg` liest weiter ganz in den Speicher | gebaut; ein 72-MiB-Paket im Test installiert | Gerät |
| 2.5 | Browser-Bündel (Servo): unsigniert, Paketart `runtime` im Store ungeprüft, Start der Engine auf dem Kern ungeprüft (`integration/servo-*.md`) | – | Cloud + QEMU |
| 2.6 | Store: kein Cache je App im Starter; zwischen 100 % und der Antwort meldet der Starter nichts (langsames Gerät: nach 30 s „nicht erreichbar“). Am Gerät: Laden mit Prozent, volles Gerät | gebaut (Fortschritt, Abbrechen, Größen, Kein-Platz-Ansicht; `integration/ultar-store.md`) | Cloud · Gerät |

### 3. Kern
Punkt 3.7: S0–S3 fertig (in QEMU belegt, AB-TEST 44 Prüfungen); S4 erledigt 05.12. (Kern-Installer entfernt,
in QEMU belegt). Offen: S5-S7. Die Installation mit Oberfläche (`ultar-installer-ui`) bleibt.
Die Zeile 3.7 unten ist wegen des Parallelzweigs unverändert gelassen; wo sie „S4 offen“ sagt, gilt dieser Absatz.

| # | Offen | Beleg bisher | Wo |
|---|---|---|---|
| 3.1 | Android: Test mit einer **echten App** (ART selbst läuft, siehe Erledigt) | QEMU (`integration/ultar-foreign.md`) | QEMU · Gerät |
| 3.2 | Leichtschlaf für Apps (ausgeschaltet ausgeliefert, `[sleep] enabled = false`): letzte Meldung einer gestorbenen Oberfläche bleibt stehen; Halter „Ladevorgang“ (`netd`); Wecker des Programms; Anzeige gedrosselter Apps; Messung und Einschalten am Gerät (`architecture/adr-wecken-und-ruhe.md`) | QEMU (`schlaftest`) | Cloud + QEMU · Gerät |
| 3.3 | Rechenzeit: Wartezeit auf einen Prozessor fehlt; ob `cpu.stat` je Gruppe in der CI lief: **unbelegt** | QEMU (`/proc/<pid>/stat`, `/proc/ultar/rechenzeit`) | QEMU |
| 3.6 | Auslöser `topic:`/`path:`/`timer:`: die Dienste selbst umstellen (`screend`, `mediad`, `mesh`, `updated`, `btd`, `volumed`, `sysdialog`), je Dienst nach Messung (`architecture/dienste-bei-bedarf.md`) | gebaut (Vermittler, Dienstverwalter, Prüfungen) | Cloud |
| 3.7 | Altlast: Installer, Startseite und Konsole (`install.rs`, `startseite.rs`, `shell.rs`) stecken noch im Kern. *04.12.:* Bestandsaufnahme und Plan in acht Schritten (`architecture/kern-altlast-3.7.md`). **Umgesetzt (S0):** die Kern-Konsole führt jeden Befehl mit Kern-Rechten und ohne Anmeldung aus; auf einem installierten System nimmt sie jetzt nur noch mit Entwicklerzugang (`fs::developer`) Befehle an, und nur dann zeigt die Startseite die Kachel „Terminal“. Testabbild und Installationsmedium behalten die Konsole. Belegt in QEMU: `konsole-zu.sh` (neu, in `ci.sh`, 17 Punkte), Grundprüfung 12/12 vorher und nachher, AB-TEST 40/40. *05.12.:* **S1–S3 umgesetzt:** Zeichenwerkzeug in `bild.rs` (Abbild bytegleich, Bildschirmfotos bytegleich); `crc32`/Layout/GPT des Kern-Installers aus `ultar_slots::install` (AB-TEST 40/40, Host-Vergleich 200 Fälle bytegleich); `ultar-install-headless` als Prüfwerkzeug (derselbe `Wizard`, dieselbe `engine`, Nutzer 840 mit `raw_device` unter dem Dienstverwalter) – AB-TEST installiert damit, 40/40. Die Oberfläche `ultar-installer-ui` ist unverändert. **S4 umgesetzt (05.12., Zweig `offen/s4-kern-installer`, vom Inhaber freigegeben):** der Kern-Installer ist gelöscht – Assistent in `install.rs` (1192 → 50 Zeilen: nur noch die Sitzungsweiche), `install_ab.rs`, Kern-Befehl `installieren` (auch `install`, `einrichten`, `تثبيت`); im Kern 1313 Zeilen weg, 185 dazu (Texte, Eingabe und Geräteliste der Startseite stehen jetzt in `startseite.rs`), Kern-Abbild 4 512 256 Bytes (Bau von main in `/root/w-main`: 4 579 328). Der Kern schreibt damit bei der Installation nicht mehr selbst auf rohe Platten. Ein Medium ohne `session=`-Zeile meldet das auf der Konsole, die Konsole folgt. Die Installation mit Oberfläche (`ultar-installer-ui`) ist unverändert. Umgestellt: `tools/vm/make-vmware.sh` (Abbild mit vorab angelegtem Konto) installiert mit `ultar-install-headless` auf dem Bau-Rechner direkt in die Abbilddatei (Weg a aus dem Plan; kein QEMU), den Antwortsatz in `ULTAR-BOOTCTL` wendet `ultar-firstboot` dort auf ein Wegwerf-Verzeichnis an und löscht ihn; `vmware-vm.py install` entfällt (neu: `part`). Gelöscht: `tools/kern-test/qinstall.py`, `tools/kern-test/make-install-medium.sh`; `scripts/wsl-x11.py` baut das Installationsabbild mit Oberfläche und installiert im Fenster von Hand (`--auto` entfällt; **nicht gelaufen**, kein X11). Belegt in QEMU mit diesem Stand: `konsole-zu.sh` 17/17, AB-TEST 44/44, INSTALLER-E2E (Medium bauen → Installation mit der Oberfläche in 500 s → Start von der installierten Platte mit dem Konto), `make-vmware.sh` (VMWARE-CHECK: 25 Dienste, 5 Apps, Bereich a, Sperrbildschirm), `vmware-input-e2e.sh` ALLES OK (usb, ps2, usb-hd, usb-xga, bt, je ein Lauf; der bekannte Befund „usb-xga high contrast did not survive a restart“ trat in diesem Lauf nicht auf). **Offen (S5–S7):** die Konsole hängt an 36 Prüfskripten (`qtest.py`), die Startseite am Rückfall, wenn die Sitzung endet. Nicht gelaufen: ganze `ci.sh`, INSTALLER-DISK, Grundprüfung, `build-release.sh`, Start des VMware-Abbilds in VMware Workstation selbst | Cloud + QEMU | C `architecture/kern-altlast-3.7.md` |
| 3.8 | Fäden auf mehreren Kernen: `ultar-llm` wieder mit mehreren Fäden und am Gerät messen; Aufrufe eines Programms laufen weiter nacheinander (eine Sperre je Adressraum) | QEMU (`mehrkern`) | Gerät |
| 3.9 | Große Dateien: Überschreiben mitten in der Datei (`ESPIPE`); `fsync` erst mit `close` dauerhaft; `bigfile` liest bei Speichermangel den Rest still als Nullen; Platten-E/A unter `PROCS` | QEMU (`GROSSDATEI: ALLES OK`, CI m21) | Cloud + QEMU |
| 3.10 | Warten je Objekt (`architecture/adr-warten-je-objekt.md`): **am Gerät ungemessen**. TCP/UDP und die Konsole warten weiter global; 8-ms-Frist der Eingabeknoten; Nachschau nach 1 s | QEMU/KVM: idle 37,2 % → 99,81 % (`weckziel`, `leerlauf-mess.sh`) | Gerät |

### 4. Treiber
Stand je Treiber und die Liste für die Freigabe des Beelink (B1–B12): `docs/TREIBER-STAND.md`.

| # | Offen | Beleg bisher | Wo |
|---|---|---|---|
| 4.1 | USB-Tonkarten: am Gerät mit echten Karten (Aufnahme), Mikrofon getrennt wählen, Audio-Klasse 2.0, Ton im Kamera-Video | QEMU | Gerät · Cloud |
| 4.2 | Bluetooth (BE200): Koppeln und Verbinden (Tastatur/Maus/Ton) | Gerät: Firmware wird geladen (Firmware im Release-Bau); Gerätesuche laut Inhaber (03.12.) | Gerät |
| 4.3 | WLAN: Beitritt schlägt in etwa 4 von 48 Versuchen fehl (Ursache unbekannt); VHT/HE, A-MPDU, AP-Modus (`integration/wlan.md`) | Gerät | Gerät |
| 4.4 | Thunderbolt-Modus der Type-C-Ports in der Intel-Anzeige: ohne Dock **unbelegt**; Registerablauf teils angenommen (`integration/intel-display.md` §3a) | Gerät: nur der Fall ohne Dock (`tc=…6:legacy`) | Dock + Monitor |
| 4.5 | Xe: GPU-Kopie für den Compositor messen; iGPU/NPU an den Modell-Dienst binden; NPU-Inferenz (`integration/intel-gt.md`, `intel-npu.md`) | – | Gerät |
| 4.6 | virtio-gpu: Unterbrechungen statt Abfragen, Schadbereiche, zweiter Scanout, Abmelden (`integration/virtio-gpu.md`) | QEMU | Cloud + QEMU |
| 4.7 | Unterbrechungen statt Abfragen: am Gerät fehlt der Beleg für xHCI, AHCI, HDA; Zusammenhang mit dem Hänger (1.2) ungeklärt | Gerät: NVMe mit MSI-X und Startwächter; QEMU: NVMe, AHCI | Gerät |
| 4.8 | Am Gerät belegen: 10 GbE mit Gegenstelle, SD mit Karte (SD-Schreiben fehlt noch), VT-d mit beiden Einheiten, NVMe-Schreibtest auf eigener Partition | – | Gerät |

### 5. Helfer (Ayo)
Plan: `docs/HELFER-AYO-PLAN.md`; Dienst: `docs/integration/ultar-agentd.md`.

| # | Offen | Beleg bisher | Wo |
|---|---|---|---|
| 5.1 | Modell mittlerer Größe (1,5–3 Mrd.) prüfen und als Vorgabe festlegen; Antwort Stück für Stück; `ultar-llm` fehlt im Abbild (kein `llm.toml`, kein Programm); `ultar-llm` mit Vulkan gegen `grafik-laufzeit` bauen; Nachdenken des Modells abschalten; `/pkg` beim Start bereitstellen | Gerät (03.12.): 35B-Modell auf der Grafikeinheit, 9 von 9 Anfragen richtig | .8 · Gerät |
| 5.2 | P2 Sicht: Reiter „Bildschirm“/„Markierung“; Oberfläche „Text scannen“ | – | Cloud |
| 5.3 | P3: Fälligkeit und Erinnerungskarte, Seite „Was der Helfer weiß“, Ringe, je Person; mit echtem Modell nicht gelaufen · P5 Vorschläge · P6 Dateien und Web | Linux (Werkzeuge `remember`/`task_*`) | Cloud |
| 5.4 | Gestalt der Karten (Ecke, Randleuchten, Figur), Handy-Blatt | – | Cloud |
| 5.5 | Werkzeuge für den Store (kein Vertrag am Bus); `updates`, `update_check`, `drivers` am Gerät noch nicht gefragt | gebaut | Cloud |

### 6. Verbund
Der Verbund ist bei der Installation wählbar; eine Lieferung ohne Verbund ist auf Kundenwunsch möglich.
Einzelheiten: `docs/integration/ultar-mesh.md`, `docs/integration/file-picker.md`, `docs/integration/ultar-bus.md`.

| # | Offen | Beleg bisher | Wo |
|---|---|---|---|
| 6.1 | Dateien zwischen Geräten: Starter und Verbund als echte Dienste zusammen am Gerät; **Dateien im Verbund sind nur unter Linux getestet**; „An Gerät senden“ in „Dateien“ hat **keinen Menüeintrag** (keine freigegebene Tafel, Stufe D0); `files_gate` am Gerät 3 von 4 – der vierte Fall ist offen | Gerät: `fd_pass` 5/5, `files_gate` 3/4 · QEMU: Kern-Deskriptoren (`fdtest`, 143 Prüfungen) · Linux: `handover.rs`, `files_gate.rs` | Cloud + QEMU · Gerät |
| 6.2 | Zwei echte Geräte koppeln, gegen den echten Konto-Server, Rundruf im echten Netz – nie gelaufen | – | Geräte + Server |
| 6.3 | Bindung an die Geräte-Identität: Ausrollen auf den echten Server (erst Geräte, dann Server); `ultar-verbund` (v1) sendet keine Beglaubigung; Beglaubigung ohne Frische; Relais-Zustand nicht in den Einstellungen; am Gerätepaar belegen | Linux | Inhaber · Geräte |
| 6.4 | „Dort weitermachen“: Dialog nach Tafel, Browser, Ultar Office; ungespeicherte Änderungen und die Stelle in der Datei reisen nicht | Linux (Editor, Dokument, Tabelle, PDF melden ihre Datei) | Cloud |
| 6.5 | Rechenaufgaben in einer Zelle: `jobs` am Gerät 9 von 10 (der zehnte in QEMU grün, am Gerät offen); Verbund und Starter zusammen als echte Dienste; im Abbild wird nichts verliehen (Verbund startet ohne `--jobs`) – Entscheidung des Inhabers; eigene Aufträge laufen ohne Zelle | Gerät: `jobs` 9/10 · QEMU: 10/10 | QEMU · Gerät · Inhaber |

### 7. Vor der Freigabe (Sicherheit)
Fahrplan und Begründungen: `docs/ROADMAP-SECURITY.md`; Entscheidung: `docs/ARCHITECTURE-DECISION-SECURITY.md`.

| # | Offen | Beleg bisher | Wo |
|---|---|---|---|
| 7.1 | Fernprüfung nur im Laborbau, Schalter nur mit Entwicklerzugang: am Gerät belegen. Konsolen-Sperre am Gerät belegen | QEMU (`konsole-zu.sh`) | Gerät |
| 7.2 | `seat` als Benutzer 848 mit dem Kern-Recht `device_nodes` am Gerät belegen. Spätere Auswege für die bewusst als root laufenden Dienste stehen je Dienst in `ROADMAP-SECURITY.md` („Stand 7.2“) – keine Arbeit vor der Freigabe | QEMU | Gerät |
| 7.3 | Start: `stage0` läuft in der Startkette des Beelink nicht; die UEFI-Kette des Ultar-Kerns prüft die Verity-Wurzel nicht (`integration/boot-ab.md` K5); Zähler liegt auf der Platte (kein TPM); `mkverity.sh` fehlt im Repo (`integration/verity-start.md`) | Linux (17 Tests) | Cloud · Gerät |
| 7.4 | Anruf-Bildschirm: Lauf in QEMU/am Gerät gegen den echten Anrufdienst (Band über dem Sperrbildschirm) | gebaut | QEMU · Gerät |

### 8. Netz und Ton
| # | Offen | Wo |
|---|---|---|
| 8.1 | Hotspot (NAT, DHCP-Server; braucht den AP-Modus aus 4.3) | Cloud · Gerät |
| 8.2 | Netz N3-Rest/N4–N6 (getaktet, Limit, Roaming) · Ton T2–T6 (`integration/netz-ton-mehrfach.md`) | Cloud |

### 9. Dateien (Explorer, Systemauswahl, Teilen zwischen Bereichen)
Plan: `docs/DATEIEN-EXPLORER-PLAN.md`; Auswahl und Deskriptor-Übergabe: `docs/integration/file-picker.md`.

| # | Offen | Beleg bisher | Wo |
|---|---|---|---|
| 9.1 | D1 am Gerät/in QEMU belegen: Einstellungen startet „Dateien“ als Auswahl, Antwort über den echten Vermittler | Linux | QEMU · Gerät |
| 9.2 | D1b `launcher.pick`: Auswahl im vertrauenswürdigen Rahmen des Compositors; Browser, Store- und Fremd-Apps; „Ersetzen?“; Laufwerke; Lauf mit echtem „Dateien“-Fenster | Linux · QEMU (Kern-Deskriptoren) | Cloud + QEMU |
| 9.3 | D0: Tafeln für D2–D4 → Freigabe | – | Cloud · Inhaber |
| 9.4 | D2 Explorer-Oberfläche (Dieses Gerät, Bereiche, Reiter, Krümel, Vorschau) | – | Cloud |
| 9.5 | D3/D4 `ultar-filesd`, Bereiche der Zellen, Teilen und Freigeben | – | Cloud + QEMU |
| 9.6 | D5/D6 interne Partitionen, Netzlaufwerke, Verbund-Orte; Auswahl aus fremden Apps | – | Cloud · Gerät |
| 9.7 | `images`, `media`: am Gerät starten (Texterkennung gegen den echten `ultar-ocrd`, Ton); VP9/AV1/H.265, Untertitel in der Datei, Wiedergabeliste, Lautstärke in der App (`integration/ultar-images.md`, `ultar-media.md`) | gebaut | Cloud · Gerät |
| 9.8 | Archive: rar (unrar-Lizenz – Entscheidung des Inhabers), einzelne Datei herausziehen (`integration/ultar-files.md`) | gebaut | Cloud |
| 9.9 | Datenträger: ATA Secure Erase / NVMe Sanitize, Verschlüsselung mit Schlüsselvernichtung; App `disks`: eingebaute Platten, Partitionieren, exFAT/ext4 als Ziel, Fortschritt; am Gerät belegen (`integration/volumes-format.md`, `ultar-disks.md`) | gebaut | Cloud + QEMU · Gerät |
| 9.10 | Fremde Platten: große Dateien (Grenze 2 GiB, Datei wird beim Öffnen ganz gelesen); komprimierte/verschlüsselte NTFS-Dateien; unter dem Ultar-Kern sind Laufwerke nur lesend – Schreiben auf Sticks braucht einen schreibenden FAT-/exFAT-Treiber und Einhängen zur Laufzeit | Gerät (NTFS der Windows-Platte gelesen) · QEMU (`fremd-platten.sh`) | Cloud + QEMU · Gerät |

## B. Braucht den Inhaber oder Hardware

- **Schnitt für Release 1** bestätigen → danach Webseite und Veröffentlichung.
- Zweige klären: `release/1.0`, `feat/android-kern`, `claude/agenten-plan`.
- Installationstest in VMware.
- Aufräumen: Test-AP auf .8, `/root/hw-sperre`, Testnetz.
- Hardware zum Belegen: USB4-Dock, zweiter Bildschirm/HDMI, USB-Netz-Dongle, Kabel/Gegenstelle für E610, SD-Karte.
- Arabische Texte gegenlesen.

## C. Groß, nach Release 1

ACPI-AML (Akku, Thermik) · Energie (C-Zustände, Schlafen) · TPM 2.0 · ladbare Kern-Module ·
ARM64 ausführen und A30-Abbild · Video-Dekodierung (Xe) · Secure Boot, KPTI, Systemaufruf-Filter je Zelle.

## D. Zurückgestellt (bewusst nicht jetzt)

- **„Weitergeben vom Handy“**: die Handy-Shell setzt vor dem Weitergeben ihre eigene Aktivität ohne Datei – die
  Datei reist nicht mit (Entscheidung des Inhabers, 05.12.).
- **LLM-Leistungsmessreihe** (Entscheidung des Inhabers, 05.12.).
- **Ton über Bluetooth** (späteres Vorhaben, Entscheidung des Inhabers, 05.12.): `ultar-btd` kann nur HID. Es fehlen
  SDP, AVDTP/A2DP mit SBC, AVCTP/AVRCP, RFCOMM/HFP, im Kern SCO, und ein Bluetooth-Ausgang in `ultar-audiod`.
  Kleinster Schritt: nur Musik (SDP + A2DP/SBC + audiod-Senke). Bis dahin zeigt der Desktop bei Tongeräten
  „Ton über Bluetooth wird noch nicht unterstützt“ (Zweig `fix/bt-kopfhoerer`); Ton geht über USB-Audio.
- Administrator-Einstellungen in der App (Zeitfenster für Kinder, automatische Anmeldung, Gastkonto) ·
  Einstellungs-Zeilen ohne Wirkung · Themenpakete-Rest · Handy-Blätter mit Geste · Kamera: QR öffnen ·
  `ultar-files --select` · **ThinkPad ganz** (Touch über I2C, AX201, I219, NVIDIA) · alte Hülle `ultar-shell`,
  `ultar-sprache`, deutsche Bezeichner · Tafeln (mittlere Größe, Kontrast) · DisplayLink, Fingerabdruck ·
  USB4-Feinheiten (Bonding, TMU) · HDMI 4K60/InfoFrames · Einstellungsdienst- und Updater-Kleinigkeiten
  (`review/OFFENE-BEFUNDE.md`).

## Gestrichen (Entscheidung des Inhabers)

- Das alte Linux-Abbild und seine Dienste (`net`, `drivers`, `netzregeln`, `ril`, die Dateien in `editions/` u. a.).
- Updates alter A30-Installationen.

## Erledigt (je eine Zeile; Einzelheiten im Fachdokument und in der Git-Historie)

| # | Was | Beleg |
|---|---|---|
| 2.1 (Teil) | Signieren und Veröffentlichen über das Portal eingerichtet: `uupdate-sign` auf dem Release-Server installiert (seit 03.12.), `ultar-signd` und `ultar-portal-publish.path` aktiv, Admin-2FA eingerichtet | am Release-Server nachgesehen 05.12. |
| 2.3 | Browser, Telefon, Kamera in `apps.list` (04.12.) | .8: gebaut, `check-staging` |
| 3.1 (Teil) | Android-Laufzeit (ART) läuft auf dem Ultar-Kern, mit JIT-Codebereich | QEMU; laut Inhaber fertig |
| 3.4 | Fehlende Aufrufe (`waitid`, `getrusage`, `times`, CPU-Uhren, Planer-Aufrufe, Prioritäten) | gebaut |
| 3.5 | Gruppen-Grenze im Kern 48 statt 32 (`cred.rs`) | Code |
| 3.7 S0–S3 | Konsole nur mit Entwicklerzugang; Zeichenwerkzeug, Layout/GPT aus `ultar_slots::install`; `ultar-install-headless` | QEMU (AB-TEST 44 Prüfungen) |
| 6.5 (Teil) | Rechenaufgaben nur in einer eigenen Zelle des Starters (`launcher.job_run`) | Gerät 9/10, QEMU 10/10 |
| 7.2 | Dienste als root aufgeteilt. Bewusst root, begründet: `updated`, `firstboot`, `verbund` (`ROOT_ALLOWED` in `system/core/ultar-init/tests/shipped_services.rs`, wortgleich in der Dienstdatei) und der Entwickler-Zugang `ultar-sshd`, den der Kern selbst startet (`ultar-init/tests/kernel_started.rs`) | Tests |
| 7.3 (Teil) | `stage0` prüft `verity.sig` gegen den eingebauten Schlüssel, Zähler gegen ältere Fassung | Linux (17 Tests) |
| 7.4 (Teil) | Anruf-Band in `ultar-sysdialog` (Rolle `ui.call-screen`) | gebaut |
| 4.2 (Teil) | Bluetooth-Firmware im Release-Bau, wird am Beelink geladen | Gerät |

## Regeln

Kleine Schritte; vor jedem Merge `ultar-check all` und die betroffenen Tests; gemeinsame Kern-Dateien nicht parallel
ändern; nichts als „geprüft“ melden, was nicht gelaufen ist.
