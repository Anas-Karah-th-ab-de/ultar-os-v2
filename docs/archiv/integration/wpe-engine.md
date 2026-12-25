# WPE WebKit als volle Engine des Browsers – TV-Box und PC (`external/wpe-host`, `system/hal/ultar-hal-wpe`)

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 21.12.2026 (Servo aufgegeben, WPE einzige Engine; Fragen der Seite 2.10b, mit dem echten WebKit geprüft; Zweig `offen/ent1-entscheidungen`) / 15.12.2026 · geprüft gegen Zweig `offen/2.5c-browser-wpe` (aus `main` 0e64e832 mit dem Browser des Zweigs `tv-box` 65da4554) · Beleg TV-Box: CI unter qemu-user (ARMv7 mit WebKit 2.54.3: Probeseite, Skript, Ton) und qemu-system-arm, auf der Box nicht gelaufen · Beleg PC: Laufzeit für x86_64 gebaut (Buildroot 2026.08.2, G2, 15.12.), Engine-Prozess und Bündel gebaut (`web-pc.sh`: 167 Programme und Bibliotheken geprüft, 0 Probleme, 268 MB); im Abbild und am Gerät: siehe „PC“

## Zweck

Der Browser (`apps/ultar-web`, `ultar-web.md`) zeigt Seiten auf der TV-Box RK3128 (`tv-box-rk3128.md`) bisher nur
mit der Reader-Engine (kein JavaScript, kein CSS). Die frühere volle Engine Servo (am 21.12.2026 entfernt, `legacy/servo-engine.md`) schied
auf der Box aus: WebRender verlangt OpenGL ES 3, der Mali-400 kann nur ES 2. Hier steht deshalb **WPE WebKit**
(2.54.3, über WPEPlatform) als eigener Prozess `ultar-web-engine` hinter demselben Protokoll, das der Browser zuerst
mit Servo sprach (`apps/ultar-web/src/ipc`, Version 1). Der Browser selbst ändert sich dafür nicht: er startet den
Prozess, schickt Befehle und liest Bilder aus geteiltem Speicher.

## Aufbau

| Teil | Ort | Aufgabe |
|---|---|---|
| Laufzeit | `tools/ultar-web-br` (Buildroot 2026.08.2, CI-Lauf `tvbox-web`) | WPE WebKit für ARMv7 gegen Kernel-Header 3.10; liefert Laufzeit und SDK als Artefakte |
| C-Schicht | `system/hal/ultar-hal-wpe/shim/` (`uw.h`, `uw.c`, `uw_platform.c`) | alles, was WebKits GObject-API berührt; eigene WPE-Plattform (Anzeige, Ansicht, Fenster) ohne Bildschirm; ruft nie nach Rust zurück, meldet Ereignisse als Daten (`uw_next_event`) |
| HAL-Crate | `system/hal/ultar-hal-wpe` (Feature `wpe`) | jeder `unsafe`-Aufruf der C-Schicht, sichere Schnittstelle nach außen (`Wpe`, `Frame`, `Event`); ohne Feature nur der Ereignistyp, baut überall |
| Engine-Prozess | `external/wpe-host` (eigener Workspace, Programm `ultar-web-engine`, `forbid(unsafe_code)`) | Protokoll zum Browser, Tabs, Bildübergabe, Tasten, Downloads, Berechtigungen |
| Selbstbeschränkung | `external/wpe-host/src/confine.rs`, `system/hal/ultar-sys/src/seccomp.rs` | vor dem Start von WebKit: nie root, keine neuen Rechte, Filter für Systemaufrufe |
| Ton der Seiten | `system/hal/ultar-hal-wpe/gst/ultaraudiosink.c` (GStreamer-Plug-in `libgstultaraudio.so`, im Bündel unter `lib/gstreamer-1.0/`), `external/wpe-host/src/runtime.rs` (`environment`) | Ausgabe `ultaraudiosink` in den Seitenprozessen: schreibt den Ton als Stream an den Tondienst (`system/core/ultar-audio-stream`); der Engine-Prozess legt den Socket in die Umgebung (`ULTAR_AUDIO_SOCKET`) |
| Pforte | `apps/ultar-web/src/privacy/gate.rs`, `system/hal/ultar-hal-system/src/tcp_peers.rs` | der einzige Weg der Engine ins Internet auf der Box: HTTP-Proxy des Browsers auf 127.0.0.1, erreicht nur Adressen im Internet und bedient nur Prozesse des eigenen Nutzers |
| Verbindung | `apps/ultar-web/src/ipc/host.rs` (`HostLink`) | Host-Ende des Protokolls: Befehle lesen, Ereignisse und Deskriptoren (`SCM_RIGHTS`) senden |
| Browser | `apps/ultar-web` (`engine::remote::HostConfig` mit `direct`, `spatial`; `bin/ultar-web.rs` `start_box_engine`) | startet den Prozess auf der Box mit `--proxy http://127.0.0.1:<Port> --spatial --no-cell --audio-socket /run/ultar/audio/app.browser.sock`, sobald sein Bündel installiert ist; endet er, zeigt die Reader-Engine die Seiten |
| Bündel | `tools/release/tvbox-web-bundle.sh`, `external/wpe-host/src/runtime.rs` (`bundle_root`, Umgebung) | `/usr/lib/ultar/web` für das Abbild der Box: Engine-Prozess, WebKits Seiten- und Netzprozess, glibc mit Lader und alle Bibliotheken der Laufzeit, GStreamer-Plug-ins (mit der Ton-Ausgabe), GIO-Module (TLS), Schriften, Tastaturbeschreibungen, Zertifikate; jedes Programm mit dem Lader des Bündels, jede Datei mit relativem Laufpfad |
| Bau und Probelauf | `.github/workflows/tvbox-web-host.yml`, `external/wpe-host/examples/shot.rs` | baut den Prozess für ARMv7 gegen das SDK des neuesten Laufs von `tvbox-web`, der Laufzeit und SDK als Artefakte trägt (ein roter Lauf wird genannt), und zeigt eine erste Seite: Laufzeit als Wurzeldateisystem, ARM-Programme über qemu-user; die Seite muss ihr Skript ausführen (Titel `js-42`) und in den richtigen Farben ankommen. Derselbe Lauf baut das Ton-Plug-in für ARMv7 und spielt in der Laufzeit eine Sekunde Ton über `autoaudiosink` zu einem Ersatz des Tondienstes (`tools/web-e2e/sound-server.py`); Programm und Plug-in liegen im Artefakt wie im Bündel. Das Bündel zeigt die Seite noch zweimal als einziges Wurzeldateisystem: über qemu-user und unter einem echten ARM-Kernel (qemu-system-arm, Debians Kernel für ARMv7-Boards, 1 GB wie die Box; `tools/web-e2e/arm-init.c` hängt ein wie `ultar-init` und startet die Probe als Nutzer 65534), wo der Filter für Systemaufrufe gilt |

