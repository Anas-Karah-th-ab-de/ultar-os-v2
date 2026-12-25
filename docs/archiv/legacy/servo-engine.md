# Servo als volle Engine des Ultar Browsers (`external/servo-host`)

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

**Entfernt am 21.12.2026** (Entscheidung des Inhabers, OFFEN-PLAN 2.10: Servo wird aufgegeben, WPE WebKit ist die
einzige Browser-Engine, `integration/wpe-engine.md`). Der beschriebene Code (`external/servo-host`, die Bau- und
Bündelskripte, `tools/kern-test/servo-run.sh`, das Paket `servo-laufzeit`) ist nicht mehr im Repository; letzter Stand
im Git-Verlauf vor dem Zweig `offen/ent1-entscheidungen`. Nur noch als Verlauf lesen.

Stand: 05.12.2026 · geprüft gegen `main` 4eee87dd · Beleg: QEMU (28.11.2026, `tools/kern-test/servo-run.sh`: `SERVO: ALLES OK`, über das Prüfprogramm `shot`; nicht in `ci.sh`)

## Zweck

Der Browser (`apps/ultar-web`, `docs/integration/ultar-web.md`) zeigt Seiten mit **Servo** (HTML, CSS, JavaScript mit
SpiderMonkey-JIT, WebRender): ein eigener Prozess `ultar-web-engine`, den der Browser startet und über
das vorhandene Protokoll (`apps/ultar-web/src/ipc`, Version 1) steuert. Bilder kommen als geteilter
Speicher (memfd + `SCM_RIGHTS`), nur geänderte Zeilen. Servo kommt unverändert von crates.io
(`servo` 0.8.0, MPL-2.0).

## Aufbau

| Teil | Datei | Aufgabe |
|---|---|---|
| Start | `src/main.rs`, `src/args.rs` | nur die Optionen, die `HostConfig::args` schreibt; ohne Tor-Weg startet er nicht (`--proxy` bei `--no-cell`, sonst `--proxy-socket` in der Zelle: `src/cell/`, `src/relay.rs`) |
| Verbindung | `src/link.rs` | Befehle lesen (nie blockierend), Ereignisse senden, Bildpuffer mit `SCM_RIGHTS` |
| Engine | `src/host.rs` | ein Servo, ein Software-Zeichenkontext, eine Web-Ansicht je Tab (entsteht mit der ersten Adresse); zeichnet den sichtbaren Tab erst, wenn der Browser das letzte Bild gelesen hat (`FrameDone`) |
| Rückmeldungen | `src/delegate.rs` | Adresse, Verlauf, Titel, Laden, neue Fenster (werden Browser-Tabs), Rechte (Kamera, Mikrofon, Standort, Mitteilungen → Frage im Browser), Absturz; nur `http`, `https`, `blob` und `about:blank` als Seiten |
| Bilder | `src/frames.rs` | RGBA → BGRX, nur geänderte Zeilen schreiben, Schadensband melden |
| Eingabe | `src/input.rs` | Zeiger, Rad, Tasten (evdev → DOM `code`/`key`, Zeichen wie getippt – auch Arabisch) |
| Persona | `src/persona.rs`, `src/persona.js` | siehe unten |
| Aufwecken | `src/waker.rs` | Servo weckt die Schleife über eine Pipe |

Protokoll-Erweiterung im Browser: `Command::decode` (Host-Seite) mit Rundlauf-Test; `HostConfig` hat
`proxy`; der Host bekommt nur `TZ=UTC` und `LANG=en_US.UTF-8` als Umgebung.

### Anonymität

- **Netz:** Servos Proxy-Einstellung zeigt auf den neuen HTTP-`CONNECT`-Port von `ultar-tor`
  (`Tor::http_proxy_url`, mit dem Geheimnis der App). Der Port weist dieses Gerät und das lokale Netz ab und
  geht nur über Tor hinaus, ein Tor-Kreis je Website. TLS bleibt zwischen Servo und der Seite.
  HTTP wird auf HTTPS gehoben (`.onion` bleibt HTTP).
- **Persona** wie beim Lese-Modus: Tor-Browser-Kennung (Firefox/Windows), `en-US`, UTC, Bildschirm
  1400×900, 4 Kerne, Plattform `Win32`; Uhr in 100-ms-Schritten (`performance.now`); Canvas lässt sich
  nicht auslesen (leeres Bild gleicher Größe); Standort nur der erfundene Ort der Sitzung (nach Erlaubnis).
- **Abgeschaltet:** WebRTC, Bluetooth, Gamepads, WebGPU, WebXR, Service Worker, Lesen der Zwischenablage,
  Entwicklerwerkzeuge.
