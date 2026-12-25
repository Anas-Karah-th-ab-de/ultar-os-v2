# Kamera-App (`apps/ultar-camera`)

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 24.12.2026 (Aktivierungs-Token beim Öffnen anderer Apps, Zweig `offen/w4-verbund`, Linux) · 23.12.2026 (Ortszeit, Zweig `offen/prod-apps2`, Linux) · 23.12.2026 („Immer“ zurücknehmen, 7.10a; Durchsatz gemessen, 7.10b; Zweig `offen/prod-hlf2` auf `main`-Schnitt 5b958fc7d, Linux) / 22.12.2026 (Ton im Video: Schreiber aus `offen/fn4-treiber` und Systemfrage aus `offen/ent1-entscheidungen` zusammengeführt, Linux) / 21.12.2026 (Ton im Video nach Ja im Systemdialog, 4.1c, Zweig `offen/ent1-entscheidungen`; Linux; Tafeln CameraMic/CompactCameraMic, Medien-App spielt den Ton, Zurücknehmen in den Einstellungen) / 17.12.2026 (Livebild am Gerät, Zweig `fix/auto-login-wait`) / 11.12.2026 · geprüft gegen `main` 5f70e717 (Kopplungscode des Verbunds; der Rest gegen 1b79a82d) · Beleg: Gerät (02.12.2026, server3 mit Logitech C920: Kern-Knoten und Start der App; die Oberfläche am Bildschirm hat noch niemand angesehen); Linux (05.12.2026: Weg über `ultar-camerad` mit Nachfrage; 10.12.2026: `cargo test -p ultar-camera`, 35 Tests mit Galerie, Zweig `claude/project-thread-6cyy4s` nach Merge von `main` bccfa3bb; 11.12.2026: 37 Tests mit dem Kopplungscode)

## Zweck

Die Kamera-App des Systems (App-Kennung `camera`): Livebild, Foto, Dokument scannen und als PDF speichern, Video
aufnehmen, QR-Code lesen, die eigenen Aufnahmen in einer Galerie ansehen. Sie liest die Bilder über den Kameradienst `ultar-camerad` (nie den Knoten des Kerns) und
schreibt nur in die Orte Bilder, Videos und Dokumente.

## Aufbau

* `source` – Bilder des Kameradienstes über `ultar-camstream` lesen (ein Lesefaden behält das neueste JPEG, ohne
  Warten); die Huffman-Tabellen, die USB-Kameras weglassen, setzt der Dienst ein (`system/core/ultar-mjpeg`).
* `scan::detect` – Blatt finden: Bild verkleinern, Schwelle nach Otsu, größte helle zusammenhängende Fläche, deren vier
  Ecken. `scan::warp` – projektive Entzerrung (8 Unbekannte aus den vier Eckpaaren), bilinear. `scan::enhance` –
  Tonwerte strecken bzw. Schwarzweiß gegen den örtlichen Mittelwert (Schatten werden nicht schwarz).
* `pdf` – kleiner eigener PDF-Schreiber (je Seite ein JPEG, `DCTDecode`). `store` – Ordner, Namen, vollständiges Schreiben.
* `corners` – Ecken des Umrisses von Hand ziehen. `code` – QR-Code lesen (`rqrr` 0.11, reines Rust, MIT/Apache-2.0, nur
  in dieser App). `video` – Aufnahme als AVI (Motion-JPEG); der Schreiber selbst liegt seit 10.12.2026 in
  `system/core/ultar-mjpeg` (`avi::Recorder`), damit die Tests des Spielers mit genau diesem Code geschriebene Dateien
  lesen. `frame` – Bild ins Fenster einpassen. `app`, `app_work` – Fenster
  und Arbeit im Hintergrund. `gallery`, `app_gallery` – die Galerie (seit 10.12.2026): Aufnahmen suchen, kleine Bilder
  machen, Kacheln, Öffnen über den Starter.
* In `tools/release/apps.list` (`ultar-camera`, Profil `system`); Manifest `apps/ultar-camera/ultar-app.toml` (Version
  0.2.0, `bus = ["camera.prepare", "launcher.start"]`; Bus-Regel `app.camera` in `rootfs/etc/ultar/bus-policy.toml`
  ebenso).

