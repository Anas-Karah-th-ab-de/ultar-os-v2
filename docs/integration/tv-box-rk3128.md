# TV-Box RK3128 (Zweig `tv-box`)

Stand: 11.12.2026 · geprüft gegen `main` 1565daba (Zweig `tv-box`, wird nicht nach `main` geführt) · Beleg: gebaut (ARMv7), Linux (Host-Tests), qemu-user (ARMv7-Tests); auf der Box nicht gelaufen

## Zweck

Ultar OS für ältere Android-TV-Boxen, zuerst die MXQ Pro 4K 5G: RK3128A mit vier Cortex-A7 (32 Bit), etwa 1 GB
RAM, WLAN ESP8285, Board ZQ01F, auf ihrem Android-Kernel 3.10. Bedient wird nur mit der Fernbedienung: eine
TV-Startseite mit App-Kacheln und ein einfacher Browser. Die Box gehört einer Person: kein Sperrbildschirm, keine
Anmeldung, kein zweites Konto. Der Browser geht direkt ins Internet, ohne Tor und ohne VPN (Vorgabe des Inhabers
vom 11.12.2026, nur für die Box). Mit dem Handy oder Rechner der Person wird die Box über einen QR-Code auf dem
Fernseher gekoppelt (Geräteverbund). Nicht dabei: Helfer und Sprachmodell, Texterkennung, Telefon, Büro, Kamera,
Bluetooth, Mobilfunk.

## Aufbau

| Teil | Wo | Was |
|---|---|---|
| Bau | `tools/release/build-tvbox.sh`, `tools/vm/make-vmware.sh` (`MINIMAL=1 TV=1 TREE_ONLY=1`) | Ziel `armv7-unknown-linux-gnueabihf`, statisch gelinkt (`+crt-static`, `cortex-a7`); Systembaum, ext4-Abbild, Rockchip-Recovery-Ramdisk; mit `WEB_BUNDLE=<ultar-web-bundle-armv7.tar.zst>` (Artefakt von `tvbox-web-host`, `tools/release/tvbox-web-bundle.sh`) zusätzlich die volle Engine des Browsers |
| Anzeige | `ultar-hal-gfx` (`fbdev.rs`) | `/dev/fb0`, kein DRM; gezeichnet wird in Software (Mali-400 hat nur einen Android-Treiber) |
| Gemeinsamer Speicher | `ultar-hal-gfx` (`ashmem.rs`, `shm.rs`) | ashmem statt memfd (3.10 hat kein `memfd_create`) |
| Eingabe | `ultar-hal-gfx` (`evdev.rs`, `evdev_devices.rs`) | erkennt eine Fernbedienung an ihren Tasten (`looks_like_remote`) und bildet ihre Codes ab (`remote_code`) |
| Hülle | `platform/ultar-tv`, `rootfs/etc/ultar/services/tv.toml` | TV-Startseite als Vollbild-Fenster (uid 816, cgroup 64 MiB) mit Uhr und Netzanzeige |
| Bildschirmtastatur | `ultar-osk --dpad` (`platform/ultar-desktop`, `osk/dpad.rs`), Dienst `osk.toml` | einzige Tastatur der Fernbedienung: Fokusring über die Tasten, OK tippt |
| Compositor | `platform/ultar-compositor` (`state/shell.rs`, `state/keys.rs`), `--dpad` | Home-Taste (172) geht als `ShellKey` an die Hülle, nie an eine App; Pfeile und OK gehen an die gezeigte Bildschirmtastatur |
| Toolkit | `ultar-surface` (`ui.rs`), `ultar-shell-host`, `ultar-ui` (`focus_with_ring`) | Zurück (158) liest das Toolkit als Escape; die Hülle fängt Pfeile und OK vor dem Toolkit ab |
| Apps mit der Fernbedienung | `ultar-ui` (`event/remote.rs`, `Ui::set_remote`), `ultar-surface` (`UiWindow::new`), `ultar-launcher` (`input = "remote"` in `launcher.toml`, `ULTAR_INPUT=remote` für jede App) | Auf/Ab führen immer weiter, Links/Rechts bedienen oder gehen zum Halt daneben, ein Textfeld wartet auf OK |
| Browser | `apps/ultar-web` mit `--dpad --direct` | Reader-Engine (reines Rust) direkt ins Internet, mit Bildern und Video; Auf/Ab springen von Link zu Link; das Fenster meldet dem Compositor sein Textfeld (`app/text.rs`), ein Feld wird nach OK betippt |
| Verbund | `platform/ultar-tv` (`pairing.rs`, `view.rs`), `ultar-mesh` mit `--kind tv`, `ultar-bus` (`PairJoin::link`) | Kachel „Geräte verbinden“: QR-Code und sechsstelliger Code; Leser sind `apps/ultar-camera` und `apps/ultar-settings` |
| Sitzung | `tools/vm/make-vmware.sh` (`TV=1`) | kein `ultar-lock`, Compositor ohne `--start-locked-in`: die Sitzung ist vom Start an offen |

Tasten der Fernbedienung (nur an einem Gerät, das wie eine Fernbedienung aussieht: Pfeile oder D-Pad, eine
OK-Taste, keine Taste A):

| Taste (Linux-Code) | wird zu | Wirkung |
|---|---|---|
| OK: `KEY_REPLY` 232, `KEY_OK` 352, `KEY_SELECT` 353 | Enter 28 | Kachel starten, Link öffnen |
| Home: `KEY_HOME` 102 | `KEY_HOMEPAGE` 172 | zurück zur TV-Startseite |
| Menü: `KEY_MENU` 139 | `KEY_COMPOSE` 127 | Menü der App (im Browser das Browser-Menü) |
| D-Pad `BTN_DPAD_*` 0x220–0x223 | Pfeile 103/108/105/106 | wie Pfeiltasten |
| Zurück: `KEY_BACK` 158 | bleibt | Toolkit: Escape; Browser: Seite zurück |

Die Codes 232 (OK) und 102 (Home) stammen aus den Tastentabellen der Rockchip-Gerätebäume (`rockchip,remote`).

