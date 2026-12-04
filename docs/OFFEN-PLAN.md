# Ultar OS v2 – was abzuarbeiten ist, nach Wichtigkeit

Stand 03.12.2026 · `main` 43c1864 (Abschnitt 9: 03.12.) · KM Code Craft

Die **einzige** Arbeitsliste. Geordnet nach Wichtigkeit; Schwerpunkte laut Inhaber: Kern, Treiber, Store mit den
Startpaketen, Helfer, Verbund. Was gerade unwichtig ist, steht nur noch als Stichwort ganz unten.
Wer etwas abschließt, streicht es hier. Quelle je Zeile: **C** im Code nachgesehen (02.12.) · **G** am Gerät/in der CI
beobachtet · **D** aus dem Fachdokument, nicht nachgeprüft. „Wo“: was ohne den Inhaber geht (Cloud, QEMU auf .8) und
was das Gerät oder ihn braucht.

## A. Reihenfolge der Arbeit

### 1. Grundlage – zuerst, sonst ist alles andere ungeprüft
| # | Was | Wo | Quelle |
|---|---|---|---|
| 1.1 | **CI ganz grün** – *Lauf m18 (03.12. nachts, `main` + lokale Commits bis `42c0e39`): 89 Prüfungen, kein Fehler, auch INSTALLER-E2E.* Lauf m19 mit dem ganzen Stand vom 04.12. läuft. **Befund:** die CI fährt nicht alle Unit-Tests des Repos (zwei rote Tests blieben unbemerkt und sind behoben) – einmal `cargo test --workspace` auf .8 fahren und in die CI aufnehmen | .8 | G |
| 1.2 | **Neues Abbild für server3** bauen; darauf prüfen: Dienste wecken/schlafen, Kamera-App, Texterkennung, Helfer-Blatt, Themenpaket, zwei Netze, Ton-Ausgabe | Bau: .8 · Start: Inhaber | G |

### 2. Store und Startpakete – ohne sie startet keine App aus dem Store
| # | Was | Wo | Quelle |
|---|---|---|---|
| 2.1 | **Neuen Paketsatz veröffentlichen**: die Pakete auf dem Server (Katalog vom 25.11.) haben das alte Layout und starten nicht. Bauen → `check-staging.sh` → signieren → `live-check.sh`. *Stand 03.12.:* gebaut und geprüft auf .8 (`build-apps` und `check-staging` ohne Fehler, 13 Pakete installiert und gestartet: store 0.8.2, settings 0.7.1, files 0.7.1, appbuilder 0.8.1, editor, sheet, doc 0.8.0, pdf, remote, images, media, disks 0.1.0, terminal 0.8.0). **Offen:** signieren, veröffentlichen, `live-check.sh` | Signieren/Portal: Inhaber | D `claude/STORE-PRUEFUNG-2026-12-02.md` |
| 2.2 | Installer bietet Komponenten an, die es nicht gibt – an lieferbare Pakete koppeln (wie der Store es schon tut) | Cloud | D ebd. |
| 2.3 | ~~Browser, Telefon, Kamera fehlen in `apps.list`~~ – **erledigt 04.12.** (`8eb9e33`): in der Paketliste mit Katalogeinträgen; auf .8 gebaut und durch `check-staging` installiert und gestartet (16 Apps: browser 0.8.0, phone 0.8.0, camera 0.1.0 neu). Offen bleibt nur das Signieren/Veröffentlichen (2.1) | Inhaber | G |
| 2.4 | ~~Große Pakete~~ – **gebaut 04.12.** (`48f6ece`): der Starter prüft ein Paket im Datenstrom (`ultar_pkg::open_stream`, 64-KiB-Stücke, beide Schlüsselordner in einem Durchgang) und entpackt erst nach gültiger Signatur, Eintrag für Eintrag aus der Datei; Zwischenordner bis zum Erfolg `0700`; Obergrenze 1 GiB (Platte/Zeit, nicht mehr Speicher). Ein 72-MiB-Paket installierte sich im Test. **Offen:** Spitzenspeicher unter der echten 64-MiB-Speichergruppe am Gerät messen; das alte Werkzeug `upkg` liest weiter ganz in den Speicher | Gerät | C |
| 2.5 | Browser-Bündel (Servo): unsigniert, Paketart `runtime` im Store ungeprüft, Start der Engine durch den Browser auf dem Kern ungeprüft | Cloud + QEMU | D `integration/servo-*.md` |
| 2.6 | Store – **gebaut 04.12.** (`9c0d833`): Fortschritt in Prozent beim Laden (Kachel, Zeile, App-Seite), Abbrechen stoppt wirklich; Größe installierter Apps aus dem signierten Katalog („laut Katalog, ohne deine Daten“); bei vollem Speicher eigener Fehlertext und Sprung zu Einstellungen › Speicher. **Gemessene Größe gebaut 04.12.** (`3383f0d`): `launcher.list` liefert `size_bytes` (Programm + eigene Daten, begrenzt gemessen, Links nie verfolgt), der Store zeigt sie vor dem Katalogwert – der Vertrag `ListReply` hat damit Version 2, Starter und alle Leser müssen zusammen ins Abbild. **Kein-Platz-Fehler, Platz frei machen, Installationsfortschritt gebaut 04.12.** (`cb17401`): der Starter prüft vor dem Entpacken den freien Platz (Reserve `install_reserve_mb`, Standard 64) und meldet Code 15; `launcher.free_items`/`launcher.free` geben liegengebliebene Zwischenordner und nicht mehr gehaltene Vorversionen frei (nur mit `launcher.admin`, nie über Links); Topic `launcher.progress`; der Store zeigt die Kein-Platz-Ansicht und die Prozent des Starter-Teils. **Store-Rest gebaut 04.12.** (`52bea29`): die Wartefrist folgt dem Fortschritt des Starters (30 s Stille, 30 min Obergrenze), geladene Paketdateien werden nach der Installation entfernt und sind in der Kein-Platz-Ansicht ein eigener Posten, „Wird geladen… N %“ / „Wird installiert… N %“. **Offen:** der Starter kennt keinen Cache je App; zwischen 100 % und der Antwort meldet der Starter nichts (langsames Gerät: nach 30 s wieder „nicht erreichbar“). **Am Gerät:** Laden mit Prozent, volles Gerät, Klick im Store | Cloud · Gerät | C |

