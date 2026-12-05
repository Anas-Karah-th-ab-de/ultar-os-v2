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
Gegen den Code geprüft am 05.12.2026 (`main` 5f80fbb1); Tests an diesem Tag **nicht** neu gelaufen – „Linux“ heißt: Test
im Baum vorhanden, laut Fachdokument grün. Ein Crate `ultar-filesd` gibt es nicht.

| # | Offen | Beleg bisher | Wo |
|---|---|---|---|
| 9.1 | **Nur der gemeinsame Lauf fehlt.** Vorhanden: Einstellungen starten „Dateien“ als Auswahl (`apps/ultar-settings/src/service/picker.rs` `BusPicker`: `launcher.start` + Thema `files.picked`; Test `ultar-settings/tests/place.rs`, 5), Auswahlfenster `apps/ultar-files/src/pick.rs` (Test `ultar-files/tests/pick.rs`, 7). Fehlt: beide Apps zusammen über den echten Vermittler auf dem Ultar-Kern – weder `tools/kern-test/` noch `tools/settings-e2e/` hat einen Auswahl-Schritt. Nächster Schritt: in `tools/settings-e2e/examples/settingstest.rs` den Schritt „Ort-Zeile → Dateien startet → Antwort setzt `assistant.model_place`“ ergänzen, in QEMU laufen lassen | Linux | QEMU · Gerät |
| 9.2a | `launcher.pick` **mit echtem „Dateien“-Fenster laufen lassen.** Vorhanden: `system/core/ultar-launcher/src/handover.rs` (`pick`, `picked`, `save_begin`/`save_end`, `offer`, `discard`; Zwecke `File`, `Edit`, `Save`), Helfer `platform/ultar-pick` (`Picker`, `Kept`); `editor`, `doc`, `sheet`, `pdf` nutzen ihn (Regeln in `rootfs/etc/ultar/bus-policy.toml`). Tests: `ultar-launcher/tests/handover.rs` (16), `ultar-pick/tests/picker.rs` (2). Fehlt: Lauf im Abbild (Starter öffnet das echte Fenster, Antwort über den echten Vermittler, Strg+O/Strg+S im echten Fenster). Nächster Schritt: `handover.rs` (heute 16 Tests; in QEMU liefen am 04.12. nur die damaligen 7) statisch bauen und in QEMU wiederholen | Linux · QEMU (7 von 7 am 04.12., `fdtest`) · Gerät (`fd_pass` 5 von 5) | QEMU · Gerät |
| 9.2b | **Vertrauenswürdiger Rahmen fehlt ganz.** Die Auswahl ist ein gewöhnliches „Dateien“-Fenster (`ultar-launcher/src/service.rs` `start_picker` → `start_opening("files", Role::Ui)`), nicht an das fragende Fenster gebunden; im Compositor gibt es dafür keinen Code. Folge: jede App braucht eine eigene Bus-Regel für `launcher.pick`. Nächster Schritt: Entwurf (Rolle/Kennzeichnung des Auswahlfensters im Compositor), dann bauen | keiner | Cloud |
| 9.2c | **Browser nicht umgestellt.** `apps/ultar-web` schreibt nur in den Download-Ordner und nutzt `ultar-pick` nicht; „Hochladen“ über die Auswahl: kein Code gefunden. Nächster Schritt: „Speichern unter“ und Hochladen über `ultar_pick::Picker`, Bus-Regel für `app.web` | keiner | Cloud |
| 9.2d | **Store-Apps nicht umgestellt.** Keine Regel für `launcher.pick` außer `app.editor/doc/sheet/pdf`; Store-Apps haben keinen Dateibereich (`ultar-launcher/src/areas.rs`). Hängt an 9.2b (sonst Regel je App). Fremd-Apps: siehe 9.6d | keiner | Cloud |
| 9.2e | **„Ersetzen?“ fehlt.** „Speichern unter“ gibt nie eine bestehende Datei heraus (Test `save_as_hands_over_a_new_file_and_never_an_existing_one`); eine Rückfrage gibt es nicht. Nächster Schritt: Rückfrage im Auswahlfenster (`apps/ultar-files/src/pick.rs`, `view/dialogs.rs`), danach erlaubt der Starter das bestätigte Ersetzen | keiner | Cloud |
| 9.2f | **Laufwerke in `launcher.pick` fehlen.** Das Fenster kann ein Laufwerk wählen (Test `a_whole_place_and_a_drive_can_be_chosen`, Pfad-Antwort für die Einstellungen); der Starter gibt aber nur Dateien der Bereiche heraus (`handover.rs` `Place::parse`, kein Laufwerkszweig). Nächster Schritt: Laufwerks-Orte (`removable`) in `Place` aufnehmen, nur lesend, mit Test | keiner | Cloud |
| 9.2g | Kleinreste (`file-picker.md`): `doc` hat kein „Öffnen“ in der App; `pdf` ohne Bus fragt noch nach einer getippten Adresse; Datei zum Bearbeiten an einem nur lesbaren Ort wird abgelehnt statt nur lesend übergeben; jeder Abonnent von `files.picked` hört jede Antwort | Code | Cloud |
| 9.3 | **D0-Tafeln für D2–D4 fehlen.** In `design/boards/project/` (54 Tafeln) trägt keine den Namen des neuen Explorers (zu Datenträgern nur `InstallerDisk`); die Inhalte der Tafeln wurden nicht einzeln gelesen. Nächster Schritt: Tafeln entwerfen (weit/mittel/kompakt, ar/en, hell/dunkel), dann Freigabe (B10) | keiner | Cloud · Inhaber |
| 9.4 | **D2 nicht begonnen.** Vorhanden ist die bisherige Oberfläche: Seitenleiste (Orte, Laufwerke), Werkzeugleiste, Raster/Liste, Sortieren, Suche im Ordner nach Name und Inhalt (`fs/search.rs`, Dateien bis 1 MiB), Miniaturen (`fs/thumb.rs`), Eigenschaften, Papierkorb, Rückgängig, Ziehen von Einträgen, Archive, kompakte Ansicht. Fehlt (kein Code): „Dieses Gerät“ mit Belegungskacheln, „Bereiche“, Reiter (Strg+T/W), Krümel-Adressleiste, Vorschau (Leertaste/Seitenbereich), Start mit „zuletzt“/„angeheftet“, Suche „überall“, „Senden an ▸“. Ungeprüft: Ziehen zwischen zwei Fenstern. Wartet auf 9.3 | Linux (alte Oberfläche) | Cloud |
| 9.5 | **D3/D4 nicht begonnen.** Kein `ultar-filesd`, kein Vertrag für Orte, Freigaben oder Übertragungszelle; die Bereiche sind fest (`ultar-launcher/src/areas.rs` `KNOWN` = 8 Namen, dazu `removable`). Vorhandene Bausteine: Deskriptor-Übergabe (9.2a). Nächster Schritt: Vertrag „Orte“ entwerfen und die Kern-Frage aus dem Plan klären (Zugriff auf Daten fremder Benutzerkennung, Bindung in eine laufende Zelle) | keiner | Cloud + QEMU |
| 9.6a | Interne Partitionen: fremde Systeme auf eingebauten Platten sind nur lesend sichtbar (erledigt, siehe unten). Fehlt: verschlüsselte Partitionen, SD-Karte (braucht Hardware, B5) | Gerät (NTFS, 03.12.) | Cloud · Gerät |
| 9.6b | **Netzlaufwerke (SMB/SFTP/WebDAV): kein Code.** Nächster Schritt: Entscheidung, welches Protokoll zuerst | keiner | Cloud |
| 9.6c | **Verbund-Geräte als Ort: kein Code.** Vorhanden ist nur das Senden einer einzelnen gewählten Datei (`mesh.send_file` gegen ein Ticket des Starters) | keiner | Cloud |
| 9.6d | **Auswahl aus fremden Apps: kein Code** (`system/core/ultar-foreign` ruft `launcher.pick` nirgends; weder Android-Zeile `@ultar` noch Linux-Portal). Wartet auf 9.2b | keiner | Cloud |
| 9.7a | `images`, `media` **am Gerät starten**: beide stehen in `tools/release/apps.list`; ein Lauf am Gerät ist in `docs/STAND.md` nicht belegt. Nächster Schritt: am Beelink ein Bild öffnen, „Text lesen“ gegen den echten `ultar-ocrd`, eine MP3 und ein MP4 mit Ton abspielen | gebaut · Linux (`ultar-images/tests/text.rs` mit Stellvertreter, `ultar-media/tests/window.rs` ohne Tonserver) | Gerät |
| 9.7b | **VP9, AV1, H.265 fehlen.** `platform/ultar-playback/src/video.rs` dekodiert nur H.264 (OpenH264); WebM-Video wird benannt und abgelehnt. Gründe und Kandidaten: `integration/ultar-media.md`. H.265 braucht eine Entscheidung (B8). Nächster Schritt: AV1 – geprüfte sichere Hülle um `rav1d` und ein WebM-Entpacker | keiner | Cloud |
| 9.7c | **Untertitel in der Datei fehlen**; vorhanden: `.srt` neben dem Video (`apps/ultar-media/src/subtitles.rs`, Test `a_video_shows_the_lines_of_the_srt_file_beside_it`). Auch nicht da: `.ass`/`.vtt`, Auswahl unter mehreren | Linux (`.srt`) | Cloud |
| 9.7d | **Wiedergabeliste nur als Ordner-Durchlauf** (nächste Datei des Ordners, Test `a_song_that_ended_is_followed_by_the_next_file_…`). Fehlt: gespeicherte Liste, Zufall, Wiederholen | Linux | Cloud |
| 9.7e | **Lautstärke in der App fehlt** (kein Regler in `apps/ultar-media/src`; es gilt die Systemlautstärke) | keiner | Cloud |
| 9.8a | **rar fehlt** – wartet auf die Entscheidung zur unrar-Lizenz (B7); `apps/ultar-files/Cargo.toml` begründet das Weglassen | keiner | Inhaber |
| 9.8b | **Einzelne Datei herausziehen fehlt.** „Inhalt ansehen“ (`Command::Peek`, `fs/archive_more.rs` `list`) zeigt nur die Liste. Nächster Schritt: im Ansehen-Dialog „Herausziehen“ je Eintrag. Kleinreste: Packen nur als zip (kein tar); bei falschem Kennwort kommt „konnte nicht geöffnet werden“ statt „falsches Kennwort“ | Linux (Liste) | Cloud |
| 9.9a | **ATA Secure Erase / NVMe Sanitize fehlen** (kein Code). Vorhanden: „Vollständig löschen“ bittet das Laufwerk zuerst um `BLKSECDISCARD`, sonst `BLKDISCARD` (`system/hal/ultar-hal-linux/src/discard.rs`), dann Überschreiben mit Nullen und Stichprobe (`ultar-volumed/src/format.rs` `erase_and_format`, Test auf einem 40-MiB-Abbild). Das läuft nur unter einem Linux-Kern | Linux | Cloud |
| 9.9b | **Verschlüsselung mit Schlüsselvernichtung fehlt** (kein Code) | keiner | Cloud |
| 9.9c | **App `disks`: vorhanden** Karten mit Belegung, „Auswerfen“, „Formatieren…“ (nur formatieren / vollständig löschen) für Wechsellaufwerke (`apps/ultar-disks/src/app.rs`, Test `tests/window.rs`, 3; Bus-Regel `app.disks`). **Fehlt:** eingebaute Platten verwalten (nur Verwalter), Partitionieren, exFAT/ext4 als Ziel (`format.rs` schreibt nur FAT), Fortschritt (der Helfer kennt die Prozent, `format_job.rs` verwirft sie), Name des neuen Dateisystems, SMART | Linux | Cloud |
| 9.9d | **Am Gerät belegen – unter dem Ultar-Kern derzeit nicht möglich:** dort sind Laufwerke Einhängungen des Kerns und nur lesbar, `volumed` lehnt Auswerfen und Formatieren ab. Wartet auf 9.10c/d | keiner | Gerät |
| 9.10a | **Große Dateien:** Grenze 2 GiB (`MAX_FILE = 1 << 31` in `kernel/ultar-kern/src/fs_exfat.rs` und `fs_ntfs.rs`), die Datei wird beim Öffnen ganz gelesen. Nächster Schritt: abschnittsweises Lesen für exFAT/NTFS | Code | Cloud + QEMU |
| 9.10b | **Komprimierte und verschlüsselte NTFS-Dateien** werden abgelehnt (`drivers/kernel/ntfs/src/lib.rs`, `Error::Unsupported`). Machbar wäre nur „komprimiert“ (LZNT1); EFS-verschlüsselt bleibt unlesbar | Code | Cloud |
| 9.10c | **Schreiben fehlt:** exFAT und NTFS sind nur lesend; FAT wird gelesen, Geschriebenes landet in der Arbeitsspeicher-Schicht des Kerns (`kernel/ultar-kern/src/fs.rs`), nicht auf dem Stick. Nächster Schritt: schreibender FAT-Treiber, danach exFAT | Code | Cloud + QEMU |
| 9.10d | **Einhängen zur Laufzeit fehlt:** `fs::mount()` läuft einmal beim Start; ein späterer Aufruf wurde nicht gefunden (Suche, nicht abschließend geprüft). USB-Massenspeicher (`drivers/gen_xhci.rs`) und USB-Hotplug (`gen_xhci/hotplug.rs`) sind da | Code | Cloud + QEMU · Gerät |
| 9.10e | `tools/kern-test/fremd-platten.sh` (NTFS und exFAT in QEMU) ist **nicht in `tools/kern-test/ci.sh` eingebunden**. Nächster Schritt: aufnehmen | QEMU (von Hand) · Gerät (NTFS der Windows-Platte gelesen, 03.12.) | QEMU |