- **Nichts bleibt:** Cookies, Speicher, Cache nur im Speicher (`temporary_storage`).

### Zelle

Der Host baut seine Zelle selbst, bevor Servo startet (`src/cell/`, zwei Stufen wie der Starter, ohne
`unsafe`): neue Namensräume für Mounts, Prozesse, IPC und **Netz** (nur ein privates Loopback), tmpfs-Wurzel
mit dem Bündel nur lesbar, Profil und Downloads schreibbar (nie ausführbar), `/dev`-Knoten, `/proc`, `/tmp`,
`pivot_root`, keine neuen Privilegien, alle Capabilities (Ultar: alle Rechte) abgelegt, Speichergrenze als
Gruppe. Die Zelle hat **kein Netz**: Servos Proxy zeigt auf einen Loopback-Port **in** der Zelle, ein
Relais (`src/relay.rs`) kopiert auf den **Unix-Socket** `--proxy-socket` (`ultar-tor`, dritte Front,
Modus 0600, ohne Geheimnis). Direkte Verbindungen (WebSockets in Servo 0.8) finden keine Route. Jeder
Fehler beendet den Host vor Servo. Einzelheiten und der Stand auf dem Ultar-Kern: `docs/integration/servo-cell.md`.

### Regeln für den Bau

Arti (Tor) und Servo dürfen **nicht im selben Programm** gebaut werden: Arti schaltet in `derive_more` das
Merkmal `eq` ein; WebRender bindet `derive_more` mit `#[macro_use]` ein – dann ersetzt dessen `PartialEq`
das eingebaute, und WebRender bricht ab („constant of non-structural type“). Deshalb: `ultar-web` hat das
Merkmal `tor` (Standard, nur das Programm `ultar-web` braucht es); der Host nutzt die Bibliothek ohne Tor.
Für Tests liefert `ultar-tor-port` (Werkzeug in `platform/ultar-tor`) die Tor-Ports als eigener Prozess.

`Tor::start` installiert Graviola bzw. RustCrypto als Krypto-Anbieter für rustls, wenn die App keinen gesetzt hat
(ohne das brach der erste Tor-Verbindungsaufbau ab; das betraf auch den Lese-Modus des Browsers).

```text
scripts/build-servo-engine.sh                      # ultar-web-engine (Release, ~25 min beim ersten Mal)
scripts/build-servo-engine.sh --shot ADRESSE OUT.png  # dazu eine Seite über Tor als Bild
scripts/build-servo-engine.sh --media              # mit Ton und Video (GStreamer)
```

Builder: clang, python3, cmake, Entwicklerpakete für fontconfig/freetype/EGL (für den Bau; das Ultar-Bündel
bringt seine eigenen Bibliotheken, siehe offen). Ziel-Ordner `TARGET` (Standard `/root/ultar-servo/target`).

```text
scripts/build-servo-engine.sh --shot ADRESSE OUT.png --cell   # eine Seite durch die Zelle und Tor (root)
ULTAR_WEB_ENGINE=…/ultar-web-engine cargo test --release --test cell   # Prüfung von innen (root)
```

Der Gast-Prozessor in QEMU ist Nehalem: der Kern rettet
die breiten Vektor-Register nicht, deshalb erzeugt llvmpipe nur 128-Bit-Code (`LP_NATIVE_VECTOR_WIDTH=128`,
vom Host gesetzt). Das Bündel, sein Bau und die Annahmen stehen in `servo-bundle.md`.

## Verhalten und Grenzen

- **Zelle auf dem Ultar-Kern:** nach dem Code verweigert der Host dort weiter den Start mit Zelle (der Kern nimmt
  `CLONE_NEWNET` inzwischen an, `CLONE_NEWIPC` nicht – `servo-cell.md`); nicht gelaufen. Entwicklung:
  `ultar-web --no-cell`.