## Verhalten und Grenzen

- **ashmem:** der Compositor nimmt eine ungesiegelte Datei nur an, wenn `memfd_create` mit ENOSYS fehlt und die
  Datei das Zeichengerät `/dev/ashmem` ist (Gerätenummer aus `stat`). Er bildet ab und prüft danach die Größe noch
  einmal (sonst SIGBUS durch Verkleinern), prüft Löcher mit `SEEK_HOLE` und setzt die Schutzmaske auf nur Lesen. Die
  App beschreibt jede Seite, bevor sie die Region schickt. Eine Region mit freigegebenem Teil (`ASHMEM_UNPIN`) lehnt
  er ab (`ASHMEM_GET_PIN_STATUS`). Grenze: gibt die App ihre Seiten erst danach frei und räumt der Kernel sie, liest
  der Compositor Nullen – falscher Inhalt im Fenster dieser App, kein Speicherfehler (12.3).
- **Eingabezeit:** `input_event` hat auf 32 Bit 4-Byte-Zeitfelder; der Decoder liest Breite und Lage nach Ziel.
- **TV-Startseite:** Kacheln aus `launcher::List`, bekannte Apps zuerst (Browser, Medien, Bilder, Dateien, Store,
  Einstellungen, Terminal), die übrigen sortiert. 5 Spalten ab 1200 px Breite, 4 ab 720, sonst 3. Das D-Pad läuft
  ohne Umbruch, Arabisch gespiegelt; OK startet über `launcher::Start`. Die Hülle schaltet den Telefonmodus des
  Compositors ein: Apps laufen im Vollbild ohne Titelleiste. Die App-Liste und die Zeitzone
  (`datetime.timezone.name`) werden alle 30 s neu gelesen; Uhrzeit (`HH:MM`, Ziffern 0–9) und Netzanzeige
  („Verbunden“: eine Ethernet- oder WLAN-Schnittstelle ist `up` mit Träger, über `ultar-hal-linux`) jede halbe
  Sekunde geprüft, neu gezeichnet nur bei Änderung.
- **Browser:** Mit `--dpad` (setzt das TV-Abbild in das Manifest) springt Auf/Ab zum nächsten Link, wenn er sichtbar
  oder höchstens einen Schritt entfernt ist, sonst rollt die Seite einen Schritt. Der Fokus bleibt nur, solange sein
  Link ganz sichtbar ist: OK öffnet nie einen Link, den man nicht sieht. Ohne `--dpad` rollen Auf/Ab wie bisher.
  Zurück geht eine Seite zurück, führt aus dem Adressfeld zur Seite und schließt Geöffnetes. „Neuer Tab“ im Menü
  setzt den Fokus ins Adressfeld.
- **Tippen im Browser** (`apps/ultar-web/src/app/text.rs`, `window.rs`): Das Browser-Fenster meldet dem Compositor
  das Textfeld, in das getippt wird (`Request::TextInput`) – das Adressfeld (Art „Adresse“), das Suchfeld der
  Startseite, ein Textfeld der Seite, das die Engine meldet (`EngineEvent::TextField`; bisher nur die volle Engine,
  `wpe-engine.md`). Der Text der Bildschirmtastatur (`Event::Text`) geht in das Feld des Fensters oder, solange
  die Seite die Tastatur hat, als Tastendrücke mit Zeichen an die Seite. **Bis zum 11.12.2026 nachts meldete das
  Fenster kein Feld: im Browser erschien die Bildschirmtastatur nie, auch nicht für das Adressfeld – mit der
  Fernbedienung ließ sich keine Adresse eingeben** (gefunden beim Lesen des Codes, belegt durch die Gegenprobe des
  Tests `tools/web-e2e`; auf `main` ist es noch so, 12.8). Mit `--dpad` gilt im ganzen Fenster die Regel der
  Fernbedienung (`Browser::with_remote`, `Ui::set_remote`): die Pfeile führen durch Leiste und Seite, ein Feld
  wird erst nach OK betippt, Zurück oder die Eingabetaste der Tastatur beenden das Tippen. Ein Feld, in das der
  Browser den Fokus selbst setzt (Suchfeld der Startseite nach „Neuer Tab“), wird sofort betippt. Für ein Feld
  der Seite hält der Browser die Regel selbst: wählt die Seite das Feld oder erreichen es die Pfeile, wartet es
  auf OK (die Seite bekommt dieses OK nicht, es würde das Feld abschicken); wurde es mit dem Zeiger gedrückt,
  wird sofort getippt. Zurück ohne Seite dahinter öffnet das Browser-Menü (von dort ist alles Weitere
  erreichbar); die Vorschlagsliste unter dem Adressfeld (Ab) gibt es mit der Fernbedienung nicht.
- **Ohne Tor:** mit `--direct` (setzt nur das TV-Abbild) startet der Browser keinen Tor-Client; die Reader-Engine
  holt Seiten direkt (`Route::Direct`). Namen löst das System auf (`/etc/resolv.conf` muss es auf der Box geben),
  behalten werden nur öffentliche Adressen (`reader/public_dns.rs`): eine Seite kann den Browser weder über eine
  Adresse noch über einen Namen, der auf das eigene Netz zeigt, an Router oder Box selbst schicken. Jede Anfrage
  trägt nur die drei Kopfzeilen der Persona, keine Cookies, keinen Referrer. Ohne `--direct` bleibt alles wie auf
  den anderen Ausgaben: ohne Tor geht keine Seite hinaus.
