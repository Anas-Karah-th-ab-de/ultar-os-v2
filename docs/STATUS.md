# Ultar OS v2 – Stand

Stand 01.12.2026 · maßgebliche Tabelle: „Abgleich 01.12.2026“ direkt darunter. Die älteren Abschnitte sind **Verlauf** (Datum im Titel); wo sie dem Abgleich widersprechen, gilt der Abgleich. Zahlen der Abschnitte vom 28.11. wurden auf dem Bau-Rechner gemessen (2 Kerne, QEMU ohne KVM).

## Abgleich 01.12.2026 (gegen Code, Commits bis `95d8d0e` und die Fachdokumente)

| Thema | Gilt (01.12.2026) | Ersetzt Aussage in |
|---|---|---|
| Start direkt auf dem Beelink (S9) | **gemacht** (Direktstart ohne KVM, 30.11.): Intel-Anzeige, Moduswechsel, zweiter Bildschirm samt Abziehen/Einstecken, USB-C-Dock-Hub, WLAN (Suche, WPA2, DHCP, Ping) am Gerät belegt. Nicht einzeln belegt: NVMe-Schreibtest, VT-d mit 2 Einheiten, SD mit Karte, BT-Firmware-Ladung | „nie gemacht“ (OFFEN-PLAN S9), „kein Start direkt auf der Hardware“ (Nicht geprüft), Stufe 1 unter KVM |
| Intel-Anzeige | Standard **ein** mit Startwache (Rückfall GOP), Moduswechsel, HDMI/TMDS, Hotplug, Projizieren (Super+P); 3D/Rechnen am Beelink belegt | „Anzeige über die Intel-Grafik offen“ (Welle A, Installation), „am Gerät ungeprüft“ |
| WLAN BE200 | **läuft** (`docs/integration/wlan.md`, 01.12.): Start ohne Entwickler-Datei, Netzsuche, WPA2 und WPA3 (SAE, geschützte Verwaltungsrahmen) über `netd`, 802.11n bis 144 Mbit/s (20 MHz), DHCP, Ping, Trennen/Wiederverbinden, Firmware-Wiederanlauf am Beelink belegt. **Offen:** 40 MHz ungeprüft (aus), A-MPDU, VHT/HE/EHT, Stromsparen, Roaming | „kein Treiber im Kern“, „offen: Scannen/WPA“, LIVE-VOLLENDUNG „UMAC-Fehler“ |
| Mehrere Netzkarten, Tonausgaben | **N1–N3 und T1 gebaut** (`docs/integration/netz-ton-mehrfach.md`, 01.12.): Routentabelle im Kern mit automatischer Metrik (QEMU, zwei Karten in zwei Netzen), Wahl der Internet-Karte im Netzdienst, Tonausgabe schaltet den Strom wirklich um. **Offen:** am Gerät ungeprüft, Einstellungen (N4), Regeln je Zelle, Hotspot/Router-Modus (N7), Ton T2–T6 | „eine aktive Karte“, „eine Tonkarte“ |
| Texterkennung | **gebaut, am Gerät ungeprüft** (`docs/integration/texterkennung.md`, 02.12.): Erkennung in reinem Rust (Arabisch/Latein, Modelle unter `ocr/`), Dienst `ultar-ocrd` (`ocr.read`), `capture.text` (Bildschirmtext ohne Speichern), Helfer bekommt mit `see_screen` den Text des Bildschirms. **Offen:** Oberfläche „Text scannen“ (kopieren, Tabelle, schwärzen), Apps, durchsuchbares PDF, schräge Zeilen | – |
| Kamera-App | **gebaut, am Gerät ungeprüft** (`docs/integration/kamera-app.md`, 02.12.): Livebild, Foto, Video (Motion-JPEG, ohne Ton), Dokumentenscanner (Blatt finden, Ecken von Hand, entzerren, Farbe/Grau/Schwarzweiß, mehrseitiges PDF), QR-Code lesen und kopieren, Fehlerbilder. **Offen:** Ton im Video, Texterkennung (Systembaustein, Entscheidung offen), Kameradienst mit Anzeige, QR „Öffnen“/WLAN | – |
| Themenpakete | **gebaut, am Gerät ungeprüft** (`docs/integration/themen.md`, 01.12.): Paketformat (Farben hell/dunkel, Anordnung), Prüfung der Lesbarkeit, Einstellung `appearance.theme_pack` als Auswahlliste der installierten Pakete, Starter reicht das Paket an Apps, Desktop und Handy-Hülle folgen sofort, ein Paket kann den Platz der Desktop-Leiste bestimmen; Beispielpaket `sand`. **Offen:** Store-Paketart „Themen“, Handy-Steuerung und Dichte anwenden, Radien/Schriften/Hintergrund im Format, Sperrbildschirm | – |
| USB-C-Netz | RNDIS-Empfang **behoben** (eigener 28-Byte-`SET`, nicht QEMU), `usb-net-e2e.sh` grün. Offen: echter Dongle (CDC-ECM/NCM, Vendor) | „RX unbestätigt“ (Welle A), OFFEN-PLAN S3b/§1b |
| Verschlüsselung | **erledigt** (LUKS2, Entsperr-Bildschirm, ext4grow). Offen: nur TPM-Bindung (S7) | „Verschlüsselung gesperrt“ (Phasen-Tabelle, PLAN) |
| Root-Dienste (R1) | **3** Dienstdateien ohne `user`, alle in `rootfs`: `updated`, `firstboot`, `verbund` (vom Test `shipped_services.rs` erzwungen, `ROOT_ALLOWED` = 3; `seat` seit 04.12. Benutzer 848 mit dem Kern-Recht `device_nodes`, in QEMU belegt; vom Kern gestartete Programme samt `ultar-sshd` in `kernel_started.rs`; je Dienst Vorrecht, Grund und Ausweg). Stand 04.12.: 21 gestrichen (4 + 5 in `editions` mit dem alten Linux-Abbild, 12 weitere, die kein Abbild startete); im Release-Abbild läuft nur `updated` als root | 17 / 19 / 26 in OFFENE-BEFUNDE, OFFEN-PLAN, ABGLEICH |
| Alte Branches (Q2) | erledigt – im Repository nur `main` und der Arbeitszweig | OFFEN-PLAN Q2 |
| P2 Linux-Apps | **in `main`** (Integration Linux/Windows/Android) | Überschrift „nicht in main“ |
| NPU (S11) | WIP in `main`: MMU, Firmware-Start, IPC, Jobs, Startwache ohne Opt-in; keine Inferenz belegt | „begonnen“ |
| USB4/Thunderbolt (P5) | Logik + Kern-Treiber in `main`, Host-Router am Beelink über VFIO belegt (`USB4TEST: ALLES OK`); Dock-Tunnel offen | DRIVER-TARGETS „Simulation“ |
| Namen S1–S8 | doppelt belegt: **S1–S12 Treiber/Server** (OFFEN-PLAN, DRIVER-TARGETS) ≠ **S1–S8 Sicherheits-Fahrplan** (ROADMAP-SECURITY) ≠ **S-4…S-15** Befunde (OFFENE-BEFUNDE). Immer mit Dokument nennen | – |
| Bezeichner englisch | Ziel (PLAN Entscheidung 2), Umbenennung **offen** (`ultar-verbund`, `ultar-zellen`, …) | README-Grundsatz „Englische Bezeichner“ |
| A30 | Samsung-Kernel eingefroren bis P11 (PLAN Entscheidung 4); der Satz „lauffähiges A30 je Phase“ gilt nicht mehr | PLAN Abschnitt Aufwand |

Weiter offen (unverändert): TLB-Shootdown (`wip/tlb-shootdown`), ACPI-AML, Energie, TPM/Wachhund, Sensoren, E610-Durchsatz, I1 (VMware-Test), P2b, P7 (`.uko`), P11 (ARM64), Android-ART und Wine-WoW64 auf dem Ultar-Kern. Gesamtliste: `docs/OFFEN-PLAN.md`.

## Android-Apps (Stufe P5, 28.11.2026, in main über `integ/fa-android`)

