# Laufzeit-Bündel der Servo-Engine (`/usr/lib/ultar/web`)

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

**Entfernt am 21.12.2026** (Entscheidung des Inhabers, OFFEN-PLAN 2.10: Servo wird aufgegeben, WPE WebKit ist die
einzige Browser-Engine, `integration/wpe-engine.md`). Der beschriebene Code (`external/servo-host`, die Bau- und
Bündelskripte, `tools/kern-test/servo-run.sh`, das Paket `servo-laufzeit`) ist nicht mehr im Repository; letzter Stand
im Git-Verlauf vor dem Zweig `offen/ent1-entscheidungen`. Nur noch als Verlauf lesen.

Stand: 05.12.2026 · geprüft gegen `main` 4eee87dd · Beleg: QEMU (28.11.2026, `tools/kern-test/servo-run.sh`: `SERVO: ALLES OK`; nicht in `ci.sh`)

## Zweck

Das Bündel ist alles, was `ultar-web-engine` (siehe `servo-engine.md`) zum Laufen braucht – gebaut aus
Original-Quellen mit `tools/ultar-paketbau`, nichts vom Wirtsrechner. Es liegt an einem festen Platz im
Systemabbild, die Engine findet ihre Bibliotheken selbst, es wird nichts exportiert (kein `LD_LIBRARY_PATH`).

## Aufbau

```text
/usr/lib/ultar/web/
  libexec/ultar-web-engine     Interpreter = Lader des Bündels, RUNPATH $ORIGIN/../lib (patchelf)
  lib/                         glibc + Lader, libstdc++, libgcc_s, zlib, bzip2, libpng, brotli, expat,
                               freetype, fontconfig, libdrm, Mesa (libEGL, libgbm, libgallium: llvmpipe, iris),
                               libwayland-client (Platzhalter, s. u.)
  share/fonts/noto, extra      Noto Sans, Naskh, Kufi Arabic (Repo), weitere Schriften mit --fonts
  share/ssl/cacert.pem         Zertifikate (Mozilla-Liste des Bauers, `--cacert`)
  etc/fonts/fonts.conf         fontconfig kennt nur die Schriften des Bündels
  share/licenses               OFL der Schriften
```

### Pakete (`tools/ultar-paketbau/pakete/servo-laufzeit`)

Ein Rezept mit Prefix `/usr/lib/ultar/web` (der Bauer erlaubt neben `/pkg/<id>` auch `/usr/lib/ultar/<name>`).
Werkzeuge: wie `grafik-laufzeit`, dazu gperf, gmp, mpfr, mpc. Laufzeit-Teile: glibc, **gcc-runtime 15.2.0**
(nur `libstdc++.so.6` und `libgcc_s.so.1` aus den GCC-Quellen; Lizenz GPLv3 **mit GCC Runtime Library
Exception**, die das Weitergeben der Bibliotheken zusammen mit beliebiger Software erlaubt – Lizenztext liegt
in den GCC-Quellen als `COPYING.RUNTIME`; nach dem Wissen des Autors, im Quelltext nicht erneut nachgelesen, kein Rechtsrat), zlib, bzip2, libpng, brotli, expat, freetype, fontconfig,
libdrm, Mesa 26.3.1 mit EGL (surfaceless + GBM), llvmpipe über statisch gelinktes LLVM 23.1.6 und iris.
Prüfungen im Rezept: `egl-probe` (EGL-Display ohne Fenster, Rot gezeichnet und zurückgelesen: „EGL: llvmpipe
ok“, Renderer „llvmpipe (LLVM 23.1.6, 256 bits)“) und `fc-list --version` (fontconfig 2.16.0).

### Bau des Bündels

```text
scripts/bundle-servo-engine.sh --runtime <paketbau work>/out/usr/lib/ultar/web \
    --engine $TARGET/release/ultar-web-engine [--out DIR] [--fonts DIR] [--cacert FILE] [--tests FILE...]
```

Das Skript sammelt, setzt Lader und RUNPATH der Engine, legt Schriften, Schrift-Konfiguration und
Zertifikate dazu und **prüft jede ELF-Datei** (readelf/objdump): Lader und Laufpfade nur im Bündel, jede
NEEDED-Bibliothek vorhanden, keine zu neuen GLIBC-/GLIBCXX-Versionen, und der Lader des Bündels listet die
Engine ohne Umgebung vollständig auf. Letzter Lauf: `BUNDLE: OK … (276M), 107710324 bytes packed, 304
objects checked`, Probleme 0. Ergebnis: `usr/…`, `CHECK.txt` und ein **unsigniertes** Paar
`servo-bundle-<v>.manifest.toml` + `.payload.tar.gz` (Art `runtime`; Signatur nur auf dem Release-Server;
ob der Store die Art `runtime` annimmt, ist nicht geprüft).

### Was der Host selbst setzt (`external/servo-host/src/runtime.rs`)

Liegt das Programm in `<Wurzel>/libexec/` mit `lib/` und `etc/fonts/fonts.conf`, setzt der Host vor Servo:
`FONTCONFIG_FILE`/`FONTCONFIG_PATH` (immer), `MESA_SHADER_CACHE_DISABLE`, `MESA_GLSL_CACHE_DISABLE`
(immer), `EGL_PLATFORM=surfaceless`, `LIBGL_ALWAYS_SOFTWARE=1`, `LP_NATIVE_VECTOR_WIDTH=128`,
`SSL_CERT_FILE` (Vorgaben, ein von außen gesetzter Wert gewinnt) und, falls `lib/gstreamer-1.0` da ist, die
`GST_*`-Pfade. Außerhalb eines Bündels ändert sich nichts. 8 Einheitentests.