Veraltete Stellen in Fachdokumenten (noch nicht berichtigt): `integration/ultar-files.md` Zeile 42–43 nennt 7z/xz/zst,
„Inhalt ansehen“ und Kennwort-zips als fehlend (weiter unten im selben Dokument als gebaut beschrieben) ·
`integration/volumes-format.md`: „nur `app.files` darf `volumes.format`“ – die Regel gilt auch für `app.disks` ·
`integration/file-picker.md` „Limits“: „Save as ist nicht Teil dieser Stufe“ (ist gebaut) ·
`platform/ultar-playback/src/lib.rs` Zeile 10 nennt Opus-Ton als nicht unterstützt (ist gebaut).

## B. Braucht den Inhaber oder Hardware

Zum Abhaken. **F** = Frage (eine Antwort genügt), **H** = Handlung.

| # | Was der Inhaber tut | Stand im Code / am Server (05.12.) |
|---|---|---|
| B1 | **F:** Welche Punkte aus A müssen vor Release 1 fertig sein? (Liste A durchgehen, je Punkt „R1“ oder „danach“.) Danach: Webseite und Veröffentlichung | Kein Dokument legt den Schnitt fest |
| B2 | **F:** Gibt es `release/1.0`, `feat/android-kern`, `claude/agenten-plan` noch auf GitHub – löschen oder übernehmen? | Auf .8 gibt es keinen der drei (32 lokale Zweige, 2 unter `origin`); GitHub nicht geprüft |
| B3 | **H:** Installationstest in VMware am Windows-PC: Maschine aus `tools/vm/make-vmware.sh` mit `tools/vm/install-vmware.ps1` einrichten, Installation durchklicken, Ergebnis melden | Anleitung: `integration/vmware.md`; die Platte schreibt seit 05.12. `ultar-install-headless` |
| B4 | **F:** Dürfen auf .8 die WLAN-Testreste gelöscht werden: `/root/ap.sh`, `/root/wlan`, `/root/wlan-ci`, `/root/w-wlan`, `/root/wlan.tgz`, `/root/wlan-sync.tar`, `/root/tests-wlan.log`? Und: was ist mit „Testnetz“ gemeint? | `/root/hw-sperre` gibt es nicht mehr; `hostapd` läuft nicht, der Dienst ist maskiert; `wlp172s0f0` ist oben, ohne Träger |
| B5 | **H:** Hardware anschließen und Bescheid geben, je Teil ein Beleg: USB4-Dock (Tunnel, Bildschirm am Dock – „nie“ laut `TREIBER-STAND.md`) · zweiter Bildschirm/HDMI · USB-Netz-Dongle (RNDIS/CDC-ECM) · Kabel und Gegenstelle für E610 (10 GbE) · SD-Karte (9.6a) | – |
| B6 | **H:** Arabische Texte gegenlesen (`system/core/ultar-i18n/locales`) und Fehler melden | – |
| B7 | **F:** rar-Archive mit dem unrar-Quelltext entpacken? Dessen Lizenz ist nicht frei (kein Nachbau eines Packers erlaubt). Ja/Nein (9.8a) | rar fehlt; alles andere ist reines Rust |
| B8 | **F:** H.265 aufnehmen (Patentlizenz nötig)? Ja/Nein (9.7b) | nur H.264 |
| B9 | **F:** Wo erscheint „An Gerät senden“ in „Dateien“ (Kontextmenü, „Senden an ▸“)? Dafür fehlt die Tafel | Logik und Test sind da (`apps/ultar-files/src/update.rs` `send_to_device`, `Effect::SendToDevice`, `tests/send.rs`); `Command` hat keinen Menüeintrag |
| B10 | **H:** D0-Tafeln des neuen Explorers freigeben, sobald sie vorliegen (9.3) | Tafeln fehlen |
| B11 | **F:** `docs/legacy/` (v1; 24 Einträge, 74 Dateien) löschen oder behalten? | – |
| B12 | **F:** `devices/a30/docs/` (25 Dateien) löschen oder behalten? | – |
| B13 | **F:** `docs/PLAN.md` behalten oder die Verweise umschreiben? | 10 Dateien verweisen darauf: `Cargo.toml`, `tools/budgets.toml`, `apps/ultar-settings/tests/access.rs`, `drivers/depot/build.sh`, sechs Dateien in `drivers/manifests/` |
| B14 | **F:** Medien-Leiste im Arabischen spiegeln (heute: „zurück“ rechts) oder wie üblich von links nach rechts lassen? | `integration/ultar-media.md` |