### 3. Kern
| # | Was | Wo | Quelle |
|---|---|---|---|
| 3.1 | **Android-Laufzeit (ART) startet nicht**: Platz unter 2 GiB, JIT-Codebereich (Commit `414d980`, Zweig `feat/android-kern`) | andere Sitzung arbeitet daran | D `FREMD-APPS.md` |
| 3.2 | **Leichtschlaf für Apps** – *Kern gebaut 03.12.* (`cgroup.freeze`, `ultar.wake`, Ereignis `ultar-group`; Prüfung `schlaftest` in der CI). **Starter-Teil gebaut 04.12.** (`97051fe`, ausgeschaltet ausgeliefert: `[sleep] enabled = false`): Entscheidung (Schonfrist 30 s, Halter, Drossel → wach), Anhalten/Fortsetzen der eigenen Zellgruppe, Fortsetzen vor jeder Anfrage, Weck-Ereignis des Kerns; nur fremde Programme (`app.foreign`, Rolle `ui`). **Meldungen gebaut 04.12.** (`90bc5f7`): `shell.windows` (Rechner und Telefon) und `audio.streams` (`audiod`), nur der Starter darf sie lesen; ohne gültige Meldung schläft nichts. **Offen:** stirbt die Oberfläche bei laufendem Bus, bleibt ihre letzte Meldung bis zum Neustart stehen; Halter „Ladevorgang“ (`netd`); Wecker des Programms; Anzeige gedrosselter Apps; Messung und Einschalten am Gerät | Cloud + QEMU · Gerät | C `architecture/adr-wecken-und-ruhe.md` |
| 3.3 | ~~Aufwach- und Rechenzeit je Prozess~~ – *gebaut 03.12.*: `/proc/<pid>/stat` (utime, stime, cutime, cstime, Fäden), `schedstat`, `status`, `/proc/ultar/rechenzeit` (alle Prozesse, der fleißigste zuerst); `/proc/meminfo` zeigt in einer Gruppe mit Speichergrenze diese Grenze. **Rechenzeit je Gruppe gebaut 04.12.** (`5fa9719`): `cpu.stat` je Gruppe (`usage_usec`, `user_usec`, `system_usec`), laufend in die Gruppe und ihre Vorfahren gebucht, fällt nie; Prüfung in `schlaftest` – **der Lauf in QEMU steht aus** (nächste CI). **Offen:** Wartezeit auf einen Prozessor | QEMU auf .8 | G / C |
| 3.4 | ~~Fehlende Aufrufe~~ – *gebaut*: `waitid` (früher), `getrusage`, `times`, CPU-Uhren, `sched_setscheduler`/`-getscheduler`/`-setparam`/`-getparam`, `setpriority`/`getpriority`. Der Planer nimmt Echtzeit-Fäden zuerst, Hintergrund (nice ≥ 10) zuletzt | – | D `integration/ultar-foreign.md`, `claude/PAKETBAU.md` |
| 3.5 | ~~`busd` an der Grenze von 32 Gruppen~~ – Kern-Grenze steht seit 02.12. bei 48 (`cred.rs`, `ultar-sys`), belegt 34 | – | C |
| 3.6 | Auslöser `topic:`, `path:`, `timer:` – *gebaut 03.12.* (Vermittler, Dienstverwalter, Prüfungen). **Offen:** die Dienste selbst umstellen (`screend`, `mediad`, `mesh`, `updated`, `btd`, `volumed`, `sysdialog`) – je Dienst nach Messung | Cloud | C `architecture/dienste-bei-bedarf.md` |
| 3.8 | **Fäden eines Programms auf mehreren Kernen** – *gebaut 03.12.* (`paging/mark.rs`: im Benutzercode nebeneinander, im Kern je Adressraum ein Kern zur Zeit; Seiten werden erst frei, wenn die anderen Kerne ihre Übersetzungen verworfen haben). Prüfung `mehrkern` in der CI. **Offen:** `ultar-llm` wieder mit mehreren Fäden und am Gerät messen; Aufrufe eines Programms laufen weiter nacheinander (eine Sperre je Adressraum) | Gerät | G |
| 3.9 | **Dateien größer als 256 MiB** – *gebaut 03.12.*: neue Dateien gehen ab der Speichergrenze stückweise auf die Platte (ext4; Prüfung `grossdatei`, 300 MiB mit hartem Stopp). *04.12. (`23c5ef4`)*: vorhandene große Datei zum Schreiben öffnen (vorher Datenverlust: kam als leer zurück), anhängen, lesen während des Schreibens; reine Logik `drivers/kernel/ext4` mit Host-Tests. **Wartet auf Test:** `tools/kern-test/ext4-gross.sh` in QEMU (sechs Starts) ist nicht gelaufen. **Offen:** Überschreiben mitten in der Datei (`ESPIPE`); `fsync` einer stückweise geschriebenen Datei ist erst mit `close` dauerhaft; `bigfile` liest bei Speichermangel den Rest still als Nullen; Platten-E/A unter `PROCS` beim stückweisen Schreiben | Cloud + QEMU | G |
| 3.7 | Altlast: Installer, Startseite und Konsole (`install.rs`, `startseite.rs`, `shell.rs`) stecken noch im Kern | Cloud + QEMU | C |