Schichtregel (`tools/check-layers.toml`): `external` darf `system/hal/ultar-hal-wpe`, `system/hal/ultar-hal-gfx`
und `system/hal/ultar-sys` benutzen; der Browser fragt die Größe geteilten Speichers über `ultar_surface::shared::len` (ashmem auf Kerneln ohne
`memfd_create`).

### PC (x86_64, OFFEN-PLAN 2.5c, seit 15.12.2026)

Auf `main` ist WPE WebKit auch die volle Engine des PC-Abbilds (Entscheidung des Inhabers 15.12.2026: Browser wie auf
der TV-Box, für Release 1). Seit 21.12.2026 (Entscheidung des Inhabers, OFFEN-PLAN 2.10) ist WPE die **einzige** volle Engine: der Servo-Host,
seine Bau- und Bündelskripte und sein QEMU-Lauf sind entfernt, `bin/ultar-web.rs` versucht nach WPE nur noch die
Reader-Engine (Test `apps/ultar-web/tests/engine_choice.rs`).

| Schritt | Werkzeug | Ergebnis |
|---|---|---|
| Laufzeit | `tools/ultar-web-br/br-ext/configs/ultar_x86_64_defconfig` (x86-64-v2, Kernel-Header 6.1, glibc), Buildroot 2026.08.2 mit `br-build.sh x86_64` | `out-x86_64/` (G2, 16 Threads: etwa 1 h mit leerem Cache) |
| Engine-Prozess, Ton, Bündel | `tools/release/web-pc.sh <out-x86_64> [<Ziel>]` | `ultar-web-bundle-x86_64.tar.zst` (`web-bundle.sh --arch x86_64`: Lader und Laufpfade im Bündel, jede Abhängigkeit aufgelöst, `CHECK.txt`) |
| Abbild | `tools/vm/make-vmware.sh` mit `WEB_BUNDLE=<…tar.zst>` | `/usr/lib/ultar/web` und die zwei Verknüpfungen unter `/usr/libexec`, `/usr/lib` |

- Gebaut wird der Engine-Prozess gegen das Sysroot der Laufzeit; als Linker dient der Compiler hinter Buildroots
  Hülle (`…-gcc.br_real`), weil die Hülle den Bibliothekspfad von rustc als „unsafe path“ ablehnt.
- Der Browser sieht `/usr` in seiner Zelle (`launcher.toml` `system_view`), die Engine startet ohne eigene Zelle
  (`--no-cell`, Selbstbeschränkung wie auf der Box) unter der Kennung der Browser-App; Speichergrenze der App
  2048 MB (`ultar-app.toml`).
- Weg ins Internet: die Pforte des Browsers, direkt oder über Tor (`ultar-web.md`, „Way to the internet“). Die
  Pforte braucht `/proc/net/tcp`; der Ultar-Kern hat es seit 15.12.2026 (`fdtest` „tcp:“, QEMU/KVM).
- Tracking-Schutz: `FILTER_LISTS="<easylist> <easyprivacy>"` für `web-pc.sh`; ohne Listen keine Filterliste im
  Bündel (so am 15.12. gebaut).
- `prctl` (24.12.2026, am Quelltext von 2.54 und am Maschinencode von JavaScriptCore, GLib, GStreamer und glibc
  nachgesehen, OFFEN-PLAN 7.33): gerufen werden `PR_SET_NAME`, `PR_GET_NAME` und `PR_SET_DUMPABLE`, die der Kern kennt, und
  `PR_SET_VMA` (Namen für Speicherbereiche), dessen `EINVAL` WebKit nicht liest. Die Probe der Engine nach seccomp
  (`PR_SET_SECCOMP`) bekommt `EINVAL` und meldet „system calls are not filtered“. Ein Lauf mit dem Bündel steht aus.
- Unter dem Ultar-Kern (21.12.2026, QEMU/KVM, Abbild aus `make-vmware.sh` mit diesem Bündel und `DISK_MIB=8192` –
  mit den voreingestellten 4096 MiB lehnt der Installer mangels Platz ab): der Browser, aus der Leiste geöffnet, startet
  die volle Engine (`ultar-web-engine: WPE WebKit for UltarWeb/0.9.10`, `ultar-web: full engine started`) und endet mit
  Code 0. Der Kern hat kein seccomp (die Engine meldet „system calls are not filtered“) und kein `oom_score_adj`
  („not marked to be ended first“). Unbelegt: eine geladene Seite unter dem Kern, gemeinsamer Speicher mit WebKits
  Prozessen über längere Zeit; am Gerät G1 zu prüfen.

## Verhalten und Grenzen

- **Fragen der Seite (OFFEN-PLAN 2.10b, gebaut am 21.12.2026).** `shim/uw_page.c` hängt sich an die WebKit-Signale
  `script-dialog` (alert/confirm/prompt/„Seite verlassen?“), `show-option-menu` (`<select>`), `run-file-chooser`
  (`<input type=file>`) und `context-menu`; jede Frage bekommt eine Nummer (höchstens 32 offen), wird als Ereignis 14–17
  (`UW_EVENT_DIALOG`, `_OPTIONS`, `_FILES`, `_CONTEXT`) gemeldet und hält WebKit an, bis `uw_dialog_answer`,
  `uw_options_answer`, `uw_files_answer` (Pfade durch Zeilenumbruch getrennt, mehrere für `multiple`) kommt;
  `uw_tab_edit` schneidet, kopiert, fügt ein, wählt alles; `uw_tab_download` lädt eine Adresse der Seite herunter
  („Bild speichern unter“ des Browsers, Befehl 19 `Download`, nur für bekannte Tabs) – sie kommt wie jeder Download
  über `download-started` der Sitzung.
