# Treiber über einem Herstellerkern – Vorgehen aus der TV-Box

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 13.12.2026 · geprüft gegen `main` c7bb193 · Beleg: Gerät (MXQ Pro 4K 5G, RK3128, 12./13.12.2026; Code im Zweig `tv-box` des Forks, nicht in `main`)

## Zweck

Dieses Dokument hält fest, wie auf der TV-Box Treiber entstanden sind, die unter einem fremden
Herstellerkern laufen. Daraus folgt ein Vorgehen, das für jeden weiteren Treiber dieser Art gilt, also für jedes
Gerät, dessen Kern vom Hersteller kommt (Android-Kern, eigene ioctl-Schnittstellen, kein Mainline). Der Code
selbst bleibt im Zweig `tv-box`. Hier stehen nur die Erfahrung und die Regeln, die daraus folgen.

Ausgangslage der Box: Linux 3.10.104 von Rockchip (RK3128A, 4× Cortex-A7, 1 GB), Mali-400 MP2 mit dem
Herstellertreiber Utgard r7p0 (`/dev/mali`, UK-API 900), Video-Einheit über `/dev/vpu_service` (Rockchip MPP),
Speicher über `/dev/ion`, Bild über `/dev/fb0`. Ultar läuft dort als Abbild in der Recovery-Partition, Android
bleibt der normale Start.

## Aufbau

### Das Muster: Übersetzer im Benutzerraum statt eigener Kernteil

Der Herstellerkern bleibt unverändert. Den Treiber bildet eine Übersetzungsschicht im Benutzerraum. Sie spricht
unten die Herstellerschnittstelle (ioctl des Herstellertreibers) und bietet oben die offene Schnittstelle, die
fertige freie Bibliotheken schon kennen. Für die GPU war das `ultar-hal-mali`: Die Lima-DRM-Schnittstelle wird
über die UK-API 900 des Herstellers nachgebildet, damit Mesa `lima` unverändert darauf läuft.

Bausteine, die sich bewährt haben und für jeden weiteren Treiber gelten:

| Baustein | Aufgabe | Erfahrung |
|---|---|---|
| Strukturen der Herstellerschnittstelle | ioctl-Nummern und Strukturen der genauen Herstellerversion (hier r7p0) | jede Struktur mit Größenprüfung zur Übersetzungszeit; eine falsche Größe gibt sonst stille `EINVAL` |
| Nachbildung (Emulator) | Zustand der offenen Schnittstelle: Puffer, Adressraum, Aufträge, Sync-Objekte | hinter einer Schnittstelle zum Gerät (`Backend`), damit sie ohne Gerät mit einer Attrappe (memfd als dma-buf) getestet werden kann |
| Einhänger (`LD_PRELOAD`) | fängt `open`, `ioctl`, `mmap`, `close`, `dup*`, `fcntl` auf dem Geräteknoten ab | muss auch die 64-Bit-Zeit-Varianten der glibc abfangen (`__ioctl_time64`, `__fcntl_time64`) und die Geräte-Aufzählung von libdrm (`drmGetDevice2`, `drmGetDevices2` …); `RTLD_NEXT` findet per `dlopen` geladene Bibliotheken nicht, daher `dlopen(…, RTLD_NOLOAD)` |
| Prüfprogramm (Probe) | Schritt für Schritt: Handschlag, Speicher, Nachbildung, echte Aufträge, je mit Zeit | eigenes Programm, das ohne die große Bibliothek läuft; zeigt sofort, auf welcher Stufe es bricht |
| Spur | Umgebungsvariable (`ULTAR_MALI_TRACE=1`) schreibt ioctl, Aufträge, Ereignisse | ohne Spur waren Fehler im Seitenprozess des Browsers nicht zu finden |

### Speicher: dma-buf als gemeinsame Währung

- Alle Puffer, die zwischen Einheiten wandern (GPU, Video, Anzeige, Browser), sind dma-bufs aus ION. Damit
  können GPU-Bild und Video-Bild ohne Kopie weitergereicht werden.
