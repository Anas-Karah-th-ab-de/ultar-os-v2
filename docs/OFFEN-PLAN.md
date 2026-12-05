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
Plan: `docs/HELFER-AYO-PLAN.md`; Dienst: `docs/integration/ultar-agentd.md`. Am Code geprüft 05.12. (`main` 5f80fbb1).
Je Zeile: **Fehlt** · **Vorhanden** · **Nächster Schritt**.

| # | Offen | Beleg bisher | Wo |
|---|---|---|---|
| 5.1a | **Modell als Vorgabe.** Fehlt: ein Lauf des Helfers mit einem Modell von 1,5–3 Mrd. Parametern und danach die Festlegung. Vorhanden: Eintrag „Qwen3 1.7B“ im Katalog und `recommend()` (`ultar-llm/src/models.rs`); `rootfs/etc/ultar/llm.toml` nennt kein Modell (alles auskommentiert). Nächster Schritt: die 18 Anfragen aus `ultar-agentd.md` („Echtes Modell“) mit Qwen3 1.7B über `ultar-llm` laufen lassen | keiner für diese Größe · Gerät (03.12.): 35B-Modell über `llama-server`, 9 von 9 | .8 · Gerät |
| 5.1b | **Antwort Stück für Stück.** Fehlt: der Weg bis zur Karte – `ultar-llm-bus` fragt mit `"stream": false` (`src/backend.rs`), `Thinker::think` in `ultar-agentd` gibt einen ganzen Text zurück (`src/model.rs`), `llm.complete` hat kein Teilstück. Vorhanden: `ultar-llm` selbst kann es (`src/http.rs` `text/event-stream`, `client::chat_stream`). Nächster Schritt: Vertrag für Teilstücke am Bus festlegen (`llm.*`/`agent.progress`) | Code | Cloud |
| 5.1c | **`ultar-llm` im Abbild.** Im Baum seit 03.12. (2f46efd9): Programm in `PROGRAMS`, Dienstdatei `llm` in `SERVICES_UP` (`tools/vm/make-vmware.sh`), Benutzer 810, Recht `compute`, Start bei Bedarf über `ultar-llm-bus`. Die Einstellungsdatei `/etc/ultar/llm.toml` kopiert der Bau **nicht** (nur `init`, `ids`, `bus-policy`, `compositor-rights`, `devd-seat`); der Dienst braucht sie nicht (`src/config.rs`: Gerätevorgaben, dann die Dateien, die es gibt). Am Gerät (Abbild 634cfaa4) am 05.12. kein `llm.toml` gesehen – ob damit die Einstellungs- oder die Dienstdatei gemeint ist und ob `/usr/bin/ultar-llm` da ist, ist **ungeprüft**. Nächster Schritt: am Gerät `/usr/bin/ultar-llm` und `/etc/ultar/services/llm.toml` nachsehen | gebaut (Bau-Skript gelesen) | Gerät |
| 5.1d | **Bau für die Grafikeinheit.** Fehlt: der Release-Bau übergibt ihn nicht – `tools/release/*.sh` setzt `LLM_GPU_DIR` nirgends, also kein `/usr/lib/ultar/llm-gpu` im Abbild. Vorhanden: `scripts/build-ultar-llm-gpu.sh` (Vulkan, gegen `grafik-laufzeit`), Übergabe in `ultar-llm/src/gpubuild.rs`, Schalter `LLM_GPU_DIR` in `make-vmware.sh`. Am Gerät lief am 03.12. `llama-server` aus dem Paket `llama`, nicht dieser Bau. Nächster Schritt: Skript auf .8 laufen lassen, `LLM_GPU_DIR` in `build-release.sh` setzen | gebaut, kein Lauf | .8 · Gerät |
| 5.1e | **Nachdenken abschalten.** Vorhanden: `ultar-llm/src/llama.rs` gibt bei verlangter JSON-Form oder `/no_think` einen leeren Denk-Block vor – nur wenn die Architektur des Modells mit `qwen3` beginnt. Fehlt: dasselbe für andere Modelle; ein Lauf mit dem 35B-Modell über `ultar-llm` (der Lauf vom 03.12. brauchte `--reasoning-budget 0` an `llama-server`). Nächster Schritt: mit 5.1d am Gerät prüfen | Code | Gerät |
| 5.1f | **`/pkg` beim Start.** Vorhanden: der Kern zeigt `/data/pkg` unter `/pkg`, mit Entwicklerzugang auch `pkg` einer anderen eingehängten Platte (`kernel/ultar-kern/src/fs.rs` `packages()`, `isolation/mount.rs`, seit 03.12. acfb9bd4). Fehlt: ein Beleg am Gerät (Kernprotokoll „`[fs] packages: /pkg shows …`“) | gebaut | Gerät |
| 5.2a | **Reiter „Bildschirm“ und „Markierung“.** Fehlt: die Reiter selbst – `MODES` in `platform/ultar-desktop/src/model/helper.rs` hat nur Auto, Allgemein, Handeln; die Sicht des Plans (H3: `sight.focus`/`tree`/`at`/`region`) gibt es als Vertrag nicht. Vorhanden: `AskMode::Screen`/`Clip` und `Ask::attach` am Bus (`messages/agent.rs`), der Dienst behandelt beide als „nur schauen“ (`ultar-agentd/src/service.rs`), Texte für die Reiter (`view/helper.rs`), Werkzeug `see_screen` (fragt im Systemdialog, liest den Bildschirmtext über `ultar-captured` und die Texterkennung). Nächster Schritt: entscheiden, ob die Reiter vorerst mit `see_screen` statt mit dem Bedienbaum arbeiten | Code (Vertrag, Dienst) | Cloud |
| 5.2b | **„Text scannen“.** Vorhanden im Bildbetrachter: `apps/ultar-images/src/text.rs`, `app_text.rs` (Befehl `images.text`, alles kopieren), Test `tests/text.rs` (seit 03.12., 95d34956). Fehlt: derselbe Befehl in Kamera, Dateien und PDF (kein Aufruf von `ocr.read` dort); ein Lauf am Gerät. `docs/integration/texterkennung.md` Zeile 4 („Oberfläche fehlt“) ist überholt | Linux (Tests vorhanden, hier nicht ausgeführt) | Cloud · Gerät |
| 5.3a | **P3 Gedächtnis und Aufgaben, Rest.** Fehlt: Fälligkeit und Erinnerungskarte, Seite „Was der Helfer weiß“ in den Einstellungen (kein Busaufruf dafür), Ändern einer Notiz, Ringe, Ablage je Person (der Dienst unterscheidet keine Personen), Lauf mit echtem Modell. Vorhanden: 7 Werkzeuge (`remember`, `recall`, `forget`, `task_add`, `tasks`, `task_done`, `task_delete`) in `ultar-agentd/src/toolbox_memory.rs`, `memory.rs`, `shelf.rs`; Tests `memory_tests.rs`, `tests/memory.rs`. Nächster Schritt: Busaufruf zum Lesen/Löschen und die Einstellungsseite | Linux | Cloud |
| 5.3b | **P5 Vorschläge und „Gewohnt“.** Fehlt ganz: kein `proactive`, `start_usual`, `session.snapshot` im Baum | keiner | Cloud |
| 5.3c | **P6 Dateien und Netz.** Fehlt: lokaler Index, Antwort mit Quellenstelle, `web.lookup` (kein Treffer im Baum). Vorhanden: Dokumente lesen über Ultar Office (`toolbox_office.rs`, `tests/office.rs`) | Linux (nur Office-Werkzeuge) | Cloud |
| 5.4 | **Gestalt der Karten, Handy-Blatt.** Fehlt: Ecke, Randleuchten, Figur (kein Treffer in `ultar-desktop/src/view/helper.rs`); in `platform/ultar-mobile` kein Aufruf von `agent.*` – das Handy hat kein Blatt des Helfers. Vorhanden: Blatt und Karte am Desktop (`agent.card`, `tests/helper.rs`, 7 Tests). Nächster Schritt: freigegebene Tafel | Linux (Desktop-Blatt) | Cloud |
| 5.5a | **Werkzeuge für den Store.** Fehlt: jedes Werkzeug (in `tools.rs` keines; der Store ist nur als App-Name zum Öffnen bekannt, `msg.rs`) und ein Vertrag des Stores am Bus | keiner | Cloud |
| 5.5b | **`updates`, `update_check`, `drivers` am Gerät fragen.** Vorhanden: `toolbox_update.rs` (2 Tests), `toolbox_system.rs` (`drivers`). Fehlt: eine Anfrage am Gerät | gebaut | Gerät |