| Teil | Stand |
|---|---|
| Android-Apps | `.apk` über `ultar-foreign`: eigene begrenzte Leser (ZIP, AXML, ARSC, Signatur v2/v3 mit RSA/ECDSA, Fuzz-Tests), Ablehnung von reinem ARM-Code, unsignierten, nur-v1-signierten und veränderten Apps, Aktualisierung nur vom selben Signierer und nie auf eine ältere Fassung, Art `compat-apk`. Laufzeit: Android Translation Layer + ART (art_standalone) aus festen Quellen gebaut (`tools/foreign/make-android-runtime.sh`, Paket `ultar-android-runtime` im Linux-Bereich). Bilder über den bwrap-Ersatz des Linux-Bereichs (`bwrap-shim.c`, wendet jetzt glycins seccomp-Filter an; `bwrap-cell` entfällt). Prüfung `tools/foreign/android-e2e.sh` (Gravity Defied) → `FOREIGN-ANDROID-E2E: ALLES OK` auf .12 (vor der Zusammenführung); Dateien zeigt die Ablehnungsgründe. Doku `docs/integration/ultar-foreign.md` § Android |
| Ultar-Kern | ART läuft noch nicht (`android-art`): `readlink("/proc/self/exe")` nur im eigenen `/proc` des Kerns (glibc-`$ORIGIN`), `/proc/<pid>/maps` fehlt, `MAP_32BIT`/Abbildungen unter 4 GB, ein abstürzendes ART endet nicht – Kern-Fork `feat/fa-k2-wine` |
| Android-Berechtigungen (02.12.2026) | Anfrage zur Laufzeit: ATL-Zusatz `tools/foreign/android-ultar` → Zeile über den Starter (`foreign.android_line`) → Systemdialog; Antworten je App gespeichert, Schalter unter Einstellungen › Apps aus anderen Systemen; Benachrichtigungen der App über den Benachrichtigungsdienst. Telefon (Zustand, Nummer, Anrufe starten) seit 02.12. ebenfalls auf Anfrage; Anrufliste/SMS nie. Kamera, Mikrofon, Standort, Kontakte: „nicht verfügbar“, bis es eine Brücke in die Zelle gibt. Geprüft auf .12 (Linux, echte Zellen): Laufzeit baut, `FOREIGN-ANDROID-E2E: ALLES OK` einschließlich `FOREIGN-ANDROID: permissions ok` (Test-App fragt, zwei Fragen – Benachrichtigungen und Telefon –, Benachrichtigung kommt an, Zurücknehmen wirkt). **Offen:** Frage an echtem Bildschirm, „nur dieses Mal“, WhatsApp selbst |
| Mikrofon für fremde Apps (02.12.2026) | Aufnahme nur für genau die App, der die Person es erlaubt: Schalter (Linux/Windows, mit Bestätigung) bzw. Android-Frage `microphone`; `ultar-audiod` prüft die Nutzerkennung der Gegenstelle gegen `foreign.microphones` (Regel `app.foreign.mic`), Zurücknehmen beendet die Aufnahme. Weg: eigenes ALSA-Aufnahmegerät `pcm_ultar` im Linux-Bereich → Socket des Tondienstes; ohne Erlaubnis Stille im Takt eines Mikrofons. Android: `ultar-apk-run` schaltet ATLs Aufnahme ein (vorher nahm eine erlaubte App nichts auf). **Freigabelauf .12 (02.12.):** `ultar-check`, Clippy, 485 Unit-Tests; Linux- und Android-Bereich neu gebaut; `SOUND-ALSA-MIC: OK` im Bereich; `FOREIGN-ANDROID-E2E: ALLES OK` (die erlaubte Test-App nimmt über `AudioRecord` auf, was der Tondienst gibt); Ultar-Kern in QEMU (6 GiB): `android-art ok` mit JIT, `area-sound ok`, `FOREIGN: ALLES OK`. **Testrechner (Beelink, eingebaute Karte):** Wiedergabe über die Brücke gehört, Aufnahme liefert das Signal der Karte. **Befund:** Wiedergabe während laufender Aufnahme zu langsam (5 s Ton in 15,5 s abgenommen). Echo-Unterdrückung für Android-Apps und Gerät `ultarvoice`. Desktop: App-Raster fragt den Starter beim Öffnen neu (später installierte Apps fehlten; VMWARE-INPUT usb wieder grün). **Offen:** Wiedergabe+Aufnahme zugleich am Gerät, echte Apps (WhatsApp, Spotify) in einer Zelle auf dem Gerät (braucht dort den Stand von `main`), PulseAudio |
| Kamera für Android-Apps (02.12.2026, Zweig `feat/android-kamera`) | **Gebaut, hier geprüft – am Gerät, im Kern und mit der echten Android-Laufzeit ungeprüft.** Kameradienst `ultar-camerad` (Nutzer 846, nur Kernrecht `camera`): einziger Halter des Kameraknotens für Apps aus anderen Systemen; Bilder über einen Stromsockel in eigenem Verzeichnis (`/run/ultar/camera/app.foreign`), das der Starter nur in Zellen von Android-Apps bindet (`foreign_camera`, `/.ultar-camera`). Durchsetzung im Dienst, nicht in der App: Gegenstelle laut Kern (`SO_PEERCRED`), bei **jeder** Verbindung frisch gefragt (`launcher.list`, `foreign.cameras` – gespeichertes Ja oder „nur dieses Mal“ solange die App läuft); keine Antwort = niemand; Zurücknehmen beendet den laufenden Strom (sofort über `foreign.changed`, sonst binnen 2 s); Knoten nur offen, solange jemand Erlaubtes zusieht (sonst Kamera aus). **Regel zum einen Öffner:** wer zuerst kommt, hat die Kamera – Kamera-App/Videoanruf halten sie → Android-App bekommt „belegt“, und umgekehrt; niemand wird unterbrochen. Nur bei Bedarf: `wake = ["call:camera"]`, `idle_stop = 30`; `ultar-foreign` ruft `camera.prepare` nur für eine erlaubte App (Zeile `camera`; Zeile `cameras` sagt einer App mit Kamera im Manifest nur, dass es eine gibt). ATL-Seite: `Camera.java` ersetzt die leere ATL-Klasse (`android.hardware.Camera`: Vorschau als NV21-Rückruf und in die Vorschaufläche, `takePicture` als JPEG der Kamera), `UltarCamera.java`; `camera2` fehlt. `camera` steht in `ANDROID_AVAILABLE`. Gruppen-Grenze des Kerns 32 → 48 (der Vermittler ist jetzt in 33 Gruppen): **Abbild braucht den neuen Kern.** Nebenbei: Standort-Verdrahtung in `apply.py` berichtigt (ATL-`Location` hat keine Setter; Standort bleibt „nicht verfügbar“). Geprüft: `ultar-camerad` 18 Unit-Tests + Prozesstest (echter Dienst, echter Vermittler, Röhre als Kamera), `ultar-foreign`, `ultar-launcher`, `ultar-bus`, `ultar-busd`, `ultar-init`, `ultar-sys`, `android-ultar/check.py` (apply.py auf Stellvertreter-Baum mit den in ATL nachgelesenen Stellen, Java 8 übersetzt, `Camera` gegen die Bytes des Dienstes). **Offen/ungeprüft:** echte Kamera, Ultar-Kern (Gruppen-Grenze, Wecken über den Dienstverwalter), echte Zelle (Prüfpunkt im Android-Ende-zu-Ende ergänzt, läuft auf .12), Java gegen echtes ATL übersetzen und in einer App laufen lassen, Vorschau in echter `SurfaceView`; Kamera-App und Anrufe hinter den Dienst (eine „Kamera läuft“-Anzeige, Vorrang für Anrufe). `docs/integration/ultar-foreign.md` § „Camera“ |
| Standort, Kontakte für Android-Apps (02.12.2026; Kamera: Zeile darüber) | **Kontakte seit dem Kontaktdienst verfügbar (Zeile darunter); Standort weiterhin „nicht verfügbar“ – es fehlt ein Anbieter des Systems, nichts wird zum Schein erlaubt oder erfunden.** Stand vor Kamera- und Kontaktdienst: Befund: Kamera nur als Kernknoten `/dev/ultar/kamera(-voll)` mit einem Öffner (Kamera-App, Anrufdienst), kein Kameradienst; Standort nur HAL-Trait `Gnss` (nur Nachbildung) und die A30-Datei `/run/ultar/gnss.nmea` der alten Handy-Oberfläche, kein Ortungsdienst am Bus; Kontakte: kein Speicher im System (nur `contacts.toml` der alten Handy-Oberfläche). Gebaut: Zeilen `location` und `contacts <offset>` (nur lesen) mit Durchsetzung je App in `ultar-foreign` (`src/devices.rs`: Manifest, Antwort der Person, Zurücknehmen wirkt bei der nächsten Zeile; Anbieter-Schnittstellen `LocationSource`/`ContactsSource`, auf dieser Fassung leer), Rückweg des Starters als eine schlichte Zeile (`android_answer_ok`), `foreign.cameras` (Liste der erlaubten Apps für einen künftigen Kameradienst, noch ohne Bus-Regel), ATL-Seite `UltarDevices.java`/`UltarContacts.java` (`apply.py` verdrahtet `getLastKnownLocation` und `ContentResolver.query` nur, wo ATL genau diese Stellen hat). Geprüft: Unit-Tests (`ultar-bus`, `ultar-foreign`, `ultar-launcher`), `android-ultar/check.py` (Java übersetzt gegen Stellvertreter-Klassen, Zeilen streng gelesen). **Offen:** Kameradienst, Ortungsdienst, Kontaktspeicher; Java gegen die echten ATL-Quellen nicht übersetzt (Quellen lagen nicht vor), nichts davon in einer laufenden App. `docs/integration/ultar-foreign.md` § „Camera, location, contacts“ |
| Kontakte der Person, auch für Android-Apps (02.12.2026) | **Gebaut, auf dem Bau-Rechner mit Tests belegt; im Abbild, am Gerät und mit einer echten Android-App ungeprüft.** Kontaktdienst `ultar-contactsd` (`docs/integration/ultar-contactsd.md`): Kontakte je Person, die vorn ist (`session.state`), eine geprüfte Datei je Person unter `/data/ultar/contacts` (atomar, CRC-32, „erledigt“ erst nach dem Schreiben; beschädigte Datei wird nie überschrieben und nie gelistet), höchstens 2000, Name ≤ 96 Bytes, Nummer ≤ 32 Bytes aus Ziffern `+ * # -`, Leerzeichen und `UOS`. Bus `contacts.list` (seitenweise, 250) / `get` / `add` / `update` / `remove`, Thema `contacts.changed`; startet beim ersten Aufruf, endet nach 60 s Ruhe. Rechte: nur `app.phone` (alles) und `system.foreign` (nur `contacts.list`). **Eigener Nutzer 847, eigene Gruppe und eigene Bus-Identität `system.contactsd`** (seit der Zusammenführung 02.12.: die Gruppengrenze des Kerns ist mit dem Kameradienst 48, der Vermittler steht bei 34 – braucht den neuen Kern zusammen mit den neuen Dienstdateien); der Kalenderdienst kann die Kontakte weder lesen noch anbieten. Telefon-App: Kontakte neben dem Wählfeld bzw. als Seite, Suche, anlegen, ändern, entfernen (mit Rückfrage), anrufen; bekannte Nummern zeigen ihren Namen in Verlauf, Vorschlag und Anrufbild. Android: `ultar-foreign` liest je Zeile `contacts <offset>` eine Seite über den Bus, nur für die App, der die Person es erlaubt hat (Frage „Kontakte“ im Systemdialog, Texte ar/en/de auf Desktop und Handy; Zurücknehmen wirkt bei der nächsten Zeile); nicht lesbar (niemand vorn, Datei beschädigt, Dienst stumm) → `error`, nie eine leere Liste; **nur lesen**. `contacts` steht in `ANDROID_AVAILABLE`. Geprüft: Unit- und Prozesstests mit echtem Vermittler (`ultar-bus`, `ultar-contactsd`, `ultar-foreign` mit echtem Dienst `ultar-foreign` und Stellvertretern für Dialog und Kontaktdienst, `ultar-phone` mit echter Zeiger- und Tasteneingabe, `ultar-desktop`, `ultar-mobile`, `ultar-busd`, `ultar-init`), `ultar-check`, Clippy. **Offen:** Abbild bauen und Dienst unter `ultar-init` auf dem Ultar-Kern starten; Telefon-App am Bildschirm ansehen (nicht auf den Entwurfstafeln, keine Zeilen in `docs/ui/CLICKS.md`); `ultar-foreign` und `ultar-contactsd` zusammen in einem System; Java gegen die echten ATL-Quellen; eine echte App (WhatsApp) – die Test-App von `android-e2e.sh` fragt keine Kontakte an; eigener Dienstnutzer (Kerngrenze 32 Gruppen); Anrufdienst füllt `name` nicht selbst; kein Import/Export, keine zweite Nummer je Kontakt |
| PulseAudio für fremde Apps (02.12.2026) | Programme, die nur PulseAudio sprechen: eigener `pulseaudio`-Daemon je App in ihrer Zelle, von libpulse selbst gestartet (autospawn; kein systemd/Bus/udev), spielt und nimmt auf über `pcm_ultar` (jetzt auch getaktetes Wiedergabegerät `ultarout`; Aufnahme `ultarin` fragt erst nach 200 ms, damit der Daemon beim Start das Mikrofon nicht anfragt). Rechte unverändert: nur der eine Socket, der Tondienst entscheidet. Reines ALSA bleibt beim bisherigen Weg (ALSA-Haken des Pakets per `dpkg-divert` abgeschaltet). Geprüft im Container (Ubuntu 24.04, Ersatz-Tondienst): `SOUND-ALSA-CLOCKED: OK`, `SOUND-PULSE: OK`, auch mit `AREA=/` nach Einrichtung wie im Bereich. **Offen/ungeprüft:** `make-linux-runtime.sh` mit den Änderungen (nur `sh -n`), echter Bereich und echte Zelle, echter `ultar-audiod`, Ultar-Kern, echte Apps (Firefox, Wine), Größe des Bereichs; Wine/SDL nehmen jetzt den Weg über den Daemon |
| Ton für fremde Apps (02.12.2026) | Wiedergabe: ALSA-Standardgerät des Linux-Bereichs → `ultar-sound` in der Zelle → Socket `app.foreign/sound.sock` des Tondienstes (`--streams app.foreign:profile`, nur `audio.play`). Geprüft auf .12: `SOUND-ALSA: OK`, `FOREIGN-ANDROID: sound ok`. **Offen:** echter `ultar-audiod` mit Karte, echte App, Ultar-Kern, Mikrofon, PulseAudio-Programme; bestehende Linux-Bereiche müssen neu gebaut werden |
| Android auf dem Ultar-Kern (02.12.2026) | Großes Fenster unter 2 GiB (0x1000_0000–0x5000_0000, offen ab 4 GiB nutzbarem Speicher und freier Firmware-Karte; `/proc/ultar_low_mb`): ART läuft mit seinem üblichen Heap (`ultar-apk-run`: `-Xmx256m`, sonst `-Xmx64m`). JIT: eine Abbildung eines **selbst** angelegten Speicherobjekts darf schreibbar **oder** ausführbar werden, nie beides, nie ein fremdes Objekt, eine Datei oder Bildspeicher. Geprüft auf .12: QEMU mit 6 GiB – `FOREIGN: android-art ok` mit der Kern-Zeile „eigener Speicher wird ausführbar (JIT)“; `tools/kern-test/ci.sh`: alle Kern-Prüfungen grün (29× ok), rot nur VMWARE-INPUT usb/ps2/usb-hd/usb-xga am Wählfeld der Telefon-App – derselbe Fehler auch ohne diese Kern-Änderung (Gegenlauf). **Offen:** echtes Gerät, eigener Kern-Test der JIT-Regel, ATL mit Fenster auf dem Ultar-Kern, 32-Bit-Windows-Programme (nicht vorgesehen) |