- Der Herstellertreiber kann einen gebundenen dma-buf nicht selbst abbilden (`EFAULT`). Die CPU-Abbildung läuft
  deshalb immer über den dma-buf-Deskriptor selbst.
- `lseek` auf einem dma-buf gibt auf 3.10 `EINVAL`. Die Größe kommt aus dem ioctl des Herstellers
  (`MEM_DMA_BUF_GET_SIZE`).
- **Ungecachter Speicher ist für CPU-Lesezugriffe sehr langsam.** Der Videodecoder legte seine Bilder in
  ungecachtem ION ab, und die NEON-Umwandlung war allein dadurch der Engpass: 66–86 verworfene Bilder je 6 s
  bei 122–198 % CPU. Mit gecachtem ION (`ION_FLAG_CACHED|NEEDS_SYNC`) und `ION_IOC_SYNC` vor jedem Lesen waren
  es 0 verworfene Bilder bei ~20 % CPU. Regel: Jeden Puffer, den die CPU liest, gecacht anlegen und vor dem Lesen
  synchronisieren.

### Was der freie Benutzerraum vom Kern erwartet

- Die Versionsnummer, die die Nachbildung meldet, entscheidet über die Wege in der Bibliothek. Lima 1.0 lässt
  Mesa einen festen Tile-Heap von 1 MiB nehmen; erst 1.1 schaltet den wachsenden Heap ein. Vor dem Melden einer
  Version im Quelltext der Bibliothek nachsehen, was sie damit einschaltet.
- Fehlt dem Herstellertreiber eine Kernfunktion, lässt sie sich oft mit dessen eigenen Mitteln nachbilden. Den
  wachsenden Heap bildet die Wiederaufnahme eines angehaltenen GP-Auftrags nach
  (`GP2_SUSPEND_RESPONSE`, `RESUME_WITH_NEW_HEAP`), mit weiteren 1-MiB-Stücken statt Abbruch.
- Sync-Objekte bildet man im Benutzerraum nach. Eine „Sync-Datei“ ist ein `eventfd`, das nach dem Auftrag
  signalisiert wird. Ohne sie scheitert `eglCreateSync` mit `EGL_BAD_ALLOC`.
- Ein Browser braucht neben dem GPU-Treiber einen Software-Weg (`softpipe`): WebKit öffnet auch im CPU-Betrieb
  eine EGL-Anzeige ohne Oberfläche und bricht sonst ab.

### Vor dem Verdacht auf die Hardware: mit der Referenz vergleichen

Ein Auftrag mit 1920×1080 schlug im Prüfprogramm fehl, während Mesa dieselbe Größe richtig zeichnete. Ursache
waren die Rahmenwerte des Prüfprogramms (Bounding Box, `origin_y`, Puffer nicht auf ganze Kacheln aufgerundet),
nicht Chip oder Treiber. Regel: Weicht ein selbst gebauter Auftrag ab, zuerst die Werte der freien Bibliothek für
denselben Fall nachlesen (hier `lima_job.c`, `lima_resource.c`) und genau übernehmen.

## Verhalten und Grenzen

- Die Übersetzung im Benutzerraum hängt an genau einer Herstellerversion der Schnittstelle. Ein anderes
  Kernabbild mit anderer UK-API braucht neue Strukturen. Darum zuerst die Version am Gerät auslesen.
- Was der Herstellerkern nicht kann, kann auch die Übersetzung nicht (z. B. fehlen dma-buf-Abbildung und
  `lseek`). Solche Grenzen wurden am Gerät gefunden, nicht aus der Dokumentation.
- Änderungen an den USB-Funktionen des Kerns (Gadget) führten auf dieser Box zu Kernfehlern. Die
  Verbindung zum PC (serielle Konsole über USB-ACM) wurde deshalb nicht mehr umgeschaltet.