- **Bilder:** die Reader-Engine holt die Bilder einer Seite nach dem Text (drei zugleich, höchstens 60 je Seite,
  6 MB je Datei) und zeigt sie an ihrer Stelle im Text: in eigener Größe, nie breiter als die Spalte; ein Bild in
  einem Link ist ein Halt des D-Pads, OK öffnet sein Ziel. PNG, JPEG, GIF (erstes Bild), WebP, BMP; kein SVG, kein
  AVIF. Dekodiert wird in reinem Rust mit festen Grenzen (Seite höchstens 8192 px, 64 MB je Dekodierung, eine
  zugleich), behalten wird höchstens Spaltenbreite (1024 × 2048 px), je Tab 48 MB, alle Tabs zusammen 96 MB – ein
  Tab im Hintergrund gibt seine Bilder für den sichtbaren ab und holt sie beim Zeigen wieder. Bis ein Bild da ist,
  steht seine Beschreibung oder (bei angegebener Größe) eine Platte; kommt es, rückt der Text nach, der sichtbare
  Ausschnitt bleibt stehen. Bilder, die Seiten erst per Skript nachladen, werden aus `data-src` und `srcset`
  gelesen. Zählpixel und Symbole unter 32 px bleiben Text.
- **Video und Ton:** `<video>`/`<audio>` und Adressen, die selbst eine Datei sind, spielt der Spieler des Systems
  (MP4/H.264 mit AAC, MP3, WAV, Ogg, FLAC) im Kasten auf der Seite; der Kasten zeigt vorher das Standbild
  (`poster`). Er ist ein Halt des D-Pads: OK startet, hält an, spielt weiter. Die Datei wird ganz geholt, bevor sie
  spielt, und bleibt im Speicher: höchstens ein Sechstel des Arbeitsspeichers (auf der Box rund 160 MB), sonst
  300 MB. Nicht gespielt werden WebM, HLS/DASH und Seiten, die ihren Spieler mit Skripten bauen (YouTube und
  ähnliche) – dort läuft kein Skript.
- **TLS:** Graviola nur auf x86_64 und aarch64 (es hat keinen ARMv7-Code); auf ARMv7 RustCrypto
  (`rustls-rustcrypto` 0.1.0-pre.0, Vorabversion) im Browser und in `ultar-tor`.
- **Bildschirmtastatur:** im TV-Abbild laufen Compositor und `ultar-osk` mit `--dpad`. Die Tastatur zeigt sich für
  jedes Textfeld (die Fernbedienung zählt als Hardware-Tastatur, „automatisch“ hieße sonst nie; „nie“ gilt
  weiter). Solange sie gezeigt wird, gibt der Compositor Pfeile und OK an sie statt an das
  Feld; Zurück bleibt bei der App (der Browser verlässt damit das Adressfeld, die Tastatur verschwindet). Auf/Ab
  gehen zur Taste der nächsten Reihe, die quer am nächsten liegt (die breite Leertaste ist von jeder Taste darüber
  erreichbar), Links/Rechts folgen dem Bildschirm (Arabisch von rechts). OK tippt die Taste unter dem Fokusring,
  ihre Eingabetaste schickt das Feld ab. Ohne `--dpad` behalten Felder ihre Pfeiltasten.
- **Apps mit der Fernbedienung:** das TV-Abbild schreibt `input = "remote"` in `launcher.toml`; der Starter gibt
  jeder App `ULTAR_INPUT=remote` mit, und jedes App-Fenster (`UiWindow::new`) schaltet damit im Toolkit den
  Fernbedienungsmodus ein (`Ui::set_remote`). Ohne ihn blieb die Fernbedienung in jeder App hängen: der erste
  Druck auf Ab landete in den Einstellungen auf dem Rollbereich der Seitenleiste und rollte sie zeilenweise, ein
  Schieberegler, eine Auswahlgruppe und das Suchfeld behielten die Pfeile, ein Kästchen ließ sich ohne Leertaste
  nicht ankreuzen. Im Modus gilt: Auf/Ab gehen immer zum nächsten Halt (Schieberegler, Auswahlgruppe und
  Anordnung geben sie ab; Tabelle, Baum und Monatsraster an ihrem Rand; ein Rollbereich mit eigenen Halten ist
  kein Halt, der Fokus rollt ihn; ein reiner Lesetext bleibt Halt und wird mit Auf/Ab gerollt). Links/Rechts
  bedienen das Element (Regler, Auswahl, Reiter, Baum); wo es sie nicht braucht, gehen sie zum nächsten Halt auf
  dieser Seite – von der Liste in die Seite daneben, eine Knopfreihe entlang. Ein Textfeld, das mit den Pfeilen
  erreicht wird, ist nur überfahren: es meldet dem Compositor kein Textfeld, die Bildschirmtastatur bleibt weg.
  OK beginnt das Tippen (die Tastatur zeigt sich und bekommt die Pfeile), Zurück oder die Eingabetaste der
  Tastatur beenden es, das Getippte bleibt. Setzt die App selbst den Fokus in ein Feld (ein Dialog) oder klickt
  jemand hinein, wird sofort getippt. OK kreuzt ein Kästchen an. Der Modus gehört zum Gerät, nicht zum Baum: er
  übersteht `Ui::clear`, mit dem die Apps ihre Seite nach fast jeder Handlung neu aufbauen (die erste Fassung
  b7fb1087 verlor ihn beim ersten Neuaufbau – gefunden am Test der Medien-App). Weil kaum eine App den Fokus
  danach selbst zurücksetzt, tut es der Baum vor dem nächsten Bild und der nächsten Taste: auf den Halt mit
  demselben Namen und derselben Art (bei mehreren den nächstliegenden), sonst auf den Halt am selben Platz der
  Reihenfolge – OK auf „Weiter“ bleibt auf „Weiter“; ein überfahrenes Textfeld bleibt überfahren. Setzt die App
  den Fokus selbst, gilt ihre Wahl. In Dateien öffnet OK einen Ordner oder eine Datei, und Zurück geht eine
  Ebene hoch, wenn nichts ausgewählt, gesucht oder geöffnet ist (`App::remote_back`; ohne den Modus hebt Escape
  wie bisher nur die Auswahl auf). In Medien und Bilder erreichen die Pfeile jeden Knopf, Links/Rechts stellen
  den Balken oder gehen die Knopfreihe entlang. Ohne `ULTAR_INPUT` (jedes andere Abbild) gelten
  die Tasten einer Tastatur unverändert. Den Modus bekommen Einstellungen, Dateien, Medien, Bilder und Terminal
  (alle über `UiWindow`); der Browser öffnet sein Fenster selbst und kennt ihn nicht – dort gilt weiter `--dpad`
  der Reader-Engine. Grenzen: Auf/Ab folgen der logischen Reihenfolge, nicht der Lage – in einem Raster geht Ab
  zum nächsten Element der Reihe; die Zeichenfläche des Terminals kennt den Modus nicht.