## Apps aus anderen Systemen, Integration 2 (28.11.2026, Zweig `integ/fa-windows`)

| Baustein | Stand |
|---|---|
| Windows (P4) in main | `setup` der Zelle bleibt, die alte `net_barrier` ist ersetzt durch `Feature::NetGuard`; `foreigntest` meldet Wine gesondert (`FOREIGN-WINDOWS: …`). Grün: `FOREIGN-LINUX-E2E`, `FOREIGN-WINDOWS-E2E` (.8), `FOREIGN: ALLES OK`, `FREMD-KERN: ALLES OK` (.12) |
| Startweg auf dem Ultar-Kern | `tools/kern-test/foreign-app-kern.sh` (in `ci.sh`): Dateien installiert `mousepad.deb` über `foreign.install` (Systemdialog), Start **über den Launcher** (`app.foreign`, eigene uid ≥ 20000, `ui.client-header`, hinter `ultar-wayland`), Bildschirmfoto, Stopp beendet die Zelle, Entfernen spurlos → `FOREIGN-APP-KERN: ALLES OK` |
| Abbild | `ultar-foreign` (Benutzer 844) in `SERVICES_UP` von `tools/vm/make-vmware.sh`/`build-release.sh`, `ultar-wayland` unter `/usr/lib/ultar/foreign/`; die Brücke findet den System-Compositor (`/run/ultar/ui/compositor.sock`) |
| Komponente „Linux-Programme“/„Windows-Programme“ | zwei Dateien: kleines signiertes `.uap` (pinnt Größe und SHA-256) + Archiv beliebiger Größe (gestreamt; Grenzen von Launcher 256 MiB und Store gelten nur für das `.uap`). Der Dienst sucht auf USB/in den Bereichen, prüft gegen `/etc/ultar/trusted-keys`, fragt den Administrator, packt in einer eigenen Entpack-Zelle aus (nur der neue Bereich beschreibbar, `cell_chown`, keine Geräte, set-id weg) und tauscht; Einstellungen bietet „Installieren“. `componenttest` → `COMPONENT: ALLES OK` (Linux .8 und Ultar-Kern .12). Mit `RuntimeUpdate::package` nimmt der Dienst genau die genannte Datei: gleiche Fassung mit zusätzlichem Teil (Wine, Android-Laufzeit) wird installiert, eine Komponente, der ein vorhandener Teil fehlt, abgelehnt; `runtime_state` nennt die Teile (Unit-Tests) |
| Laufzeiten als Zusatz aus dem Store (02.12.2026) | „Linux-Programme“, „Windows-Programme“, „Android-Apps“ sind Katalogeinträge `[[component]]` (beide Dateien mit Größe und SHA-256 im signierten Katalog; `tools/release/catalog/foreign.{linux,windows,android}-runtime.toml`). Der Store zeigt einen Eintrag **nur**, wenn der geladene Katalog ihn für den Prozessor des Geräts anbietet; Zustand (installiert, Aktualisierung, „würde einen Teil entfernen“) aus `foreign.runtime_state`. Installieren: beide Dateien gestreamt in „Downloads“ (`.part`, Fortsetzen nach Abbruch, Abbrechen), Größe und SHA-256 gegen Katalog **und** gegen das signierte `.uap` geprüft (Signatur gegen die Geräteschlüssel), dann `foreign.runtime_update` – die Bestätigung des Administrators bleibt beim Dienst (Systemdialog); Phasen, Fortschritt und jedes Ende (abgelehnt, beschäftigt, beschädigt, Bereich behalten, kein Platz …) werden angezeigt. Bus-Regel `app.store`: nur `runtime_state`, `runtime_update`, `foreign.progress`. **Geprüft nur mit Tests** (`cargo test -p ultar-store`, auch `--features bus,online`: echte Dateien, echt signiertes `.uap`, Dienst-Attrappe, echter Bus mit der ausgelieferten Regeldatei). **Nicht geprüft:** echter Dienst auf einem Gerät, echter Store-Server; **nichts veröffentlicht** – der Store-Server bietet noch keine Komponente an, der Store zeigt deshalb keine. Der eingebaute Katalog des Abbilds führt die drei nicht mehr als App-Einträge (Attrappen entfernt); die Auswahl bei der Installation nennt die echten Kennungen `foreign.linux-programs`/`…windows-programs`/`…android-apps`. Seit 03.12.2026 führt der eingebaute Katalog **keine** App mehr (die neun Einträge ohne Paket sind nur noch Testdaten der Store-Tests); ohne signierten Katalog sagt „Entdecken“, woher Apps kommen. Die Auswahl bei der Installation nennt die echten Kennungen der Veröffentlichung (Büro → `doc`, `sheet`, `pdf`, `editor`; Entwicklung → `km-code-craft.appbuilder`, `terminal`; Medien → `media`, `images`; Fernzugriff → `remote`) |
| Komponenten über das Portal veröffentlichen (03.12.2026, Zweig `feat/komponenten-zip`) | Dritte Upload-Art **„components“** (eine Komponente je ZIP): `make-linux-runtime.sh`/`make-android-runtime.sh` schreiben die Komponente jetzt auch **ohne** `ULTAR_PKG_KEY` unsigniert nach `OUT/component` (gemeinsam `tools/foreign/write-component.sh`: Manifest, Payload, Archiv, ausgefüllte Katalogtabelle aus `tools/release/catalog/`); **nie aus einem Testbereich** (`TEST_EXTRA`/`TEST_PACKAGE` → `etc/ultar-test-build`, keine Komponente; mit Schlüssel Abbruch); „Android-Apps“ nur auf dem Bereich mit Wine. `pack-upload.sh components OUT/component` prüft und packt `ultar-component-<id>-<version>-<arch>.zip`. Auf dem VPS: `portal-publish.sh` → neues `publish-component.sh` (SHA256SUMS, Prüfung mit `component-catalog.py`, `.uap` mit dem **Store-Schlüssel** über `ultar-signd`, neuer Satz = harte Links des aktuellen + `.uap` + Archiv, Tabelle ersetzt gleiche id+arch, Katalog neu signiert, Symlink-Tausch, 5 Sätze); `publish-store.sh` übernimmt vorhandene Komponenten (Tabellen + harte Links). Nebenbei behoben: „Was ist neu“ veränderte `ultar-catalog.in.toml` nach der Prüfung, das echte `publish-store.sh` hätte die Prüfsummen abgelehnt. **Geprüft (Container):** `test-portal-publish.sh` mit echtem `publish-store.sh`/`publish-component.sh` und Ed25519-Stellvertreter für `ultar-signd` → `ALLES OK` (Komponente erscheint, Apps-Veröffentlichung behält sie per hartem Link, zweite Komponente behält die erste, neuere ersetzt die ältere, gefälschtes ZIP abgelehnt); `tools/release/component-e2e.sh` (Schein-Bereich → write-component → pack-upload → portal-publish → echter Parser `ultar-catalog` + `upkg verify`) → `OK`. **Nicht geprüft:** echter Bereich (mmdebstrap), echtes `ultar-signd`, VPS, Portal-Seite (eigener Agent), Gerät |
| Offen | Komponenten bauen, eintragen und auf dem Store-Server veröffentlichen (Weg über das Portal steht, Zeile darüber; noch nichts veröffentlicht), danach Ende-zu-Ende am Gerät; „Android-Apps“ als Zwei-Datei-Komponente ist in `make-android-runtime.sh` geschrieben, aber nie gebaut; Aktualisieren eines Bereichs mit Apps braucht Netz (P0-Barriere in der Installationszelle); Freigabeschlüssel im Abbild für eine veröffentlichte Komponente |