Nicht mehr offen: Admin-2FA im Portal, Signieren/Veröffentlichen (siehe „Erledigt“ 2.1) · Kern-Installer gelöscht (3.7 S4,
05.12.) · A30-Updates und altes Linux-Abbild gestrichen.

## C. Groß, nach Release 1

Im Code nachgesehen (Suche in `kernel/ultar-kern/src` und `kernel/ultar-loader`); „kein Code“ heißt: kein Treffer.

| Vorhaben | Vorhanden | Fehlt |
|---|---|---|
| ACPI-AML (Akku, Thermik) | feste Tabellen; Ausschalten über FADT und `\_S5` (`power.rs`) | AML-Interpreter, Akku, Thermik-Zonen – kein Code |
| Energie (C-Zustände, Schlafen) | Leichtschlaf (`proc/nap.rs`; CI laut `STAND.md`) | tiefe C-Zustände, S3/s2idle – kein Code gefunden |
| TPM 2.0 | – | kein Code |
| ladbare Kern-Module | Treiber fest im Kern (`drivers/`), Logik in `drivers/kernel/*` | Laden zur Laufzeit – kein Code |
| ARM64 ausführen, A30-Abbild | `devices/a30/`, `tools/release/build-a30.sh` (ungeprüft, was es heute baut) | kein `aarch64` in `kernel/ultar-kern` |
| Video-Dekodierung (Xe) | H.264 in Software (`platform/ultar-playback`); `drivers/kernel/intel-gt` kennt die Engines | Dekodieren über die Grafikeinheit – kein Pfad |
| Secure Boot | – (`verity.sig` in `stage0` ist Punkt 7.3) | kein Code im Lader/Kern |
| KPTI | – | kein Code |
| Systemaufruf-Filter je Zelle | Zellen (`isolation/`; Umfang ungeprüft) | Filter – kein Code gefunden |

