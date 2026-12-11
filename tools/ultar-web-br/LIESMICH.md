# Laufzeit für Ultar Web (Buildroot)

Baut WPE WebKit 2.54.3 (nur WPEPlatform), GStreamer, Mesa (nur als Bauvoraussetzung), glibc u. a. für aarch64
(Cortex-A73/A53, Kernel-Header 4.4) – ohne Ubuntu. Getestet mit Buildroot 2026.08.2.

```bash
curl -L https://buildroot.org/downloads/buildroot-2026.08.2.tar.xz | tar xJ
cd buildroot-2026.08.2
make BR2_EXTERNAL=<repo>/tools/ultar-web-br/br-ext O=<out> ultar_aarch64_defconfig
make BR2_EXTERNAL=<repo>/tools/ultar-web-br/br-ext O=<out>        # 16 Threads: ca. 1,5–2 h
<repo>/scripts/build-ultar-web.sh <out> aarch64                     # Rust-Kern + Bündel + Filter
```
Patches: `0001` (Bau ohne libdrm), `0002` (CPU-Darstellung per `WEBKIT_DISABLE_HARDWARE_ACCELERATION`).
GnuTLS liest die Zertifikate aus `/usr/lib/ultar/web/etc/ssl/certs/ca-certificates.crt` (external.mk).

## ARMv7 für die TV-Box (Zweig `tv-box`)

`ultar_armv7_defconfig` baut dieselbe Laufzeit für die TV-Box RK3128 (`docs/integration/tv-box-rk3128.md`):
Cortex-A7, harte Gleitkomma-ABI, Thumb-2 (WebKits JavaScript-Compiler gibt es auf ARMv7 nur für Thumb-2, sonst
läuft JavaScript im Interpreter) und Kernel-Header 3.10 – Buildroot stellt die C-Bibliothek auf die Header-Fassung
ein, mit neueren Headern endet jedes Programm auf dem Kernel 3.10 der Box mit „kernel too old“. Ohne die
GStreamer-Plug-ins für V4L2 (sie brauchen neuere Header; der Decoder der Box hat eine eigene Schnittstelle), dafür
mit HLS. Gebaut wird im CI-Lauf `tvbox-web` (`.github/workflows/tvbox-web.yml`, nur bei Änderungen in diesem
Ordner; Ergebnis als Artefakte `ultar-web-runtime-armv7` und `ultar-web-sdk-armv7`), `check-runtime.sh` prüft das
Ergebnis (ARMv7, Thumb-2, C-Bibliothek für Kernel 3.10, keine fehlende Bibliothek, Decoder für H.264 und AAC).

Stand 11.12.2026: die Konfiguration löst in Buildroot 2026.08.2 auf (Header 3.10, Thumb-2, WPE, GStreamer mit
libav); gebaut und auf der Box gelaufen ist davon noch nichts.