## Apps aus anderen Systemen, Stufe P3 Oberfläche (28.11.2026, in main)

Dateien: `.deb/.exe/.msi/.apk` öffnen, doppelklicken oder „Installieren“ im Kontextmenü (auch am Schreibtisch-Symbol) → Blatt mit Warnung „Nicht geprüft“, Angaben laut Datei, Rechten (Internet, LAN nur mit Internet, jeder Ordner einzeln) – alle aus –, Fortschritt und „Öffnen“; Einstellungen › „Apps aus anderen Systemen“ (Linux-Bereich + Aktualisieren, App-Seite mit Rechten, Daten behalten, Entfernen über den Dienst); Herkunftszeichen im App-Raster (Desktop, Handy) und in der Store-Herausgeberzeile; ar/en/de, hell/dunkel (docs/integration/ultar-foreign.md, Abschnitt P3). Geprüft: Klick-/Bildtests `apps/ultar-files/tests/foreign.rs`, `apps/ultar-settings/tests/foreign.rs` und die Crate-Tests von Dateien, Einstellungen, Bus, busd, Desktop, Mobil, Store, Dialogkern auf .8; nicht im Ultar-Kern gelaufen.

## Apps aus anderen Systemen, Integration Linux-Stufe (28.11.2026, Zweig `integ/fa-linux`, in main)

P0 (Netz-Namensraum, Netzsperre, Einzel-Binds, `cell_chown`), P2 und P3 zusammengeführt; fremde Apps nutzen `Feature::NetGuard`, die Installationszelle hält nur `cell_chown`, apt ohne `_apt`-Wechsel, `app.foreign` mit `ui.client-header`. Kern für apt/dpkg/GTK ergänzt: `execve` setzt gefangene Signale zurück (SIGILL/Seitenfehler bei 0x5555555687c0 in dpkg-deb und perl), `rmdir`/`unlink` nur für die eigene Art (`ENOTDIR`/`EISDIR`, dpkg hielt Dateien für Verzeichnisse), `close_range`/`sync_file_range`/`msync`/`fchdir`, Pseudo-Terminals `/dev/ptmx` + `/dev/pts` (Slave nur für den Besitzer), in Zellen über `mount_ptys`; im Linux-Bereich ersetzt `bubblewrap 99:0.11-ultar1` (tools/foreign/bwrap-shim.c) bwrap für glycin – die Zelle ist die Sandbox. Grün (.12 QEMU/KVM, .8): `FOREIGN: ALLES OK` bis `package-install` auf dem Ultar-Kern, `FREMD-KERN: ALLES OK` (37 Prüfungen), GTK-Bild mit Mousepad (`foreign-gtk-kern.sh`, 453 Farben), Erststart des Kern-Tors (12 Urteile), `ZELL-NETZ`, `ZELL-BIND`, `LAUNCHER`, `NETZ`, `SSH`, `ZELLTEST-EXT4`, `EXT4TEST`, `FOREIGN-LINUX-E2E: ALLES OK`, `cargo check --workspace --locked`, Tests ultar-sys (22), ultar-foreign (17). Rot wie auf main: `DESKTOP` (headless), ultar-launcher `tests/cell.rs` (`cgroup.procs` leer auf .8). Näherungen: `MAP_SHARED`-Dateiabbildungen sind Kopien, Teil-Schreibzählung am Terminal nach `ONLCR` ungefähr.

## Windows-Programme (Stufe P4, in main über `integ/fa-windows`)