- **Eine Person, kein Sperrbildschirm:** das TV-Abbild enthält `ultar-lock` nicht, der Dienst `tv` wartet nicht
  auf `lock`, und der Compositor startet ohne `--start-locked-in`. Ohne Sperrbildschirm-Client lehnt der Compositor
  jede spätere Sperre ab. Der Baum hat kein Konto; Einstellungen und App-Daten liegen im Gerät, nicht je Person.
- **Verbund per QR-Code:** im TV-Abbild läuft `ultar-mesh` (als Gerät der Art `tv`). Läuft der Dienst, steht nach
  den System-Apps die Kachel „Geräte verbinden“. OK darauf schaltet den Verbund ein, falls er aus ist, holt einen
  Code (`mesh.pair_begin`: sechs Ziffern, fünf Minuten, fünf Versuche) und zeigt ihn groß neben einem QR-Code;
  ein abgelaufener Code wird erneuert, solange die Seite offen ist, und nach der Kopplung nennt die Seite das
  Gerät. OK oder Zurück schließen sie. Der QR-Code trägt `settings://mesh/pair?device=<Geräte-ID>&code=<Code>`,
  also nicht mehr, als der Bildschirm ohnehin zeigt. Auf dem anderen Gerät liest ihn die Kamera-App (Reiter
  „QR-Code“), nennt ihn als Kopplungscode und öffnet mit „Koppeln“ die Einstellungen; dort erscheint der
  Kopplungsdialog für genau dieses Gerät mit dem Code im Feld. Gekoppelt wird erst, wenn die Person bestätigt: ein
  fremder QR-Code kann nichts koppeln, er öffnet nur diesen Dialog. Die Adresse wird streng gelesen (Geräte-ID
  aus 20 Zeichen `a-z2-7`, sechs Ziffern, nichts sonst). Ist das Gerät noch nicht in Reichweite oder der Verbund
  des Handys aus, sagt die Seite Verbund das und wartet höchstens fünf Minuten. Ohne Kamera geht es wie bisher:
  Einstellungen › Verbund, die Box antippen, Code eintippen. Grenze: laufen die Einstellungen schon, kommt die
  Adresse nicht an (der Starter reicht sie nur einer frisch gestarteten App); die Kamera zeigt deshalb den Code.
- **Volle Engine und schnelles Bild (begonnen 11.12.2026, Auftrag des Inhabers: „wie Android“):** Android
  bekommt auf dieser Box sein Bild über drei Treiber desselben Kernels 3.10: den Videodecoder des Chips (VPU), der
  H.264 und H.265 ohne die CPU dekodiert; die Ebenen des Bildschirmcontrollers (`rk_fb`), der das dekodierte
  Videobild selbst skaliert und unter die Oberfläche legt; und den Grafikchip Mali-400 (OpenGL ES 2) für die
  Oberfläche. Ultar nimmt dieselben Treiber, in drei Stufen. **Stufe 1, volle Engine:** WPE WebKit als eigener
  Engine-Prozess hinter dem vorhandenen Engine-Protokoll des Browsers (`apps/ultar-web` `engine::remote`, `ipc`
  Version 1), gezeichnet von der CPU in geteilten Speicher (`tools/ultar-web-br`, Patch 0002) – JavaScript, CSS,
  Formulare, Streaming. Servo, die volle Engine auf `main`, scheidet hier aus: WebRender verlangt OpenGL ES 3, der
  Mali-400 kann nur ES 2, und ohne Grafikchip (llvmpipe) ist es auf vier Cortex-A7 zu langsam; WebKit zeichnet
  ohne Grafikchip und kann Video als Loch in der Seite der Bildebene darunter überlassen. **Stufe 2, Video:** der
  Hardware-Decoder über Rockchips offene Bibliothek MPP und das Videobild als eigene Ebene des
  Bildschirmcontrollers. **Stufe 3, Grafikchip:** die Mali-Bibliothek für das Zusammensetzen und Scrollen – welche
  zur Treiberfassung im Kernel der Box passt, liest `tools/release/tvbox-probe.sh` unter Android aus. Stand: die
  Bau-Konfiguration der Laufzeit für ARMv7 (`ultar_armv7_defconfig`, Kernel-Header 3.10, Thumb-2) und der CI-Lauf
  `tvbox-web` stehen. Der zweite Lauf (48876502858, 11.12.2026, 1 h 48 min) baute WebKit 2.54.3 für ARMv7; er
  endete rot an einem Fehler der Ergebnisprüfung, die berichtigt ist (`tools/ultar-web-br/LIESMICH.md`). Eine
  Laufzeit als Artefakt gibt es noch nicht, gestartet wurde WebKit noch nicht. Der Engine-Prozess (`external/wpe-host`) und die Bindung an WebKit
  (`system/hal/ultar-hal-wpe`) sind geschrieben und ohne WebKit geprüft (`wpe-engine.md`). Eine Zelle kann der
  Prozess auf dem Kernel der Box nicht bauen; er beschränkt sich selbst, bevor WebKit startet (nie root, keine
  neuen Rechte, Filter für Systemaufrufe, wo der Kernel ihn hat), und erreicht das Internet nur über die Pforte des
  Browsers, die nie zu diesem Gerät oder ins lokale Netz verbindet. Der Ton der Seiten geht aus den Seitenprozessen
  über eine eigene GStreamer-Ausgabe an `ultar-audiod` (Stream-Socket des Browsers; geprüft unter Linux gegen einen
  Ersatz des Tondienstes, nicht für ARM, nicht mit WebKit, nicht am Gerät). Der Browser startet ihn mit `ultar-web --direct`,
  sobald das Bündel der Engine im Abbild liegt; bis dahin und wenn der Prozess endet, bleibt die Reader-Engine.
  Stufe 2 und 3 sind nicht begonnen.