Hinweis vom Gerät (05.12., kein Arbeitspunkt): `ultar-voiced` verbraucht im Leerlauf rund 3 % eines Kerns.

### 6. Verbund
**Was „Verbund“ im Abbild ist:** Im Release- und im Installationsabbild (`tools/vm/make-vmware.sh`) läuft der Dienst
**`mesh`** (`ultar-mesh`, v2) als Benutzer 833 ohne Kern-Recht; er tut nichts, bis die Person `mesh.enabled` einschaltet
(Vorgabe aus). **`verbund`** (`ultar-verbund`, v1, root) ist nur eine Dienstdatei im Baum und liegt allein auf der
Kern-Testplatte (`tools/kern-test/make-test-disk.sh`, von Hand zu starten) – in keinem Release-Abbild.
**Lieferung ohne Verbund:** Der Installer führt „mesh“ als wählbaren Teil und hält die Wahl in `selection.toml` fest
(`ultar-installer-ui/src/components.rs`, `firstboot_settings.rs`); der Teil hat keine Pakete, und eine Wirkung der
Abwahl auf Dienst oder Abbild ist im Installer nicht zu finden (ungeprüft, ob anderswo). Ein Bau ohne `ultar-mesh`
hat keinen Schalter in `make-vmware.sh` – siehe 6.6.
Einzelheiten: `docs/integration/ultar-mesh.md`, `docs/integration/file-picker.md`, `docs/integration/ultar-bus.md`.

