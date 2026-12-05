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
Am Code geprüft 05.12. (`main` 5f80fbb1). Je Zeile: was fehlt · was da ist · nächster Schritt.

| # | Offen | Beleg bisher | Wo |
|---|---|---|---|
| 1.1a | **Fehlt:** `cargo test --workspace` als Schritt der CI. **Vorhanden:** `tools/kern-test/ci.sh` (Z. 92–106) lässt nur die Unit-Tests von acht Treiber-Crates laufen (`intel-display`, `intel-gt`, `intel-npu`, `usb4`, `uac`, `dl3`, `lvm`, `ext4`); der ganze Arbeitsbereich läuft nur von Hand (`tools/remote/integ-check.sh`: `cargo test --workspace --no-fail-fast`). **Nächster Schritt:** diesen Aufruf als Schritt in `ci.sh` aufnehmen, einen grünen Lauf festhalten | Code. QEMU: CI-Läufe m23/m24 (04.12.) je 90 Prüfungen ohne Fehler (Protokolle bei dieser Prüfung nicht eingesehen) | .8 |
| 1.1b | **`vmware-input-e2e` Lauf `usb-xga` ist unstet:** am 05.12. einmal rot, zweimal grün; im Lauf zu 3.7 S4 grün. Die Meldung „high contrast did not survive a restart“ kommt aus `tools/vm/vmware_input_gate.py:701` (Prüfung der Bedienungshilfen am Sperrbild: nach `system_reset` muss binnen 120 s ein Bild mit über 60 % schwarzem Grund kommen). **Ursache ungeklärt;** am Code nicht entscheidbar, ob die Einstellung nicht gespeichert wurde oder das Bild zu spät kam. **Nächster Schritt:** `INPUT_RUNS=usb-xga REPEAT=5`, beim roten Lauf das Bild `a11y-restart` und die gespeicherte Einstellung sichern | QEMU, unstet | .8 |
| 1.2a | **Hänger in der Geräteerkennung** am Beelink (Startbild 35 %, nicht bei jedem Start): Ursache **ungeklärt**. Mit Abbild `634cfaa4` laut Inhaber „keine Hänger“ – ein Start ohne Hänger ist kein Beweis. Am Code: 35 % ist `startseite::startbild(35, "p_hw")` in `main.rs:220`; bis 60 % (`p_net`, Z. 239) laufen `pci::init_ecam`, `pci::scan` und die Treiber. **Fehlt:** ein Start mit Protokolltext auf dem Bildschirm – ein installiertes System startet immer ruhig (`ruhig = sprache::FEST`, `main.rs:171`), einen Schalter dagegen gibt es in `main.rs` nicht; das Protokoll geht nur an die serielle Leitung und in `klog` (64 KB). **Nächster Schritt:** Schalter für lauten Start (oder die letzte `klog`-Zeile nach dem Neustart durch den Wachhund sichern), dann die letzte Zeile festhalten. Verdacht (unbelegt): Unterbrechungen von USB/Ton/NVMe, siehe 4.7 | Gerät: Start mit `1e1526d`, `b9056da5`, `634cfaa4`; kein Beleg zur Ursache | Gerät · Inhaber |
| 1.2b | Am Gerät noch zu prüfen (am Code nicht entscheidbar): Dienste wecken/schlafen, Kamera-App, Texterkennung, Helfer-Blatt, Themenpaket, zwei Netze, Ton-Ausgabe | keiner | Gerät · Inhaber |

### 2. Store und Startpakete
Signieren und Veröffentlichen läuft über das Firmenportal und den Release-Server (`docs/integration/portal-publish.md`).
Am Code geprüft 05.12. (`main` 5f80fbb1).