## D. Zurückgestellt (bewusst nicht jetzt)

- **„Weitergeben vom Handy“** (Entscheidung des Inhabers, 05.12.): die Datei reist nicht mit. Stelle:
  `platform/ultar-mobile/src/program/bus.rs` setzt vor `mesh.handoff_send` eine eigene Aktivität mit `uri: None,
  file: None` und ruft dann `launcher.file_offer_arm`. Fehlt: die Handy-Shell lässt die Aktivität der App (mit ihrer
  Datei) stehen. Test heute ohne Datei: `platform/ultar-mobile/tests/handoff_flow.rs`.
- **LLM-Leistungsmessreihe** (Entscheidung des Inhabers, 05.12.): im Baum gibt es kein Messwerkzeug dafür (Messläufe nur
  für Oberfläche, Compositor, `devd`). Bei Wiederaufnahme: Messskript und Ergebnistabelle.
- **Ton über Bluetooth** (späteres Vorhaben, Entscheidung des Inhabers, 05.12.): `ultar-btd` kann nur HID. Es fehlen
  SDP, AVDTP/A2DP mit SBC, AVCTP/AVRCP, RFCOMM/HFP, im Kern SCO, und ein Bluetooth-Ausgang in `ultar-audiod`.
  Kleinster Schritt: nur Musik (SDP + A2DP/SBC + audiod-Senke). Der Hinweis „Ton über Bluetooth wird noch nicht
  unterstützt“ ist auf `main` (`ultar-btd/src/service.rs` `audio_unsupported`, `platform/ultar-desktop/src/view/bluetooth.rs`);
  Ton geht über USB-Audio.