### 4. Treiber
Genauer Stand je Treiber und die Liste für die **Freigabe des Beelink** (B1–B9): `docs/TREIBER-STAND.md`.

| # | Was | Wo | Quelle |
|---|---|---|---|
| 4.1 | **USB-Tonkarten**: gebaut 02.12. (Audio-Klasse 1.0, Knoten `pcm-usb<N>`, Tonserver listet Karten, Lautstärke/Stumm per Software auch für die eingebaute Karte); in QEMU spielt der Ton lückenlos. **Offen:** am Gerät mit echten Karten prüfen (Aufnahme!), Mikrofon getrennt von der Ausgabe wählen, Audio-Klasse 2.0, Ton im Kamera-Video | Gerät · Cloud | C / G |
| 4.2 | **Bluetooth (BE200)**: laut Inhaber (03.12.) funktioniert die Gerätesuche am Testrechner – der frühere Befund „Firmware wird nicht geladen, kein Funk“ gilt damit nicht mehr. **Offen:** Koppeln und Verbinden (Tastatur/Maus/Ton) am Gerät belegen | Gerät | G (Inhaber) |
| 4.3 | **WLAN**: Beitritt schlägt in etwa 4 von 48 Versuchen fehl (Ursache unbekannt); dann VHT/HE, A-MPDU, AP-Modus (für den Hotspot) | Gerät (server3) | G / C |
| 4.4 | **Thunderbolt-Modus der Type-C-Ports** in der Intel-Anzeige (ohne ihn kein Bild über ein USB4-Dock) | Code: Cloud · Beleg: Dock | C |
| 4.5 | Xe: GPU-Kopie für den Compositor am Gerät messen; iGPU/NPU an den Modell-Dienst binden, NPU-Inferenz belegen | Gerät | D `integration/intel-gt.md`, `intel-npu.md` |
| 4.6 | virtio-gpu (VMware/QEMU laufen über Firmware-Bild bzw. Bochs) | Cloud + QEMU | C |
| 4.7 | **Unterbrechungen statt Abfragen** für NVMe, xHCI, AHCI, HDA (MSI/MSI-X nutzt heute nur die 10-GbE-Karte) – kostet sonst Rechenzeit und Strom im Leerlauf | Cloud + QEMU · Gerät | C |
| 4.8 | Am Gerät belegen, was gebaut ist: HDMI/zweiter Bildschirm/Hotplug, NVMe-Schreiben, 10 GbE mit Gegenstelle, SD mit Karte (SD-Schreiben fehlt noch) | Gerät | C / D |