- **Was WebKit kopiert, geht in die Systemablage (2.10b).** Die eigene Anzeige der C-Schicht (`uw_platform.c`) hat eine
  eigene `WPEClipboard`; WebKit schreibt hinein, was die Seite kopiert („Kopieren“/„Ausschneiden“, Strg+C). Nach jeder
  Runde der Schleife liest `uw_page_clipboard` den Änderungszähler und meldet neuen Text als Ereignis 18 (`UW_EVENT_COPIED`,
  höchstens 1 000 000 Bytes); der Host gibt ihn als Ereignis 120 (`Copied`, höchstens 60 000 Bytes) an den Browser, der ihn
  der Systemablage anbietet (`ultar-web.md`). Die andere Richtung macht seit 24.12.2026 der
  Browser (`apps/ultar-web/src/app/paste.rs`): er tippt den Text in das Feld; `EditCommand::Paste` bekommt WebKit nur
  noch für das, was es selbst kopiert hat.
- **Schriften für Chinesisch, Japanisch, Koreanisch und Thai.** Die Laufzeit bringt nur DejaVu mit, das Bündel dazu
  Noto (Latein, Arabisch, Hebräisch): WebKit zeichnete für jedes CJK- und Thai-Zeichen ein Kästchen. Seit 21.12.2026 legt
  `web-bundle.sh` `assets/fonts/web/` nach `share/fonts/web` (Droid Sans Fallback für Han/Kana, Nanum Gothic für
  Hangul, Noto Sans Thai; Herkunft und Lizenzen in `assets/fonts/web/SOURCES.md`, zusammen 8,8 MB, Bündel 264 → 273 MB);
  fontconfig wählt sie über die Abdeckung der Zeichen. WebKits eigenes Kontextmenü wird nie gezeigt. Der Host (`external/wpe-host` `events.rs`,
  `host.rs`) reicht Fragen nur für bekannte Tabs weiter (sonst „nein“) und gibt die Antwort des Browsers zurück; den
  Datei-Pfad liefert der Browser (Kopie aus der Systemauswahl, `ultar-web.md`).

- **Bilder folgen dem Browser (Rückstau).** WebKit zeichnet mit der CPU (`WEBKIT_DISABLE_HARDWARE_ACCELERATION=1`,
  Patch 0002 der Laufzeit) in einen Puffer und übergibt ihn der C-Schicht. Der Engine-Prozess kopiert die geänderten
  Zeilen in den geteilten Speicher des Tabs (`ultar_hal_gfx::shm::SharedBuffer`: Speicherdatei, auf Kernel 3.10
  ashmem) und meldet dem Browser das geänderte Band. Erst wenn der Browser es gelesen hat (`FrameDone`), bekommt
  WebKit die Freigabe für das nächste Bild. Ein versteckter Tab, ein unverändertes Bild oder ein geschlossener Tab
  geben sofort frei. Das erste Bild eines Puffers gilt immer als ganz geändert.
- **Bildspeicher wird nur kopiert, nie geliehen.** Der Puffer liegt in Speicher, den der Seitenprozess weiter
  schreiben kann. `Frame::copy_row` kopiert zeilenweise heraus; solange ein `Frame` lebt, ist die Engine
  ausgeliehen, sodass kein Aufruf den Puffer freigeben kann. WebKits eigene Schadensrechtecke werden nicht benutzt
  (Zeilenvergleich gegen den geteilten Speicher).
- **Weg ins Netz.** Der Browser nennt genau einen: `--proxy` oder `--direct` (die Box, weder Tor noch VPN). Ein
  Prozess ohne Angabe oder mit beiden startet nicht. Mit `--direct` gibt es, anders als in der Reader-Engine, keine
  Sperre privater Adressen.
- **Keine Zelle, der Prozess beschränkt sich selbst.** Der Kernel der Box (Androids Linux 3.10) hat keine
  User-Namespaces; ein Prozess ohne Rechte kann dort keine Zelle bauen. Der Prozess gibt deshalb selbst ab, was
  er abgeben kann, als Erstes und bevor WebKit einen Thread oder einen Prozess startet (`confine.rs`). Es gilt
  damit auch für WebKits eigene Prozesse.
  - Er läuft nie als root und endet sonst mit 1. Der Browser startet ihn unter der Kennung der Browser-App.
  - Keine neuen Rechte (`PR_SET_NO_NEW_PRIVS`). Auf der Box liegt, solange die USB-Tür offen ist, eine
    setuid-Shell (`rootsh`, `tools/release/build-tvbox.sh`); sie gibt dem Prozess damit nichts.
  - Filter für Systemaufrufe (seccomp mit klassischem BPF-Programm, `ultar_sys::seccomp`), wo der Kernel ihn hat.
    Er ist eine Verbotsliste, weil eine Engine zu viele Aufrufe braucht, um sie aufzuzählen. Abgelehnt werden:
    Aufrufe, die das System ändern oder in andere Prozesse sehen (`ptrace`, `mount`, Kernel-Module,
    Kernel-Schlüssel, `perf_event_open`, `bpf` und weitere, `EPERM`); neue Namespaces (`unshare`, `setns`, `clone`
    mit Namespace-Flag, `EPERM`; `clone3` und `io_uring` mit `ENOSYS`); jeder Socket außer Unix, TCP und UDP über
    IPv4/IPv6 und Route-Netlink (also kein Ping-Socket, CVE-2015-3636; kein DCCP, CVE-2017-6074; kein SCTP, kein
    Paket-Socket, kein Bluetooth); `futex` mit den Requeue-PI-Operationen (CVE-2014-3153); jeder Aufruf aus der
    Tabelle einer anderen Architektur. Die Nummer wird durch Halbieren gesucht: ein gewöhnlicher Aufruf kostet
    höchstens 12 Befehle des Programms, das der Kernel 3.10 bei jedem Aufruf interpretiert.
  - Wird der Speicher knapp, beendet der Kernel diesen Prozess und WebKits Prozesse zuerst: `oom_score_adj`
    mindestens 900 (`confine::end_first`, `ultar_sys::raise_oom_score`; ein höherer geerbter Wert bleibt). Die
    Box hat 1 GB und keine Speicher-cgroups; so nimmt eine Seite keinen Dienst und nicht den Browser mit, der
    danach mit der Reader-Engine weiterzeigt. Androids Low-Memory-Killer im Kernel der Box liest denselben Wert
    und beendet solche Prozesse schon, solange noch etwas Speicher frei ist (Schwellen des Kernels unbelegt).
  - Hat der Kernel keine seccomp-Filter, startet der Prozess ohne Filter und schreibt es
    (`this kernel has no seccomp filters`). Dann trennt ihn nur seine Kennung vom Rest, wie unter Android auf
    diesem Gerät. Nimmt ein Kernel mit Filtern das Programm nicht an, endet der Prozess.
  - Was das nicht leistet: Der Filter sieht Nummern, keine Dateinamen. Was der Prozess öffnen darf, entscheidet
    seine Kennung, und das ist die des Browsers (Profil, Downloads). Lücken des Kerns in Aufrufen, die eine
    Engine braucht (`madvise`, `ioctl` eines Geräts, das sie öffnen darf), bleiben offen.

  Der Prozess startet weiter nur mit `--no-cell` und lehnt die Zellen-Optionen (des früheren Servo-Hosts) ab, statt sie zu
  übergehen. WebKits eigener Sandbox ist im Bau der Laufzeit aus. Der Browser der Box startet die volle Engine
  ohne Entwicklungsschalter, sobald ihr Bündel installiert ist; endet der Prozess vor `Ready`, zeigt der Browser
  die Seiten sofort mit der Reader-Engine.