- musl scheidet aus: `libc::SIOCADDRT` hat dort einen anderen Typ (`netif.rs`); gebaut wird gegen glibc, statisch.

## Prüfung

Am 11.12.2026, Container (x86_64) mit `gcc-arm-linux-gnueabihf` und `qemu-user`:

- Host: `cargo test` für `ultar-hal-gfx`, `ultar-hal-linux`, `ultar-sys`, `ultar-wayland` (183 grün),
  `ultar-tv` (10), `ultar-compositor --test shortcuts` (7), `ultar-shell-host` und `ultar-surface` (33),
  `ultar-ui` Fokus (22), `ultar-init --test shipped_services` (14, mit `tv.toml`), `ultar-compositor --test
  ime_keyboard` (4, darunter `with_a_remote_the_dpad_moves_over_the_shown_keyboard_and_back_stays_with_the_app`),
  `ultar-desktop` osk (14), `ultar-hal-gfx` (58 + 5), `ultar-tv` (12, mit Uhr und Netzanzeige), `ultar-web` Reader-Engine (25,
  darunter `with_a_remote_down_reaches_the_links_and_ok_opens_one`,
  `the_pictures_of_a_page_come_after_it_and_are_drawn_in_the_text`,
  `a_video_shows_its_still_picture_and_ok_on_the_remote_plays_it`, `only_internet_addresses_are_kept`; die ganze
  Bibliothek 60) und `--test clicks` (15, darunter `the_back_key_of_a_remote_goes_back_and_leaves_the_address_field`).
- Verbund per QR-Code, Host: `ultar-tv` (16, darunter
  `the_pairing_tile_stands_after_the_system_apps_only_where_the_mesh_runs`,
  `the_pairing_page_is_built_in_every_state_and_language`), `ultar-bus` mesh (11, darunter
  `a_pairing_link_is_read_back_and_nothing_else_is_taken`), `ultar-ui` QR (1), `ultar-camera` (37, darunter
  `a_pairing_code_of_the_mesh_is_handed_to_settings`: der QR-Code aus `PairJoin::link` wird aus einem JPEG
  gelesen), `ultar-settings --test mesh` (13, darunter
  `a_scanned_code_fills_the_dialog_and_pairs_only_when_the_person_confirms`,
  `a_scanned_code_waits_for_its_device_and_ends_by_itself`); alle Tests von `ultar-settings`, `ultar-tv` und
  `ultar-camera` zusammen 261 grün. ARMv7 unter `qemu-arm`: `ultar-tv` (16), `ultar-bus` mesh (11), `ultar-ui`
  QR (1); `ultar-tv` und `ultar-mesh` als Release gebaut. Die Kopplungsseite wurde als Bild angesehen (Deutsch und
  Arabisch, 1280×720).
- Apps mit der Fernbedienung, Host: `ultar-ui --test remote` (11, darunter
  `a_tree_built_again_keeps_the_remote_control_and_the_passed_field`,
  `a_tree_built_again_gets_its_focus_back_by_name_and_else_by_place`,
  `down_and_up_pass_every_stop_once_and_no_widget_holds_them`,
  `a_text_field_is_passed_until_ok_and_left_with_back`,
  `a_scroll_container_with_stops_is_no_stop_and_a_text_to_read_is_scrolled`,
  `without_a_remote_control_the_keys_of_a_keyboard_hold`); alle Tests von `ultar-ui` 416 grün;
  `ultar-settings --test remote` (5, darunter `every_stop_of_every_area_is_reached_with_down_and_again_with_up`:
  alle 36 Bereiche, Deutsch und Arabisch auf leerem Gerät und Deutsch auf einem Gerät in Benutzung, je mit Ab
  hin und mit Auf zurück; `the_search_field_is_only_passed_until_ok`, `the_page_lies_beside_the_list`,
  `a_slider_of_a_page_is_set_sideways_and_left_with_down`,
  `after_ok_on_an_area_the_remote_control_still_leads_on`); `ultar-files --test remote` (3:
  `down_passes_the_places_the_bar_and_every_file`, `ok_opens_a_folder_and_back_leaves_it`,
  `without_a_remote_control_escape_stays_in_the_folder`; alle Tests von `ultar-files` 105 grün);
  `ultar-media --test window` (8, darunter
  `with_a_remote_control_every_control_is_reached_and_the_bar_is_moved_sideways`); `ultar-images --test window`
  (8, darunter `with_a_remote_control_ok_on_a_button_goes_through_the_folder`); `ultar-surface` und
  `ultar-launcher` zusammen 292 grün (darunter `a_remote_control_is_told_to_every_app`,
  `the_input_of_a_tv_box_is_a_remote_control`). ARMv7 unter `qemu-arm`: `ultar-ui --test remote` (11),
  `ultar-settings --test remote` (5), `ultar-files --test remote` (3). Clippy `-D warnings` für `ultar-ui`,
  `ultar-surface`, `ultar-launcher`, `ultar-settings`, `ultar-files`, `ultar-media`, `ultar-images` auf dem Host
  und für `ultar-ui`, `ultar-surface`, `ultar-launcher`, `ultar-files` auf ARMv7 ohne Befund. `cargo fmt --check` und `ultar-check` melden an diesem Stand (677a616b) Befunde nur in Dateien
  anderer Commits: Format in `ultar-tv/src/model.rs`, `ultar-hal-gfx/src/rkfb.rs`,
  `ultar-hal-netlink/src/genl.rs`; Größe in `ultar-compositor/src/bin/ultar-compositor.rs` (`Args` 17 Felder,
  `serve` 63 Zeilen), `ultar-hal-gfx/src/fbdev.rs` (648 Zeilen), `ultar-hal-netlink/src/nl80211/mod.rs` (632).
  Nicht gelaufen: eine App im TV-Abbild mit dem Compositor und der Bildschirmtastatur zusammen (die Tests fahren
  das Toolkit und die Apps ohne Fenster); das Öffnen einer Datei aus Dateien in Medien oder Bilder über den
  Starter; Dateien in der Listenansicht und im Papierkorb.