| # | Offen | Beleg bisher | Wo |
|---|---|---|---|
| 6.1a | **Speichern über den Starter am Gerät – 2 Befunde** (`ultar-launcher/tests/handover.rs`, Gerät 05.12., Abbild 634cfaa4, 10 von 16): (a) `an_app_saves_through_the_launcher_and_a_refused_save_leaves_the_file_whole` – das zweite `kept.save()` gibt `PermissionDenied` (Zeile 929); (b) `saving_into_a_file_handed_over_replaces_it_whole_or_not_at_all` – der Deskriptor der Kopie hat nach dem Speichern eine andere Inode-Nummer als die Datei (Zeile 874). Ursache ungeklärt (Kern: `renameat`/Inode-Nummern, oder Test). Nächster Schritt: beide Tests einzeln am Gerät mit Kernprotokoll wiederholen | Gerät (05.12.): 10/16 · Linux: grün laut Fachdokument (05.12.) | Gerät · Kern |
| 6.1b | **Verweis-Prüfungen am Gerät nicht gelaufen:** 4 Tests in `handover.rs` und 1 in `ultar-mesh/tests/files_gate.rs` brechen ab, weil `symlink()` im flüchtigen Baum (`/tmp`) am Gerät `EPERM` gibt – die Ablehnung eines Verweises ist dort also unbelegt. Nächster Schritt: die Tests legen den Verweis auf der Datenplatte an (oder melden „NICHT GEPRÜFT“ statt Fehler) | Gerät (05.12.): `files_gate` 6/7, `fd_pass` 5/5 · Linux: 7/7 laut Fachdokument (05.12.) | Cloud · Gerät |
| 6.1c | **Starter und Verbund als echte Dienste zusammen:** `ultar-launcher` und `ultar-mesh` als Prozesse am echten Bus, mit `--files launcher` (so in `services/mesh.toml`), sind in keinem Test und an keinem Gerät gelaufen; die Tests fahren den Code beider Seiten an echten Brokern. Nächster Schritt: Lauf mit zwei Geräten (6.2) | keiner | Geräte |
| 6.1d | **„An Gerät senden“ ohne Menüeintrag.** Vorhanden: Befehl und Logik in „Dateien“ (`apps/ultar-files/src/update.rs` `send_to_device`, `tests/send.rs`), Schein des Starters. Fehlt: der Menüeintrag (keine freigegebene Tafel, Stufe D0); mehrere Dateien, Ordner, Laufwerk | Linux | Inhaber (Tafel) · Cloud |
| 6.2 | **Zwei echte Geräte:** koppeln, gegen den echten Konto-Server, Rundruf im echten Netz – nie gelaufen. Am Code nicht entscheidbar. Vorhanden: `ultar-mesh/tests/pairing.rs` (6), `network.rs`, `relay.rs` (3) unter Linux; `live_server.rs` (gegen den echten Server) ist nicht gelaufen. Es fehlt ein zweites Gerät mit dem Abbild | Linux | Geräte + Server |
| 6.3a | **Beglaubigung auf dem echten Server ausrollen** (erst Geräte, dann Server; Schema 4 lässt kein Zurück, `server/ultraos-server/DEPLOY.md` §8). Vorhanden: `server/ultraos-server/src/mesh_binding.rs`, `tests/verbund_binding.rs`, `server/cloud-e2e` | Linux | Inhaber |
| 6.3b | **Beglaubigung ohne Frische:** kein Ablauf, keine Einmalzahl (`ultar-mesh/src/binding.rs`); wer Verbund-Schlüssel und Beglaubigungsdatei kopiert, weist sich weiter aus. Eine zurückgezogene Datei beendet eine stehende Verbindung nicht. Nächster Schritt: Ablaufzeit in die signierten Bytes (Geräte und Server zugleich) | Code | Cloud + Server |
| 6.3c | **Relais-Zustand nicht in den Einstellungen:** steht in `Relay::state()` und im Protokoll, nicht in `MeshState` am Bus (`messages/mesh.rs`); `apps/ultar-settings` kennt kein Relais. Ein abgewiesenes Gerät heißt dort „nicht gekoppelt“ ohne Grund | Code | Cloud |
| 6.3d | **Bindung am Gerätepaar belegen** (hängt an 6.2) | Linux (`tests/binding.rs`, 11) | Geräte |
| 6.3e | `ultar-verbund` (v1) sendet keine Beglaubigung (kein Treffer im Quelltext) – betrifft nur die Kern-Testplatte, kein Release-Abbild. Kein Arbeitspunkt, solange v1 nicht ausgeliefert wird | Code | – |
| 6.4 | **„Dort weitermachen“.** Fehlt: Dialog auf der empfangenden Seite nach Tafel; der Browser meldet keine Aktivität (kein Treffer in `apps/ultar-web`); Ultar Office ungeprüft; ungespeicherte Änderungen und die Stelle in der Datei reisen nicht. Vorhanden: Dokument, Tabelle, PDF melden ihre Datei über `launcher.file_offer` (`set_activity` in `apps/ultar-doc`, `ultar-sheet`, `ultar-pdf`; Editor laut Fachdokument über `ultar-pick` – ungeprüft); Test `the_file_open_in_an_app_goes_with_its_activity_…` (`files_gate.rs`). Vom Handy aus: zurückgestellt (Abschnitt D) | Linux | Cloud |
| 6.5a | **`jobs` am Gerät parallel:** nacheinander (`--test-threads=1`) 10 von 10, parallel 3 von 10 (`StartFailed`/`Platform(Groups)`) – vermutlich stoßen die Tests im echten Gruppenbaum zusammen, ungeklärt. Nächster Schritt: klären, ob zwei Zellen zugleich am Gerät gehen (`max_running` > 1) oder nur die Tests sich stören | Gerät (05.12.): 10/10 nacheinander, 3/10 parallel · QEMU: 10/10 | Gerät |
| 6.5b | **Verbund und Starter zusammen als echte Dienste** für Rechenaufgaben: nicht gelaufen (`ultar-mesh/tests/job_cell.rs` nutzt einen Ersatz für die Zellen) | Linux (2) | Geräte |
| 6.5c | **Im Abbild wird nichts verliehen:** `services/mesh.toml` hat kein `--jobs`, niemand legt `/data/ultar/jobs` an, `mesh.share_compute` ist aus. Entscheidung des Inhabers. Eigene Aufträge des Geräts laufen ohne Zelle (`ultar-mesh/src/compute.rs` kennt keine) | Code | Inhaber |
| 6.6 | **Abbild ohne Verbund auf Kundenwunsch.** Fehlt: ein Schalter im Bau, der `ultar-mesh`, `services/mesh.toml`, die Brandmauer-Regel für Port 47810 und die Verbund-Seiten weglässt, und ein Test dazu; heute ist „ohne Verbund“ nur „ausgeschaltet“ (`mesh.enabled` aus). Nächster Schritt: Entscheidung des Inhabers, ob „aus“ genügt | keiner | Inhaber · Cloud |