### 5. Helfer (Ayo)
| # | Was | Wo | Quelle |
|---|---|---|---|
| 5.1 | **Mit echtem Modell geprüft (02.12.)** – Ergebnis in `integration/ultar-agentd.md` („Echtes Modell“). Kurz: mit 7 Mrd. Parametern hält das Modell die Antwortform und wählt das richtige Werkzeug (16 von 18, die 2 übrigen waren Zeitüberschreitungen des überlasteten Prüfrechners); mit 0,5 Mrd. hält es die Form (17 von 18), wählt aber oft das falsche Werkzeug (9 von 18 richtig). Am Gerät (server3) antwortet der Helfer mit dem kleinen Modell auf einem Prozessor-Faden in 1,4–8,8 s und **mit dem 35B-Modell auf der Grafikeinheit in 1,4–5,2 s, alle 9 Anfragen richtig (03.12.)**. **Offen:** ein Modell mittlerer Größe (1,5–3 Mrd.) prüfen und als Vorgabe festlegen; Antwort Stück für Stück; der Modell-Dienst `ultar-llm` fehlt im Abbild (kein `llm.toml`, kein Programm); `ultar-llm` mit Vulkan gegen das Paket `grafik-laufzeit` bauen; Nachdenken des Modells für den Helfer abschalten; `/pkg` beim Start bereitstellen | .8 · Gerät | G |
| 5.2 | **P2 Sicht**: Reiter „Bildschirm“/„Markierung“; dazu die Oberfläche der Texterkennung („Text scannen“: auswählen, alles kopieren, als Tabelle, maskieren; Textauswahl am Bildschirm) | Cloud | C / D `HELFER-AYO-PLAN.md` |
| 5.3 | **P3 Gedächtnis und Aufgaben** – *erster Teil gebaut 04.12. (`2fe4c96`)*: Werkzeuge `remember`/`recall`/`forget`, `task_add`/`tasks`/`task_done`/`task_delete` im Helfer, nur auf Auftrag, zu bei Inkognito und Sperre, Gelesenes wird in derselben Anfrage nicht gemerkt. **Offen P3:** Fälligkeit und Erinnerungskarte, Seite „Was der Helfer weiß“, Ringe, je Person und eigene Dienste (hängt an B6); mit echtem Modell nicht gelaufen · P5 Vorschläge · P6 Dateien und Web | Cloud | D ebd. |
| 5.4 | Gestalt der Karten (Ecke, Randleuchten, Figur), Handy-Blatt | Cloud | D ebd. |
| 5.5 | Werkzeuge für den Store (kein Vertrag am Bus). **Aktualisierungen: gebaut 03.12.** – `updates` (Stand, `update.status`) und `update_check` (nach einer neuen Fassung sehen); Laden und Einspielen bleiben bei der Person in den Einstellungen. **Treiber: gebaut 03.12.** – Werkzeug `drivers` (nur lesen, `devices.list`): Art, Name, Treiber je Teil, Teile ohne Treiber zuerst; am Gerät noch nicht gefragt | Cloud | C |

