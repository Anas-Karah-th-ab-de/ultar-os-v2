# WPE WebKit als volle Engine des Browsers auf der TV-Box (`external/wpe-host`, `system/hal/ultar-hal-wpe`)

Stand: 11.12.2026 · geprüft gegen `main` 6b4fbf3f (Zweig `tv-box`, wird nicht nach `main` geführt) · Beleg: Linux (Host-Tests ohne WebKit), qemu-user (ARMv7-Tests ohne WebKit), gebaut (C-Schicht gegen die Kopfdateien von WPE WebKit 2.54.3 übersetzt, nicht gelinkt); mit WebKit und auf der Box nicht gelaufen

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
| Verbindung | `apps/ultar-web/src/ipc/host.rs` (`HostLink`) | Host-Ende des Protokolls: Befehle lesen, Ereignisse und Deskriptoren (`SCM_RIGHTS`) senden |
| Browser | `apps/ultar-web` (`engine::remote::HostConfig` mit `direct`, `spatial`; `bin/ultar-web.rs` `start_box_engine`) | startet den Prozess auf der Box mit `--direct --spatial --no-cell` |
| Bau und Probelauf | `.github/workflows/tvbox-web-host.yml`, `external/wpe-host/examples/shot.rs` | baut den Prozess für ARMv7 gegen das SDK des letzten erfolgreichen Laufs von `tvbox-web` und zeigt eine erste Seite: Laufzeit als Wurzeldateisystem, ARM-Programme über qemu-user; die Seite muss ihr Skript ausführen (Titel `js-42`) und in den richtigen Farben ankommen |

Schichtregel (`tools/check-layers.toml`): `external` darf `system/hal/ultar-hal-wpe` und `system/hal/ultar-hal-gfx`
benutzen; der Browser fragt die Größe geteilten Speichers über `ultar_surface::shared::len` (ashmem auf Kerneln ohne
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
- **Keine Zelle.** Der Prozess startet nur mit `--no-cell`; die Zellen-Optionen des Servo-Hosts lehnt er ab, statt
  sie zu übergehen. WebKits eigener Sandbox ist im Bau der Laufzeit aus. Der Browser startet die volle Engine der
  Box deshalb nur mit dem Entwicklungsschalter `--no-cell` (`ultar-web --direct --no-cell`); ohne ihn bleibt die Box
  bei der Reader-Engine, die keinen Code einer Seite ausführt.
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

- Linux: `cargo test` in `external/wpe-host` – 31 grün (29 am Abend, 2 zur Meldung der Textfelder in der Nacht).
  Der Engine-Prozess läuft dabei gegen einen Ersatz für WebKit und gegen das echte Browser-Ende (`RemoteEngine`):
  neuer Tab versteckt, Bild als geänderte Zeilen mit Deskriptor-Übergabe, Rückstau, unbekannte Tabs, Tab-Grenze,
  Download-Name, Berechtigung, Textfeld der Seite, `Quit` und abgerissene Verbindung, dazu ein Lauf von `Ready` bis
  `Quit` mit dem Prozess in eigenem Thread.
- qemu-user (ARMv7): dieselben 31 Tests grün.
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
  nicht gelaufen: es gibt noch keine fertige Laufzeit.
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