- **Sicherheit beim Flashen:** Firmware für einen ähnlich benannten, aber anderen SoC (hier RK3229 statt RK3128)
  darf nie geschrieben werden. Vor jedem Schreiben in eine Partition den SoC am Gerät prüfen und das
  Geschriebene zurücklesen und vergleichen.

### Nicht der Treiber, aber am Gerät gefunden

- **Tastatur-Fokus:** Eine App, die die Startseite ohne Aktivierungsmarke startet, bekommt vom Compositor keinen
  Tastaturfokus (Schutz vor Fokusraub). Mit der Fernbedienung wirkte das wie ein „hängender“ Browser. Die Lösung
  im Zweig `tv-box`: Die Startseite fordert die Aktivierung des neuen Fensters an, bis die Fensterliste den Fokus
  meldet. Am Gerät belegt ist nur die erste Fassung (12.12.); die wiederholte Anforderung ist gebaut, aber noch
  nicht am Gerät gelaufen. Für jede Oberfläche ohne Zeigegerät gilt: den Fokus nach dem Start prüfen.
- **Leerlauf-Schleifen:** Bildschirmtastatur und Systemdialog luden viermal je Sekunde die Übersetzungen neu,
  je 3–8 % CPU im Leerlauf. Auf schwacher Hardware zuerst die CPU je Prozess und Thread im Leerlauf messen.

## Prüfung

Reihenfolge, die sich bewährt hat, für jeden neuen Treiber dieser Art:

1. Geräteknoten, Rechte und Version der Herstellerschnittstelle am Gerät auslesen.
2. Strukturen mit Größenprüfung schreiben; Handschlag im Prüfprogramm.
3. Nachbildung mit Attrappe als Komponententests auf dem Bau-Rechner (hier 16 Tests: Adressraum, Puffer,
   Aufträge, Sync, wachsender Heap, Abbruch).
4. Echte Aufträge im Prüfprogramm am Gerät, mehrere Größen, jedes Bildpunkt prüfen.
5. Die freie Bibliothek selbst über den Einhänger mit einem kleinen Testprogramm (hier `limatest`), dazu eine
   Lastgröße, die Grenzfälle erzwingt (hier: viele Dreiecke je Bild füllen den Tile-Heap).
6. Erst dann die eigentliche Anwendung (Browser, Video) mit Messung: verworfene Bilder, CPU je Thread, Ton.

Arbeitsweise am Gerät:

- Gebaut wird auf einem eigenen Bau-Rechner, nicht auf der Box. Auf die Box kommt das ganze Abbild über ADB
  aus Android, etwa 10 MB/s. Die serielle Konsole schafft nur ~20 KB/s und eignet sich für Befehle und kleine
  Dateien, nicht für Programme im MB-Bereich.
- Lange Befehle über die serielle Konsole im Hintergrund starten und das Ergebnis aus einer Datei lesen; die
  Konsole bricht nach 120 s ab.
- Bilder für die Kontrolle direkt aus `/dev/fb0` lesen. Tasten über ein virtuelles Eingabegerät einspeisen,
  das erst nach kurzer Wartezeit vom Compositor erkannt wird.
- Testskripte selbst prüfen: Ein doppelt gedrücktes OK pausierte das Video sofort wieder und sah aus wie ein
  Fehler des Systems.

Belegt am Gerät (12./13.12.2026): Mesa lima über `ultar-hal-mali` zeichnet 1280×720 in 2,8 ms je Bild und
1920×1080 richtig; der Tile-Heap wächst bei 400 und 2000 Dreiecken je Bild ohne Abbruch; WebKit rendert Google,
Wikipedia und YouTube TV über die GPU; Video (H.264 720p über MPP) ohne verworfene Bilder bei ~20 % CPU; Ton über
HDMI läuft.

## Offen

Keine Nummer: Die Arbeit an der TV-Box ruht (Entscheidung des Inhabers, 13.12.2026); die Box läuft weiter mit Android.

## Verlauf

- 13.12.2026: aus der Arbeit an der TV-Box (Zweig `tv-box` des Forks, 12./13.12.) zusammengefasst; Code bleibt
  dort.