### 6. Verbund
| # | Was | Wo | Quelle |
|---|---|---|---|
| 6.1 | **Dateien zwischen Geräten gehen im Abbild nicht** (Bereiche der Person erreicht nur der Starter) – Übergabe per Deskriptor über den Bus. *Grundlage gebaut 04.12. (`0a6e768`)*: der Bus übergibt offene Deskriptoren mit Aufruf und Antwort (höchstens 4, nur mit der Regel `pass_fd`, Standard verboten; der Vermittler schließt sie bei Ablehnung, Fehler, unbekanntem Empfänger; Tests Ende-zu-Ende, Ablehnung, Obergrenze, kein Leck – auf Linux grün), siehe `docs/integration/ultar-bus.md`. **Offen:** Verbund und Dateien nutzen es noch nicht – der Fehler im Abbild besteht also weiter; keine ausgelieferte Regel erlaubt `pass_fd`; nicht auf dem Ultar-Kern und nicht im Abbild gelaufen | Cloud + QEMU | D (Liste vom 25.11.) |
| 6.2 | **Zwei echte Geräte koppeln**, gegen den echten Konto-Server, Rundruf im echten Netz – nie gelaufen | Geräte + Server | D |
| 6.3 | ~~Verbund-Schlüssel an die Geräte-Identität binden~~ – **gebaut 04.12.** (`5e76984`): der Konto-Dienst beglaubigt den Verbund-Schlüssel mit dem Geräteschlüssel (Etikett `ultar-device-mesh-v1`, Datei neben der Relais-Marke), der Verbund sendet die Beglaubigung nur im aufgebauten Noise-Kanal an gekoppelte Geräte; der erste gültige Geräteschlüssel einer Gegenstelle wird festgehalten (`peers.bound`), danach ohne passende Beglaubigung abgewiesen bis neu gekoppelt; Geräte ohne Konto und alte Kopplungen gehen weiter. **Server-Teil gebaut 04.12.** (`68385dc`): das Relais verlangt die Beglaubigung und nimmt sie nur von einem aktiven Gerät des Kontos an; ein entferntes Gerät fliegt beim nächsten Anmelden raus; der Client meldet sich ohne Beglaubigung nicht an (Schema des Servers 3 → 4). **Offen:** Ausrollen auf den echten Server (Inhaber; erst Geräte, dann Server); der alte Dienst `ultar-verbund` (v1) sendet keine Beglaubigung; Beglaubigung ist statisch (keine Frische); Relais-Zustand nicht in den Einstellungen; am echten Gerätepaar belegen | Inhaber · Geräte | C |
| 6.4 | „Dort weitermachen“: Dialog nach Tafel, Büro-Apps und Browser melden, was offen ist | Cloud | D |
| 6.5 | Rechenaufgaben in einer Zelle ausführen | Cloud | D |