### Platzhalter für libwayland-client

surfman (Servos Grafik-Schicht) versucht zuerst Wayland; die Rust-Bibliothek `wayland-sys` bricht aber mit
einem Panic ab, wenn `libwayland-client.so` fehlt, statt auf die Anzeige ohne Fenster zurückzufallen. Das
Ultar-System hat keinen Wayland-Server. Das Bündel bringt deshalb eine winzige Ersatz-Bibliothek
(`pakete/servo-laufzeit/pruefung/wayland-client-stub.c`, wird beim Bündeln mit gcc gebaut), die jede von
`wayland-sys` gesuchte Funktion anbietet und „keine Anzeige“ meldet; surfman fällt dann über X11 (Xlib
fehlt ebenfalls, Fehler) auf die EGL-Anzeige ohne Fenster zurück. Es ist kein Wayland-Ersatz.

### Ton

`external/servo-host/src/pcm.rs`: Schreib-Logik für `/dev/ultar/pcm` (48 kHz, 16 Bit, 2 Kanäle, nicht
blockierend: ein volles Gerät lässt den Rest fallen, halbe Frames werden zu Ende geschrieben, ein dauerhaft
fehlendes Gerät wird als „weg“ gemeldet). `src/media/gst.rs`: GStreamer-Senke `ultarpcmsink` (BaseSink,
S16LE/48000/2), Rang 356, registriert in `media::install()` beim Start, nur mit Merkmal `media`.
Einheitentests: 10 (Logik, mit Schreib-Attrappe) + 3 (Senke: Registrierung, Pufferfluss zum Knoten,
Verwerfen ohne Gerät).

## Verhalten und Grenzen

- GStreamer (base, good, matroska, isomp4, vpx, dav1d/libav, opus) als Pakete: nicht gebaut; das Bündel hat kein
  `lib/gstreamer-1.0`. Ton auf dem Kern: nicht belegt.
- Noto Serif und CJK/Thai-Schrift: nicht im Bündel (Lizenz OFL erlaubt es, Quelle nicht gepinnt).
- iris: gebaut, nie benutzt (die Messrechner-GPU gehört einem anderen Team); nur llvmpipe belegt.
- Bündel unsigniert; Annahme der Art `runtime` im Store ungeprüft; Start der Engine durch den Browser auf dem
  Kern ungeprüft (belegt ist `shot`, das die Engine als Kind startet).
- Quell-Prüfsummen einiger Tarballs (bzip2, gmp, mpfr, mpc, gcc) sind „wie geladen“, nicht gegen
  Entwickler-Signaturen geprüft; `Cargo.lock` von `servo-host` ist nicht eingecheckt.
- Annahme, kein Fund: Der Kern rettet keine AVX-Register, darum Nehalem-CPU und 128-Bit-llvmpipe.

## Prüfung

`tools/kern-test/servo-run.sh --bundle DIR --kernel ultar-kern.efi` baut ein Wurzel-Abbild (ext4 mit dem
Bündel, `/etc/passwd`, `group`, `nsswitch.conf`, `resolv.conf`, `/tmp`), startet QEMU/KVM (q35, OVMF, virtio-blk,
user-Netz, Gast-CPU Nehalem, seriell in eine Datei) und lässt den Selbsttest des Kerns das Programm
`tests/shot` ausführen: `shot` startet `ultar-tor-port` (Tor-Anschluss) und die Engine, lädt die Seite und
schickt das PNG Base64-kodiert über die serielle Leitung. Das Urteil `SERVO: ALLES OK` kommt nur, wenn der
Host-Rechner aus diesem PNG mindestens 300 Pixel findet, die vom Hintergrund abweichen.

Beleg (Lauf vom 28.11.2026): Engine bereit nach 0,48 s, Seite `https://example.org/` über Tor in 31 s geladen,
`SHOT-PIXELS: 34927 of 1024000`, `SERVO: ALLES OK (1280x800 PNG … 1161 colours)`. Das Bild zeigt den Text der
Seite in Latein, Arabisch (mit Verbindungen), Kyrillisch; Thai als Kästchen. Vorausgesetzt im Wurzel-Abbild:
`/etc/passwd`/`group` (Tor-Port), der Wayland-Platzhalter, der Zertifikatsspeicher (Servos Verifizierer bricht
ohne ihn ab).

Im Lauf meldete der Kern einmal `getrusage` (Nr. 98) als nicht umgesetzt (ohne Folge; der Aufruf ist seither
gebaut, OFFEN-PLAN „Erledigt“ 3.4), sonst keine fehlenden Aufrufe. `servo-run.sh` ist nicht in
`tools/kern-test/ci.sh` eingebunden; seit dem 28.11.2026 ist kein weiterer Lauf festgehalten.

## Offen

- siehe OFFEN-PLAN 2.5a – Bündel unsigniert und nicht veröffentlicht.
- siehe OFFEN-PLAN 2.5b – Start der Engine durch den Browser auf dem Kern.
- siehe OFFEN-PLAN 2.9 – GStreamer samt Plug-ins als Pakete nicht gebaut.