| # | Offen | Beleg bisher | Wo |
|---|---|---|---|
| 2.1a | **Paketsatz vom 04.12. – Veröffentlichung unbelegt.** Im Repo: `tools/release/apps.list` nennt 16 Apps (mit `ultar-web`, `ultar-phone`, `ultar-camera`) und `ultar-office-suite` (Commit f90ecb8c: „Bau und Prüfung auf .8 folgen“). `portal-publish.md` („Status on the release server“, 05.12.) nennt Veröffentlichungen nur vom 02. und 03.12. – für den Satz vom 04.12. steht nichts. Ein Lauf von `tools/release/live-check.sh` ist nirgends vermerkt. **Nicht am Code entscheidbar.** **Nächster Schritt:** auf dem Release-Server `result.json` des letzten Baus ansehen, dann `live-check.sh` laufen lassen und das Ergebnis in `portal-publish.md` eintragen | Über das Portal mit echtem Signierdienst veröffentlicht: Store 02.12. (store-0.8.0) und 03.12. (store-0.8.2), System-Update 0.9.0 und drei Laufzeit-Komponenten am 03.12. | Inhaber |
| 2.1b | **Hochgeladene ZIPs bleiben liegen** (am Code bestätigt, nicht mehr „ungeprüft“): `tools/release/vps/portal-publish.sh` löscht nach der Arbeit nur die Anfrage (`rm -f -- "$req"`, Z. 206), `<builds>/<id>/upload.zip` nie. **Nächster Schritt:** nach `result.json` mit `ok=true` das ZIP löschen (im Agenten oder im Portal), Prüfung in `test-portal-publish.sh` ergänzen | Code | Cloud |
| 2.2 | **Der Installer bietet 5 von 12 Komponenten an, für die es kein Paket gibt:** Kommunikation, Verbund, Helfer, Firefox, Container – `Component::catalog_ids` gibt für sie `&[]` zurück (`platform/ultar-installer-ui/src/components.rs:75`), der Schritt zeigt trotzdem alle (`Component::ALL`), und der Umfang „Erweitert“ wählt Kommunikation und Firefox vor. Der Test `every_component_has_its_entry_in_the_store_catalogue` prüft nur die sieben mit Einträgen. Ob „Verbund“ ohne Paket etwas bewirkt (der Verbund ist im Abbild): ungeprüft. **Nächster Schritt:** Komponenten mit leerem `catalog_ids` ausblenden oder als „folgt“ kennzeichnen; Test, dass jede angebotene Komponente mindestens einen Eintrag hat | Code | Cloud |
| 2.4 | **Große Pakete.** Der Starter liest ein Paket nicht mehr ganz in den Speicher: `ultar-launcher/src/install.rs` prüft und entpackt stückweise (`ultar_pkg::open_stream_watched`, Stücke von 64 KiB, Grenze `MAX_PACKAGE` 1 GiB); Tests `tests/large_package.rs` (drei Tests, dazu der abgeschaltete `a_package_above_64_mib_installs` mit 72 MiB). **Fehlt:** (a) Spitzenspeicher am Gerät unter `memory.max = 64M` (`rootfs/etc/ultar/services/launcher.toml:36`) messen; (b) der Befehl `upkg` und `ultar_pkg::open_signed`/`install_at` lesen weiter ganz in den Speicher (`ultar-pkg/src/lib.rs`, `payload.rs`); (c) `integration/ultar-launcher.md` Z. 343 f. beschreibt noch den alten Stand (256 MiB ganz im Speicher) – berichtigen. **Nächster Schritt:** (a) | Linux (Tests; 72-MiB-Test nur von Hand) | Gerät · Cloud |
| 2.5a | **Browser-Bündel (Servo) unsigniert und nicht veröffentlicht:** `scripts/bundle-servo-engine.sh` packt ein unsigniertes Paketpaar mit `kind = "runtime"`; signiert wird auf dem Release-Server. Ob der Store ein Paket der Art `runtime` annimmt: **ungeprüft** (eine einfache Suche in `apps/ultar-store/src` und `ultar-pkg/src/lib.rs` fand keine Behandlung dieser Art). **Nächster Schritt:** ein Bündel über `component-e2e.sh` bzw. das Portal schicken und im Store installieren | keiner | Cloud |
| 2.5b | **Engine auf dem Kern:** der Start selbst ist belegt (siehe Erledigt). **Fehlt:** der Start der Engine durch den Browser `ultar-web` auf dem Kern (belegt ist nur das Prüfprogramm `shot`); `servo-run.sh` steht nicht in `ci.sh`; GStreamer-Pakete (kein Ton/Video im Bündel); `servo-engine.md` nennt die Zelle der Seite auf dem Kern „nicht baubar (kein Netz-Namensraum)“ – das ist vom 28.11., der Kern hat inzwischen Netz-Namensräume (`zell-netz-e2e.sh`): neu prüfen | QEMU 28.11. (`servo-run.sh`: `SERVO: ALLES OK`) | QEMU |
| 2.6a | **Store/Starter, am Code bestätigt:** (1) kein Cache-Ordner je App im Starter (`ultar-launcher/src/free.rs:12`); (2) zwischen dem letzten Schritt auf `launcher.progress` und der Antwort meldet der Starter nichts (Programm an seinen Platz schieben, Zustand schreiben) – dauert das länger als 30 s, meldet der Store „nicht erreichbar“, obwohl der Starter fertig wird (`apps/ultar-store/src/space.rs`, `InstallLimits`); (3) der Teil des Starters lässt sich nicht abbrechen; (4) das Paket einer in der Kein-Platz-Ansicht abgebrochenen Installation bleibt bis zu einem Tag liegen, der Hintergrunddienst räumt beim Start nicht auf (`src/pkgcache.rs`); (5) der Store kann vor dem Laden nicht nach freiem Platz fragen. **Nächster Schritt:** (2) – einen Schritt „Abschluss“ vor dem Verschieben veröffentlichen | Linux (Tests am echten Bus: `tests/space_bus.rs`, `tests/parts.rs`, `tests/install_backend.rs`) | Cloud |
| 2.6b | Am Gerät ungetestet: Laden mit Prozent, Abbrechen, volles Gerät (Kein-Platz-Ansicht, „Platz freigeben“), Größenangaben | keiner | Gerät |