### Kern

* Knoten `/dev/ultar/kamera-voll` (`kernel/ultar-kern/src/svcdev/kamera.rs`): dieselbe Kamera mit dem vollen Bild (genau 1280×720, sonst das größte kleinere);
  `/dev/ultar/kamera` bleibt bei 320×240 für Anrufe. Beide teilen sich den einen Öffner. Der Starter nennt der App den
  vollen Knoten, wo es ihn gibt.

### Rechte

Die Kamera hat einen einzigen Zugang: den Kameradienst `ultar-camerad`, der als Einziger das Kernrecht `camera` hält.
Das Manifest erklärt die Kamera als Gerät, nicht als Kernrecht (`[permissions] devices = ["camera"]`); kein Profil des
Starters lässt das Kernrecht `camera` zu (`profile.rs`: auch `system` nur noch `sound`; ein Manifest mit
`kernel = ["camera"]` wird abgelehnt). Für ein App-Profil mit Kamera (`system`) bindet der Starter das Verzeichnis
des Dienst-Sockets (`apps_camera`, `/run/ultar/camera/app.system`) nach `/.ultar-camera` und nennt den Socket in
`ULTAR_CAMERA` (`plan.rs` `kept_rights`, `camera_socket`). Eine App, die die Kamera neu erklärt, gilt beim Update als
„mehr Rechte“ (`confirm::widens`).

Die App weckt den Dienst (`camera.prepare`, Bus) und liest die vollen Bilder über `ultar-camstream` (ein Lesefaden
behält das neueste Bild). Den Bus-Socket nimmt sie aus `ULTAR_BUS_SOCKET`, wie der Launcher ihn jeder App gibt
(`--bus` nur von Hand; bis 10.12.2026 las sie nur `--bus`, `camera.prepare` ging also beim Start aus dem Startmenü nie
hinaus). Die Bilder laufen nie über den Bus, sondern über den Strom-Socket des Dienstes: je Bild
ein Schreiben in den Socket, keine Kopie über den Vermittler.

**Nachfrage je App:** beim ersten `camera.prepare` einer System-App fragt der Dienst die Person im Systemdialog
(`sysdialog.permission`, Recht Kamera, die App benannt nach ihrer Bus-Kennung `app.camera`, nicht nach einem Text der
App); die Antwort auf `camera.prepare` kommt erst nach der Entscheidung (die App wartet bis zu 59 s). „Immer“ hält der
Dienst in `/data/ultar/camerad/apps` (`--grants`, eine App-Kennung je Zeile), „nur diesmal“ bis zum Ende des letzten
Bildstroms der App, „Nein“ und keine Antwort behalten nichts – die App zeigt „nicht erlaubt“, „Erneut versuchen“ fragt
neu. Ohne Ja bekommt die App am Socket `denied` (`grants.rs`, `service.rs`).

**Anzeige „Kamera läuft“:** der Dienst meldet `sensor.camera` mit den Apps, die gerade Bilder bekommen; Hülle und
Telefon-Hülle zeigen daraus den grünen Punkt (`platform/ultar-desktop/src/model/signs.rs`,
`platform/ultar-mobile/src/model/signs.rs`). Videoanrufe (`ultar-calld`, `--allow-service 829:phone`) und
Android-Apps gehen denselben Weg; ein Anruf wird nicht nachgefragt (die Person hat ihn begonnen). Eine Größe zur Zeit:
liest jemand das kleine Bild (Anruf), meldet die App „belegt“; niemand wird unterbrochen.
Dateien: `media:pictures:rw`, `documents:rw`. Kein Netz; Bus nur `camera.prepare`.

Durchsatz (Messung auf dem Bauserver, `cargo test -p ultar-camerad --test throughput -- --nocapture`): siehe
Abschlussbericht des Zweigs `ui-umbau/sicher2`.

## Verhalten und Grenzen