- **Fernbedienung.** `--spatial` schaltet WebKits räumliche Navigation ein (Pfeiltasten von Link zu Link); die
  OK-Tasten einer Fernbedienung (evdev 232, 352, 353) kommen als Eingabetaste an.
- **Textfelder.** Der Prozess zeigt keine eigene Tastatur. WebKit sagt der C-Schicht über deren
  Eingabemethoden-Kontext (`UwTextField`, `WPEDisplayClass.create_input_method_context`), wann ein Textfeld der
  Seite die Tastatur bekommt oder verliert und welcher Art es ist; der Prozess meldet es dem Browser
  (`EngineEvent::TextField`, Nachricht 115: Tab, Feld ja/nein, Art 0–9 wie `ultar-ime`). Ein Feld mit
  `inputmode="none"` gilt als keines. Der Browser entscheidet, ob getippt wird (`ultar-web.md`), und schickt den
  Text der Bildschirmtastatur als Tastendrücke mit Zeichen zurück; zusammengesetzt wird hier nichts.
- **Downloads** landen nur im Download-Ordner, unter einem Namen, den der Prozess sicher macht (kein Pfad, keine
  versteckte Datei, belegte Namen nummeriert, eine Verknüpfung zählt als belegt). Ohne Ordner wird jeder Download
  abgelehnt.
- **Berechtigungen** (Kamera, Mikrofon, Ort, Benachrichtigungen) fragt der Browser; eine Anfrage ohne bekannten Tab
  oder mit unbekanntem Recht wird sofort abgelehnt, Kamera und Mikrofon in einer Anfrage ebenfalls.
- **Speichergrenze.** Ein Seitenprozess über zwei Fünfteln des Arbeitsspeichers (mindestens 192, höchstens
  2048 MiB) wird von WebKit beendet; der Tab meldet `Crashed`.
- **Ende.** `Quit` beendet den Prozess mit 0. Was der Browser vor dem Schließen der Verbindung noch gesendet hat,
  wird erst abgearbeitet, dann gilt die Verbindung als geschlossen.
- **Weg ins Internet auf der Box.** Die Box nutzt weder Tor noch VPN, und WebKit würde von sich aus jede Adresse
  erreichen, auch den Router und dieses Gerät. Der Browser gibt der Engine deshalb seine Pforte als Proxy
  (`privacy::gate`): WebKit schickt jede Anfrage dorthin, HTTPS und WebSocket als `CONNECT`, einfaches HTTP in
  absoluter Form. Die Pforte löst jeden Namen selbst auf und verbindet nur zu Adressen im Internet (dieselbe
  Prüfung wie die Reader-Engine, `privacy::guard::local_ip`) – auch nach einer Weiterleitung und wenn ein Name
  zwischen zwei Anfragen seine Adresse wechselt. Sonst antwortet sie `403`, ein Name ohne Adresse `502`, alles
  andere `400`. Einfaches HTTP geht mit `Connection: close` weiter (eine Anfrage je Verbindung), ohne die Kopfzeilen
  des Proxys. Sie bedient nur Prozesse des Nutzers, unter dem der Browser läuft: eine TCP-Verbindung trägt keine
  Kennung, also liest sie aus der Verbindungstabelle des Kernels (`/proc/net/tcp`, über die HAL), wem das andere
  Ende gehört; einem anderen Nutzer antwortet sie nicht. Ein Geheimnis in der Proxy-Adresse taugte nicht: die
  Befehlszeile der Engine kann jeder Prozess der Box lesen, und libsoup 3 schickt nach einer `407` die erste
  Anfrage an die falsche Adresse. Höchstens 128 Verbindungen zugleich. `--direct` (ohne Pforte) bleibt nur für
  den Probelauf der Engine.
- **Bündel.** Die Laufzeit ist für den Präfix `/usr` gebaut, das Abbild der Box hat aber keine glibc: das
  Bündel bringt sie mit und liegt unter `/usr/lib/ultar/web`. Jedes Programm nimmt den Lader des Bündels, jede
  Bibliothek und jedes Plug-in findet seine Abhängigkeiten über einen Laufpfad relativ zu sich (`$ORIGIN`), ohne
  `LD_LIBRARY_PATH`. Was eine Bibliothek über einen eigenen Pfad sucht, setzt der Engine-Prozess, sobald er in
  einem Bündel liegt (`libexec/` mit `lib/` und `etc/fonts/fonts.conf` daneben): GStreamer-Plug-ins und
  -Scanner nur aus dem Bündel (Pfade von außen werden entfernt), die Registry im Profil, GIO-Module (TLS jeder
  HTTPS-Verbindung), Schriften, Tastaturbeschreibungen, MIME-Datenbank. GnuTLS ist für die Zertifikate des
  Bündels gebaut (`etc/ssl/certs/ca-certificates.crt` darin, `tools/ultar-web-br/br-ext/external.mk`). Zwei Pfade
  sind in WebKit fest eingebaut und führen über je eine Verknüpfung ins Bündel: `/usr/libexec/wpe-webkit-2.0`
  (Seiten- und Netzprozess) und `/usr/lib/wpe-webkit-2.0` (das eingebettete Bündel jedes Seitenprozesses). Das
  Skript prüft alle drei in den Bibliotheken nach.
