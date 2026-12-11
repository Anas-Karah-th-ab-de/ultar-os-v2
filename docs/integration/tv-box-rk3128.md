# TV-Box RK3128 (Zweig `tv-box`)

Stand: 11.12.2026 · geprüft gegen `main` 1565daba (Zweig `tv-box`, wird nicht nach `main` geführt) · Beleg: gebaut (ARMv7), Linux (Host-Tests), qemu-user (ARMv7-Tests); auf der Box nicht gelaufen

## Zweck

Ultar OS für ältere Android-TV-Boxen, zuerst die MXQ Pro 4K 5G: RK3128A mit vier Cortex-A7 (32 Bit), etwa 1 GB
RAM, WLAN ESP8285, Board ZQ01F, auf ihrem Android-Kernel 3.10. Bedient wird nur mit der Fernbedienung: eine
TV-Startseite mit App-Kacheln und ein einfacher Browser. Nicht dabei: Helfer und Sprachmodell, Texterkennung,
Telefon, Büro, Kamera, Bluetooth, Mobilfunk.

## Aufbau

| Teil | Wo | Was |
|---|---|---|
| Bau | `tools/release/build-tvbox.sh`, `tools/vm/make-vmware.sh` (`MINIMAL=1 TV=1 TREE_ONLY=1`) | Ziel `armv7-unknown-linux-gnueabihf`, statisch gelinkt (`+crt-static`, `cortex-a7`); Systembaum, ext4-Abbild, Rockchip-Recovery-Ramdisk |
| Anzeige | `ultar-hal-gfx` (`fbdev.rs`) | `/dev/fb0`, kein DRM; gezeichnet wird in Software (Mali-400 hat nur einen Android-Treiber) |
| Gemeinsamer Speicher | `ultar-hal-gfx` (`ashmem.rs`, `shm.rs`) | ashmem statt memfd (3.10 hat kein `memfd_create`) |
| Eingabe | `ultar-hal-gfx` (`evdev.rs`, `evdev_devices.rs`) | erkennt eine Fernbedienung an ihren Tasten (`looks_like_remote`) und bildet ihre Codes ab (`remote_code`) |
| Hülle | `platform/ultar-tv`, `rootfs/etc/ultar/services/tv.toml` | TV-Startseite als Vollbild-Fenster (uid 816, cgroup 64 MiB) mit Uhr und Netzanzeige |
| Bildschirmtastatur | `ultar-osk --dpad` (`platform/ultar-desktop`, `osk/dpad.rs`), Dienst `osk.toml` | einzige Tastatur der Fernbedienung: Fokusring über die Tasten, OK tippt |
| Compositor | `platform/ultar-compositor` (`state/shell.rs`, `state/keys.rs`), `--dpad` | Home-Taste (172) geht als `ShellKey` an die Hülle, nie an eine App; Pfeile und OK gehen an die gezeigte Bildschirmtastatur |
| Toolkit | `ultar-surface` (`ui.rs`), `ultar-shell-host`, `ultar-ui` (`focus_with_ring`) | Zurück (158) liest das Toolkit als Escape; die Hülle fängt Pfeile und OK vor dem Toolkit ab |
| Browser | `apps/ultar-web` mit `--dpad` | Reader-Engine (reines Rust) über Tor; Auf/Ab springen von Link zu Link |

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
  setzt den Fokus ins Adressfeld. Alle Seiten gehen über Tor; ohne Tor geht keine Seite hinaus. Die Reader-Engine
  zeigt Text und Links, keine Bilder und keine Skripte.
- **TLS:** Graviola nur auf x86_64 und aarch64 (es hat keinen ARMv7-Code); auf ARMv7 RustCrypto
  (`rustls-rustcrypto` 0.1.0-pre.0, Vorabversion) im Browser und in `ultar-tor`.