| Bereich | Stand |
|---|---|
| Livebild | Bild der Kamera im Fenster, eingepasst; etwa 30 Bilder je Sekunde abgefragt, aufgestaute Bilder werden übersprungen |
| Foto | „Foto aufnehmen“ (auch Leertaste/Eingabe) speichert das JPEG der Kamera unverändert nach Bilder › `Kamera/Foto_JJJJ-MM-TT_hh-mm-ss.jpg` |
| Dokument scannen | Blatt wird im Bild gesucht und umrandet; „Seite scannen“ entzerrt es zu einer geraden Seite, hellt das Papier auf (Farbe / Grau / Schwarzweiß) und legt die Seite ins Dokument; „Als PDF speichern“ schreibt alle Seiten nach Dokumente › `Scans/Scan_….pdf` (A4, hoch oder quer je Seite); „Seiten verwerfen“ |
| Ecken von Hand | Im Reiter „Dokument“ lässt sich jede Ecke des Umrisses mit dem Zeiger greifen und ziehen (auch wenn kein Blatt gefunden wurde: Umriss mit Rand als Ausgang); die Suche lässt den Umriss dann in Ruhe, „Blatt neu suchen“ gibt ihn zurück. Ein Umriss, der kein Blatt mehr wäre (gekreuzt, Seite zusammengefallen), wird nicht angenommen |
| Video | Reiter „Video“: „Aufnahme starten/Stopp“ (auch Leertaste/Eingabe) schreibt die JPEG-Bilder der Kamera unverändert in eine AVI-Datei (Motion-JPEG) nach Videos › `Kamera/Video_….avi`; laufende Sekunden in der Zeile; Reiterwechsel und Schließen beenden die Aufnahme sauber; Ende von selbst bei 3 GiB. **Ton** (Entscheidung des Inhabers 21.12.2026): vor der Aufnahme fragt die App `audio.prepare_mic` (eigener Faden, Zeile „Frage nach dem Mikrofon …“); `ultar-audiod` fragt beim ersten Mal im Systemdialog (Mikrofon). Mit Ja nimmt die App den Aufnahme-Strom ihres Sockets `/run/ultar/audio/app.camera.sock` (48 kHz mono, 16 Bit) als zweiten Strom `01wb` in dieselbe AVI-Datei (`ultar_mjpeg::avi::Recorder::with_sound`, `src/mic.rs`); mit Nein oder ohne Tondienst wie bisher ohne Ton, und die App fragt nicht erneut, solange sie läuft. Nimmt die Person das Mikrofon während der Aufnahme zurück, läuft das Video stumm weiter |
| Galerie | Neben dem Auslöser (Foto und Video) die neueste Aufnahme als kleines Bild und der Knopf „Galerie“; die Galerie zeigt die Aufnahmen der Kamera (Bilder › `Kamera`, Videos › `Kamera`), neueste zuerst, als Kacheln mit kleinem Bild (Foto selbst, beim Video das erste Bild) und Dateinamen (mit Datum und Uhrzeit); eine Kachel öffnet ein Foto in „Bilder“, ein Video in „Medien“ (`launcher.start` mit der `files://`-Adresse und dem Aktivierungs-Token); „Zurück zur Kamera“ oder Esc. Während einer Aufnahme bleibt die Galerie zu. Leer: eigener Text |
| QR-Code | Reiter „QR-Code“: Code im Bild wird gelesen (`rqrr`), umrandet, sein Text angezeigt; „Text kopieren“ legt ihn in die Zwischenablage. Den Kopplungscode eines Geräts im Verbund (`settings://mesh/pair?device=…&code=…`, streng gelesen mit `PairJoin::from_link`) nennt die App als solchen, zeigt die sechs Ziffern statt der Adresse und öffnet mit „Koppeln“ die Einstellungen (`launcher.start` mit der Adresse und dem Aktivierungs-Token des Klicks, seit 24.12.2026: das Fenster kommt nach vorn und bekommt die Tasten); gekoppelt wird erst nach der Bestätigung dort (`docs/integration/ultar-mesh.md`) |
| Ohne Bild | eigener Text für: keine Kamera, belegt (z. B. Videoanruf), nicht erlaubt, antwortet nicht – je mit „Erneut versuchen“; auch wenn der Strom im Betrieb endet (Kamera abgezogen, Recht entzogen): ein laufendes Video wird fertig gespeichert, gescannte Seiten bleiben und lassen sich noch als PDF sichern |
| Sprachen | ar, en, de |