- **Tracking-Schutz.** Das Bündel trägt die Regeln aus EasyList und EasyPrivacy
  (`share/ultar-web/filter.json`, von `ultar-web-filter` aus `apps/ultar-web/src/filter.rs` übersetzt; der Lauf
  `tvbox-web-host` lädt die Listen bei jedem Bau neu, `tvbox-web-bundle.sh --filter`); der Browser gibt die Datei
  dem Engine-Prozess mit `--filter`. WebKit übersetzt die Regeln in einen Automaten und blockiert Anfragen, bevor
  sie das Netz erreichen. Den Automaten bringt das Bündel fertig mit (`filter.json.store/`, im Lauf
  `tvbox-web-host` von demselben WebKit für ARMv7 übersetzt, nur gelesen); sein Name ist der Hash der Liste
  (`filter.json.id`, erste 16 Stellen von SHA-256). Fehlt er dort, lädt der Engine-Prozess ihn aus dem Profil und
  übersetzt erst, wenn auch dort keiner liegt – auf der Box wäre das beim ersten Start rund eine Minute und
  300 MB Spitze (siehe Belege). Was das Profil sonst hält (frühere Listen, abgebrochene Übersetzungen), wird
  entfernt. Ohne `.id` (eine Liste von Hand) gelten Größe und Änderungszeit als Name. Das Protokoll nennt den Weg:
  `content filter: loaded from the bundle in … s`, `… from the profile …` oder `compiled in … s, peak memory of
  the engine … MiB`.
- **Heimatordner und geteilter Speicher.** Die Kennung einer App steht auf der Box nicht in der Nutzerdatenbank;
  ohne `HOME` fragte GLib dort nach und fiele auf `/` zurück (im Probelauf aus dem Bündel als Warnung gesehen).
  Mit einem Profil setzt der Engine-Prozess deshalb `HOME` auf das Profil und `XDG_CONFIG_HOME`,
  `XDG_CACHE_HOME`, `XDG_DATA_HOME` in dessen Unterordner. WebKit ist gegen die Kernel-Header 3.10 gebaut und
  kennt dort kein `memfd_create`: geteilter Speicher zwischen Seiten- und Engine-Prozess entsteht über
  `shm_open` (Name `/WK2SharedMemory.<Zufall>`, in `libWPEWebKit-2.0.so` nachgelesen) in `/dev/shm`, das
  `ultar-init` als tmpfs für alle (1777) einhängt (`system/core/ultar-init/src/boot.rs`).
- **Ton der Seiten.** WebKit spielt Ton in seinen Seitenprozessen über GStreamer und fragt nach `autoaudiosink`.
  Das Plug-in `ultaraudiosink` meldet sich mit einem Rang über den Ausgaben für ALSA und Tonserver an (356), wird
  also gewählt, und schreibt jeden Puffer als Stream an den Tondienst: 48 kHz, 16 Bit, Stereo, Klasse Medien; was
  davor umzurechnen ist, erledigen die Wandler von GStreamer. Der Socket ist der Stream-Socket des Browsers
  (`/run/ultar/audio/app.browser.sock`): der Browser nennt ihn mit `--audio-socket`, der Engine-Prozess legt ihn
  als `ULTAR_AUDIO_SOCKET` in die Umgebung, bevor WebKit einen Prozess startet. Ohne die Option wird die Variable
  entfernt und Seiten bleiben stumm. Niemand hält die Seite auf: der Socket blockiert nie, was der Tondienst nicht
  sofort nimmt, wird verworfen (ganze Frames, links und rechts tauschen nie), ohne Tondienst oder bei abgelehntem
  Stream läuft die Seite stumm im Takt weiter und fragt nach einer Sekunde wieder. Auf der Box gibt es keine
  Zelle, also auch keine Weiterleitung wie beim früheren Servo-Host: die Seitenprozesse laufen unter der Kennung des
  Browsers und erreichen dessen Socket direkt. Lautstärke und Stummschalten einer Seite rechnet GStreamer vor der
  Ausgabe; die Lautstärke des Geräts regelt der Tondienst.
- **Video der Seiten über die Videoeinheit (12.12.2026).** Das Element `ultarmppdec`
  (`system/hal/ultar-hal-wpe/gst/ultarmppdec.c`) dekodiert H.264 mit der Videoeinheit des Rockchip-Chips über
  Rockchips Media Process Platform (`librockchip_mpp` 1.0.8, im Ablauf `tvbox-web-host` gebaut, Apache-2.0) und
  `/dev/vpu_service`, wie Androids Mediendienst; heraus kommt NV12 im gewöhnlichen Speicher. Sein Rang liegt über
  `avdec_h264`; wo keine Videoeinheit antwortet, scheitert sein Start und GStreamer nimmt den nächsten Decoder.
  YouTube bekommt von einem Seitenskript des Engine-Prozesses gesagt, dass es nur H.264 gibt (`MediaSource`,
  `canPlayType`, `mediaCapabilities`, nichts über 1080 Zeilen), sonst schickt es VP9, das die Box nur auf dem
  Prozessor dekodieren könnte (auf der Box gesehen: die Seite endete binnen einer Minute). Endet ein
  Seitenprozess, steht der Grund im Protokoll der App (`page process of tab … ended: …`).
- Nicht vorhanden: Zähler blockierter Inhalte, WebGL und beschleunigtes 2D-Canvas (aus). Das Umrechnen der
  Videobilder nach RGB und das Zeichnen geschehen auf der CPU (eigene Bildebene für Video: offen, 12.2 (d)).

## Prüfung

Am 11.12.2026, Container (x86_64) mit `gcc-arm-linux-gnueabihf` und `qemu-user`; WebKit selbst lag nicht vor.

