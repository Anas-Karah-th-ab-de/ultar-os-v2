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
Am 05.12.2026 Punkt für Punkt gegen den Code (`main` 5f80fbb1) und lesend gegen das Gerät (.70, Abbild 0.9.0
634cfaa4) geprüft. „Gerät 05.12.“ heißt: an diesem Tag in `/proc/ultar/…` oder `ulog` gelesen.

| # | Offen | Beleg bisher | Wo |
|---|---|---|---|
| 4.1a | **Mikrofon getrennt von der Ausgabe wählen.** Vorhanden: `audio.inputs`/`audio.set_input` über den Bus (`ultar-audiod` `inputs.rs`, `service.rs:set_input`; 2 Tests). Fehlt: die Wahl wird nicht gespeichert (`set_input` schreibt nichts in die Zustandsdatei); kein Aufrufer außerhalb des Tonservers – in den Einstellungen gibt es keine Auswahl; Lauf am Gerät (Kamera-Mikrofon + Lautsprecher). Nächster Schritt: Wahl in `Saved` aufnehmen, Auswahlzeile in den Einstellungen | Unit-Test; Gerät: keiner | Cloud · Gerät |
| 4.1b | **USB-Audio-Klasse 2.0.** Fehlt ganz: `drivers/kernel/uac` bindet nur Klasse 1.0 (`lib.rs`: „Audio Class 2.0 devices are not bound by this stage“; `desc.rs` erkennt Protokoll 0x20 nur, um es abzulehnen). Nächster Schritt: Deskriptoren der Klasse 2.0 (Clock Source, Formate) in `desc.rs` lesen | Code | Cloud · Gerät |
| 4.1c | **Ton im Kamera-Video.** Fehlt ganz: `apps/ultar-camera/src/video.rs` („Sound is not recorded yet“). Nächster Schritt: Aufnahmestrom des Tonservers in die Videoaufnahme mischen | Code | Cloud |
| 4.2a | **Bluetooth: Tastatur/Maus am Gerät koppeln und benutzen.** Vorhanden: HCI, L2CAP, SMP, ATT, HID – LE und klassisch (`ultar-btd/src/stack/*`; Tests `tests/classic.rs` „a_classic_keyboard_pairs_with_numeric_comparison_and_types“, `headset.rs`, `sim.rs`, `scan.rs`); Firmware wird geladen. Am Gerät: eine Kopplung im Dienstprotokoll (`btd.paired`, 05.12. 01:36 UTC; laut Inhaber ein Headset über LE). Fehlt: Beleg, dass eine gekoppelte Tastatur/Maus am Gerät tippt/zeigt und nach Neustart von selbst wiederkommt. Nächster Schritt: eine BT-Tastatur am Gerät koppeln, Eingabe und Wiederverbinden prüfen | Unit-Tests; QEMU ohne Funk (BTTEST-UINPUT); Gerät 05.12.: Firmware „bereits geladen (operativ)“, `hci0`, eine Kopplung | Gerät |
| 4.2b | **`ultar-btd` wird im Leerlauf rund 125-mal je Sekunde geweckt.** Gerät 05.12. (`/proc/ultar/rechenzeit`): 295 058 Weckungen und 29,4 s Rechenzeit in 2363 s Laufzeit. Im Code: die Hauptschleife wartet höchstens 50 ms auf ein Paket und läuft dann weiter (`runner.rs`, `Duration::from_millis(50)`), Anfragen kommen über einen Kanal ohne eigenen Weckgrund. Warum es mehr als die 20/s der Schleife sind, ist **ungeprüft** (`svcdev/hci.rs:ready` ruft bei jeder Abfrage `bt::poll`). Fehlt: Warten ohne Zeitgrenze auf HCI-Knoten und Anfragen zugleich. Nächster Schritt: `poll()` auf HCI-Deskriptor + eventfd der Anfragen, Zeitgrenze nur bis zum nächsten fälligen Zeitgeber des Stacks | Gerät 05.12. (Messung), Code | Cloud · Gerät |
| 4.2c | Ton über Bluetooth (SDP, A2DP, AVRCP, HFP, SCO): **nicht hier** – zurückgestellt, Abschnitt D. Im Stack gibt es dafür keinen Code; seit 3da1bd93 koppelt `btd` Kopfhörer mit BR/EDR und LE nicht mehr über LE, der Desktop zeigt „kein Ton“ | Code; Tests `headset.rs` | – |
| 4.3a | **WLAN: WPA2-Beitritt am Gerät nach dem MIC-Fix belegen.** Am 05.12. scheiterte am Gerät jede WPA2-Anmeldung an Zugangspunkten, die in EAPOL-Nachricht 3 das Feld „Key IV“ füllen (MIC wurde über den neu zusammengesetzten Rahmen geprüft). Behoben in bf4385d4 (`ultar-netproto` `wpa/eapol.rs:received_mic_ok`, Tests in `handshake_tests.rs` für WPA2 und WPA/WPA2 gemischt). **Am Gerät nicht belegt:** seit dem Start von 634cfaa4 kein Verbindungsversuch (Dienstprotokoll `system.netd`: nur Suchen; `/proc/ultar/wlan`: `state idle`, Suchen finden 8–12 Netze). Nächster Schritt: ein Beitritt zu „Code-Craft-tech“, im Verlauf muss `port open` stehen | Unit-Tests; Gerät 05.12.: Firmware, Suche | Gerät |
| 4.3b | **WLAN: „4 von 48“ nachmessen.** Herkunft der Zahl: Gerät (server3), 01.12., Test `t16` gegen den eigenen Test-Zugangspunkt (hostapd, WPA3, 2,4 GHz), der am Dienst vorbei in den Kern greift – 44 von 48 gut (`integration/wlan.md`). Am 03.12. geändert (7f72d44a: `ultar-netd` `wifi/join.rs:scan_again_or` sucht nach 0,4 s einmal neu), **nicht nachgemessen**; der Test `t16` liegt nicht im Repo. Die Belege „WPA2/WPA3/DHCP am Gerät“ vom 01./02.12. gelten für das WLAN „Ak“ und den Test-Zugangspunkt, nicht für jeden Zugangspunkt (siehe 4.3a; ob diese beiden das IV-Feld leer lassen, ist ungeprüft). WPA/WPA2 gemischt mit TKIP-Gruppenschlüssel (224199ab, 04.12.): gebaut, am Gerät nie gelaufen. Nächster Schritt: `t16` ins Repo holen oder durch 48 Beitritte über `wlan-beitreten` ersetzen | Gerät 01.12. (vor der Änderung) | Gerät |
| 4.3c | **WLAN-Tempo: 5 GHz bevorzugen, 802.11ac mit 80 MHz.** Liegt auf dem Zweig `fix/wlan-tempo` (29482998: `ultar-netd` `wifi/choose.rs`, `drivers/kernel/iwl/src/vht.rs`; 90b7e67e: WLAN und Kabel in den Einstellungen getrennt) – **nicht auf `main`, am Gerät ungetestet**. Auf `main`: 802.11n mit zwei Strömen, 40 MHz im 5-GHz-Band (a51ad3d7; laut Commit am Gerät auf Kanal 36 mit 300 Mbit/s geprüft – `integration/wlan.md` nennt 40 MHz noch „ungeprüft“). Nächster Schritt: Zweig am Gerät prüfen, dann zusammenführen | Zweig: Unit-Tests; Gerät: keiner | Gerät |
| 4.3d | **WLAN: gebündelte Rahmen (A-MPDU).** Auf `main` lehnt der Treiber jede Block-Ack-Sitzung des Zugangspunkts ab (`iwl_ht.rs:decline_block_ack`, `ultar-iwl` `ht.rs:addba_decline`; Test `own_ht_capabilities_and_declined_block_ack`) und öffnet selbst keine. Fehlt: ADDBA annehmen je TID, BAID und Umordnungspuffer im Empfang, A-MSDU, Bündeln beim Senden. Folge: der Durchsatz bleibt deutlich unter der ausgehandelten Rate | Code | Cloud · Gerät |
| 4.3e | **WLAN: 802.11ax/be (HE/EHT), 160 MHz, 6 GHz.** Fehlt ganz (`ultar-iwl` `cmd.rs`: „no HE/EHT in the first stage“; `lib.rs`: nur 2,4 und 5 GHz) | Code | Cloud · Gerät |
| 4.3f | **WLAN: AP-Modus** (Voraussetzung für 8.1), **Roaming, Stromsparen, Hintergrundsuche, Landeskennung.** Fehlt ganz: `genl.rs` kennt kein START_AP, in `ultar-netd` `wifi/` gibt es kein Roaming. AX201 nie gelaufen (ThinkPad zurückgestellt) | Code | Cloud · Gerät |
| 4.3g | Kleinigkeit: beim Binden meldet der Kern am Gerät `gen-iwl FEHLER: WLAN Stufe W1a: erkannt … Firmware-Ladung (W1b) folgt`, obwohl der Treiber danach läuft – die Meldung ist veraltet und führt in die Irre | Gerät 05.12. (`/proc/ultar/protokoll`) | Cloud |
| 4.4 | **Thunderbolt-Modus der Type-C-Ports in der Intel-Anzeige** (gebaut 04.12., `integration/intel-display.md` §3a; Registerablauf teils angenommen). Am Gerät nur der Fall ohne Dock: `tc=3:none,4:none,5:none,6:legacy`. Die beiden USB4-Host-Router sind am Gerät erkannt, aber nicht gestartet (`/proc/ultar/usb4`: `state=stopped`). Fehlt: jeder Lauf mit Dock/Bildschirm am Type-C-Port. Nicht am Code entscheidbar | Gerät 05.12.: nur ohne Dock | Dock + Monitor |
| 4.5a | **GPU-Kopie für den Compositor messen.** Vorhanden: `system/hal/ultar-hal-gfx/src/xeblit.rs`, `fbgpu.rs`, Beispiel `xeblit` (ebcf07a7, 30.11.); Grafikkern läuft am Gerät (`GuC 70.53.0 running`, `/dev/dri/renderD128`). Fehlt: jede Messung (Zeit je Bild mit/ohne GPU-Kopie) und der Blick auf das Bild. Nächster Schritt: Beispiel `xeblit` am Gerät laufen lassen, Zahlen nach `integration/intel-gt.md` | Code; Gerät 05.12.: nur der Grafikkern | Gerät |
| 4.5b | **iGPU am Modell-Dienst.** Vorhanden: `ultar-llm` übergibt beim Start an den Vulkan-Bau, wenn das Paket `grafik-laufzeit` da ist (`gpubuild.rs`, 1 Test; 2f46efd9, 03.12.); `llama-bench` am Gerät gemessen (03.12., `TREIBER-STAND.md` B9). Fehlt: Beleg, dass der **Dienst** am Gerät auf der iGPU rechnet (bisher nur das Messprogramm). Nächster Schritt: mit installiertem Paket eine Anfrage an den Dienst, GPU-Zeit in `/proc/ultar/gpu_busy_ns` ablesen | Unit-Test; Gerät: nur `llama-bench` | Gerät |
| 4.5c | **NPU-Inferenz.** Vorhanden: Treiber und `/dev/accel/accel0` (03.12., über VFIO: NPUTEST/ACCELTEST); am Gerät erkannt, aus (`NPU 3720 … off; powered down until used; 0 interrupt(s)`, MSI-Vektor 0x90). Fehlt: Stufe N4 – Intels Laufzeit (Level Zero) mit Compiler und OpenVINO, ein Netz, das rechnet, und ein NPU-Zweig in `ultar-llm` (außer `tools/kern-test/npu-laufzeit` greift nichts auf `/dev/accel` zu); kein Auftrag direkt am Gerät | VFIO 03.12.; Gerät 05.12.: nur Erkennung | Gerät |
| 4.6 | **virtio-gpu:** Unterbrechungen statt Abfragen, Schadbereiche, zweiter Scanout, Abmelden. Unverändert offen; im Code bestätigt: das Bild wird vom Zeitgeber aus verglichen und gesendet, es wird der erste eingeschaltete Scanout genommen (`drivers/virtio_gpu.rs`). Nie auf einem Cloud-Wirt gelaufen (`integration/virtio-gpu.md`) | QEMU 04.12. | Cloud + QEMU |
| 4.7b | **xHCI mit Unterbrechung: im Code abgeschaltet**, nicht nur unbelegt. `gen_xhci.rs`: `USE_INTERRUPT = false` seit 04.12. – mit der Unterbrechung blieb der Beelink stehen (einmal beim Anmelden der Ports, in drei Starts fror das System ein, sobald sich der Zeiger bewegte). Ursache laut Kommentar: der Handler holt Eingabeberichte im Interrupt-Kontext (`irq.rs:on_interrupt` → `pump_input`). Am Gerät gibt es folglich keine Zeile `[xhci] … interrupt vector`; Eingabe wird abgefragt. Fehlt: neuer Entwurf (Handler quittiert und weckt nur, das Lesen geschieht außerhalb). Das ist die im Code belegte Verbindung zum Hänger aus 1.2; ob es dessen einzige Ursache war, ist ungeprüft | Code; Gerät 05.12.: abgefragt | Cloud · Gerät |
| 4.7c | **AHCI mit Unterbrechung: am Beelink nicht belegbar** – das Gerät hat keinen AHCI-Controller (keine Bindung im Startprotokoll; die Zeile `ahci: auto; 0 interrupt(s) … waits poll` ist der leere Zähler). Gebaut 03.12., in QEMU belegt 04.12. Fehlt: ein Rechner mit SATA-Platte | QEMU | anderes Gerät |
| 4.7d | **HDA mit Unterbrechung: eingerichtet, Wirkung unbelegt.** Am Gerät: `[hda] interrupt vector 0x91`. Der Zähler (`gen_hda/irq.rs:count`) wird nirgends ausgegeben. Fehlt: Zähler in `/proc/ultar/geraet`, dann ein Lauf mit Wiedergabe. Nächster Schritt: Zähler ausgeben | Gerät 05.12.: nur der Vektor | Cloud · Gerät |
| 4.7e | Hinweis: am Gerät feuert Vektor 0x42 rund 16 000-mal je Sekunde – **nicht zugeordnet** (wird gesondert untersucht; laut Startprotokoll liegt die Grafik auf 0x41, NPU 0x90, HDA 0x91, NVMe 0x92/0x93, E610 0x94/0x95) | Gerät 05.12. | Gerät |
| 4.8a | **E610 mit 10 Gbit/s und Durchsatz.** Am Gerät läuft das Netz des Rechners über die Karte: `eth1` Verbindung steht mit 100 Mbit/s, DHCP gebunden, MSI-X; `eth0`: Kabel steckt, keine Verbindung, Schleifentest gut. Fehlt: Verbindung mit 10 Gbit/s an einer passenden Gegenstelle und eine Durchsatzmessung | Gerät 05.12.: 100 Mbit/s | Kabel/Gegenstelle |
| 4.8b | **SD-Karte lesen und schreiben.** Schreiben ist gebaut (03.12., `gen_sdhci.rs:write`/`write_chunk`, CMD24/25) – die frühere Angabe „SD-Schreiben fehlt noch“ war falsch. Am Gerät: Controller 1217:9863 erkannt, „keine Karte eingelegt“. Fehlt: jeder Lauf mit Karte. Der Treiber fragt ab (keine Unterbrechung) | Code; Gerät 05.12.: ohne Karte | SD-Karte |
| 4.8d | **NVMe-Schreibtest auf eigener Partition.** Schreiben über das Dateisystem ist am Gerät belegt (02.12.: 491 MB, Prüfsummen, auch nach Neustart – `TREIBER-STAND.md` B6). Ein Schreibtest auf einer eigenen Testpartition wurde im Repo nicht gefunden. Offen ist zu entscheiden, ob er noch gebraucht wird; Grenze dabei: höchstens 256 MiB je Datei | Gerät 02.12. (über Dateisystem) | Gerät |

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
Am 05.12.2026 gegen den Code geprüft (`main` 5f80fbb1).