Bekannte Grenzen:

* Das Blatt muss heller sein als der Untergrund und ganz im Bild liegen; sonst wird das ganze Bild zur Seite (die Ecken
  lassen sich dann von Hand ziehen).
* Nur die erste Kamera, Auflösung wie der Kern sie einstellt; kein Wechsel der Kamera, kein Zoom, kein Selbstauslöser.
* Ton im Video: die Medien-App spielt ihn seit 21.12.2026 (`ultar-playback` `avi_sound.rs`, `ultar-media.md`).
  Lippensynchron nur so gut, wie Bild- und Tonstrom gleichzeitig beginnen (kein Zeitstempel je Block).
  Motion-JPEG ist groß (grob 1 MB je Sekunde bei 720p). Die Medien-App spielt diese AVI-Dateien seit 10.12.2026
  (Bild, Länge, Spulen; Linux mit vom Kamera-Schreiber erzeugten Dateien, `docs/integration/ultar-media.md`); eine echte
  Aufnahme der Kamera am Gerät in der Medien-App ist nicht gelaufen.
* QR-Code: nur kopieren – „Öffnen“ einer Adresse und WLAN-Codes („mit diesem Netz verbinden“) fehlen; nur QR, keine
  Strichcodes.
* Keine Texterkennung in dieser App. Die Texterkennung ist ein Baustein des Systems (`ultar-ocrd` hinter dem Bus,
  `docs/integration/texterkennung.md`); der Bildbetrachter nutzt sie (`ocr.read`), die Kamera-App nicht.
* Dateinamen in der Zeitzone der Person (`ULTAR_ZONE` vom Starter, seit 23.12.2026; Test `tests/zone.rs`); ohne diese
  Angabe Weltzeit. Eine laufende App behält die Zone ihres Starts.
* Handy-Layout nicht eigens entworfen (die Leisten sind dieselben).
* Galerie (Entscheidungen vom 10.12.2026, selbst getroffen nach Sicherheit und Leistung): sie zeigt nur, was die Kamera
  benannt hat (`.jpg`, `.avi` in den Ordnern `Kamera`; eine laufende Aufnahme `.part` nicht), höchstens 60 Aufnahmen,
  kleine Bilder mit höchstens 96 Pixel Kante und höchstens 8 MB gelesen je Datei; Löschen, Teilen und Bearbeiten
  bleiben in „Bilder“ und „Medien“ – die Kamera bekommt dafür keine weiteren Rechte, nur `launcher.start`.
* Kameras ohne MJPEG (24.12.2026, Zweig `offen/w4-treiber`): der Kern-Knoten gibt ihr Bild unkomprimiert (YUY2, NV12, bis 1280×720);
  `ultar-camerad` macht daraus einmal für alle Leser ein JPEG (`source.rs`, Güte 85). App und Anruf merken davon nichts.
* Bildstrom: `ultar-camerad` liest jedes Bild einmal vom Kern-Knoten und reicht dasselbe JPEG an alle Leser gleicher
  Größe weiter (Kamera-App, Videoanruf, Android-Apps); je Leser wird das komprimierte JPEG in den Stromsockel kopiert
  (bei 720p grob 1 MB/s je Leser; gemessen 23.12.2026, Linux, `ultar-camerad` `tests/throughput.rs`: 30 Bilder/s ohne Verlust, Verzögerung im Median 0,12 ms, ungebremst 191 Bilder/s und 35 MB/s) – kein geteilter Speicher und keine Deskriptor-Weitergabe. Für JPEG genügt das;
  für Rohbilder (YUV) wäre ein Ring in geteiltem Speicher (`memfd` über `SCM_RIGHTS`) nötig (OFFEN-PLAN 7.10b).

### Ton im Video (4.1c, 21.12.2026)