- Administrator-Einstellungen in der App: **Zeitfenster für Kinder und automatische Anmeldung sind laut Code
  angeschlossen** (`apps/ultar-settings/src/wired.rs` `WIRED`: `users.parental*` → Sperrbildschirm und
  `ultar-sessiond/src/parental.rs`; `users.auto_login` → `ultar-accountd` und Sperrbildschirm), am Gerät ungeprüft.
  Ohne Wirkung ist das Gastkonto (`users.guest`, braucht Desktops je Benutzer).
- Einstellungs-Zeilen ohne Wirkung: Liste im Test von `wired.rs`, u. a. `accessibility.dwell_click`,
  `accessibility.screen_reader`, `search.source.files`, `search.file_places`, `storage.trim`,
  `storage.clean_old_updates`, `users.guest`, `emergency.power_presses`, `emergency.key_escape`; die App zeigt sie als
  „noch nicht verfügbar“.
- Themenpakete-Rest (`integration/themen.md`, „Offen“): `mobile_nav` und `density` ohne Wirkung; Eckenradien,
  Schriften, Hintergrundbild, Symbole nicht im Format; Store-Eintrag und Vorschau fehlen; der Sperrbildschirm folgt dem
  Paket nicht.
- Handy-Blätter mit Geste: im Compositor gibt es keine Wischgesten (`themen.md`); in `platform/ultar-mobile` kein Code.
- Kamera: QR **öffnen** – der Code wird gelesen und sein Text kopiert (`apps/ultar-camera/src/code.rs`), „Öffnen“ fehlt.
- `ultar-files --select`: `apps/ultar-files/src/bin/ultar-files.rs` kennt den Schalter nicht (unbekannter Schalter =
  Aufruffehler). **Der Browser ruft ihn aber** für „Im Ordner zeigen“ (`apps/ultar-web/src/app/handoff.rs`
  `show_in_folder`) – nach dem Code kann das nicht gehen; am Lauf ungeprüft.
