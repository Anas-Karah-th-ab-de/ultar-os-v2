# Eigener Treiber für den Mali-400 der TV-Box (`system/hal/ultar-hal-mali`)

Stand: 12.12.2026 · geprüft gegen Zweig `tv-box` b2880e8 (wird nicht nach `main` geführt) · Beleg: Linux x86_64 (15 Tests der Emulation gegen einen Ersatz des Chips), auf der Box (Kernel 3.10.104, Mali-400 MP2, `ultar-mali-probe` am 12.12.: Handschlag API 900, Speicher anlegen, abbilden, schreiben, lesen, freigeben; Puffer als ION-dma-buf gebunden, abgebildet, ausgeführt und zweimal eingeführt; Ereignis-Thread endet; Fragment-Aufträge über die Lima-Schnittstelle auf beiden Kernen: 1280×720 in 2,5–5 ms, 1920×1088 in 7–8 ms beschrieben; Mesa lima 25.2.8 darauf: Dreieck mit OpenGL ES 2 über GBM/EGL pixelgenau, 500 Bilder ohne Fehler, 1920×1080 in 1,4 ms je Bild – `tools/tvbox-gpu/limatest.c`; WebKit im Browser rendert über den Chip: Google- und Wikipedia-Seite gezeichnet, alle Aufträge mit Erfolg beendet; die YouTube-Wiedergabeseite bleibt nach den ersten Bildern stehen)

## Zweck

Die Box (`tv-box-rk3128.md`) hat einen Mali-400 MP2 (2 Fragment-Kerne, GP 0x0b070101, PP 0xcd070101, 297 MHz).
Ihr Kernel 3.10 trägt nur den Herstellertreiber (Utgard r7p0, Gerät `/dev/mali`, UK-API 900) – kein DRM, kein
lima. Die passenden ARM-Bibliotheken (`libmali-utgard-400-r7p0`) sind für diese Box unbrauchbar: die fbdev-Bauten
von radxa und Rockchip stürzen in `_egl_get_display` ab (sie suchen ein Symbol, das sie nicht ausführen), die Bauten
von tsukumijima/libmali-rockchip verlangen DRM (geprüft am 12.12.). Mesa hat mit **lima** einen freien Treiber für
genau diesen Chip – OpenGL ES 2 samt Shader-Übersetzern –, der aber die Lima-DRM-Schnittstelle des neuen Kernels
erwartet.

Diese Crate schließt die Lücke im Nutzerraum: sie spricht die Schnittstelle des Herstellertreibers und bietet darauf
die Lima-Schnittstelle an. Mesa lima läuft so unverändert auf dem Kernel der Box.

## Aufbau

| Teil | Ort | Aufgabe |
|---|---|---|
| Herstellerschnittstelle | `src/uk.rs` | Strukturen und Anfrage-Nummern der UK-API 900, aus den Kopfdateien des Rockchip-Kernels 4.4 (`drivers/gpu/arm/mali400/mali/include/linux/mali/`) mit dem ARMv7-Compiler ausgemessen; Größen und Lagen zur Übersetzungszeit geprüft |
| Lima-Schnittstelle | `src/lima.rs` | die DRM-Anfragen, die Mesa lima und libdrm senden (`lima_drm.h`, `drm.h`) |
| Adressraum | `src/vaspace.rs` | Grafikadressen je Sitzung, seitenweise, 0x1000_0000–0x7000_0000 (bleibt als 32-Bit-`mmap`-Versatz positiv) |
| Übersetzung | `src/translate.rs` | Lima-Rahmen in Herstelleraufträge: GP 6 Register 1:1; PP 23 Register, die Adressen von Kern 0 im Rahmen (`FRAME` 0x00, `STACK` 0x30), die der Kerne 1…n in `frame_registers_addr_frame/_stack`, Write-back-Einheiten 3×12 |
| Emulation | `src/emu.rs` | Puffer, Kontexte, Aufträge mit Reihenfolge, Warten, Sync-Objekte; hinter dem Merkmal `Backend`, daher ohne Chip prüfbar |
| Gerät | `src/device.rs` | die echte Sitzung auf `/dev/mali`, ION (`/dev/ion`) für Puffer |
| Anfragen | `src/drm.rs` | entschlüsselt die Argumente der DRM-Anfragen, ruft die Emulation |
| Zwischenschicht | `src/preload.rs` (Merkmal `preload`, `libultar_hal_mali.so`) | vorgeladen: Öffnen des Render-Knotens (`ULTAR_MALI_NODE`, Vorgabe `/dev/dri/renderD128` – auf der Box frei) wird eine Sitzung auf `/dev/mali`; `ioctl` auf diesem Deskriptor geht an die Emulation; `dup`/`fcntl` werden mitverfolgt; `mmap` eines dma-buf-Puffers geht an dessen Deskriptor |
| Probe | `src/bin/ultar-mali-probe.rs` | prüft den Chip am Gerät, Rückgabe 0 nur wenn jeder Schritt gelingt |

## Verhalten und Grenzen