| Baustein | Stand |
|---|---|
| Windows-Programme | `.exe`/`.msi` über `ultar-foreign`: Angaben aus der Datei (PE-Versionsressource, MSI-Property-Tabelle, eigene begrenzte Leser mit Fuzz-Tests), Bestätigung durch den Administrator, Datei als eigener Installer der App (`setup/<id>`, im Launcher schreibgeschützt bei `/.setup`), Art `compat-exe`; die App installiert sich beim ersten Start **in ihrer eigenen Zelle** über Wine 10 aus Ubuntu (WoW64, Wayland-Treiber, nur Laufwerk `C:`), Komponente `COMPONENTS=windows` im Linux-Bereich. Prüfung `tools/foreign/windows-e2e.sh` (Notepad++ NSIS, 7-Zip MSI) → `FOREIGN-WINDOWS-E2E: ALLES OK` auf Server .8 (28.11.2026, echte Zellen unter Linux, beide Programme starten mit arabischer Oberfläche; Installer laufen von eigenem Laufwerk `S:`, weil NSIS am `\\?\unix\`-Pfad scheitert). Doku `docs/integration/ultar-foreign.md` § Windows |
| Ultar-Kern | Wine (Stufe K2): `wine --version` und das 64-Bit-Präfix (`wineboot -i` legt `system.reg` und `system32` an, der wineserver läuft) gehen auf dem Ultar-Kern; `wineboot` endet am ersten 32-Bit-Prozess (WoW64: `int 0x80`/`set_thread_area`, Codeselektor 0x23 – abgegrenzt, braucht eine Direktabbildung des Kerns in der oberen Hälfte). Neu im Kern, `WINE-KERN: ALLES OK` in `ci.sh`: Adresswünsche bei `mmap` (Hinweis, `MAP_FIXED_NOREPLACE`, `MAP_FIXED`, `MAP_32BIT`, 64 GiB `MAP_NORESERVE`), zweites Fenster 0x7c000000–0x80000000, `waitid`, GS-Basis, `sigaltstack`, Fehlerangaben im Signalrahmen, `MAP_SHARED` auf Dateien, `/proc/self/{exe,cwd,fd,maps}` auch in Zellen und nach chroot + `mount -t proc`, Signale für einen Faden (abort() in Fäden beendet den Prozess), Unix-Sockets über `SCM_RIGHTS` ohne Ringe, `statfs` und `ENOSPC` auf ext4 (Umschreiben ohne Platz für eine Kopie), `creat`/`getrusage`/`get_mempolicy`, `spur fehler <name>`; ART (`android-art`) auf dem Ultar-Kern noch nicht gelaufen (kein fertiger Android-Bereich auf den Servern). Doku `docs/integration/kern-wine.md` |

## Apps aus anderen Systemen, Stufe P2 Linux (28.11.2026, Zweig `feat/fa-p2-linux`, seit der Integration in main)

`.deb`-Programme laufen als eigene Apps (`app.foreign`, eigene uid, Linux-Bereich Ubuntu 26.04 schreibgeschützt als Wurzel, kein Bus, kein Netz ohne Erlaubnis); Installation nur nach Administrator-Bestätigung in den Zellen von `ultar-foreign` (docs/integration/ultar-foreign.md). Geprüft: `tools/foreign/linux-e2e.sh` → `FOREIGN-LINUX-E2E: ALLES OK` (Linux, echte Zellen, feindliches Paket); Ultar-Kern in QEMU (`tools/kern-test/foreign-e2e.sh`): Ubuntu-Programme laufen, es fehlen Netz-Namensraum, Einzeldatei-Bind, `chown` ohne Rechte und die Netzsperre (P0).

## Rechtsklick auf den Schreibtisch und App-Verknüpfungen (28.11.2026)

| Baustein | Stand |
|---|---|
| `ultar-wayland` | Wayland-Server in reinem Rust (ohne libwayland, statisch baubar) für **eine** App-Zelle; gibt Fenster als gewöhnlicher Client an `ultar-compositor` weiter (Fenster, Unterflächen, Menüs, Tastatur ar/en/de, Zeiger, Touch, Zwischenablage, Maximieren/Vollbild/Minimieren, Schließen). Grenzen je Verbindung und gegenüber dem Compositor; falsche Anfragen beenden nur die eine Verbindung |
| Geprüft | `tools/kern-test/wayland-e2e.sh` → `WAYLAND: ALLES OK`: weston-simple-shm, weston-terminal, foot, gtk4-demo, Qt 6, SDL3 mit Bildschirmfotos; Fuzz-Test (200 Verbindungen); auf dem Ultar-Kern in QEMU `WAYLAND-QEMU: OK` |
| Offen | GTK 4 zeigt zwei Titelleisten ohne Recht `CLIENT_HEADER`; keine GPU-Puffer, kein Xwayland, keine Eingabemethode – siehe `docs/integration/ultar-wayland.md` |

## Systemauslastung auf dem Schreibtisch, Logo ohne Platte (28.11.2026)

| Baustein | Stand |
|---|---|
| Systemanzeige | Karte oben in der Ecke gegenüber den Symbolen: Prozessor, Arbeitsspeicher (belegt von gesamt), Grafik, Datenverkehr (↓/↑), je mit einer Minute Verlauf als Balken (Upload als Linie); alle 2 s neu gelesen und an Ort und Stelle geändert (kein Neuaufbau, Doppelklick bleibt sicher); nicht Messbares zeigt „–“ |
| Einstellung | `desktop.metrics.enabled` (Standard an, Einstellungen › Arbeitsfläche & Leiste) und „Systemauslastung anzeigen“ im Rechtsklick-Menü des Schreibtischs |
| Ultar-Kern | `/proc/stat` zählt Arbeits- und Leerlaufzeit aller Kerne (vorher stand dort nur die Zeit seit dem Start – die Last wäre immer 100 %), `/proc/net/dev` mit dem Datenverkehr der Netzwerkkarten, `/proc/ultar/gpu_busy_ns` aus den Auftragszeiten der Intel-GT; QEMU: `kerntest` ALLES OK, Zähler steigen |
| Logo | das Firmenlogo (transparenter Hintergrund) steht in beiden Themen ohne dunkle Platte; auf dem Schreibtisch ruhig (dunkel halbe, hell drei Viertel Stärke) |
| Geprüft | `tests/metrics.rs` (Werte in der Sprache, Ecke, Bilder), Bildvergleiche aller Flächen neu |

## Rechtsklick auf den Schreibtisch, App-Verknüpfungen und Schreibtisch-Ordner (28.11.2026)

| Baustein | Stand |
|---|---|
| Rechtsklick auf den Hintergrund | Menü am Zeiger (öffnet zur Endseite, kippt an Rand und Leiste): Neue Verknüpfung…, Neuer Ordner (Files legt ihn im Schreibtisch-Ordner an, Name zum Tippen), Einfügen (gesperrt: Files hält seine Zwischenablage je Fenster), große/mittlere/kleine Symbole, Schreibtischsymbole anzeigen, Nach Name sortieren, Hintergrund ändern, Anzeigeeinstellungen, Schreibtisch anpassen, Im Terminal öffnen |
| Symbole auf dem Schreibtisch | in dieser Reihenfolge: Persönlicher Ordner, eingehängte Laufwerke, App-Verknüpfungen, Dateien und Ordner des Schreibtisch-Ordners (Bereich `desktop`, Ordner zuerst, alle 2 s neu gelesen, versteckte Namen und Verweise ausgelassen); Klick wählt, Doppelklick öffnet (Ordner/Laufwerk in Files, Datei mit ihrer Standard-App über `launcher.resolve`, keine App → Hinweis) |
| Rechtsklick auf ein Symbol | Verknüpfung: Öffnen, Umbenennen (Dialog), An Leiste anheften/lösen, Vom Schreibtisch entfernen, Eigenschaften; Datei/Ordner: Öffnen, In Dateien zeigen, Umbenennen, In den Papierkorb, Eigenschaften – die Änderung macht Files (`files://desktop/<name>?action=rename|trash|properties`, mit Rückgängig); Laufwerk: Öffnen, Auswerfen; Persönlicher Ordner: Öffnen, Eigenschaften |
| Verknüpfungen anlegen | „Neue Verknüpfung…“ (App-Raster wählt die App), im App-Raster „Zum Schreibtisch hinzufügen“/„Vom Schreibtisch entfernen“, oder eine App aus dem App-Raster auf den Schreibtisch ziehen (während des Ziehens zeigt der Hintergrund blass, wo sie hinkommt) |
| Gespeichert | Verknüpfungen je Person neben der Hülle (`<state>/<person>/desktop.json`), beim Start gelesen; nicht installierte Apps werden nicht gezeigt |
| Rechte | die Hülle (816) ist in der Gruppe `userfiles` und liest nur den Bereich `desktop` (`--desk-folder`); Bus-Recht `launcher.resolve` |
| Einstellungen | `desktop.icons.enabled`, `.size`, `.start_corner` wirken sofort |
| Werkzeugkasten | `BrickKind::DeskIcon`, `Ui::set_brick` (Auswahl ohne Neuaufbau, damit der Doppelklick gelingt), `HostEvent::Menu` trägt den Zeigerpunkt |
| Geprüft | `tests/desk.rs`, `tests/desk_items.rs` (Klicks, Menüs, Reihenfolge, Ecken, Arabisch, Ziehen), Files `tests/desk_actions.rs`, CLICKS `desk.icon` jetzt in der Hülle geprüft; Bildvergleiche aller Flächen neu (der Schreibtisch zeigt jetzt den persönlichen Ordner wie Tafel „Main“) |

## Netz-Abschottung der Zellen (28.11.2026) – Stufe P0 von `docs/FREMD-APPS.md`

| Baustein | Stand |
|---|---|
| **Netz-Namensraum** im Ultar-Kern | `CLONE_NEWNET` (unshare/clone, Recht `MOUNT`): eigenes Loopback (eigene Ports, eigene abstrakte Unix-Namen), kein Host-Loopback, kein Weg nach außen, Lauscher von außen unerreichbar |
| **Schranke „nur Internet“** | `prctl(PR_ULTAR_NET_GUARD)`, vererbt, über `execve` erhalten, nie rücknehmbar: kein Host-Loopback, keine eigene Adresse, kein LAN/Broadcast/Multicast; DNS nur zu den Servern der Netzkonfiguration auf Port 53; im Host-Namensraum zusätzlich kein `listen`/fester Port. Sockets behalten Namensraum und Schranke ihres Erzeugers |
| `PR_SET_PDEATHSIG` | wirkt jetzt (Waise endet mit dem Elternprozess) |
| Launcher | ohne Netz-Recht eigener Namensraum (wie bisher gefordert, jetzt auch auf dem Ultar-Kern); mit Netz-Recht außerhalb des System-Profils eigener Namensraum **mit Schranke** (Fähigkeit `net-guard`, sonst Start verweigert) |
| Prüfung | `zell-netz-e2e.sh` (`ZELL-NETZ: ALLES OK`, in `ci.sh`) – Doku `docs/integration/zell-netz.md` |
| **Einzelne Dateien** in der Sicht einer Zelle | Bind von Gerätedatei, Datei oder Socket-Knoten auf eine Datei (Art muss passen, sonst `ENOTDIR`), Neueinhängen/Aushängen; Einhängepunkte lassen sich nicht löschen oder umbenennen (`EBUSY`, schützt den gebundenen Wirtseintrag). Launcher: Zellen bekommen auf dem Ultar-Kern ein kleines `/dev` (null, zero, random, urandom; mit Recht `sound` auch `ultar/pcm`) statt des ganzen Gerätebaums |
| **Recht `cell_chown`** (Bit 14) | `chown` beliebiger Ids nur in einer Zelle, nur auf ihren beschreibbaren Einhängungen (nie der ganze Wirtsbaum, nie `/dev`/`/proc`/`/sys`), Set-ID-Bits immer gelöscht; kein Profil und kein Dienst hält es (für die Installationszelle fremder Pakete). In Zellen ohne `file_admin` entstehen nie Set-ID-Bits, `fchmod`/`fchown` brauchen eine beschreibbare Einhängung (Lücke über Deskriptoren geschlossen) |
| Prüfung | `zell-bind-e2e.sh` (`ZELL-BIND: ALLES OK`, in `ci.sh`) – Doku `docs/integration/zell-chown.md` |

## Logo, Ein/Aus und Einstellungen, die sofort wirken (28.11.2026)

Befund des Eigentümers in VMware (v2 gegen v1): das Firmenlogo fehlte an mehreren Stellen, besonders bei der
Installation; der Ein/Aus-Knopf fehlte; Änderungen in den Einstellungen wurden nicht übernommen. Ursache des
dritten Punkts: viele Einstellungen hatten keinen Abnehmer – u. a. wurde die bei der Installation gewählte
Sprache nirgends angewandt, Apps bekamen weder Sprache noch Thema, Uhr und Sperrbildschirm zeigten UTC.

| Baustein | Stand |
|---|---|
| Logo | `BrickKind::Logo` (Bitmap aus `ultar-brand`, flächengemittelt verkleinert, dunkle Platte im hellen Thema); Installer: Willkommen, Schreiben, Fertig; Einstellungen › Info; Sperrbildschirm; Desktop-Hintergrund „ultar-noir“ (Logo ruhig in der Mitte wie in v1); Kern: Startbild und Text-Installer |
| Ein/Aus | im App-Raster (Startmenü) unten am Ende, öffnet das Ein/Aus-Menü (Ruhezustand, Neustart, Ausschalten, Abmelden, Benutzer wechseln) |
| Sprache, Thema, Akzent, Textgröße | sofort und ohne Neustart: Leiste und Blätter, Sperrbildschirm, Systemdialoge, Bildschirmtastatur, Einstellungen-Fenster, Titelleisten des Compositors (`Request::ConfigureLook` über displayd), jede neu gestartete App (Launcher übergibt `ULTAR_LANG`/`ULTAR_THEME`/`ULTAR_ACCENT`/`ULTAR_FONT_SIZE`) |
| Uhr | Zeitzone mit Sommerzeit (`ultar_i18n::tz`), 12/24 h, Sekunden, Wochentag, Datum, Hidschri – Leiste und Sperrbildschirm |
| Leiste | Symbole mittig/am Anfang, Papierkorb, Laufwerke, Akku-Prozent |
| Ehrlichkeit | Einstellungen ohne Abnehmer in acht der ersten Bereiche zeigen jetzt „In dieser Version noch nicht verfügbar“ statt nur einen Wert zu speichern (`docs/integration/settings-wiring.md` §2) |

## Welle B (28.11.2026) – SSH auf den Ultar-Kern, USB-C-Netz, Doku-Abgleich

| Baustein | Stand |
|---|---|
| **SSH auf den Ultar-Kern** | `ultar-sshd` (reines Rust) läuft auf dem eigenen Kern: Schlüssel-Anmeldung, Befehle, Exit-Code, scp/sftp, fremder Schlüssel und Kennwort abgewiesen, parallele Sitzungen – `ssh-e2e.sh` (`SSH: ALLES OK`) in `ci.sh`. Server-/Desktop-Ausgabe ohne OpenSSH aus dem Ubuntu-Bereich, ein Dienst (`entwickler`), Server standardmäßig an (nur mit Schlüssel); Web-Verwaltung schreibt Schlüssel dorthin, wo `ultar-sshd` liest. Offen: Empfangstempo ~0,3 MB/s (`docs/integration/ssh.md`) |
| **USB-C-Netz** | RNDIS-Empfang behoben (Ursache: eigener RNDIS-`SET` mit 28 statt 32 Byte, nicht QEMU); DHCP, DNS, TCP, ping über `usb0`; Abziehen gibt Adresse und Standardroute ab, erneutes Anstecken (`usb1`) übernimmt sie – `usb-net-e2e.sh` in `ci.sh`. CDC-ECM-Treiber da, braucht einen echten Dongle |
| Doku-Abgleich | Abgleich vom 28.11. (abgelöst durch `docs/OFFEN-PLAN.md`, 02.12.): jeder offene Punkt gegen den Code geprüft; STATUS, OFFENE-BEFUNDE, DRIVER-TARGETS, PLAN berichtigt |
| TLB-Abgleich | Entwurf + halbe Umsetzung auf `wip/tlb-shootdown`, nicht übernommen |

## Treiber-Welle A (28.11.2026) – Netzwerk-Fundament und DMA-Schutz

| Baustein | Stand |
|---|---|
| **MSI/MSI-X** (`msi.rs`) | Gemeinsamer Rahmen: Vektoren 0x90–0xEF, je Vektor ein Handler (bekommt seinen Vektor), Einzel-MSI und MSI-X-Tabelle in einem BAR. 96 IDT-Tore aus einer Einsprungtabelle. Fundament für Unterbrechungen je Warteschlange (10G, NVMe) statt reinem Abfragen |
| **10G-Netz (E610)** | `gen-ixgbe` richtet MSI-X für RxQ0 ein (Auto-Maske + Auto-Quittung + EITR-Drossel → kein Sturm). **Am echten E610-Port des Beelink über VFIO belegt**: Treiber bindet, Firmware 7.8.18, Kabel erkannt, und nach dem Boot zeigt `netz` „10G MSI-X-Unterbrechungen: 1" (die im Treiberstart bei IF=0 angestoßene Schleifentest-Unterbrechung wird nach `sti` zugestellt) → MSI-X-Zustellung auf echter Hardware bewiesen. Datenpfad pollt weiter; der IRQ ist die Grundlage für einen blockierenden Empfang |
| **IOMMU (VT-d)** (`iommu.rs`) | DMA-Schutz Stufe 1: DMAR gelesen, Einheit(en) an, nutzbarer RAM 1:1 (2-MiB-Seiten), sonst nichts. **In QEMU (`-device intel-iommu`) geprüft**: „VT-d 1.0: 1/1 Einheit(en) an", virtio-blk/-net arbeiten durch die IOMMU, DHCP holt eine Adresse, keine vIOMMU-Fehler. Eigene Domäne je Gerät und Prüfung auf der echten 2-Einheiten-Hardware offen (`docs/integration/iommu.md`) |
| **USB-Netz (RNDIS)** (`gen_xhci/rndis.rs`) | `NetDev` über USB-Bulk mit bewaffneten Bulk-IN-Puffern, für USB-C-Tethering → SSH. TX ok; RX war zunächst unbestätigt – **später behoben** (Ursache: eigener RNDIS-`SET` mit 28 statt 32 Byte, siehe Welle B); echter Dongle offen (`docs/integration/usb-net.md`) |
| **SD-Leser (SDHCI)** (`gen_sdhci.rs`) | Controller-Reset/Takt/Strom, Karten-Init (CMD0/8/ACMD41/2/3/9/7/16), CSD-Kapazität (v1/v2), PIO-Lesen, `BlockDev`. **Bring-up auf echtem O2 Micro (VFIO) belegt**; Lesen mit eingelegter Karte offen |
| **Bluetooth (Intel Read Version)** (`gen_xhci/bt.rs`) | HCI 0xFC05, TLV-Auswertung (CNVi/CNVr, Image-Typ), Firmware-Dateiname `ibt-<cnvi>-<cnvr>.sfi`. **Auf echtem BE200 belegt** (operational). Firmware-Download am Live-Server vorbereitet (`docs/integration/bt-intel.md`) |

Offen in Welle A: NVMe am echten Gerät (die Crucial-Platten tragen Linux → nur beim Direktstart prüfbar),
E610-Verbindung mit Gegenstelle und Durchsatz (braucht ein Kabel zur Gegenstelle), VT-d auf echter Hardware,
SD-Lesen am echten Gerät (RNDIS-RX inzwischen behoben, siehe Welle B; Direktstart inzwischen erfolgt, siehe Abgleich 01.12.2026).

**WLAN Intel BE200 (01.12.2026)** (`drivers/iwl_*.rs`, `drivers/kernel/iwl`, `genl.rs`): Firmware-Start (von selbst,
mit Wiederanlauf nach einem Absturz), Netzsuche, Verbinden mit 802.11n (20 MHz, bis 144 Mbit/s) oder 802.11a/g,
WPA2 und WPA3 (SAE, geschützte Verwaltungsrahmen) über `ultar-netd`, CCMP in der Karte, DHCP, Ping, Trennen und
Wiederverbinden auf server3 belegt. Offen: 40 MHz (gebaut, ungeprüft, aus), A-MPDU, VHT/HE/EHT, Stromsparen,
Roaming – `docs/integration/wlan.md`.

**Live-Vollendung vorbereitet** (`docs/LIVE-VOLLENDUNG.md`): Handbuch für die nur am laufenden Ultar-Server
prüfbaren Teile – BT-Firmware-Download (Secure-Send-Offsets/Opcodes, Intel-Reset, DDC), WLAN W1–W4, Xe X1–X3,
plus S9-Direktstart, NVMe-Schreibtest, VT-d/SD auf echter HW. Das alte Linux-PC-Abbild (Bau-Skript am 04.12. gestrichen; den Schritt macht jetzt `tools/vm/bt-firmware.sh` im Release-Bau) legte die Intel-BT-Firmware
(`ibt-*.sfi/.ddc`) entpackt nach `/lib/firmware/intel` (Kern liest über `fs::read_all`).


## Installation auf dem Ultar-Kern vollständig geprüft (26.11.2026)

| Baustein | Stand |
|---|---|
| Grafische Installation A–Z | `installer-e2e.sh` grün in QEMU: alle 16 Schritte per Tastatur (inkl. Konto), Schreiben, **Neustart** aus dem letzten Schritt, Erststart der installierten Platte allein mit Konto. Läuft in `ci.sh` und als eigener GitHub-Job `installer` |
| Neustart nach der Installation | „Neu starten“ ruft `init.power` (Reboot); ultar-init beendet alle Dienste geordnet und startet die Maschine neu |
| Erststart übernimmt alle Antworten (28.11.2026) | `ultar-firstboot` legt neben dem Konto Sprache, Tastatur, Zeitzone, Barrierefreiheit und Gerätenamen im Speicher des Einstellungsdienstes an (geprüft gegen das Schema, nach Geltungsbereich in `system.toml`/`user-default.toml`, Vorhandenes bleibt) und die gewählten Komponenten als `apps.install_selection` – der Store zeigt auf „Entdecken“, wie viele davon fehlen, und markiert ihre Karten („Bei der Installation gewählt“); Ausgabe/Codecs zusätzlich in `/data/ultar/install/selection.toml`; settingsd startet im Installationsabbild nach dem Erststart; `installer-e2e` prüft es |
| Kern: Unix-Sockel | Verbindungen in der Warteschlange eines verschwundenen Lauschers lesen Dateiende (vorher ewiges Warten); `SO_RCVTIMEO` gilt für read/recvfrom/recvmsg – beides hielt ultar-init beim Herunterfahren fest |
| Kern: AVX | XSAVE: CR4.OSXSAVE, XCR0 = x87/SSE/AVX; YMM-Register bleiben über Planerwechsel, Signale und fork erhalten (`avxtest`). Programme (glibc, Graviola-TLS, llama.cpp) sehen AVX jetzt als nutzbar |

Datenverschlüsselung (2026-11-28): Installer schreibt LUKS2 (ultar-luks, nur RustCrypto), der Kern entschlüsselt
`ultar-data` (aes-xts-plain64), grafischer Entsperr-Bildschirm beim Start (`ultar-unlock`, Konsole als Rückfall);
geprüft gegen cryptsetup/dm-crypt. Datenpartition füllt bei „ganze Platte“ die Platte, das ext4 wächst mit
(`ultar-ext4grow`, auch verschlüsselt). Stand 01.12.2026 offen: TPM-Bindung,
Bluetooth-Firmware, Ton/Touchpad auf echter Hardware (Intel-Anzeige, Direktstart und WLAN-Verbindung am Beelink sind erledigt).
Details: `docs/integration/installer-boot.md`, `docs/integration/kernel-xsave-unix-sockets.md`.

## Umsetzung Welle 4 (23.11.2026, Verlauf) – gebaut, eingebunden, unabhängig geprüft

| Baustein | Stand |
|---|---|
| Kern: Geräte und Treiber | Geräte- und Treiberliste im Linux-Format (`/sys/bus/...`), Binden/Lösen mit echtem Abbau wo möglich, Ereignisse über netlink, Prüf- und Zustandswerte; `ultar-devd` liest sie statt des Kern-Protokolls (D1 erledigt) |
| Kern: Prozesse und Wecken | vfork gibt den Elternprozess beim exec frei, `shutdown` weckt blockierte Leser, Signale erreichen jeden Faden, ganze Zeilen je Prozessorkern, keine Speicherreste nach einer Prozess-Lawine |
| Startlader A/B | eigener UEFI-Lader mit Slot-Tabelle und Startzähler, zwei Kern- und zwei System-Slots, Rückfall nach misslungenen Versuchsstarts, Stromausfall geprüft; Updater schreibt über Roh-Partitionen (K4 erledigt) |
| ext4 | Extent-Bäume, ehrliche Fehler bei fsync/close statt stiller Datenverlust |
| ultar-init | startet Dienste nach Abhängigkeit und Bereitschaft, als eigene Benutzer, in Speichergruppen, mit nur den nötigen Rechten; Ausgaben in den Protokolldienst; geordnetes Herunterfahren; `uinit` (I1 erledigt) |
| Dienste | jede ausgelieferte Dienstdatei nennt Benutzer und Begründung je Recht; „alle Rechte“ wird abgelehnt; Eingabegeräte nur über die Gruppe `seat` |
| Updater | HTTPS rein in Rust (ohne C-Bibliothek), statischer ARM64-Bau wieder in der Prüfung |
| **Compositor** | eigener `ultar-compositor`: Fenster anderer Prozesse, Software-Zusammensetzung nach Schadensbereichen (1080p unter 4 ms), Eingabe-Lenkung, Dekoration aus den Gestaltungswerten (Arabisch gespiegelt), Sperre schließt sicher, sichere Taste, gekennzeichnete Systemdialoge; läuft auf dem Ultar-Kern mit zwei App-Prozessen |
| Baukasten | Runde 4–6: Dialog dimmt das vorhandene Bild, Mehrfachauswahl, Ablegen, Mittelklick, Tabellen für Bildschirmleser, Kennwortfeld abgesichert, Knoten-Kennungen mit Generation, A/B-Messung in der Prüfung |
| Alte Oberfläche | Ursache der gelegentlichen GitHub-Fehler gefunden: Testrechner wurden als Desktop erkannt |
| Kern: Grafik und Fenster | memfd mit Siegeln, geteilter Speicher zwischen Prozessen, Übergabe von Deskriptoren, Bildspeicher mit vblank-Raster, Eingabegeräte für USB-Tastatur, -Maus und -Tablet mit Einstecken/Abziehen, Besitzer und Rechte auf Gerätedateien; der Compositor nutzt auf dem Ultar-Kern geteilten Speicher |
| **Echte Hardware** | Beelink (KVM, 16 Kerne): Stufe 1 mit allen 10 Prüfungen bestanden, inkl. Geräte-Schnittstellen, Prozess-Start, Fenster-Kern und Speichergrenzen |

Prüfrunden: Compositor 2 Runden (zuerst 3 kritisch / 8 schwer, dann 2 kritisch / 7 schwer – alles behoben), Baukasten Runden 4–6.
Rund **2 450 automatische Tests** ohne Fehler; Kern-Prüfung mit 20 Prüfungen inkl. A/B-Start, ext4 nach hartem Stopp, Init, Speichergrenzen.

## Umsetzung Welle 3 (23.11.2026, Verlauf) – gebaut, eingebunden, zweimal unabhängig geprüft

| Baustein | Stand |
|---|---|
| Kern: Speicher | ein Speicher-Vorrat statt fester Halde; jede Anforderung kann fehlschlagen statt Panik; Gruppen system/session/apps/cells mit Grenzen (cgroup2-artig unter `/sys/fs/cgroup`), dynamischer Schutz aus der Speichergröße; `grenztest` 130 Prüfungen |
| Kern: Kennungen und Rechte | Benutzer-/Gruppenkennungen, echte Dateirechte und Besitzer, Unix-Sockel als Datei mit Rechteprüfung, `SO_PEERCRED`; `rechtetest` 102 Prüfungen |
| Dienste | `ultar-service` (Signale, Grenzen, Bereitschaft, Geheimnisse nur aus Datei/Deskriptor), `ultar-sys` (einziger `unsafe`-Teil), `ultar-busd`, `ultar-logd` + `ulog` (begrenzt, faire Aufnahme, Hash-Kette); Bus, Einstellungen und devd laufen darauf |
| Geräte-Identität | Ed25519-Geräteschlüssel, Kennung aus dem Schlüssel, Anmeldung und Anrufe per Schlüsselnachweis, Wiederherstellung mit Wartezeit und Warnung auf allen Geräten, neue Geräte erst nach Freigabe |
| System-Updates | `ultar-update` / `uupdate`: signiertes Manifest mit Schlüsselwechsel, Schutz vor älterer Fassung, A/B mit Rückfall, Offline-Paket; Stromausfall an 29 Stellen geprüft |
| Schriften und Baukasten | Noto Naskh/Kufi/Sans Arabic/Mono (OFL) mit echten Stärken 400/500/600/700, 27 Bausteine (u. a. Tabelle, Baum, Seitenleiste, Kopfleiste, Hinweis, Kennwortfeld, Ziehen), vollständiger Zugänglichkeits-Baum, 641 Referenzbilder; Dialog öffnen 3–5 ms (Budget 8 ms) |
| Entwurf | Runde 3: 26 Tafeln aus denselben Gestaltungswerten wie der Baukasten; Runde 2: 23 Tafeln aus den Gestaltungswerten, Klickliste mit 65 Festlegungen (DESKTOP-SPEC §13) |
| **Echte Hardware** | **Beelink GTi15 Ultra (KVM, echter Prozessor, 16 Kerne, echte SMBIOS): Stufe 1 bestanden** – alle Geräte mit Treiber, Ring-3-Programme, Bus, Ausbruchs- und Speichergrenzen-Prüfung ohne Fehler |

Zusammen **rund 2 250 automatische Tests** ohne Fehler (Arbeitsbereich 1 872, Server 290, Ende-zu-Ende 21, Oberfläche 74), Kern-Prüfung mit 2 und 4 Kernen grün.
**Nicht produktionsreif:** offen sind die Kern-Schnittstellen für devd (D1), die Nachprüfung der Baukasten-Korrekturen, der Startlader für A/B-Updates (K4) und `ultar-init` auf dem neuen Dienst-Rahmen. Noch keine sichtbare neue Oberfläche.
Noch kein Start ohne KVM direkt auf der Hardware (Stufe 3).

## Umsetzung Welle 2 (23.11.2026, Verlauf) – gebaut, eingebunden, unabhängig geprüft

| Baustein | Stand |
|---|---|
| Kern: Abschottung Stufe 1 | Mount- und PID-Namensräume, Rechte je Prozess; Ausbruchs-Tests in der Kern-Prüfung (QEMU) grün |
| `platform/ultar-ui` | Baukasten: Gestaltungswerte aus `design/tokens.toml`, Zeichnen, arabischer Textsatz mit Leserichtung, 8 Bausteine mit allen Zuständen, Bildvergleich mit 297 Referenzbildern; ganzer Bildschirm 1920×1080 in 3,6–5,7 ms |
| `system/core/ultar-settingsd` | Einstellungsdienst mit 111 Einstellungen in 10 Bereichen, „Behalten oder zurück“, Profile je Bildschirm-Kombination; Abfrage 34 µs |
| `system/core/ultar-devd` | läuft als Dienst (Start 2–3 ms), Bus-Dienst `devices`, `udevctl`; Treiberwechsel nur, wo der Kern es kann |
| Server + Gerät | Store und Updates ohne Konto, Berechtigungen für Premium und gesperrte Kanäle, Schutz der offenen Endpunkte |
| Prüfung | drei unabhängige Prüfer: 1 kritischer und 19 schwere Befunde, davon 1 kritischer und 15 schwere behoben – Rest in `docs/review/OFFENE-BEFUNDE.md` |

Zusammen jetzt **rund 1 400 automatische Tests** ohne Fehler (Arbeitsbereich, Server, Ende-zu-Ende), Kern-Prüfung grün.
**Nicht produktionsreif:** siehe „Offen – sperrt den Einsatz“ in `docs/review/OFFENE-BEFUNDE.md`. Noch keine sichtbare
neue Oberfläche: Compositor, Desktop-Hülle und Apps sind nicht gebaut; nichts lief auf echter Hardware.

## Fertig und geprüft

| Was | Nachweis |
|---|---|
| Sieben-Bereiche-Struktur, gesamter Code des Vorgängers übernommen | Workspace baut; **842 Tests bestanden, 0 fehlgeschlagen** (2 bewusst übersprungen) |
| Einheitliche Formatierung des gesamten Codes | `cargo fmt --all --check` sauber |
| Neue Bausteine (i18n, profile, hal, hal-system, bus, driverpkg, devd, check) | zusammen rund 650 Tests; `clippy -D warnings` sauber; in diesen Bausteinen keine Regelverletzung |
| Ultar-Kern baut und startet | QEMU (q35, UEFI): bereit nach **145 ms**, alle Geräte mit Treiber, Ring-3-Prüfprogramm „ALLES OK“ |
| Systembus läuft **auf dem Ultar-Kern** | statisches Prüfprogramm im Kern in QEMU: „BUS SELFCHECK OK“ |
| Systembus Leistung (Linux, 2 geteilte Kerne) | Anfrage hin und zurück 33–40 µs (Median), 165–180 Tsd. Ereignisse/s, im Leerlauf kein Aufwachen |
| Treiber-Depot | 6 signierte Pakete + signierter Index gebaut; Zuordnung für beide Testrechner geprüft |
| Regelprüfung mit Sperrklinke | 5 602 Altlasten des übernommenen Codes erfasst; die Zahl darf nur sinken |

## Beim Übernehmen gefundene und behobene Fehler

- Der Browser `ultar-web` ließ sich auf dem alten Stand nicht mehr bauen (fehlende Abhängigkeiten und Module).
- Drei Testfehler: Bildschirm-Maßstab (Test passte nicht mehr zum Entwurf mit 390 Punkten Breite) und
  Bildschirmübertragung im Verbund (Überlauf im Testmuster); dazu liefen Tests der Oberfläche, die gemeinsame Umgebungsvariablen ändern, gegeneinander (fiel erst auf GitHub auf) – jetzt nacheinander.
- Die alte Geräteart-Erkennung (`ultar-edition`) ist durch `ultar-profile` + `ultar-hal-system` ersetzt.

## Noch nicht gemacht / nicht geprüft

Abgeglichen am 02.12.2026 gegen den Code. Alles Offene – auch was nur am Gerät noch zu prüfen ist – steht in
**`docs/OFFEN-PLAN.md`** und nur dort. Kurzfassung der Phasen des alten Plans (`docs/PLAN.md`):

| Phase | Stand |
|---|---|
| P2 Texte | TEILWEISE: `ultar-i18n` (ar/en/de) trägt die neue Oberfläche; `ultar-sprache` lebt in 15 Stellen weiter |
| P2b Kern ohne Oberfläche | OFFEN: `install.rs`, `startseite.rs`, `shell.rs` im Kern |
| P3 HAL | TEILWEISE: alte Hülle `ultar-shell` greift direkt auf `/sys`/`/dev` zu |
| P4–P6 | ERLEDIGT (devd, Compositor, Desktop-Hülle, Sperre, Systemdialoge, Starter) |
| P7 Treiber-Depot | TEILWEISE: ladbare Kern-Module fehlen |
| P8–P11 | Installation und LUKS2 ERLEDIGT; TPM offen; ARM64 nur gebaut |

## Entscheidungen der Bausteine, die noch bestätigt werden sollten

Siehe `docs/integration/*.md`, jeweils letzter Abschnitt (u. a.: ohne gesetzte Sprache ist Arabisch Standard;
ein erzwungener Modus des Nutzers gilt auch auf Servern; Handgerät ab 178 mm Diagonale zählt als Tablet;
`ultar-busd` startet nur mit Rechte-Datei).