- **ThinkPad ganz**: Touch über I2C – kein Code · AX201 – nie gelaufen · I219 – Gerätekennungen in
  `drivers/gen_intel_eth.rs`, nie am echten Gerät · NVIDIA – nur Erkennung (`drivers/nvidia/`).
- Alte Hülle: `platform/ultar-shell` und `system/core/ultar-sprache` sind noch im Workspace (`Cargo.toml`);
  `ultar-sprache` hängt an `ultar-shell`, `ultar-apps` (`uapp.rs`) und am Kern (`sprache.rs`). Deutsche Bezeichner:
  nicht gezählt.
- Tafeln (mittlere Größe, Kontrast): `design/boards/check.py` prüft den Kontrast; mittlere Größe ungeprüft.
- DisplayLink: Treiber `drivers/kernel/dl3` ist auf `main`, beide Dock-Bildschirme am Gerät gesehen (02.12.); offen:
  eigener Bildschirm je Dock-Anzeige (gebaut 03.12., am Gerät ungeprüft; `TREIBER-STAND.md` B10).
- Fingerabdruck: nur als Geräteart bekannt (`ultar-devd`, `ultar-profile`), kein Dienst.
- USB4-Feinheiten (Bonding, TMU): nicht gebaut (`integration/usb4.md`, U6).
- HDMI 4K60: TMDS über 340 MHz und HDMI 2.0 (SCDC) nicht gebaut (`drivers/kernel/intel-display/src/modeset_hdmi.rs`);
  InfoFrames: Stand ungeprüft (`drivers/intel_display/hdmi.rs`).