- **Bildschirmtastatur:** im TV-Abbild laufen Compositor und `ultar-osk` mit `--dpad`. Die Tastatur zeigt sich für
  jedes Textfeld (die Fernbedienung zählt als Hardware-Tastatur, „automatisch“ hieße sonst nie; „nie“ gilt weiter),
  auch auf dem Sperrbildschirm. Solange sie gezeigt wird, gibt der Compositor Pfeile und OK an sie statt an das
  Feld; Zurück bleibt bei der App (der Browser verlässt damit das Adressfeld, die Tastatur verschwindet). Auf/Ab
  gehen zur Taste der nächsten Reihe, die quer am nächsten liegt (die breite Leertaste ist von jeder Taste darüber
  erreichbar), Links/Rechts folgen dem Bildschirm (Arabisch von rechts). OK tippt die Taste unter dem Fokusring,
  ihre Eingabetaste schickt das Feld ab. Ohne `--dpad` behalten Felder ihre Pfeiltasten.
- musl scheidet aus: `libc::SIOCADDRT` hat dort einen anderen Typ (`netif.rs`); gebaut wird gegen glibc, statisch.

## Prüfung

Am 11.12.2026, Container (x86_64) mit `gcc-arm-linux-gnueabihf` und `qemu-user`:

- Host: `cargo test` für `ultar-hal-gfx`, `ultar-hal-linux`, `ultar-sys`, `ultar-wayland` (183 grün),
  `ultar-tv` (10), `ultar-compositor --test shortcuts` (7), `ultar-shell-host` und `ultar-surface` (33),
  `ultar-ui` Fokus (22), `ultar-init --test shipped_services` (14, mit `tv.toml`), `ultar-compositor --test
  ime_keyboard` (4, darunter `with_a_remote_the_dpad_moves_over_the_shown_keyboard_and_back_stays_with_the_app`),
  `ultar-desktop` osk (14), `ultar-hal-gfx` (58 + 5), `ultar-tv` (12, mit Uhr und Netzanzeige), `ultar-web` Reader-Engine (15,
  darunter `with_a_remote_down_reaches_the_links_and_ok_opens_one`) und `--test clicks` (15, darunter
  `the_back_key_of_a_remote_goes_back_and_leaves_the_address_field`).
- ARMv7 unter `qemu-arm`: `ultar-hal-gfx` und `ultar-hal-linux` (109 grün), `ultar-tv` (12), `ultar-desktop`
  osk (14), `ultar-web` Reader-Engine (15). `ultar-sys` bricht unter qemu-user in `ids_are_switched_and_read_back_or_refused` mit SIGABRT
  ab (ein Thread gibt root ab); auf Hardware nicht geprüft.
- Clippy `-D warnings` für Host und ARMv7, `cargo fmt --check`, `ultar-check`, `tools/doku-check.py`: ohne Befund.
- Gebaut: `ultar-web` für ARMv7 (Release, 15 MB); alle Programme von `build-tvbox.sh` für ARMv7, nach den
  Änderungen an Compositor, Tastatur und Hülle `ultar-compositor`, `ultar-osk`, `ultar-tv` erneut.
- Nicht gelaufen: irgendetwas auf der Box; TLS-Verbindung mit RustCrypto auf ARMv7; Tor auf dem Cortex-A7;
  `ASHMEM_GET_PIN_STATUS` an einem echten ashmem-Gerät (im Container gibt es keins).

## Offen

12.2, 12.3, 12.4, 12.5 in `OFFEN-PLAN.md`; Zeile TV-1 in „In Arbeit“.

## Verlauf

- 11.12.2026: Port nach ARMv7 mit ashmem (3f43226e), Abbild-Bau (dd685a08), Härtung von ashmem und 32-Bit-Eingabezeit
  (cba62afb), dann Fernbedienung, TV-Startseite `ultar-tv` und Browser mit D-Pad (6b06bcc3); danach
  Bildschirmtastatur mit dem Steuerkreuz (12.1), Uhr und Netzanzeige, Pin-Prüfung für ashmem.