- ARMv7 unter `qemu-arm`: `ultar-hal-gfx` und `ultar-hal-linux` (109 grün), `ultar-tv` (12), `ultar-desktop`
  osk (14), `ultar-web` Reader-Engine (25, mit Bildern und Video). `ultar-sys` bricht unter qemu-user in `ids_are_switched_and_read_back_or_refused` mit SIGABRT
  ab (ein Thread gibt root ab); auf Hardware nicht geprüft.
- Clippy `-D warnings` für Host und ARMv7, `cargo fmt --check`, `ultar-check`, `tools/doku-check.py`: ohne Befund.
- Tippen im Browser (11.12.2026 nachts, Linux): `cargo test -p ultar-web` grün, darin neu `tests/typing.rs` (7:
  Felder des Fensters und der Seite, Text der Tastatur, Fernbedienung mit OK, Zurück, gedrücktes Feld, Menü bei
  Zurück ohne Seite dahinter; Gegenprobe ohne die Warteregel: 3 rot) und 2 Protokoll-Tests (Nachricht 115).
  `cargo test -p web-e2e` (2): die echte Fensterschleife des Browsers (`window::run`, Test-Engine) in einem
  echten Compositor (kopflos, eigener Thread) mit dem Test als Eingabemethode – das Suchfeld der Startseite wird
  gemeldet, Adresse und Eingabetaste werden getippt, das Feld der geladenen Seite wird gemeldet und betippt; mit
  Fernbedienung wird ein Feld, das die Seite selbst wählt, nicht gemeldet. Gegenproben: ohne die Meldung im
  Fenster hört die Eingabemethode nur „kein Feld“ (der Stand davor), ohne den Textweg kommt nichts an – beide
  Male rot. Unter `qemu-arm` (ARMv7) dieselben Tests grün (`tests/typing.rs` 7, `web-e2e` 2). Nicht gelaufen: mit
  `ultar-osk` selbst, mit einer Seite in WebKit, auf der Box.
- Selbstbeschränkung des Engine-Prozesses der vollen Engine (11.12.2026 nachts): Belege und Lücken stehen in
  `wpe-engine.md`, Abschnitt Prüfung (Filter am Linux-Kernel x86_64 und im Interpreter mit den ARM-Nummern;
  nicht an einem ARM-Kern, nicht mit WebKit, nicht auf der Box).
- Ton der Seiten in der vollen Engine (11.12.2026 nachts): Belege und Lücken stehen in `wpe-engine.md`, Abschnitt
  Prüfung (GStreamer 1.24 auf Linux x86_64 gegen einen Ersatz des Tondienstes; nicht für ARM, nicht mit WebKit,
  nicht gegen `ultar-audiod`, nicht auf der Box).
- Gebaut: `ultar-web` für ARMv7 (Release, 16,5 MB mit den Bild-Dekodierern); alle Programme von `build-tvbox.sh` für ARMv7, nach den
  Änderungen an Compositor, Tastatur und Hülle `ultar-compositor`, `ultar-osk`, `ultar-tv` erneut.
- Nicht gelaufen: irgendetwas auf der Box; eine Seite aus dem Internet (die Tests holen Seiten, Bilder und Video
  von einem Server auf demselben Rechner); TLS-Verbindung mit RustCrypto auf ARMv7; der Start des TV-Abbilds ohne
  Sperrbildschirm (nur das Bau-Skript und die Dienstdateien sind geprüft); eine Kopplung zwischen zwei Geräten
  (die Tests fahren Hülle, Kamera und Einstellungen je für sich gegen einen nachgestellten Verbund-Dienst);
  `ASHMEM_GET_PIN_STATUS` an einem echten ashmem-Gerät (im Container gibt es keins).

Am Gerät (Box, 11.12.2026, Sitzung TV-1):

Ultar startet neben Android über die Recovery-Partition (Abbild auf userdata) und läuft auf der Box. Belegt mit
Bildschirmfotos über die USB-Tür und den Protokollen von `ulog`:

- **Start:** Die Ramdisk findet userdata und system nach Lage, nicht nach Nummer (im Recovery-Start setzt der
  Loader `parameter` an den Anfang von mtdparts, alles rückt um eins: userdata p15). Bei einem Fehler startet sie
  neu in Android statt am Logo zu hängen. `build-tvbox.sh` prüft die Ramdisk mit `sh -n` (ein Apostroph in einem
  Kommentar hatte sie beendet: Kernel-Panik).
- **Bild:** eigener Treiber `ultar-hal-gfx` `rkfb` für Rockchip `rk_fb`: Format über `nonstd`
  (`HAL_PIXEL_FORMAT_BGRA_8888`), `FB_ACTIVATE_FORCE`, Prüfung der Zeilenlänge. Vorher grün (YUV-Ebene des Logos).
- **Apps:** Starter und Netzdienst laufen auf diesem Kernel als root (`root_on_linux`, `--allow-root`); der Starter
  nimmt fehlende `groups`, `net-guard`, `cell` hin. Alle Systemapps werden angemeldet, die Startseite zeigt
  YouTube, Browser, Medien, Bilder, Dateien, Einstellungen, Terminal, Geräte verbinden, oben das Logo von
  KM Code Craft. Leiste oben mit „Startseite“ und „Zurück“ für Maus (Panel der Hülle).
- **Netz:** `esp8089.ko` wird beim Start aus Androids System kopiert und geladen, `wlan0` erscheint; netd schaltet
  die Verbindung ein (Linux startet sie aus) und verbindet sich mit WPA2 über einen `AF_PACKET`-Socket für EAPOL
  (Kernel 3.10 hat den Steuerport von nl80211 nicht). WLAN „mostafa“ verbunden, Netzanzeige „متصل“.