### 7. Vor der Freigabe (Sicherheit)
| # | Was | Wo | Quelle |
|---|---|---|---|
| 7.1 | ~~Fernsteuerung, `ferntest`, Entwickler-Schalter~~ – *gebaut 03.12.*: die Fernprüfung gibt es nur noch im Laborbau (`--features ferntest`), der ausgelieferte Kern sieht die Datei nicht an; `kern-schreiben`, `wlan-start`, `wlan-40mhz` wirken nur mit eingeschaltetem Entwicklerzugang (`fs::developer`); die Fernsteuerung über den Entwicklerzugang hängt schon an `sharing.remote_control` (aus). **Offen:** am Gerät belegen; Labor-Skripte (`s3-native.sh`) brauchen den Laborbau | Gerät | C |
| 7.2 | Dienste als root aufteilen: `net`, `seat`, `drivers`, `netzregeln`, `ril` – **geprüft 04.12., keiner umgestellt** (je Dienst: `ROADMAP-SECURITY.md` „Stand 7.2“). `net`, `drivers`, `netzregeln`, `ril` startet kein Release-Abbild mehr (dort `netd`, uid 826), nur das alte Linux-Abbild; ein Test hält fest, dass im Release-Abbild nur `seat` und `updated` root sind. `seat` bleibt root mit `file_admin`. **Offen:** (a) Inhaber: altes Linux-Abbild behalten oder streichen, (b) `ultar-init`: Rechte auf Linux über den uid-Wechsel behalten, (c) Kern: Recht nur für Gerätenoden, dann `seat` mit eigener uid | Cloud + QEMU | C |
| 7.3 | ~~Start: Signatur `verity.sig` in `stage0` prüfen; Zähler gegen ältere Fassung~~ – **gebaut 04.12.** (Zweig `offen/verity`): `stage0` benutzt den Root-Hash erst, wenn `verity.sig` (Umschlag wie das Update-Manifest, Kennung `UVR1`, Domäne `ultar-verity-v1`) zu genau den Bytes von `verity.conf` passt – gegen den **eingebauten** Update-Schlüssel, nicht mehr gegen eine Datei neben dem Hash; ohne `verity.conf` startet nur noch der Laborbau (`--features lab`, dort gilt auch der offene Entwicklungsschlüssel); `rollback_index` in den signierten Daten, Zähler in zwei Dateien auf `state_dev`; Werkzeug `uverity-sign`, `tools/release/vps/sign-verity.sh`; 17 Tests. **Offen:** am Gerät nie gelaufen; es gibt noch kein Bau-Skript, das `verity.conf` für das A30-Abbild schreibt (`mkverity.sh` fehlt im Repo); der Zähler liegt auf der Platte (kein TPM – wer die Platte beschreibt, setzt ihn zurück); `stage0` selbst liegt ungeprüft (Secure Boot S8); die UEFI-Kette des Ultar-Kerns prüft die Verity-Wurzel weiter nicht (boot-ab K5). `docs/integration/verity-start.md` | Cloud · Gerät | C |
| 7.4 | ~~Anruf-Bildschirm~~ – **gebaut 04.12.** (`db751e3`, Weg 1 laut Inhaber): `ultar-sysdialog` (815) hält `ui.call-screen` aus der festen Rechte-Datei und zeigt beim Klingeln das Band (Name/Nummer, Annehmen → `call.answer`, Ablehnen → `call.decline`), unabhängig von den Systemdialogen; die Telefon-App fordert die Rolle nicht mehr an; S-7 unverändert. **Offen:** Lauf in QEMU/am Gerät gegen den echten Anrufdienst (Band über dem Sperrbildschirm); entsperrt ist es seit `ad06908` dasselbe Band oben (30 %) | QEMU · Gerät | C |

### 8. Netz und Ton
| # | Was | Wo | Quelle |
|---|---|---|---|
| 8.1 | Hotspot (NAT, DHCP-Server; braucht 4.3 AP-Modus) | Cloud · Gerät | D `integration/netz-ton-mehrfach.md` |
| 8.2 | Netz N3-Rest/N4–N6 (getaktet, Limit, Roaming) · Ton T2–T6 | Cloud | D ebd. |

### 9. Dateien (Explorer, Systemauswahl, Teilen zwischen Bereichen)
Plan: `docs/DATEIEN-EXPLORER-PLAN.md`. Auf `main` seit 03.12.2026: D1 – Dateien als Auswahlfenster, Ort-Zeilen in den
Einstellungen statt Pfad-Textfeld (`docs/integration/file-picker.md`); Dateien öffnen in der Büro-App ihres Typs
(PDF → `pdf`, .docx → `doc`, .xlsx/.csv → `sheet`, Text/Code → `editor`; vorher „keine App“, weil der Standard
`documents` keine installierte App ist – `launcher.resolve`, Test `ultar-launcher/tests/defaults.rs`).