Vor der Aufnahme fragt die App über `audio.prepare_mic` (eigener Faden, `src/mic.rs`); `ultar-audiod` fragt beim ersten
Mal im Systemdialog. Mit Ja öffnet die App den Aufnahmestrom ihres Sockets beim Tonserver
(`/run/ultar/audio/app.camera.sock`, 48 kHz mono, `mic::open_stream`); der Tonserver öffnet ihn nur für Identitäten
seiner Liste (`audiod.toml` `--streams`, dort `app.camera:launcher`) und nur nach dem Ja (`app.camera.mic`,
`mic_apps.rs`). `ultar_mjpeg::avi::Recorder::with_sound` (Format `mic::SOUND`) schreibt eine AVI mit zwei Strömen:
die Bilder wie bisher (`00dc`), der Ton als PCM in Stücken `01wb` dazwischen (je Runde der Bildschleife, was seit der
letzten Runde kam; nur ganze Blöcke), Kopf mit `auds`-Strom und WAVEFORMATEX, Index über beide. Endet der Strom
(Server weg, Mikrofon zurückgenommen), läuft die Aufnahme stumm weiter. Ohne Ja, ohne Socket oder ohne Mikrofon
entsteht die stumme Datei wie vorher. Die Medien-App spielt den Ton (`ultar-playback` `avi_sound.rs`).

## Prüfung

Linux 21.12.2026 (Server 192.168.10.163): `cargo test -p ultar-camera` mit `tests/video_sound.rs`
`a_video_has_sound_after_the_yes` u. a. (Ja → zwei Ströme und Ton; Mikrofon mitten in der Aufnahme zurückgenommen → Rest
stumm; Nein → stumm, keine zweite Frage), `ultar-audiod` `tests/camera_mic_process.rs`
(echter Dienst: vor dem Ja und nach Nein wird der Aufnahme-Strom abgewiesen, „Dieses Mal“ endet mit dem Strom, „Immer“
fragt nicht erneut; Gegenprobe ohne `app.camera.mic`: nie Aufnahme, keine Frage), `ultar-busd` (Regeln der ausgelieferten
Bus-Policy). QEMU/KVM 21.12.2026: `dienste-e2e.sh` startet `audiod` mit der ausgelieferten Datei (`app.camera:launcher`):
`DIENSTE: ALLES OK` (keine Kamera in QEMU, also keine Aufnahme). Am Gerät nicht gelaufen.

QEMU/KVM 24.12.2026 (`tools/kern-test/apps-funktion.sh`, Teil `kamera`, mit der nachgestellten USB-Kamera
`kamera-usb.py`): App, `ultar-camerad`, Systemdialog und Kerntreiber zusammen – die Frage kommt, nach dem Ja steht das
Livebild, das Foto liegt als Datei da, nach dem Ende der App ist die Kamera aus. Der Lauf fand, dass die App nach dem Ja
„not allowed“ meldete, wenn der Dienst für fremde Apps nicht läuft; `ultar-camerad` fragt ihn jetzt nur noch, wenn eine
fremde App eingerichtet ist (`the_camera_app_does_not_wait_for_the_service_of_other_systems`).
Schreiber und Strom (Linux, nach dem Zusammenführen 22.12.2026 im Cloud-Container): `ultar-mjpeg`
`sound_goes_between_the_pictures_and_the_head_names_it`, `the_index_leads_to_pictures_and_sound`,
`sound_is_a_second_stream_between_the_pictures`; `ultar-camera` `mic::tests` (2: Ersatz-Tonserver mit Status Ok und
mit Ablehnung); `ultar-playback` `a_recording_with_sound_still_gives_its_pictures_in_time`.

* Nachfrage je App (05.12.2026, Linux): `cargo test -p ultar-camerad` (19 Modultests, darunter `grants`; `tests/process.rs`
  `a_system_app_gets_pictures_only_after_the_person_allowed_it`: echter Dienst und Vermittler, „Nein“ → `denied`,
  „Immer“ → Bilder und Datei); `cargo test -p ultar-launcher --test camera_way` (Manifest der App ohne Kernrecht,
  Profil `system` ohne `camera`).
* Seit dem Umzug des AVI-Schreibers (10.12.2026, Linux): `cargo test --locked -p ultar-camera` 29 Tests grün (20 in den
  Modulen), der Test des Schreibers läuft in `cargo test --locked -p ultar-mjpeg`.