| Lima / DRM | auf dem Herstellertreiber |
|---|---|
| `DRM_IOCTL_VERSION` | Name `lima`, Version 1.0 – Mesa nimmt dann feste Tile-Heaps (der Herstellertreiber kann sie nicht wachsen lassen) |
| `LIMA_GET_PARAM` | GPU Mali-400, Zahl der PP-Kerne aus `PP_NUMBER_OF_CORES_GET`, Versionen aus `*_CORE_VERSION_GET` |
| `LIMA_GEM_CREATE` | ION-Puffer (Heap vmalloc, Bit 4; sonst CMA, Bit 0) als dma-buf, mit `MEM_BIND` (Backend DMA_BUF) an eine eigene Grafikadresse; ohne ION `MEM_ALLOC` (privater Speicher) |
| `LIMA_GEM_INFO` | Grafikadresse; Abbildungsversatz = Adresse |
| CPU-`mmap` | dma-buf-Puffer über ihren eigenen Deskriptor (der Herstellertreiber bildet gebundenen dma-buf-Speicher nicht ab: `EFAULT`, am Gerät gesehen); privater Speicher über `/dev/mali` mit Versatz = Adresse |
| `GEM_CLOSE` | wartet auf die Aufträge des Puffers, `MEM_UNBIND` bzw. `MEM_FREE` |
| `PRIME_FD_TO_HANDLE` | Größe über `MEM_DMA_BUF_GET_SIZE` (der Kernel 3.10 kann auf dma-buf nicht `lseek`en), Bindung wie oben; derselbe Puffer bekommt dieselbe Nummer – erkannt über `ION_IOC_IMPORT`, weil der Kernel 3.10 allen dma-bufs dieselbe Inode gibt |
| `PRIME_HANDLE_TO_FD` | Duplikat des dma-buf-Deskriptors; privater Speicher: `ENOSYS` |
| `LIMA_GEM_SUBMIT` | `GP2_START_JOB` / `PP_START_JOB`; die Reihenfolge zu früheren Aufträgen (Schreiber vor Lesern, Leser vor dem nächsten Schreiber, `in_sync`) als Zeitleisten-Punkte des Herstellerzauns (`fence.points[GP/PP]`), der Punkt jedes Auftrags kommt über `timeline_point_ptr` zurück |
| `LIMA_GEM_WAIT`, `SYNCOBJ_*` | eigene Sync-Objekte im Nutzerraum; ein Thread liest `WAIT_FOR_NOTIFICATION` (Ende von GP/PP, Abbruch); Sync-Dateien werden beim Einführen abgewartet, Ausführen nicht angeboten |
| Tile-Heap voll (`GP_STALLED`) | Mesa nimmt bei Version 1.0 einen festen Heap von 1 MiB; läuft er über, bekommt der GP-Auftrag per `GP2_SUSPEND_RESPONSE` (`RESUME_WITH_NEW_HEAP`) ein weiteres Stück von 1 MiB aus dem Chip-Speicher, bis 15 Stücke (16 MiB, wie Mesas wachsender Heap); erst danach Abbruch (als fehlgeschlagen gezählt). Die Stücke gehören zum Heap (Startadresse aus `tile_heap_start` des GP-Rahmens), werden im nächsten Bild desselben Heaps wiederverwendet – dessen GP-Auftrag startet erst nach den PP-Aufträgen des vorigen (Pufferordnung) – und mit dem Heap freigegeben |

## Prüfung

- Host: `cargo test -p ultar-hal-mali` (16 Tests: Adressraum, Übersetzung, Reihenfolge über Zäune, Warten mit
  Zeitgrenze, Sync-Objekte, wachsender Tile-Heap und Abbruch, dma-buf-Puffer mit Ein- und Ausführen, Anfragen samt `DRM_IOCTL_VERSION` in
  beiden Durchgängen von libdrm); Zwischenschicht unter Linux vorgeladen (andere Dateien unberührt).
- Box: `ld-linux-armhf.so.3 --library-path /usr/lib/ultar/web/lib /usr/lib/ultar/web/libexec/ultar-mali-probe`
  (am 12.12. von Hand nach `/android/ultar-tv` gelegt). Sie schickt auch Fragment-Aufträge ohne Polygone über die
  Lima-Schnittstelle an den Chip (jede Kachel mit der Löschfarbe gefüllt und zurückgeschrieben, Kacheln auf beide
  Kerne verteilt wie bei Mesa) und prüft jedes Bildpunkt: 64×64, 1280×720, 1920×1080 und 1920×1088 richtig
  (seit 13.12. mit Mesas Rahmenwerten; vorher scheiterte 1080 an einer zu kleinen Bounding Box der Probe).
  `limatest Bilder Breite Höhe Dreiecke` (`tools/tvbox-gpu/limatest.c`) prüft Mesa lima über den Treiber; mit
  vielen Dreiecken je Bild auch den wachsenden Tile-Heap (`ULTAR_MALI_TRACE=1` zeigt `heap +1 MiB`).