| # | Offen | Wo |
|---|---|---|
| 8.1 | **Hotspot: nicht begonnen.** Es fehlen alle vier Teile: Weiterleiten zwischen Karten mit NAT im Kern, ein DHCP-Server (`ultar-netproto/src/dhcp` ist nur der Client), der Anmelde-Teil eines Zugangspunkts (WPA2/WPA3) und der AP-Modus im WLAN-Treiber (4.3f); es gibt weder eine Bus-Meldung noch eine Einstellung dafür. Beleg: keiner. Nächster Schritt: AP-Modus (4.3f), nur am Gerät prüfbar | Cloud · Gerät |
| 8.2a | **Netz N3-Rest.** Vorhanden: Wahl im Netzdienst mit Aufschlägen für getaktet, Energiesparen, festen Wert (`ultar-netd/src/metric.rs`, Unit-Tests). Fehlt: die Quellen – `service.rs` setzt `metered: false` fest, nichts kommt aus `ultar-settingsd`; Messung der Internet-Rate; mehrere WLAN-Karten. N1–N3 am Gerät mit Kabel **und** WLAN zugleich: nie gelaufen (am 05.12. nur `eth1`, WLAN ohne Verbindung). Beleg: QEMU (`netz-zwei.sh`), Unit-Tests | Cloud · Gerät |
| 8.2b | **Netz N4–N6:** Einstellungen je Netz (Rolle, Metrik, getaktet), Regeln je Zelle und Split-DNS, Brandmauer je Schnittstelle. N4: eine Einstellung „getaktet je Netz“ gibt es nicht (nur `updates.metered` des Updaters); die getrennte Anzeige von WLAN und Kabel liegt auf `fix/wlan-tempo` (90b7e67e), nicht auf `main`. N5/N6: am Code **ungeprüft**. Roaming: siehe 4.3f | Cloud |
| 8.2c | **Ton T2–T6.** T1 (Ausgabe umschalten, `audio.set_output`) ist gebaut. T2 (Standard-/Kommunikationsgerät, Gerät je App): fehlt – der Bus kennt nur eine Ausgabe und eine Aufnahme für alle (`ultar-bus/src/messages/audio.rs`). T3–T6 sind im Repo **nicht beschrieben** (`integration/netz-ton-mehrfach.md` nennt sie nur beim Namen; der Plan liegt im Projektdokument). Nächster Schritt: T3–T6 in das Fachdokument übernehmen; dort ist auch „USB-Ton am Gerät noch nicht“ überholt (siehe Erledigt 4.1) | Cloud |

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
| 4.1 (Teil) | USB-Tonkarten (Klasse 1.0) am Gerät: Headset spielt und nimmt auf, Kamera- und reines Mikrofon nehmen auf; reine Mikrofone als `mic-usb<N>` | Gerät 02.12. (`TREIBER-STAND.md` B1); 05.12. gelesen: `mic-usb0`, Aufnahme 16 kHz |
| 4.2 (Teil) | Bluetooth-Firmware im Release-Bau, wird am Beelink geladen; Controller `hci0` offen, eine Kopplung im Dienstprotokoll | Gerät 05.12. |
| 4.7a | NVMe mit MSI-X und Startwächter (beide Platten, Vektoren 0x92/0x93; 114 Unterbrechungen, 0 Fertigmeldungen ohne; `start guard: start confirmed`) | Gerät 05.12. |
| 4.8a (Teil) | E610: Verbindung mit Gegenstelle, DHCP und Verkehr über `eth1` (100 Mbit/s, MSI-X) | Gerät 05.12. |
| 4.8c | VT-d mit beiden Einheiten: `VT-d 7.0: 2/2 unit(s) on`, DMA-Schutz bis 100 352 MiB | Gerät 05.12. |

## Regeln

Kleine Schritte; vor jedem Merge `ultar-check all` und die betroffenen Tests; gemeinsame Kern-Dateien nicht parallel
ändern; nichts als „geprüft“ melden, was nicht gelaufen ist.
