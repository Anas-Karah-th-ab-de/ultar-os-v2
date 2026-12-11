# WPE WebKit als volle Engine des Browsers auf der TV-Box (`external/wpe-host`, `system/hal/ultar-hal-wpe`)

Stand: 11.12.2026 · geprüft gegen `main` 6b4fbf3f (Zweig `tv-box`, wird nicht nach `main` geführt) · Beleg: Linux (Host-Tests ohne WebKit; Filter für Systemaufrufe am echten Kernel), qemu-user (ARMv7-Tests ohne WebKit), gebaut (C-Schicht gegen die Kopfdateien von WPE WebKit 2.54.3 übersetzt, nicht gelinkt); mit WebKit und auf der Box nicht gelaufen

## Zweck

Der Browser (`apps/ultar-web`, `ultar-web.md`) zeigt Seiten auf der TV-Box RK3128 (`tv-box-rk3128.md`) bisher nur
mit der Reader-Engine (kein JavaScript, kein CSS). Die volle Engine von `main`, Servo (`servo-engine.md`), scheidet
auf der Box aus: WebRender verlangt OpenGL ES 3, der Mali-400 kann nur ES 2. Hier steht deshalb **WPE WebKit**
(2.54.3, über WPEPlatform) als eigener Prozess `ultar-web-engine` hinter demselben Protokoll, das der Browser schon
mit Servo spricht (`apps/ultar-web/src/ipc`, Version 1). Der Browser selbst ändert sich dafür nicht: er startet den
Prozess, schickt Befehle und liest Bilder aus geteiltem Speicher.

## Aufbau

| Teil | Ort | Aufgabe |
|---|---|---|
| Laufzeit | `tools/ultar-web-br` (Buildroot 2026.08.2, CI-Lauf `tvbox-web`) | WPE WebKit für ARMv7 gegen Kernel-Header 3.10; liefert Laufzeit und SDK als Artefakte |
| C-Schicht | `system/hal/ultar-hal-wpe/shim/` (`uw.h`, `uw.c`, `uw_platform.c`) | alles, was WebKits GObject-API berührt; eigene WPE-Plattform (Anzeige, Ansicht, Fenster) ohne Bildschirm; ruft nie nach Rust zurück, meldet Ereignisse als Daten (`uw_next_event`) |
| HAL-Crate | `system/hal/ultar-hal-wpe` (Feature `wpe`) | jeder `unsafe`-Aufruf der C-Schicht, sichere Schnittstelle nach außen (`Wpe`, `Frame`, `Event`); ohne Feature nur der Ereignistyp, baut überall |
| Engine-Prozess | `external/wpe-host` (eigener Workspace, Programm `ultar-web-engine`, `forbid(unsafe_code)`) | Protokoll zum Browser, Tabs, Bildübergabe, Tasten, Downloads, Berechtigungen |
| Selbstbeschränkung | `external/wpe-host/src/confine.rs`, `system/hal/ultar-sys/src/seccomp.rs` | vor dem Start von WebKit: nie root, keine neuen Rechte, Filter für Systemaufrufe |
| Verbindung | `apps/ultar-web/src/ipc/host.rs` (`HostLink`) | Host-Ende des Protokolls: Befehle lesen, Ereignisse und Deskriptoren (`SCM_RIGHTS`) senden |
| Browser | `apps/ultar-web` (`engine::remote::HostConfig` mit `direct`, `spatial`; `bin/ultar-web.rs` `start_box_engine`) | startet den Prozess auf der Box mit `--direct --spatial --no-cell`, sobald sein Bündel installiert ist; endet er, zeigt die Reader-Engine die Seiten |
| Bau und Probelauf | `.github/workflows/tvbox-web-host.yml`, `external/wpe-host/examples/shot.rs` | baut den Prozess für ARMv7 gegen das SDK des neuesten Laufs von `tvbox-web`, der Laufzeit und SDK als Artefakte trägt (ein roter Lauf wird genannt), und zeigt eine erste Seite: Laufzeit als Wurzeldateisystem, ARM-Programme über qemu-user; die Seite muss ihr Skript ausführen (Titel `js-42`) und in den richtigen Farben ankommen |

Schichtregel (`tools/check-layers.toml`): `external` darf `system/hal/ultar-hal-wpe`, `system/hal/ultar-hal-gfx`
und `system/hal/ultar-sys` benutzen; der Browser fragt die Größe geteilten Speichers über `ultar_surface::shared::len` (ashmem auf Kerneln ohne
`memfd_create`).

## Verhalten und Grenzen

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
  - Hat der Kernel keine seccomp-Filter, startet der Prozess ohne Filter und schreibt es
    (`this kernel has no seccomp filters`). Dann trennt ihn nur seine Kennung vom Rest, wie unter Android auf
    diesem Gerät. Nimmt ein Kernel mit Filtern das Programm nicht an, endet der Prozess.
  - Was das nicht leistet: Der Filter sieht Nummern, keine Dateinamen. Was der Prozess öffnen darf, entscheidet
    seine Kennung, und das ist die des Browsers (Profil, Downloads). Lücken des Kerns in Aufrufen, die eine
    Engine braucht (`madvise`, `ioctl` eines Geräts, das sie öffnen darf), bleiben offen.

  Der Prozess startet weiter nur mit `--no-cell` und lehnt die Zellen-Optionen des Servo-Hosts ab, statt sie zu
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
- Nicht vorhanden: Ton und Video der Seiten, Zähler blockierter Inhalte, WebGL und beschleunigtes 2D-Canvas (aus).

## Prüfung

Am 11.12.2026, Container (x86_64) mit `gcc-arm-linux-gnueabihf` und `qemu-user`; WebKit selbst lag nicht vor.

- Linux: `cargo test` in `external/wpe-host` – 33 und 3 grün (29 am Abend, 2 zur Meldung der Textfelder und 5 zur
  Selbstbeschränkung in der Nacht).
  Der Engine-Prozess läuft dabei gegen einen Ersatz für WebKit und gegen das echte Browser-Ende (`RemoteEngine`):
  neuer Tab versteckt, Bild als geänderte Zeilen mit Deskriptor-Übergabe, Rückstau, unbekannte Tabs, Tab-Grenze,
  Download-Name, Berechtigung, Textfeld der Seite, `Quit` und abgerissene Verbindung, dazu ein Lauf von `Ready` bis
  `Quit` mit dem Prozess in eigenem Thread.
- qemu-user (ARMv7): dieselben 33 und 3 Tests grün; die drei Tests am gebauten Programm sagen dort nichts, weil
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
- Der Lauf `tvbox-web-host` (Bau gegen das SDK, Probeseite mit WebKit unter qemu-user) ist eingerichtet und noch
  nicht gelaufen: es gibt noch keine Laufzeit als Artefakt. WebKit selbst ist am 11.12.2026 für ARMv7 gebaut
  (Lauf 48876502858 von `tvbox-web`; rot an einem Fehler der Ergebnisprüfung, siehe `tools/ultar-web-br/LIESMICH.md`).
- Unbelegt zur Selbstbeschränkung: ob der Kernel der Box seccomp-Filter hat; der Filter an einem ARM-Kern; WebKit
  unter dem Filter (der Probelauf `tvbox-web-host` läuft unter qemu-user, also ohne Filter, aber seit dieser
  Änderung als Nutzer 65534 statt als root).
- Unbelegt: jeder Lauf mit WebKit – also auch, ob WebKit den Eingabemethoden-Kontext so ruft, wie die C-Schicht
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