* `cargo test --locked -p ultar-camera` (10.12.2026, Linux): 30 Tests grün – 21 in den Modulen, 1 im Programm
  (`the_bus_comes_from_the_launchers_environment`), 8 in `tests/window.rs` mit einer nachgestellten Kamera, neu
  `a_camera_that_goes_away_is_said_and_nothing_recorded_is_lost` (Strom endet während einer Aufnahme und beim Scannen).
  Gegenprobe je Fehler: ohne die Änderung rot (Bus `None` statt des Sockets; kein Fehlerzustand nach dem Ende des
  Stroms), mit ihr grün. Nicht gelaufen: der Weg über den echten `ultar-camerad` mit dem Ende des Stroms und
  `tools/kern-test/kamera-e2e.sh` (kein QEMU im Prüfbehälter).
* Galerie (10.12.2026, Linux, Zweig nach Merge von `main` bccfa3bb): `cargo test -p ultar-camera` 35 grün – 23 in den
  Modulen, 1 im Programm, 8 in `tests/window.rs`, 3 in `tests/gallery.rs` (Foto erscheint neben dem Auslöser und öffnet
  in „Bilder“; Video zeigt sein erstes Bild und öffnet in „Medien“; leere Galerie sagt es). Am Bildschirm noch nicht
  angesehen.
* Kopplungscode (11.12.2026, Linux): `cargo test -p ultar-camera` 37 grün – neu `only_the_mesh_pairing_address_is_a_pairing`
  und in `tests/window.rs` `a_pairing_code_of_the_mesh_is_handed_to_settings` (der QR-Code aus `PairJoin::link` wird aus
  einem JPEG gelesen, „Koppeln“ bittet den Starter um die Einstellungen mit der Adresse). An keinem Gerät gelaufen.
* Gerät (server3, Logitech C920, 02.12.2026): der Kern liefert über `/dev/ultar/kamera-voll` 1280×720 mit 14,5 Bildern
  je Sekunde ohne verlorenes Bild, ein gespeichertes Bild ist scharf; die App startet, verbindet sich mit dem Compositor
  und hält den Strom (23 MB Speicher). Je zweimal hintereinander klein und voll geöffnet, jedes Mal 114–116 Bilder in 8 s.
* Gerät (G1, Logitech C920, 17.12.2026, Laborabbild Zweig `fix/auto-login-wait` af38f9b6, ohne Person über das
  Fernbild): **Livebild in der App** nach „Immer erlauben“, grüner Hinweis oben links. Vorher zeigte die App „keine
  Kamera“: `ultar-init` legte `/run/ultar/camera/app.system` erst beim ersten Start von camerad an (Dienst `manual`), die
  App startet vor camerad, der Launcher fand den Ordner nicht und band `/.ultar-camera` nicht ein (Protokollzeile der
  App `camera.open_failed … socket=(…, false)`). Behoben: init legt die `public_dirs` manueller Dienste beim Laden an.
  Der Systemdialog wartet 55 s; eine spätere Antwort zählt als „nein“ (`camerad.asked allowed=false`). Farben wie
  unter Ubuntu (ffmpeg-Bild derselben Szene gleich rot – rotes Licht im Raum); Foto, Scan, Video, QR nicht geprüft.
* Nicht gelaufen: Knöpfe, Scan, Video, QR am Gerät. Prüfschritte dafür:

1. App erscheint im Startmenü und startet in ihrer Zelle; beim ersten Start fragt der Systemdialog nach der Kamera; der
   Socket `/.ultar-camera/camera.sock` ist dort, der Knoten nicht.
2. Livebild der Logitech C920 flüssig; Foto landet unter Bilder › Kamera und öffnet sich in Dateien.
3. Dokument: Blatt auf dunklem Tisch wird umrandet, Seite gerade und lesbar, PDF öffnet sich im PDF-Leser.
4. Ecke ziehen mit Maus und Finger; Video 1 Minute aufnehmen, Datei am PC abspielen (Länge = Aufnahmezeit); QR-Code vom
   Handy-Bildschirm lesen und in den Editor einfügen.
