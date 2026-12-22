# Laufzeit für Ultar Web (Buildroot)

Baut WPE WebKit 2.54.3 (nur WPEPlatform), GStreamer, Mesa (nur als Bauvoraussetzung), glibc u. a. für aarch64
(Cortex-A73/A53, Kernel-Header 4.4) – ohne Ubuntu. Getestet mit Buildroot 2026.08.2.

```bash
curl -L https://buildroot.org/downloads/buildroot-2026.08.2.tar.xz | tar xJ
cd buildroot-2026.08.2
make BR2_EXTERNAL=<repo>/tools/ultar-web-br/br-ext O=<out> ultar_aarch64_defconfig
make BR2_EXTERNAL=<repo>/tools/ultar-web-br/br-ext O=<out>        # 16 Threads: ca. 1,5–2 h
```
Daraus baut `tools/release/web-pc.sh <out>` (x86_64) bzw. `tools/release/web-bundle.sh` (ARMv7, TV-Box) den
Engine-Host `ultar-web-engine` und das Bündel unter `/usr/lib/ultar/web`; der Browser selbst (`apps/ultar-web`) ist
ein statisches Rust-Programm und wird nicht gegen diese Laufzeit gebaut (das frühere `scripts/build-ultar-web.sh`
ist abgelöst).
Patches: `0001` (Bau ohne libdrm), `0002` (CPU-Darstellung per `WEBKIT_DISABLE_HARDWARE_ACCELERATION`).
Buildroot wendet Patches ohne Unschärfe an (`patch -F0`, `support/scripts/apply-patches.sh`): ein Patch muss mit
seinen drei Zeilen Kontext genau auf den Quelltext der festgelegten Fassung passen. Nach einem Wechsel der
WebKit-Fassung also die Stelle im ausgepackten Quelltext ändern, mit `diff -u` neu erzeugen und mit
`patch --dry-run -F0 -g0 -p1 -t -N` gegen den unveränderten Quelltext prüfen.
GnuTLS liest die Zertifikate aus `/usr/lib/ultar/web/etc/ssl/certs/ca-certificates.crt` (external.mk).

## ARMv7 für die TV-Box (Zweig `tv-box`)

`ultar_armv7_defconfig` baut dieselbe Laufzeit für die TV-Box RK3128 (`docs/integration/tv-box-rk3128.md`):
Cortex-A7, harte Gleitkomma-ABI, Thumb-2 (WebKits JavaScript-Compiler gibt es auf ARMv7 nur für Thumb-2, sonst
läuft JavaScript im Interpreter) und Kernel-Header 3.10 – Buildroot stellt die C-Bibliothek auf die Header-Fassung
ein, mit neueren Headern endet jedes Programm auf dem Kernel 3.10 der Box mit „kernel too old“. Ohne die
GStreamer-Plug-ins für V4L2 (sie brauchen neuere Header; der Decoder der Box hat eine eigene Schnittstelle), dafür
mit HLS. Gebaut wird im CI-Lauf `tvbox-web` (`.github/workflows/tvbox-web.yml`, nur bei Änderungen in diesem
Ordner; Ergebnis als Artefakte `ultar-web-runtime-armv7` und `ultar-web-sdk-armv7`), `check-runtime.sh` prüft das
Ergebnis (ARMv7, Thumb-2, C-Bibliothek für Kernel 3.10, WPEPlatform in der Engine-Bibliothek, keine fehlende
Bibliothek, Decoder für H.264 und AAC; fehlende Parser für gestückelte Streams nennt es nur).

Stand 11.12.2026: die Konfiguration löst in Buildroot 2026.08.2 auf (Header 3.10, Thumb-2, WPE, GStreamer mit
libav). Der erste CI-Lauf (48859765154) baute in 80 Minuten den Compiler und die Abhängigkeiten von WebKit und
brach beim Patchen von WebKit ab: beide Patches passten nur mit Unschärfe. Sie sind gegen den Quelltext 2.54.3
neu erzeugt und mit dem Aufruf von Buildroot geprüft (lokal, 11.12.2026). Der zweite Lauf (48876502858, 11.12.2026,
1 h 48 min) baute WebKit 2.54.3 für ARMv7 und installierte Engine-Bibliothek, Prozesse und Medien-Plug-ins; er
endete rot, weil `check-runtime.sh` eine eigene Bibliothek `libWPEPlatform-2.0` verlangte – WPEPlatform steckt in
diesem WebKit in `libWPEWebKit-2.0` (`wpe-platform-2.0.pc` nennt sie). Die Prüfung ist berichtigt; dazu kamen die
Plug-ins, die gestückelte Streams brauchen (`audioparsers`, `audiofx`, `mpegtsdemux`, `opus` aus -bad, `subenc`,
`debugutils`; die Auswahl folgt Buildroots eigenem Paket `wpewebkit`). Seitdem lädt der Lauf Laufzeit und SDK hoch,
bevor er sie prüft, und die Prüfung nennt alle Befunde in einem Durchgang: ein Fehler der Prüfung kostet keinen
Bau mehr. Geprüft ist das Skript an einer nachgebauten kleinen ARM-Laufzeit unter qemu-arm. Artefakte gibt es noch
keine, gestartet wurde WebKit noch nicht, auf der Box gelaufen ist davon nichts.