- Linux: `cargo test` in `external/wpe-host` – 34 und 3 grün (29 am Abend, 2 zur Meldung der Textfelder, 5 zur
  Selbstbeschränkung und 1 zum Ton-Socket in der Nacht).
  Der Engine-Prozess läuft dabei gegen einen Ersatz für WebKit und gegen das echte Browser-Ende (`RemoteEngine`):
  neuer Tab versteckt, Bild als geänderte Zeilen mit Deskriptor-Übergabe, Rückstau, unbekannte Tabs, Tab-Grenze,
  Download-Name, Berechtigung, Textfeld der Seite, `Quit` und abgerissene Verbindung, dazu ein Lauf von `Ready` bis
  `Quit` mit dem Prozess in eigenem Thread.
- qemu-user (ARMv7): dieselben 34 und 3 Tests grün; die drei Tests am gebauten Programm sagen dort nichts, weil
  der Emulator das ARM-Programm nicht aus dem Test heraus startet.
- Selbstbeschränkung (11.12.2026 nachts), Linux, Kernel 6.18: `cargo test -p ultar-sys seccomp` – 12 grün. Das
  Programm des Filters wird von einem Interpreter seiner sechs Befehle beurteilt (jede Nummer von 0 bis 460,
  Sockets, `futex`, `clone`, fremde Architektur, Länge des Wegs) und auf einem Thread am Kernel eingeschaltet:
  Unix, UDP und Route-Netlink öffnen; Ping-Socket, Geräteereignisse und Paket-Socket scheitern mit dem erwarteten
  Fehler, auch in einem danach gestarteten Thread; ein Programm lässt sich weiter starten. Gegenprobe: mit dem
  Netlink-Protokoll aus dem falschen Argument schlugen der Interpreter-Test und der Test am Kernel fehl.
- Selbstbeschränkung, gebautes Programm ohne WebKit: als root endet es mit „does not run as root“; als Nutzer
  65534 (`setpriv`) schreibt es `confined: no new privileges, system calls filtered` und erst danach, dass WebKit
  fehlt. `RemoteEngine::start` des Browsers kehrt bei einem beendeten Prozess sofort mit Fehler zurück.
- Selbstbeschränkung, qemu-user (ARMv7): die 12 Tests grün mit den Nummern von ARM, aber nur im Interpreter:
  qemu-user nimmt keinen seccomp-Filter an, das ARM-Programm meldet dort `this kernel has no seccomp filters`.
- Ton der Seiten (11.12.2026 nachts), Linux x86_64 mit GStreamer 1.24.2: `cargo test -p web-e2e --test sound` –
  5 grün. Der Test baut das Plug-in mit `-Wall -Wextra -Werror`, lädt es in das echte GStreamer und spielt gegen
  einen Ersatz des Tondienstes mit dem echten Protokoll (`ultar-audio-stream`): eine Sekunde Ton kommt als Stream
  mit dem richtigen Hello an; `autoaudiosink` wählt die Ausgabe und ihr Rang liegt über `alsasink`, `pulsesink`,
  `pipewiresink` und `osssink`; ohne Tondienst, mit einem Tondienst, der nichts liest, und mit einem abgelehnten
  Stream endet das Abspielen in der Zeit des Tons. Gegenproben: Hello an falscher Stelle und Rang auf den der
  übrigen Ausgaben gesenkt ließen je einen Test fehlschlagen. Der Weg des Sockets: der Engine-Prozess versteht,
  was der Browser für die Box schreibt (`--audio-socket`), und legt es in die Umgebung von WebKit; Gegenprobe ohne
  Weitergabe schlug fehl. Für die CI steht ein Ersatz des Tondienstes bereit (`tools/web-e2e/sound-server.py`),
  hier mit dem Plug-in erprobt: 191 996 Bytes für eine Sekunde, ohne Plug-in meldet er den Fehler.
- Pforte (11.12.2026 nachts), Linux x86_64: `cargo test -p ultar-web --lib privacy::gate` – 6 grün: `CONNECT` und
  einfaches HTTP werden verstanden, alles andere ist `400`; ein Tunnel trägt Bytes in beide Richtungen; einfaches
  HTTP kommt in Ursprungsform ohne die Kopfzeilen des Proxys und mit `Connection: close` an; private, lokale,
  Link-lokale, CGNAT- und IPv6-ULA-Adressen (auch als IPv4 in IPv6) bekommen `403`, ein zu langer Kopf `431`; ein
  Prozess des Nutzers 65534 (`setpriv`) bekommt keine Antwort. `cargo test -p ultar-hal-system tcp_peers` – 2 grün
  (Tabelle im Format von Kernel 3.10 und die echte Tabelle des Kernels 6.18). Gegenproben: ohne Nutzerprüfung schlug
  der Test mit dem fremden Nutzer fehl, ohne Adressprüfung der Test der lokalen Adressen (`192.168.1.1:443` bekam
  hier `200`). Dieselben 8 Tests unter qemu-user (ARMv7) grün. Von Hand: libsoup 3.4.4, eingestellt wie WebKit
  den Proxy einstellt (`GSimpleProxyResolver`), holte zwei Seiten durch die Pforte und bekam für `http://192.168.1.1/`
  und `https://10.1.2.3/` `403`. Unbelegt: mit WebKit, auf der Box.
- Bündel (11.12.2026 nachts): `cargo test` in `external/wpe-host` – 36 und 3 grün, darunter Erkennung des
  Bündels und seine Umgebung. `tools/release/tvbox-web-bundle.sh` an einer nachgebauten Mini-Laufzeit für ARMv7
  (glibc und Lader der Cross-Toolchain, Attrappen für WebKit, Seitenprozess, Scanner, Plug-in und GIO-Modul):
  12 Objekte geprüft, ohne Befund; aus dem entpackten Paket starteten Engine-Prozess und Seitenprozess (über die
  Verknüpfung `/usr/libexec/wpe-webkit-2.0`) unter qemu-user mit dem Lader des Bündels. Gegenprobe: ohne eine
  Bibliothek, die ein Plug-in braucht, meldete das Skript sie und brach ab.