5. Während eines Videoanrufs: „Die Kamera ist belegt“; nach dem Auflegen „Erneut versuchen“.
6. Galerie: kleines Bild neben dem Auslöser zeigt das letzte Foto; antippen öffnet die Galerie; Foto öffnet in „Bilder“,
   Video in „Medien“.

## Offen

* siehe OFFEN-PLAN 1.2b – Kamera-App am Gerät ansehen (Prüfschritte oben).
* siehe OFFEN-PLAN 4.1c – Ton im Kamera-Video: Rest (Lauf am Gerät).
* siehe OFFEN-PLAN 7.10b – Bildstrom in geteiltem Speicher statt Kopie je Leser.
* siehe OFFEN-PLAN 9.11 – Kamera-App: Reste.
* siehe OFFEN-PLAN 6.13 – Kopplung über einen QR-Code: Reste.

## Verlauf

* 23.12.2026: Dateinamen in Ortszeit (OFFEN-PLAN 9.11).
* 23.12.2026: „Immer“ für die Kamera lässt sich in Einstellungen › Apps zurücknehmen (OFFEN-PLAN 7.10a): die Seite
  fragt `ultar-camerad` (`camera.apps`) und nimmt es dort zurück (`camera.forget`; Bus-Regel: nur `app.settings`).
* 21.12.2026: Ton im Video nach Ja im Systemdialog (Entscheidung des Inhabers, OFFEN-PLAN 4.1c): Frage über
  `audio.prepare_mic` an `ultar-audiod`, Bus-Regel `app.camera.mic`, zweiter Strom in der AVI-Datei.
* 21.12.2026: Tafeln CameraMic (Fenster) und CompactCameraMic (Telefon, `design/boards/b12.py`): Systemfrage mit zwei
  Knöpfen „Ton mit dem Video aufnehmen“ – „Video ohne Ton“ (Nein) / „Erlauben“ (= „Immer“); nach Nein zeigt die
  Aufnahmezeile „Aufnahme {Zeit} · Video ohne Ton“ (`camera.recording.silent`); Klicks `camera.mode`, `camera.record`,
  `perm.allow`, `perm.deny` (`docs/ui/CLICKS.md`, `design/conformance/coverage.toml`). Test
  `the_board_clicks_record_and_name_a_silent_video` (`tests/video_sound.rs`), Desktop `tests/mic_question.rs`,
  Mobil `the_cameras_microphone_question_has_two_answers`. „Immer“ nimmt Einstellungen › Apps › Kamera › Mikrofon
  zurück (`audio.forget_mic`, `ultar-audiod.md`); eine laufende Aufnahme läuft dann stumm weiter.
* 21.12.2026 (Zweig `offen/fn4-treiber`, FN-4): AVI-Schreiber mit Tonstrom (`Recorder::with_sound`, `Sound`) und
  Aufnahme ohne Frage; am 22.12.2026 mit der Systemfrage aus ENT-1 zusammengeführt: ein Schreiber, ein Weg zum Mikrofon
  (`src/mic.rs`), die Tests des direkten Wegs laufen dort gegen `open_stream`.

* 11.12.2026: Kopplungscode des Verbunds aus einem QR-Code an die Einstellungen geben.
* 10.12.2026: Galerie (neueste Aufnahme neben dem Auslöser, Kacheln, Öffnen in Bilder/Medien; App-Welle 3, Erledigt-Zeile APP-3).

* 05.12.2026: Kamera als Gerät im Manifest statt Kernrecht `camera`; Nachfrage je App im Systemdialog durch
  `ultar-camerad` (OFFEN-PLAN 7.10).

* 02.12.2026: voller Knoten `kamera-voll` neben `kamera` (320×240 für Anrufe). Behoben: nach dem ersten Schließen
  lieferte die Kamera kein Bild mehr – die Steuerübertragung nahm ein ausstehendes Ereignis des gerade beendeten
  isochronen Endpunkts als ihre Antwort; jetzt zählen nur Ereignisse des Steuerendpunkts.
* Texterkennung: entschieden als eigener Dienst des Systems (`ultar-ocrd`), nicht als Funktion dieser App.