- Bau: `tools/release/build-tvbox.sh` baut Bibliothek und Probe mit dem Bündel (`WEB_BUNDLE`) gegen dessen C-Bibliothek
  und legt sie nach `/usr/lib/ultar/web/{lib,libexec}`; die Ramdisk öffnet `/dev/mali` für alle (wie Android).

## Offen

1. Mesa lima ins Abbild: bis die Laufzeit (`tvbox-web`) sie trägt, baut `tools/release/tvbox-mesa.sh` sie in einer
   Minute auf dem Bau-Rechner (am 12.12. so von Hand ins Bündel der Box gelegt).
2. WebKit über die GPU ist seit 12.12. Standard (Engine wählt selbst: `ULTAR_WEB_GPU`, sonst Datei `gpu` im
   Engine-Profil, sonst an, wenn Treiber im Bündel und `/dev/mali` offen). Das frühere Stehenbleiben nach acht
   Bildern war ein Prüffehler (Tasten gingen an die Startseite, siehe Verlauf). Offen: Seitenstart im GPU-Weg
   manchmal langsam, nicht vermessen.
3. Sync-Dateien ausführen, mehrere Prozesse an einem Puffer (ION-Puffer sind teilbar; geprüft nur in einem
   Prozess).

## Verlauf

- 13.12.2026 (Gerät, Abbild aus `tv-box` 655ae72 mit `main` 41b7fef gemergt): Probe aus dem Abbild grün, jetzt
  auch 1920×1080 (5,4 ms) – der frühere Fehlschlag lag an der Probe, nicht am Treiber: Bounding Box, `origin_y`
  und Zielpuffer jetzt wie Mesa lima (Breite/Höhe, 2·Höhe, Puffer ganze Kacheln hoch). Wachsender Tile-Heap:
  `limatest` mit 400 bzw. 2000 Dreiecken je Bild (1280×720) zeichnet richtig, Spur zeigt `heap +1 MiB` und die
  Wiederverwendung der Stücke im nächsten Bild; vorher wäre der GP-Auftrag abgebrochen worden.

- 12.12.2026 spät (Gerät): GPU-Weg als Standard; YouTube TV über die echte Fernbedienungsfolge (Kachel, OK, OK auf
  dem ersten Video) spielt mit Ton (`pcm0p` RUNNING), Treiber im WebProcess geladen. Video (sintel 720p, 6 s):
  vorher 66–86 verworfene Bilder bei 122–198 % CPU, mit gecachtem MPP-Speicher plus `ION_IOC_SYNC` vor jedem Lesen
  0 verworfene Bilder bei ~20 % (GPU) bzw. 106 % (CPU-Weg). Gefunden dabei: Apps aus der TV-Startseite bekamen
  keinen Tastaturfokus (ohne Aktivierungsmarke hält der Compositor ihn bei der Startseite) – `ultar-tv` aktiviert
  jetzt das Fenster der gestarteten App (a60689b).

- 12.12.2026 abends: Abbild mit Treiber gebaut (`build-tvbox.sh` mit dem Bündel aus `tvbox-web-host` 49018139712 und
  `MESA_LIMA` = Mesa 25.2.8 mit lima und softpipe aus `tools/release/tvbox-mesa.sh`; `ultar-system.img` MD5
  02bb3fd6…) und aufgespielt: `/dev/mali` `0666` aus der Ramdisk, `ultar-mali-probe` aus dem Abbild grün (ohne den
  1080-Fall der Probe), `limatest` mit Mesa aus dem Abbild 300 Bilder 1280×720 richtig (2,8 ms je Bild); Browser im
  CPU-Weg mit YouTube-Wiedergabeseite und YouTube TV gezeichnet. Mesa nur mit lima ließ den CPU-Weg abstürzen
  (WebKit öffnet auch dort eine EGL-Anzeige) – daher softpipe dabei.

- 12.12.2026: Crate angelegt; Probe am Gerät grün (API 900, 2 PP-Kerne, Speicher, ION-dma-buf binden, abbilden,
  aus- und einführen); ION-Heaps der Box gefunden (Bit 0 und 4), Abbildung gebundener dma-bufs über `/dev/mali`
  scheitert (`EFAULT`), daher über den dma-buf selbst; `lseek` auf dma-buf scheitert (`EINVAL`), daher
  `MEM_DMA_BUF_GET_SIZE`. Mesa lima lief erst, nachdem die Zwischenschicht auch `__ioctl_time64`/`__fcntl_time64`
  (32-Bit-ARM mit 64-Bit-Zeit), libdrms Gerätefragen (`drmGetDevice2`, `drmGetDevices2` – EGL sucht seinen
  Render-Knoten darin) und Sync-Dateien (EGL-Zäune, als schon signalisierte eventfd nach dem Auftrag) beantwortet.
  Erster Auftrag am Chip: Fragment-Auftrag von Hand über die Herstellerschnittstelle
  (64×64 in 0,44 ms), dann über die Lima-Schnittstelle der Emulation auf beiden Kernen (bis 1920×1088). Dabei
  gefunden: das Stack-Register des PP-Rahmens ist Wort 12 (0x30), nicht Wort 3 (die Flags).