- **Ton:** ALSA im 32-Bit-Layout, `ultar-audiod` auf Karte 0 (RK312X, i2s) offen und `PREPARED`; Karte 1 ist
  HDMI über S/PDIF (`rk-hdmi-spdif`), ohne Regler – wird jetzt als Ausgang geführt. Welche Karte der Fernseher
  hört, ist offen (Piepton über Karte 1 abgespielt, Antwort des Inhabers steht aus).
- **USB-Tür:** Das Gadget des Kernels ist ein serieller Anschluss (ACM, „Ultar OS“ 1209:0001); über ihn läuft die
  Befehlstür von `ultar-init` (`src/diag.rs`). PC-Seite `tools/release/tvbox-serial.ps1` (Befehle, Dateien in
  Stücken mit MD5). `tvkey` ist eine virtuelle Fernbedienung (uinput „ultar-tv-remote“, vom Sitz und vom
  Compositor nur unter diesem Namen zugelassen). Achtung: die Tür ist eine root-Shell ohne Kennwort, nur für die
  Testbox des Inhabers (Schalter `ultar-tv/adb-enable`). Abschalten der Gadget-Funktion bringt diesen Kernel zum
  Oops (acm unbind) – das Skript lässt ein eingeschaltetes Gadget in Ruhe.
- **Android dauerhaft erreichbar:** `lite_tweaks.sh` der Android-Systempartition schaltet USB-Debugging und den
  Gerätemodus des OTG-Anschlusses bei jedem Start ein (belegt: ADB war nach dem Neustart ohne Handgriff da).
- **Tastatur:** mit `--dpad` ohne Vorschlagszeile, Tasten gleich breit; ein Schritt des Steuerkreuzes oder ein
  getippter Buchstabe baut den Baum nicht mehr neu, nur der Fokusring wandert (war auf der Box „sehr langsam“).
  Auf der Box noch nicht angesehen.
- **Internet-Sockets (12.12.2026):** Der Kernel der Box ist ein Android-Kernel mit „paranoid network“: nur Gruppe
  3003 (`AID_INET`) darf TCP/UDP-Sockets öffnen (auf der Box geprüft: uid 20001 ohne 3003 → `EACCES`, mit 3003 →
  ok). Deshalb konnte der Verbund nicht lauschen (`mesh.listen_failed`, Kopplungsseite „Der Verbund antwortet
  nicht“) und Apps in Zellen hatten kein Netz. `ultar_sys::switch_identity` fragt den Kernel beim Wechsel der Ids
  und gibt 3003 nur dort dazu, wo er sonst ablehnt – so viel, wie jeder Prozess auf einem gewöhnlichen
  Linux-Kernel darf; was ins Netz darf, entscheiden weiter Zelle und Netzpforte. Belegt am Gerät: `ultar-mesh`
  (uid 833) lauscht, die Kopplungsseite zeigt QR-Code und Ziffern.
- **Browser-Programm (12.12.2026):** Im kleinen Baum fehlte `/usr/bin/ultar-web`; jeder Start endete im
  Ausführungsschritt der Zelle (`launcher.ended app=browser how=setup value=127`). Jetzt im Baum.
- **Voller Browser auf der Box (12.12.2026):** Abbild mit `WEB_BUNDLE` (WPE WebKit, Lauf 48926048957 von
  `tvbox-web-host`). Drei Hürden, je auf der Box gefunden und behoben: (1) ohne Zellen erreicht eine App ihr
  `HOME` nur über den Pfad – der Datenordner der Apps ist jetzt `0711` (vorher „Permission denied“ beim Start);
  (2) `/etc/resolv.conf` fehlte und netd schrieb seine Datei `0600` – jetzt Verweis auf
  `/run/ultar/net/resolv.conf` und `0644`; (3) `/dev/ashmem` war `0600` root, die Bilder der Seite kamen nie im
  Fenster an – die Ramdisk setzt `0666` wie Android. Belegt (Bildschirmfoto über die USB-Tür, Stände 2 und 3 von
  Hand auf der Box gesetzt): Kachel YouTube öffnet `https://www.youtube.com/tv`, die Seite von YouTube wird
  gezeichnet; Engine-Protokoll „full engine started“, Gruppe 3003 an Browser, Engine und Netzprozess. Noch nicht
  geprüft: Bedienung von YouTube mit der Fernbedienung, Videowiedergabe, Ton der Seite.
- **Ramdisk:** wartet bis 30 s auf die Partitionen der eMMC (einmal nach 10 s noch keine: „userdata (p0)“).
- **Video, Netz, Takt (12.12.2026, nachmittags):**
  - Seiten mit Video beendeten ihren Seitenprozess (SIGABRT im Layer-Compositor von WebKit), sobald ein Video
    begann – mit dem Software-Decoder wie mit der Videoeinheit. WebKit behält jetzt seinen Compositor und zeichnet
    mit Skia auf der CPU (`external/wpe-host/src/runtime.rs`); belegt: die YouTube-Seite eines Videos bleibt stehen
    und wird vollständig gezeichnet.
  - Videoeinheit: `ultarmppdec` wird gewählt und meldet Bilder (256x144 zuerst), `vcodec_service` schaltet die
    Einheit ein (`dmesg`). `/dev/ion` gibt devd-seat mit `shared_ion = true` allen (`0666`, wie Android).
  - WLAN lief über `p2p0` (die Wi-Fi-Direct-Schnittstelle von esp8089) statt `wlan0`; gemessen 0,76 Mbit/s.
    netd lässt `p2p*` neben einer Station weg und schaltet das Stromsparen ab (`NL80211_CMD_SET_POWER_SAVE`).
  - Prozessor: Governor `interactive` hielt 816 MHz; die Ramdisk setzt `performance` (Vorgabe des Inhabers:
    alles auf Maximum). Die Grafikeinheit hat nur 297 MHz (fest), mehr bietet der Kernel nicht an.
  - Nicht belegt: Wiedergabe mit Bild und Ton (YouTube startet nicht von selbst), Geschwindigkeit über `wlan0`.

## Offen

12.2, 12.3, 12.4, 12.5, 12.6, 12.7, 12.8 in `OFFEN-PLAN.md`; Zeile TV-1 in „In Arbeit“.