- Einstellungsdienst- und Updater-Kleinigkeiten (`review/OFFENE-BEFUNDE.md`): u. a. startet nach einer
  fehlgeschlagenen Gesundheitsprüfung niemand neu; der ARM64-Bau braucht TLS ohne C-Bibliothek.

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
| 9.2 (Teil) | Deskriptor-Übergabe: `launcher.pick` (`File`, `Edit`, `Save`), Speichern ganz oder gar nicht, gemeinsamer Helfer `platform/ultar-pick`; `editor`, `doc`, `sheet`, `pdf` nutzen ihn | Linux (`ultar-launcher/tests/handover.rs` 16) · QEMU (7 von 7 am 04.12.) |
| 9.6 (Teil) | Partitionen fremder Systeme auf eingebauten Platten nur lesend sichtbar (`volumed` meldet sie als `internal`, Kern hängt ext4/FAT/exFAT/NTFS unter `/media` ein) | Gerät (NTFS, 03.12.) · QEMU (`fremd-platten.sh`) |
| 9.7 (Teil) | `images`, `media`, `disks` in `tools/release/apps.list`; Texterkennung im Bildbetrachter; Opus-Ton; Untertitel aus `.srt` | Linux |
| 9.8 (Teil) | Archive: `tar.bz2` (04.12., `apps/ultar-files/src/fs/archive.rs` `Format::TarBz2`), Kennwort-Archive zip/7z mit Dialog (`extract_with`, `archive_more::locked`), „Inhalt ansehen“ (`Command::Peek`) | Linux (`ultar-files/tests/archive_more.rs`) |
| 9.9 (Teil) | App „Datenträger“ (Belegung, Auswerfen, Formatieren); `BLKSECDISCARD`/`BLKDISCARD` vor dem Überschreiben | Linux |
| B (Teil) | `/root/hw-sperre` auf .8 entfernt; Test-AP läuft nicht (`hostapd` maskiert) | auf .8 nachgesehen 05.12. |

## Regeln

Kleine Schritte; vor jedem Merge `ultar-check all` und die betroffenen Tests; gemeinsame Kern-Dateien nicht parallel
ändern; nichts als „geprüft“ melden, was nicht gelaufen ist.