- **Ton und Video:** Merkmal `media` (GStreamer): die Tonsenke schreibt in einen Medien-Strom des
   Tonservers (`ultar-audiod`, Socket `--audio-socket`, Standard `/run/ultar/audio/app.browser.sock`;
   `src/pcm.rs`, `src/media/gst.rs`, Einheitentests mit einem Stand-in-Server grün). Der Host hat
  kein Kernel-Recht `sound`. `ultar-web` gibt `--audio-socket` mit und legt
   den Socket der Zelle (`audio.sock`) über ein Relay an `app.browser.sock`; `audiod` nimmt die Benutzer-ID
   von `app.browser` vom Launcher. Test `ultar-audiod/tests/browser_sound.rs` mit dem echten Host:
   `<audio>` einer Seite, ohne Zelle 24 s, 880 Hz Amplitude 0,500, Spitze 0,501; in der Seitenzelle
   25 s, 880 Hz Amplitude 0,500, Spitze 0,501. Die Zelle braucht `XDG_CACHE_HOME=/tmp` (sonst
   bricht der Download-Puffer von GStreamer ab). Kein Ton auf echter Karte gehört.
  Das Bündel hat kein `lib/gstreamer-1.0` (GStreamer samt Plug-ins als Pakete: nicht gebaut); Ton auf dem Kern
  nicht gehört. YouTube & Co.
   brauchen MSE, das Servo nicht hat. Medien-Dokumente starten nicht von selbst (Klick auf Abspielen nötig).
- Auswahllisten (`<select>`), Datei-Auswahl, Dialoge (`alert`), Kontextmenüs der Seite: der Host
  beantwortet sie mit dem Standard; der Browser bräuchte dafür eigene Protokoll-Nachrichten.
- Downloads, Zähler des Tracking-Schutzes, Zwischenablage: nicht über die Engine angebunden. CJK-/Thai-Schrift fehlt
  im Bündel (`--fonts` nimmt weitere Schriften auf, Lizenz und Quelle nicht gewählt).
- Wikipedia-Symbole (CSS `mask-image`) zeichnet Servo als schwarze Flächen – Grenze von Servo 0.8.
- iris (Grafikkarte) ungetestet; das Bündel ist unsigniert (`servo-bundle.md`).

## Prüfung

**Linux (28.11.2026, Builder 192.168.100.12, ohne Bildschirm):**
- `examples/shot` als Browser-Seite → Host → Tor-Port → Internet: `https://example.org/` in 11 s (davon
  Tor-Aufbau), `https://ar.wikipedia.org/wiki/سوريا` in 14 s – Arabisch richtig geformt und von rechts nach
  links, Bilder (SVG, PNG), Tabellen. Titel, Adresse, sichere Verbindung und Fortschritt kommen als
  Ereignisse. Host bereit nach 35–80 ms.
- `examples/window`: das **ganze Browser-Fenster** (Tabs, Adressfeld, Schutz-Knopf, Seite) über Servo, ohne
  Bildschirm gezeichnet – Arabisch dunkel und Englisch hell (`win-ar-dark.png`, `win-en-light.png`).
  (Das Adressfeld zeigt arabische Buchstaben statt `%D8%AF…`: `url::readable`, Richtungszeichen bleiben maskiert.)
- Mit `--media` (GStreamer): `flower.mp4` (H.264) von MDN über Tor geladen und das Videobild gezeichnet.
  Ton auf dem Builder ohne Soundkarte nicht hörbar (ALSA/PipeWire fehlen dort).

**Ultar-Kern (QEMU/KVM, 28.11.2026):** die Engine läuft auf dem Ultar-Kern (Kern-Image des Repos, Wurzel-Platte ext4 mit dem Bündel
`/usr/lib/ultar/web`). `tools/kern-test/servo-run.sh` startet den Kern, lädt über `ultar-tor-port` die Seite
`https://example.org/` und bekommt das PNG über die serielle Leitung zurück; das Urteil fällt der Host-Rechner
aus dem PNG selbst. Beleg des letzten Laufs: `SERVO: ALLES OK (1280x800 PNG of https://example.org/: 34927
pixels differ from the background colour eeeeee, 1161 colours)` – Latein, Arabisch und Kyrillisch sind
gezeichnet, Thai erscheint als Kästchen (keine Schrift im Bündel).
`servo-run.sh` ist nicht in `tools/kern-test/ci.sh` eingebunden. Belegt ist der Start durch `shot`, nicht durch den
Browser `ultar-web`.

## Offen

- siehe OFFEN-PLAN 2.5a – Bündel unsigniert und nicht veröffentlicht.
- siehe OFFEN-PLAN 2.5b – Start der Engine durch den Browser auf dem Kern.
- siehe OFFEN-PLAN 2.8 – Zelle der Browser-Engine auf dem Ultar-Kern.
- siehe OFFEN-PLAN 2.9 – GStreamer samt Plug-ins als Pakete nicht gebaut.
- siehe OFFEN-PLAN 2.10 – Engine: Auswahllisten (`<select>`), Datei-Auswahl, Dialoge (`alert`), Kontextmenüs der Sei.

## Verlauf

- 28.11.2026: Entscheidung des Inhabers für den vollen Browser mit Servo (`servo` 0.8.0 von crates.io, unverändert);
  der frühere WPE-Plan wird nicht verfolgt.