| # | Was | Wo | Quelle |
|---|---|---|---|
| 9.1 | **D1 am Gerät/in QEMU belegen**: Einstellungen startet Dateien als Auswahl, Antwort über den echten Vermittler | QEMU auf .8 · Gerät | C |
| 9.2 | D1b: Deskriptor-Übergabe am Bus (auch 6.1) – *am Bus gebaut 04.12. (`0a6e768`), die Dateiauswahl antwortet noch mit Pfaden* –, Auswahl im vertrauenswürdigen Rahmen, „Speichern unter“, Büro-Apps | Cloud + QEMU | C |
| 9.3 | D0: Tafeln für D2–D4 → Freigabe | Cloud · Inhaber | D |
| 9.4 | D2 Explorer-Oberfläche (Dieses Gerät, Bereiche, Reiter, Krümel, Vorschau) | Cloud | D |
| 9.5 | D3/D4 `ultar-filesd`, Bereiche der Zellen, Teilen und Freigeben | Cloud + QEMU | D |
| 9.6 | D5/D6 interne Partitionen, Netzlaufwerke, Verbund-Orte; Auswahl aus fremden Apps | Cloud · Gerät | D |
| 9.7 | **Bilder: die App `images` ist auf `main` (03.12., `docs/integration/ultar-images.md`)** – mit Texterkennung (`ocr.read`: Zeilen markiert, Zeile/alles/als Tabelle kopieren) und nach Design-Prüfung überarbeiteten Leisten; offen: Abbild mit ihr bauen, am Gerät starten, gegen den echten `ultar-ocrd` prüfen. **Videos/Musik: die App `media` ist auf `main` (03.12., `docs/integration/ultar-media.md`)** auf `platform/ultar-playback` (das Abspielwerk des Browsers, jetzt geteilt; neu: Spulen, Abspielen direkt von der Datei). Offen: am Gerät mit Ton belegen; **Opus und Untertitel (.srt neben dem Video) sind auf `main` (03.12.)**; offen bleiben VP9/AV1/H.265 (kein geprüfter Entpacker in sicherem Rust bzw. Patentlizenz – Begründung in `ultar-media.md`), Untertitel in der Datei, gespeicherte Wiedergabeliste, Lautstärke in der App | Cloud · Gerät | C |
| 9.8 | Archive (tar.bz2 seit 04.12., Zweig offen-rest): **auf `main` (03.12.)** – entpacken: zip, tar, tar.gz, tar.xz, tar.zst, 7z (alle Entpacker in reinem Rust: `lzma-rust2`, `ruzstd`, `sevenz-rust2`); zip packen; **„Inhalt ansehen“** ohne Entpacken (`fs/archive_more.rs`, `docs/integration/ultar-files.md` § Archives). **Archive mit Kennwort (zip AES/ZipCrypto, 7z AES) auf `main` (03.12.)**: gesperrtes Archiv fragt nach dem Kennwort. Rest: **rar** (kein frei nutzbarer Entpacker: unrar-Lizenz verbietet die Weiterverwendung – Entscheidung des Inhabers), einzelne Datei aus dem Archiv herausziehen | Cloud | C |
| 9.9 | **Formatieren/Löschen von Wechsellaufwerken ist auf `main` (03.12., `docs/integration/volumes-format.md`)**: „Dateien“ → Laufwerk → „Formatieren…“ → nur formatieren oder vollständig überschreiben (einmal Nullen, Stichproben zurückgelesen), danach FAT, wieder eingehängt, Benachrichtigung. **Ehrliche Grenze:** auf USB-Stick/Karte/SSD garantiert Überschreiben nicht „ohne Wiederherstellung“ (Reserveblöcke) – **seit 03.12.** fragt „Vollständig löschen“ vorher das Laufwerk selbst (`BLKSECDISCARD`, sonst `BLKDISCARD`; `ultar-hal-linux/src/discard.rs`) – wo das Laufwerk es kann, gehen auch die Reserveblöcke. **Offen:** ATA Secure Erase / NVMe Sanitize für eingebaute Platten, Verschlüsselung mit Schlüsselvernichtung, **App „Datenträger“ (`disks`) ist auf `main` (03.12., `docs/integration/ultar-disks.md`)**: Belegung, Auswerfen, Formatieren von Wechsellaufwerken; offen darin: eingebaute Platten (nur Verwalter), Partitionieren, exFAT/ext4 als Ziel, Fortschritt in Prozent, am Gerät belegen | Cloud + QEMU · Gerät | C |
| 9.10 | **Auf `main` (03.12.):** (1) Linux-Dienst: `ultar-volumed` hängt Partitionen fremder Systeme auf eingebauten Platten nur lesend ein (`internal`), „Dateien“ zeigt „Platte … (nur lesen)“. (2) **Ultar-Kern liest jetzt exFAT und NTFS nur lesend**: `drivers/kernel/exfat` (eigene reine Logik) und `drivers/kernel/ntfs` (die `ntfs`-Crate von Colin Finck hinter derselben kleinen Schnittstelle), eingehängt in `kernel/ultar-kern/src/fs.rs` (`Mnt::Exfat`, `Mnt::Ntfs`, `fs_exfat.rs`, `fs_ntfs.rs`) unter `/media/<platte>-<sektor>`; der Kern baut damit (Prüf- und Release-Bau in der Cloud, `ultar-kern.efi` 4,2 MB). **Befund beim Testen:** die `ntfs`-Crate stürzte bei einem beschädigten Datenträger ab (Indexeintrag kürzer als sein Kopf → Zugriff außerhalb; im Kern ein Absturz durch einen präparierten Stick) – behoben in der mitgeführten Kopie `drivers/kernel/ntfs/vendor/ntfs` (eine Prüfung, sollte an das Original gemeldet werden); danach 6000 zufällig beschädigte Datenträger ohne Absturz. **Belegt 03.12.:** (a) QEMU/KVM auf .8 mit echten Dateisystemen aus `mkntfs` und `mkfs.exfat`: `tools/kern-test/fremd-platten.sh` → „FREMD-PLATTEN: ALLES OK“ (beide eingehängt, kleine Datei, Datei unter arabischem Ordnernamen, 5-MiB-Datei bytegenau auf beiden); (b) **am Testrechner (Beelink, .70)**: der Kern hängt die echte Windows-Platte ein (`[fs] NTFS "Windows" on nvme1n1:2336768`, dazu „Recovery“), `Windows/System32` listet 4795 Einträge, `win.ini` lesbar, `explorer.exe` (4,2 MB) beginnt mit `MZ` und gibt zweimal dieselbe Prüfsumme, kein Kernfehler. Beobachtung: `ls /media` scheitert, wenn die Wurzel selbst keinen Ordner `/media` hat (nur-ESP-Testwurzel); mit der ext4-Wurzel am Gerät geht es. **Offen:** am Testrechner mit Windows-Platte belegen; große Dateien (der Kern liest eine Datei beim Öffnen ganz, Grenze 2 GiB); komprimierte/verschlüsselte NTFS-Dateien, BitLocker/LUKS nur benennen; **seit 03.12. gebunden:** der Launcher bindet `[paths] drives_root = "/media"` nur lesend als `/areas/removable` in Zellen von System-Apps, die `removable` verlangen (vorher bekam **keine** Zelle diesen Bereich – „Dateien“ konnte in seiner Zelle gar keine Laufwerke erreichen), und `volumed` meldet die Einhängungen des Kerns (`ultar /media/<name>` in `/proc/mounts`) als Platten; am Gerät belegen. Folge unter dem Ultar-Kern: Laufwerke sind dort nur lesend (der Kern hängt sie selbst ein; `mount` eines Dienstes wirkt im Anfangs-Namensraum nicht), Formatieren und Schreiben auf Sticks brauchen dort einen schreibenden FAT-/exFAT-Treiber und Einhängen zur Laufzeit im Kern | Cloud + QEMU · Gerät | C |