### 3. Kern
Am Code geprüft 05.12. (`main` 5f80fbb1). 3.7: S0–S4 fertig (siehe Erledigt), offen S5–S7. 3.11–3.13 sind neu
(Messung am Gerät, Abbild `634cfaa4`, 05.12.). Die Installation mit Oberfläche (`ultar-installer-ui`) bleibt.

| # | Offen | Beleg bisher | Wo |
|---|---|---|---|
| 3.1 | **Android: Test mit einer echten App auf dem Ultar-Kern fehlt.** Vorhanden: unter Linux `tools/foreign/android-e2e.sh` (Testapp Gravity Defied und die eigene `android-ultar/testapp`: installieren, Fenster, Berechtigungsfrage, Ton); auf dem Kern nur ART mit `hello.dex` (`tools/kern-test/foreign-e2e.sh`, Prüfung `android-art`, nur mit gebauter Komponente; kein Android-Schritt in `ci.sh`). `integration/ultar-foreign.md` sagt an zwei Stellen noch „ART does not run there yet“ – veraltet. **Nächster Schritt:** `android-e2e` mit derselben Testapp auf dem Kern (QEMU), danach eine App aus dem Alltag am Gerät | QEMU (ART, `hello.dex`); Linux (Testapp) | QEMU · Gerät |
| 3.2 | **Leichtschlaf für Apps** – ausgeschaltet ausgeliefert (`rootfs/etc/ultar/launcher.toml:61`: `[sleep] enabled = false`). Fehlt laut `architecture/adr-wecken-und-ruhe.md` („Offen“), am Code gegengeprüft: (a) Halter „Ladevorgang“: der Eingang ist da (`Seen::Transfer`, `ultar-launcher/src/sleep/listen.rs:65`), in `ultar-netd` liefert ihn niemand – ein Hochladen eines angehaltenen Programms steht still; (b) Wecken durch den gestellten Wecker des Programms; (c) Meldung eines gedrosselten Programms in den Einstellungen (heute nur Journal); (d) Antippen einer Benachrichtigung weckt nur, wenn es als Start-Anfrage oder Daten ankommt – ungeprüft; (e) letzte Meldung einer gestorbenen Oberfläche bleibt stehen – bei dieser Prüfung am Code nicht nachverfolgt (ungeprüft); (f) Messung am Gerät und Einschalten. **Nächster Schritt:** (a) | QEMU (`schlaftest` in `mehrkern.sh`, in `ci.sh`) | Cloud + QEMU · Gerät |
| 3.3 | **Rechenzeit.** (a) Wartezeit auf einen Prozessor fehlt: `/proc/<pid>/schedstat` gibt als zweites Feld fest `0` aus (`procfs.rs:192`). (b) `wait4` füllt `rusage` mit Nullen (`syscall.rs:484–490`). `cpu.stat` je Gruppe ist **nicht mehr unbelegt**: `user/schlaftest.c:94–96` prüft `usage_usec`/`user_usec`/`system_usec`, läuft in `tools/kern-test/mehrkern.sh`, das `ci.sh` aufruft (Protokoll eines Laufs hier nicht eingesehen). **Nächster Schritt:** Wartezeit in `acct.rs` buchen (bereit → läuft) und in `schedstat` ausgeben | QEMU (`/proc/<pid>/stat`, `/proc/ultar/rechenzeit`, `cpu.stat` in `schlaftest`) | QEMU |
| 3.6 | **Auslöser `topic:`/`path:`/`timer:` sind gebaut, aber kein ausgelieferter Dienst nutzt sie.** Von 44 Dienstdateien in `rootfs/etc/ultar/services/` haben sechs ein `wake` (`calendard`, `camerad`, `captured`, `contactsd`, `llmcloud`, `ocrd`), alle mit `call:`. Ohne `wake`/`idle_stop`, also Dauerläufer: `screend`, `mediad`, `mesh`, `updated`, `btd`, `volumed`, `sysdialog`. **Nächster Schritt:** je Dienst Speicher und Aufwachen messen, dann einzeln umstellen, mit Halter (`in_use`); zuerst `updated` (`timer:`) (`architecture/dienste-bei-bedarf.md`) | gebaut (Vermittler, Dienstverwalter, Prüfungen); kein Dienst umgestellt | Cloud |
| 3.7a | **S5 – Startseite aus dem Kern.** Im Kern: `startseite.rs` (653 Zeilen: Startbild, Startseite mit Kacheln, Texte, Geräteliste, `ip_text`, `platten`). `startseite::run` wird in `main.rs` erreicht, wenn `shell::init_starten()` bzw. `shell::desktop_starten()` zurückkehren (Sitzung endet oder fehlt). **Fehlt:** Sitzung neu starten statt Startseite, danach ein Zwei-Tasten-Bild; `startseite::run` löschen. `startseite::startbild` (fünf Aufrufe in `main.rs`) bleibt. Neue Prüfung „Sitzung endet“ fehlt. **Nächster Schritt:** diese Prüfung schreiben, dann den Rückfall umbauen | keiner (Plan: `architecture/kern-altlast-3.7.md`) | Cloud + QEMU |
| 3.7b | **S6 – Prüfungen von der Kern-Konsole lösen** (der große Brocken). 37 Skripte unter `tools/` rufen `tools/kern-test/qtest.py` auf (darunter `ci.sh`), und `qtest.py` spricht mit der Kern-Konsole. **Fehlt:** ein Prüf-Einstieg im Testabbild (`sh` an der seriellen Leitung, Marke auf der Startpartition wie `ultar/testprogramm` – diese Marke gibt es schon, `selftest.rs:25`), `qtest.py` für dessen Eingabezeichen, Ersatz der Kern-Befehle durch `/proc/ultar/*` und Werkzeuge. **Nächster Schritt:** Prüf-Einstieg bauen und ein kleines Skript (`konsole-zu.sh`) als erstes umstellen, beide Wege parallel | keiner | Cloud + QEMU |
| 3.7c | **S7 – Konsole löschen** (braucht S5 und S6). Im Kern: `shell.rs` (732 Zeilen). `shell::run` ist das Ende von `main.rs`. Bleiben müssen die Starthelfer, die `main.rs` und `selftest.rs` rufen: `init_starten`, `desktop_starten`, `entwickler_starten`, `set_installed`, `info`, `dhcp`, `partitions` (Plan: nach `start.rs`). `install.rs` (50 Zeilen: `startmedium_ist_installer`, `sitzung_aktiv`, `sitzung_starten`) ist nur noch die Sitzungsweiche und bleibt | keiner | Cloud + QEMU |
| 3.7d | Nach S4 **nicht gelaufen:** ganze `ci.sh`, INSTALLER-DISK, Grundprüfung, `build-release.sh`, Start des VMware-Abbilds in VMware Workstation selbst, `scripts/wsl-x11.py` (kein X11) | keiner | .8 · Inhaber |
| 3.8 | **Fäden auf mehreren Kernen.** `ultar-llm` wählt die Fadenzahl wieder selbst: es misst beim Start, ob zwei Fäden zugleich rechnen (`system/services/ultar-llm/src/platform.rs:265`, `threads_run_together`), nur sonst bleibt es bei einem Faden – der Kommentar darüber („der Ultar-Kern lässt … noch nicht“) ist veraltet. **Fehlt:** (a) Messung am Gerät (Token/s mit mehreren Fäden); (b) „Aufrufe eines Programms laufen nacheinander (eine Sperre je Adressraum)“ – bei dieser Prüfung am Code nicht nachvollzogen (**ungeprüft**); gefunden: der Planer lässt ein `vfork`-Kind nie neben den Fäden des Elternprogramms laufen (`proc.rs:944 ff.`). **Nächster Schritt:** (a) | QEMU (`mehrkern`, in `ci.sh`: 4 Fäden über 2,5-fach) | Gerät |
| 3.9 | **Große Dateien (ab 64 MiB), am Code bestätigt:** (a) Schreiben mitten in die Datei wird abgelehnt (`ESPIPE`), ebenso `ftruncate` (`EINVAL`) und `mmap` (`ENOMEM`) – `ofile/large.rs`; (b) `fsync` einer stückweise geschriebenen Datei speichert nichts (`OpenFile::take_written` gibt bei `spool` nichts zurück, `ofile.rs:232`) – dauerhaft erst mit `close`; gewöhnliche Dateien speichert `sys_fsync` sofort; (c) schlägt das Lesen fehl oder fehlt Speicher, liefert `MemObj::read` den Rest still als Nullen (`memfd.rs:312–314`) statt `EIO`/`ENOMEM`; (d) Platten-E/A unter der Sperre `PROCS`: ungeprüft. **Nächster Schritt:** (c) – Fehler an den Aufrufer geben | QEMU (`GROSSDATEI: ALLES OK`, `ext4-gross.sh` in `ci.sh`) | Cloud + QEMU |
| 3.10 | **Warten je Objekt – Rest** (am Gerät belegt, siehe Erledigt). Global wartet weiter: (a) **TCP/UDP** – alle Sockets teilen `Key::UNSORTED` (`waitkey.rs:65`, `:181`; `socket.rs:1157`), jedes Segment weckt alle Wartenden; `socket::gen()` nutzen `sys_connect` (`syscall.rs:3316`), `sys_accept` (3413), `sock_recv` (3434), `sys_sendto` (3450), `sys_recvmsg` (3627); (b) **Konsole** – `Wait::Input` (`syscall.rs:971`, Weckregel `proc.rs:1225`): ungelesene Terminal-Eingabe weckt jeden poll-Wartenden; (c) eine Nummer ohne offenen Deskriptor in einer epoll-Liste wartet auf `Key::FD_TABLE`; (d) 8-ms-Frist der Eingabeknoten und Nachschau nach 1 s (laut `architecture/adr-warten-je-objekt.md` rund 120 bzw. 75 Weckungen/s in QEMU) – Stelle im Code bei dieser Prüfung nicht gesucht. **Nächster Schritt:** (a) – ein Schlüssel je Socket | Gerät (Leerlauf, `weckziel`); QEMU/KVM 37,2 % → 99,81 % | Cloud + QEMU |
| 3.11 | **Weck-IPI-Rundruf (neu, 05.12.).** Vektor 0x42 (`VEC_WAKE`, `trap.rs:68`) feuert am Gerät im Leerlauf 12–16 Tsd./s: jede Platten-Unterbrechung ruft über `irqwait::Line::fired()` (`irqwait.rs:152`) `apic::wake_waiters()` (`apic.rs:68`), und das sendet, sobald irgendein anderer Kern schläft, an **alle** anderen Kerne (gemessener Faktor ≈ 13,7). Dieselbe Funktion rufen `proc::device_wake`, `input.rs:490`, `groups/freeze.rs:48`, `drivers/gen_ixgbe.rs:127`. **Nächster Schritt:** nur Kerne wecken, die in `halt_unless` warten (`IN_WAIT[]`, `irqwait.rs:14`); `device_wake` höchstens einen schlafenden Kern | Gerät (Messung, Abbild `634cfaa4`); Ursache am Code bestätigt | Cloud + QEMU · Gerät |
| 3.12 | **ext4 ohne Zwischenspeicher für Inodes und Verzeichnisse (neu, 05.12.).** `ext4.rs` hält nur Gruppendeskriptor-Blöcke vor (`gd_cache`, Z. 22); `lookup` (Z. 303) und `inode` (Z. 135) lesen bei jeder Pfadauflösung von der Platte. Am Gerät gemessen: 33 NVMe-Unterbrechungen je `stat` auf `/usr/bin/…`, NVMe im Leerlauf 850–1170 Unterbrechungen/s. Folge u. a.: `ultar-voiced` verbraucht im Leerlauf am meisten Rechenzeit – vermutet wegen eines 1-s-Takts mit `is_file()` auf Modelldateien (`ultar-voiced/src/models.rs:47`, `whisper.rs:117`; der Takt selbst ist ungeprüft). Verstärkt 3.11. **Nächster Schritt:** Inode- und Verzeichnisblöcke zwischenspeichern, beim Schreiben ungültig machen (wie `gd_cache`) | Gerät (Messung); Code | Cloud + QEMU |
| 3.13 | **`symlink()` in `/tmp` gibt außerhalb einer Zelle `EPERM` (neu, 05.12.; am Gerät auch `ln -s`).** Am Code: `sys_symlink` (`isolation/calls.rs`) erlaubt Links nur im privaten tmpfs einer Zelle (`tmpfs::is_private`: Pfad mit dem tmpfs-Präfix) und auf Platte nur einer Zelle mit `CELL_CHOWN`; das `/tmp` des Wirts ist die RAM-Schicht, kein solches tmpfs, und fällt damit unter „auf Platte: nie für den Wirt“. Der Kommentar begründet das Verbot nur für die Platte – ob es für die RAM-Schicht gewollt ist, ist **nicht entschieden**. Folge: fünf Tests laufen am Gerät nicht. **Nächster Schritt:** Entscheidung des Inhabers; wenn erlaubt, Links in der RAM-Schicht des Wirts für `/tmp` und `/run` zulassen (`tmpfs::symlink` verlangt heute eine Baumnummer) | Gerät (EPERM); Code | Inhaber · Cloud |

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
| 2.1 (Teil) | Signieren und Veröffentlichen über das Portal eingerichtet und gelaufen: `uupdate-sign` auf dem Release-Server (seit 03.12.), `ultar-signd` und `ultar-portal-publish.path` aktiv, Admin-2FA; Store 02./03.12., System-Update 0.9.0 und drei Komponenten 03.12. | am Release-Server nachgesehen 05.12. (`integration/portal-publish.md`) |
| 2.3 | Browser, Telefon, Kamera in `tools/release/apps.list` (04.12., Commit f90ecb8c) | Code; .8: gebaut, `check-staging` |
| 2.4 (Teil) | Starter prüft und entpackt Pakete stückweise statt ganz im Speicher (`ultar_pkg::open_stream_watched`) | Linux (`ultar-launcher/tests/large_package.rs`; 72 MiB von Hand) |
| 2.5 (Teil) | Servo-Engine startet auf dem Ultar-Kern und zeichnet eine Seite (über das Prüfprogramm `shot`) | QEMU 28.11. (`servo-run.sh`: `SERVO: ALLES OK`) |
| 3.1 (Teil) | Android-Laufzeit (ART) läuft auf dem Ultar-Kern, mit JIT-Codebereich | QEMU (`foreign-e2e.sh`, Prüfung `android-art`); laut Inhaber fertig |
| 3.3 (Teil) | `cpu.stat` je Gruppe wird in der CI geprüft | QEMU (`schlaftest` in `mehrkern.sh`) |
| 3.4 | Fehlende Aufrufe (`waitid`, `getrusage`, `times`, CPU-Uhren, Planer-Aufrufe, Prioritäten; `prio.rs`, `waitid.rs`) | gebaut; `mehrkern` prüft `getrusage`, CPU-Uhr, `times` |
| 3.5 | Gruppen-Grenze im Kern 48 statt 32 (`cred.rs:15`, `MAX_GROUPS`) | Code |
| 3.7 S0–S3 | Konsole nur mit Entwicklerzugang; Zeichenwerkzeug in `bild.rs`, Layout/GPT aus `ultar_slots::install`; `ultar-install-headless` | QEMU (`konsole-zu.sh` 17/17, AB-TEST 44 Prüfungen) |
| 3.7 S4 | Kern-Installer gelöscht (05.12., Merge 5f80fbb1): `install.rs` 1192 → 50 Zeilen, `install_ab.rs` und der Befehl `installieren` weg; der Kern schreibt bei der Installation nicht mehr selbst auf rohe Platten; `make-vmware.sh` installiert mit `ultar-install-headless` | QEMU (`konsole-zu.sh` 17/17, AB-TEST 44/44, INSTALLER-E2E, VMWARE-CHECK, `vmware-input-e2e` je ein Lauf) |
| 3.8 (Teil) | `ultar-llm` misst selbst, ob Fäden zugleich rechnen, und nimmt dann wieder mehrere (`platform.rs`, `threads_run_together`) | Code; QEMU (`mehrkern`) |
| 3.10 (Teil) | Warten je Objekt am Gerät belegt: Leerlauf ≈ 97 % (16 Kerne, 10-s-Messung, Abbilder `b9056da5` und `634cfaa4`); `weckziel 48 300` und `200 400` bestanden (1,2 bzw. 1,4 Weckungen je Nachricht); `fdtest` bestanden (142 ok-Zeilen, „FDTEST: ALLES OK“); `/proc/net/dev` im eigenen Netz-Namensraum zeigt nur `lo` | Gerät (Abbild `634cfaa4`, 05.12.) |
| 6.5 (Teil) | Rechenaufgaben nur in einer eigenen Zelle des Starters (`launcher.job_run`) | Gerät 9/10, QEMU 10/10 |
| 7.2 | Dienste als root aufgeteilt. Bewusst root, begründet: `updated`, `firstboot`, `verbund` (`ROOT_ALLOWED` in `system/core/ultar-init/tests/shipped_services.rs`, wortgleich in der Dienstdatei) und der Entwickler-Zugang `ultar-sshd`, den der Kern selbst startet (`ultar-init/tests/kernel_started.rs`) | Tests |
| 7.3 (Teil) | `stage0` prüft `verity.sig` gegen den eingebauten Schlüssel, Zähler gegen ältere Fassung | Linux (17 Tests) |
| 7.4 (Teil) | Anruf-Band in `ultar-sysdialog` (Rolle `ui.call-screen`) | gebaut |
| 4.2 (Teil) | Bluetooth-Firmware im Release-Bau, wird am Beelink geladen | Gerät |

## Regeln

Kleine Schritte; vor jedem Merge `ultar-check all` und die betroffenen Tests; gemeinsame Kern-Dateien nicht parallel
ändern; nichts als „geprüft“ melden, was nicht gelaufen ist.