### 7. Vor der Freigabe (Sicherheit)
Fahrplan und Begründungen: `docs/ROADMAP-SECURITY.md`; Entscheidung: `docs/ARCHITECTURE-DECISION-SECURITY.md`.

| # | Offen | Beleg bisher | Wo |
|---|---|---|---|
| 7.1a | **Konsolen-Sperre am Gerät.** Am Gerät ist der Entwicklerzugang **an** (`/data/ultar/entwickler/an`, SSH 2222 nur mit Schlüssel) – die Konsole ist dort also gewollt offen, die Sperre ließe sich nur nach Umschalten (`…/aus`) prüfen. Vorhanden: `shell::console_open`, `tools/kern-test/konsole-zu.sh` (17 Prüfungen, zuletzt 05.12.). Nächster Schritt: Inhaber entscheidet, ob am Gerät umgeschaltet wird oder QEMU genügt | QEMU | Inhaber · Gerät |
| 7.1b | **Fernprüfung nur im Laborbau.** Vorhanden: cargo-Feature `ferntest` (`kernel/ultar-kern/Cargo.toml`); ohne es ist `ferntest_off.rs` eingebunden (liest die Merkdatei nicht); kein Bau-Skript in `scripts/`, `tools/`, `.github/` nennt das Feature. Am Gerät nur mittelbar: Kernprotokoll ohne Zeile „ferntest“, auf der Startpartition nur `ultar/ferntest.aus`; das Kernabbild ist am Gerät nicht lesbar. Fehlt: ein Test, der das Release-Kernabbild auf das Feature prüft | Code · Gerät (05.12., mittelbar) | Cloud |
| 7.2 | **Rest, laut Entscheidung des Inhabers (05.12.) keine Arbeit vor der Freigabe:** `updated` läuft als uid 0 (ohne `file_admin`) und darf in root-eigene Ordner schreiben, also auch `/data/ultar/entwickler/an` und `authorized_keys` anlegen – nach einem Neustart wäre das der Entwicklerzugang. Schließt erst `updated` mit eigenem Benutzer (`rawpart::open` nach Gruppe 841; `ROADMAP-SECURITY.md` „Offen 1“). Alles andere aus 7.2 steht unter „Erledigt“ | Code | Kern |
| 7.3a | **Kein geprüfter Start auf dem Ultar-Kern.** `stage0` (`system/core/ultar-secure/src/bin/stage0.rs`) ist ein Programm für den Linux-Kern: es ruft `veritysetup` (dm-verity) und `switch_root`. Im Abbild fehlt es (nicht in `PROGRAMS` von `make-vmware.sh`); den ersten Prozess `ultar-init` startet der Kern selbst (`shell.rs` `spawn_init`). Der Ultar-Kern und der Lader haben keine Verity-Prüfung (kein Code in `kernel/ultar-kern`, `kernel/ultar-loader`). Nächster Schritt: Entscheidung des Inhabers – Prüfung der Systempartition im Kern/Lader bauen oder für Release 1 als bekannte Lücke führen | Linux (17 Tests in `ultar-secure`: Signatur, Zähler, Konfiguration) | Inhaber · Kern |
| 7.3b | **Verity-Wurzel wird geschrieben, aber nie gelesen (K5):** der Updater trägt sie aus dem Manifest in den Slot-Datensatz ein (`ultar-update/src/apply.rs`, `ultar-slots/src/meta.rs`); beim Start liest sie niemand (`integration/boot-ab.md` §6) | Code | Kern |
| 7.3c | **Kein Bauschritt erzeugt Hash-Baum und `verity.conf`:** im Baum nur das Signieren (`tools/release/vps/sign-verity.sh`, `uverity-sign`); `mkverity.sh` gibt es nicht (`integration/verity-start.md` §5). Ob `build-release.sh` eine Wurzel ins Manifest schreibt: ungeprüft | Code | Cloud |
| 7.3d | Zähler gegen ältere Fassungen liegt auf der Platte, nicht im TPM/in einer EFI-Variable; TPM steht in Abschnitt C | Code | nach Release 1 |
| 7.4 | **Anruf-Bildschirm gegen den echten Anrufdienst.** Fehlt: ein Lauf in QEMU oder am Gerät, in dem `ultar-calld` klingelt und das Band über dem Sperrbildschirm steht – `tools/kern-test/telefon-e2e.sh` fährt nur Anrufdienst und Telefon-App ohne Bildschirm. Vorhanden: Band in `platform/ultar-desktop/src/app/sysdialog_call.rs`, `dialog/call.rs`; Rolle `ui.call-screen` für Benutzer 815 (`compositor-rights.toml`), Ebene im Compositor (`state/layers.rs` `call_band`); Tests `ultar-desktop/tests/call_band.rs` (6), `ultar-compositor/tests/call_screen.rs` (9). Nächster Schritt: `desktop-e2e.sh` um einen eingehenden Anruf erweitern | Linux (Tests vorhanden, hier nicht ausgeführt) | QEMU · Gerät |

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
| 5.1 (Teil) | `ultar-llm` und seine Dienstdatei sind im Abbild-Bau (`tools/vm/make-vmware.sh`, seit 03.12.); `/pkg` zeigt der Kern beim Start (`fs.rs` `packages()`); Nachdenken aus für Qwen3-Modelle bei JSON-Form (`llama.rs`) | gebaut (Code gelesen 05.12.); am Gerät offen: 5.1c–f |
| 5.2 (Teil) | „Text scannen“ im Bildbetrachter (`apps/ultar-images`, 03.12.) | Linux |
| 6.1 (Teil) | Deskriptor-Übergabe am Bus (`fd_pass`) am Gerät; Dateien gehen nur über den Starter und nur nach der Wahl der Person (`launcher.file_send`, Schein, Angebot der offenen Datei) | Gerät 05.12.: `fd_pass` 5/5 · Linux: `files_gate.rs` 7, `handover.rs` 16 |
| 6.5 (Teil) | Rechenaufgaben nur in einer eigenen Zelle des Starters (`launcher.job_run`); der zehnte Test (`a_job_reaches_nothing_outside_its_cell`) geht auch am Gerät | Gerät 05.12.: 10/10 nacheinander · QEMU 10/10 |
| 7.2 | Dienste als root aufgeteilt. `seat` läuft am Gerät als Benutzer 848 mit dem einen Kern-Recht `device_nodes` (Maske 0x10000). Bewusst root, begründet (Entscheidung des Inhabers 05.12.): `updated`, `firstboot`, `verbund` – die drei Einträge von `ROOT_ALLOWED` in `system/core/ultar-init/tests/shipped_services.rs`, wortgleich in der Dienstdatei – und der Entwickler-Zugang `ultar-sshd`, den der Kern selbst startet und der deshalb nicht in `ROOT_ALLOWED`, sondern in `KERNEL_STARTED` steht (`ultar-init/tests/kernel_started.rs`: nur mit Schalter). Im Release-Abbild läuft davon als root nur `updated`, im Installationsabbild einmal `firstboot`; `verbund` (v1) liegt in keinem Release-Abbild, dort läuft `mesh` als Benutzer 833 | Gerät 05.12. (`/proc/ultar/rechte`, Abbild 634cfaa4) · QEMU · Tests |
| 7.3 (Teil) | `stage0` prüft `verity.sig` gegen den eingebauten Schlüssel, Zähler gegen ältere Fassung | Linux (17 Tests) |
| 7.4 (Teil) | Anruf-Band in `ultar-sysdialog` (Rolle `ui.call-screen`) | gebaut |
| 4.2 (Teil) | Bluetooth-Firmware im Release-Bau, wird am Beelink geladen | Gerät |

## Regeln

Kleine Schritte; vor jedem Merge `ultar-check all` und die betroffenen Tests; gemeinsame Kern-Dateien nicht parallel
ändern; nichts als „geprüft“ melden, was nicht gelaufen ist.