- Bündel aus der echten Laufzeit (12.12.2026, Lauf 48895118620 von `tvbox-web`; Engine-Prozess und Ton-Plug-in
  durch Platzhalter aus der Laufzeit ersetzt): 172 Programme und Bibliotheken, jedes vom Lader des Bündels unter
  qemu-user vollständig aus dem Bündel aufgelöst, ohne Befund; 183 MB entpackt, 71 MB gepackt. Gestartet wurde
  daraus noch nichts; der Lauf `tvbox-web-host` baut das Bündel mit dem echten Engine-Prozess und zeigt die
  Probeseite ein zweites Mal mit dem Bündel als einzigem Wurzeldateisystem.
- Mit WebKit (12.12.2026, CI-Lauf 48910340501 von `tvbox-web-host`, Stand ce599c86, ARMv7 unter qemu-user):
  Engine-Prozess gegen das SDK gebaut, als Nutzer 65534 gestartet (`confined: no new privileges; this kernel has
  no seccomp filters` – qemu-user), Probeseite mit Titel `js-42`, Bild 640 × 360 pixelgenau (57 600 Pixel
  `#e0a020` oben links, 172 800 Pixel `#204080`, sonst keine). Dasselbe Bild, Byte für Byte, mit
  dem Bündel als einzigem Wurzeldateisystem (172 Objekte ohne Befund). Ton: das Plug-in für ARMv7 mit Rang 356 im
  GStreamer der Laufzeit, eine Sekunde über `autoaudiosink` kam beim Ersatz des Tondienstes an (191 996 Byte,
  1,00 s, Hello wie erwartet). Gesehen dabei: im Bündel allein warnte GLib, dass die Kennung 65534 in keiner
  Nutzerdatenbank steht und `HOME` fehlt – seitdem setzt der Engine-Prozess `HOME` (Test
  `the_sound_socket_of_the_browser_reaches_the_page_processes`, 36 und 3 grün).
- Unbelegt zum Ton: mit einer Seite, die Ton spielt; gegen `ultar-audiod`; am Gerät.
- Linux: `cargo test -p ultar-hal-wpe` – 2 grün: Kopfdatei der C-Schicht und Rust-Deklarationen stimmen überein
  (23 Funktionen, 3 Strukturen, 13 Ereignisnummern). Gegenprobe: ein geänderter Parametertyp und ein geänderter
  Feldtyp ließen den Test fehlschlagen.
- Linux: `cargo test -p ultar-web --lib ipc::host` (3), `--test remote_engine` (5), `cargo test -p ultar-surface
  --lib shared` (1) grün.
- Gebaut: `cargo clippy --features wpe` für `ultar-hal-wpe` und `external/wpe-host` übersetzt die C-Schicht mit
  `-Wall -Wextra` ohne Warnung gegen die Kopfdateien von WPE WebKit 2.54.3 (aus dem Quellarchiv erzeugt). Gelinkt
  und gestartet wurde nichts.
- `cargo clippy -D warnings` ohne und mit Feature, `cargo fmt --check`, `ultar-check` ohne Befund in den neuen
  Teilen.
- Tracking-Schutz (12.12.2026): EasyList und EasyPrivacy vom 12.12. ergaben mit `ultar-web-filter` 122 087 Regeln
  (4 426 Zeilen übersprungen, 15,7 MB JSON). WebKit für ARMv7 nahm sie an (CI-Lauf 48920217582): unter
  qemu-user übersetzt in 25,2 s, Spitzenspeicher 333 MiB (mit dem Emulator); unter dem echten ARM-Kernel
  (qemu-system-arm, 4 × Cortex-A7 emuliert, 1 GB, Filter für Systemaufrufe aktiv) in 64,7 s mit 305 MiB Spitze
  des Engine-Prozesses (VmHWM); ein zweiter Start mit demselben Profil lud den Automaten in 0,0 s. Wegen der
  300 MB auf einer Box mit 1 GB übersetzt seitdem die CI und das Bündel trägt den Automaten (Lauf 48923928247:
  übersetzt in 39,1 s unter qemu-user, 48,9 MB groß, das Bündel wächst damit auf 245 MB entpackt, 90 MB gepackt);
  aus dem Bündel geladen in 0,0 s (qemu-user) bzw. 0,1 s unter dem echten ARM-Kernel mit aktivem Filter, dort
  mit der Probeseite pixelgenau. Auf der Box unbelegt. Im selben Lauf scheiterten die Seiten der beiden
  chroot-Proben an „Failed to create shared memory“: das Aushängen des rekursiv gebundenen `/dev` der
  Vorab-Übersetzung hatte über die geteilte Weitergabe `/dev/shm` des Runners mit ausgehängt; seitdem wird die
  Bindung vorher zum Sklaven gemacht. Lauf 48926048957 (7e055b26) danach ganz grün: übersetzt in 40,9 s mit
  303 MiB Spitze, zweiter Start aus dem Profil, Probeseite und Ton in der Laufzeit, aus dem Bündel geladen in
  0,2 s, unter dem echten ARM-Kernel 0,1 s bei aktivem Filter für Systemaufrufe.
- Unter einem echten ARM-Kernel (12.12.2026, CI-Lauf 48916228916, qemu-system-arm: Debian-Kernel 6.1 armmp,
  4 × Cortex-A7, 1 GB, das Bündel als einziges Wurzeldateisystem, Nutzer 65534): `confined: no new privileges,
  system calls filtered` – der Filter galt –, und WebKit zeigte darunter die Probeseite pixelgenau (57 600 Pixel
  `#e0a020`, 172 800 Pixel `#204080`), Start bis Ende 18 s emuliert. Der Filter ist damit mit WebKit auf ARM
  belegt, auf dem Kernel 3.10 der Box nicht. Dieselbe Probe meldete den Tracking-Schutz fälschlich nach 0,0 s
  als fertig: WebKit legt die Übersetzung zunächst als `ContentRuleList-XXXXXX` an; `shot` wartet seitdem auf
  den genauen Namen.
- Ende zuerst bei Speichermangel (12.12.2026), Linux: `cargo test -p ultar-sys --lib ended_first` (Wert 900
  gesetzt und zurückgelesen, ein niedrigerer Wunsch lässt ihn stehen, 1001 abgelehnt) und in `external/wpe-host`
  `the_host_is_marked_to_be_ended_first` (37 und 3 grün), beide als root; als Nutzer 65534 prüft es der Lauf aus
  dem Bündel in `tvbox-web-host`.