## Verlauf

- 11.12.2026: Port nach ARMv7 mit ashmem (3f43226e), Abbild-Bau (dd685a08), Härtung von ashmem und 32-Bit-Eingabezeit
  (cba62afb), dann Fernbedienung, TV-Startseite `ultar-tv` und Browser mit D-Pad (6b06bcc3); danach
  Bildschirmtastatur mit dem Steuerkreuz (12.1), Uhr und Netzanzeige, Pin-Prüfung für ashmem.
- 11.12.2026 (Vorgabe des Inhabers): eine Person ohne Sperrbildschirm; Browser direkt ohne Tor (`--direct`); Bilder
  in der Reader-Engine, Standbild und OK-Taste für Video; Verbund per QR-Code (Kachel und Kopplungsseite der
  Hülle, `ultar-mesh` im TV-Abbild, Kamera und Einstellungen als Leser).
- 11.12.2026 (Auftrag des Inhabers: voller Browser mit flüssigem Bild wie unter Android): Entscheidung für WPE
  WebKit als volle Engine der Box, Bau-Konfiguration für ARMv7 und CI-Lauf `tvbox-web`, Prüfskript
  `tools/release/tvbox-probe.sh` für Grafikchip, Videodecoder und Bildebenen.
- 11.12.2026: Engine-Prozess für WPE WebKit (`external/wpe-host`, `system/hal/ultar-hal-wpe`, `wpe-engine.md`)
  und sein Start im Browser (`ultar-web --direct --no-cell`); geprüft ohne WebKit, die Laufzeit ist noch im Bau.
- 11.12.2026 (Frage des Inhabers nach den Einstellungen auf der Box): Fernbedienungsmodus des Toolkits für alle
  Apps (`Ui::set_remote`), eingeschaltet vom Starter des TV-Abbilds; die Einstellungen sind damit Seite für Seite
  nur mit Pfeilen, OK und Zurück erreichbar (Host- und qemu-Tests). Danach Medien, Bilder und Dateien geprüft:
  der Modus übersteht den Neuaufbau einer Seite, der Fokus kommt danach zurück, Zurück verlässt in Dateien den
  Ordner.
- 11.12.2026 (nachts): Tippen im Browser – das Fenster meldet dem Compositor sein Textfeld (vorher kam im Browser
  keine Bildschirmtastatur), Regel der Fernbedienung im ganzen Browser-Fenster, Textfelder der Seite aus der vollen
  Engine; Ende-zu-Ende-Test `tools/web-e2e`.
- 11.12.2026 (nachts): der Engine-Prozess der vollen Engine beschränkt sich selbst statt in einer Zelle zu laufen
  (`wpe-engine.md`); der Entwicklungsschalter `--no-cell` entfällt für die Box.
- 11.12.2026 (nachts): Ton der Seiten in der vollen Engine – GStreamer-Ausgabe zum Tondienst (`wpe-engine.md`).
- 11.12.2026 (nachts): Pforte des Browsers – die volle Engine erreicht nur Adressen im Internet (`wpe-engine.md`).
- 11.12.2026 (nachts): Bündel der vollen Engine (`tools/release/tvbox-web-bundle.sh`), ins Abbild mit `WEB_BUNDLE`.
- 11.12.2026 (Sitzung TV-1, am Gerät): Start über Recovery mit Partitionen nach Lage, eigener Bildtreiber `rkfb`,
  Apps und Netz mit root auf dem Linux-Kernel, WLAN mit Treiber `esp8089` und EAPOL über `AF_PACKET`, Ton über ALSA
  im 32-Bit-Layout, USB-Tür mit `tvbox-serial.ps1` und virtueller Fernbedienung, Leiste mit Startseite/Zurück,
  schnellere Bildschirmtastatur; `main` (bis 6b4fbf3) eingemischt. Einzelheiten unter Prüfung, „Am Gerät“.
- 12.12.2026 (Sitzung TV-1, am Gerät): Gruppe `AID_INET` für gewechselte Ids auf Android-Kerneln, Browser-Programm
  im kleinen Baum; Ablauf `tvbox-image` baut das Abbild auf GitHub, wenn der Bau-Rechner nicht erreichbar ist.
  Danach voller Browser (WPE) im Abbild: Datenordner `0711` ohne Zellen, Namensauflösung, `/dev/ashmem` `0666`;
  YouTube TV auf der Box gezeichnet.
- 12.12.2026 (Sitzung TV-1): eigener Treiber für den Mali-400 (`system/hal/ultar-hal-mali`, `mali-utgard.md`):
  ARMs libmali-Bauten scheitern auf der Box (fbdev: Absturz in `_egl_get_display`; sonst nur DRM); Probe am Gerät
  grün bis Speicher und ION-dma-buf; `/dev/mali` in der Ramdisk `0666`.
- 12.12.2026 spät (Sitzung TV-1): Fernbedienung erreicht die aus der Startseite gestarteten Apps (Fenster wird nach
  dem Start aktiviert, a60689b; vorher blieb der Fokus bei der Startseite). Video aus `ultarmppdec` mit gecachtem
  ION-Speicher (`tvbox-mpp-patch.sh`, `ULTAR_MPP_CACHED`) ohne verworfene Bilder; GPU-Weg (`mali-utgard.md`) Standard;
  `/var/tmp` zeigt auf `/data/tmp` (WebKits Medien-Zwischendateien).
- 13.12.2026 (Sitzung TV-1): `main` 41b7fef in `tv-box` gemergt (fa9867b, Konflikte nur in Dokumenten). Startseite
  aktiviert das Fenster einer schon laufenden App immer (ab44221; die Fokusangabe der Fensterliste konnte älter
  sein als die Home-Taste – die Kachel brachte den laufenden Browser nicht nach vorn). `ultar-osk` und
  `ultar-sysdialog` laden im Leerlauf keine Übersetzungen mehr je Runde (je ~3 % CPU auf der Box, 384ef25).
  Beides noch nicht im Abbild auf der Box (Bau-Rechner war nicht erreichbar).