## B. Braucht den Inhaber oder Hardware

- **Schnitt für Release 1** bestätigen → danach Webseite und Veröffentlichung.
- Zweige klären: `release/1.0`, `feat/android-kern`, `claude/agenten-plan`.
- Paketsatz signieren und veröffentlichen (2.1); Installationstest in VMware.
- server3 mit neuem Abbild starten (1.2); Aufräumen: Test-AP auf .8, `/root/hw-sperre`, Testnetz.
- Hardware zum Belegen: USB4-Dock, zweiter Bildschirm/HDMI, USB-Netz-Dongle, Kabel/Gegenstelle für E610, SD-Karte,
  NVMe-Schreibtest.
- Arabische Texte gegenlesen.

## C. Groß, nach Release 1

ACPI-AML (Akku, Thermik) · Energie (C-Zustände, Schlafen) · TPM 2.0 · ladbare Kern-Module ·
ARM64 ausführen und A30-Abbild · Video-Dekodierung (Xe) · Secure Boot, KPTI, Systemaufruf-Filter je Zelle.

## D. Zurückgestellt (bewusst nicht jetzt)

Administrator-Einstellungen in der App (Zeitfenster für Kinder, automatische Anmeldung, Gastkonto) ·
Einstellungs-Zeilen ohne Wirkung · Themenpakete-Rest · Handy-Blätter mit Geste · Kamera: QR öffnen ·
`ultar-files --select` · **ThinkPad ganz** (Touch über I2C, AX201, I219, NVIDIA) · alte Hülle `ultar-shell`, `ultar-sprache`, deutsche Bezeichner · Tafeln (mittlere Größe,
Kontrast) · DisplayLink, Fingerabdruck · USB4-Feinheiten (Bonding, TMU) · HDMI 4K60/InfoFrames ·
Einstellungsdienst- und Updater-Kleinigkeiten (`review/OFFENE-BEFUNDE.md`).

## Regeln

Kleine Schritte; vor jedem Merge `ultar-check all` und die betroffenen Tests; gemeinsame Kern-Dateien nicht parallel
ändern; nichts als „geprüft“ melden, was nicht gelaufen ist.