- Unbelegt zur Selbstbeschränkung: ob der Kernel der Box seccomp-Filter hat; der Filter auf dem Kernel 3.10.
- Fragen der Seite (21.12.2026, Linux, Server 192.168.10.163): `external/wpe-host` `src/tests/page.rs` (Frage zum Browser,
  Antwort zu WebKit, Frage eines geschlossenen Tabs „nein“, Download nur für bekannte Tabs) und `events.rs` mit dem
  Ersatz-Motor; `ultar-hal-wpe` `abi_tests.rs` (18 Ereignisarten, 28 Funktionen in `uw.h` und `ffi.rs` gleich). Linux 21.12.2026 mit dem echten WebKit 2.54.3 (Server 192.168.10.163): Bündel mit `tools/release/web-pc.sh` aus der Buildroot-Laufzeit `out-x86_64` gebaut (167 Objekte geprüft, 0 Probleme; `uw_page.c` mit `-Wall -Wextra` ohne Warnung), `external/wpe-host/examples/page_questions.rs` mit dem Bündel als einzigem `/usr` (bwrap, Nutzer 65534, ohne Bildschirm): `alert`/`confirm`/`prompt` beantwortet (Titel `d:true:nach`), `<select>` mit gesperrter Option und Gruppe, Wahl „Birne“ kommt an, Datei-Feld `multiple` bekommt zwei Dateien (`f:a.txt=4,b.txt=5`), Abbrechen lässt es so, Kontextmenü auf Link, Bild und Feld (Link- und Bildadresse, `editable`), „Alles auswählen“+„Ausschneiden“ leeren das Feld, das Bild wird heruntergeladen (70 Bytes) – `WPE-PAGE: OK`; Gegenprobe mit dem Bündel von `main` (17.12.): WebKit beantwortet die Dialoge selbst still (`d:false:null`), kein `PageAsk` – Schritt A1 rot.
  Aufruf: `web-pc.sh <out-x86_64> <ziel>`, Beispiel mit `+crt-static` für `x86_64-unknown-linux-gnu` bauen, Bündel
  entpacken, `bwrap --unshare-user --uid 65534 --gid 65534 --tmpfs / --ro-bind <baum>/usr /usr --bind <arbeit> /work
  --dev /dev --proc /proc --perms 1777 --tmpfs /tmp /work/page_questions /usr/lib/ultar/web/libexec/ultar-web-engine`.
  Mit demselben Lauf seit dem zweiten Schritt: „Ausschneiden“ im Feld kommt als `Copied { text: "Text" }` beim Browser an
  (`step cut copied: ok`). Schriften (21.12.2026, gleiches Verfahren): `examples/glyphs.rs` zeichnet Beispielzeichen je
  Schrift auf eine Leinwand und vergleicht jedes mit dem Kästchen für ein Zeichen, das keine Schrift hat (U+E000) – vor
  den Schriften `la=6/6 zh=0/9 ja=0/9 ko=0/8 th=0/10`, mit Droid Sans Fallback und Noto Sans Thai `ko=1/8`, mit Nanum
  Gothic `la=6/6 zh=9/9 ja=9/9 ko=8/8 th=10/10` → `WPE-GLYPHS: OK`.
  Unter dem Ultar-Kern (QEMU/KVM, 21.12.2026): `make-vmware.sh` mit `WEB_BUNDLE`, dann `vmware-input-e2e.sh`
  (`INPUT_RUNS=usb`, `LOGS=1`) → `VMWARE-INPUT: ALLES OK`; im Protokoll der Maschine (`ulog export`) startet der Browser
  die volle Engine (siehe „PC“). Nicht geprüft: am Gerät und auf der TV-Box (ARMv7).
- Unbelegt: mehr als die Probeseite mit WebKit – also auch, ob WebKit den Eingabemethoden-Kontext so ruft, wie die C-Schicht
  es erwartet, und wie die räumliche Navigation mit einem Textfeld umgeht; ashmem im Browser (`ultar_surface::shared::len`) und zeilenweises Lesen aus
  einer ashmem-Region auf Kernel 3.10; Tempo auf dem Cortex-A7; der Weg über `--proxy`.

## Offen

12.2 in `OFFEN-PLAN.md`.

## Verlauf

- 11.12.2026: Engine-Prozess, HAL-Crate mit C-Schicht, Host-Ende der Verbindung und Start im Browser gebaut;
  Tests ohne WebKit.
- 11.12.2026 (nachts): Textfelder der Seite werden dem Browser gemeldet (Eingabemethoden-Kontext der C-Schicht,
  Nachricht 115).
- 11.12.2026 (nachts): Selbstbeschränkung statt Zelle (nie root, keine neuen Rechte, Filter für Systemaufrufe);
  der Browser der Box braucht für die volle Engine keinen Entwicklungsschalter mehr.
- 11.12.2026 (nachts): Ton der Seiten – GStreamer-Ausgabe `ultaraudiosink` zum Tondienst, Socket vom Browser über
  den Engine-Prozess bis in die Umgebung von WebKit.
- 11.12.2026 (nachts): Pforte des Browsers – die volle Engine der Box erreicht nur noch Adressen im Internet.
- 11.12.2026 (nachts): Bündel für das Abbild der Box (`tools/release/tvbox-web-bundle.sh`, `WEB_BUNDLE` in
  `build-tvbox.sh`); der Engine-Prozess lädt im Bündel nur dessen Plug-ins und Module.
- 15.12.2026: PC – Laufzeit für x86_64, `web-pc.sh`, `web-bundle.sh --arch`, `WEB_BUNDLE` in `make-vmware.sh`;
  auf `main` übernommen (2.5c).
- 12.12.2026: erste Seite mit WebKit für ARMv7 (CI, qemu-user), aus der Laufzeit und aus dem Bündel allein, mit
  Ton; `HOME` im Profil; Probe unter einem echten ARM-Kernel mit dem Filter eingerichtet. Tracking-Schutz im
  Bündel; WebKit übersetzt die Regeln nur noch einmal je Liste statt bei jedem Start. Bei Speichermangel endet
  die volle Engine zuerst (`oom_score_adj` 900).
