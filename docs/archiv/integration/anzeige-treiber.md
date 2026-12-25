# Bildschirm als Prozess (`ultar-anzeigetreiber`)

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 23.12.2026 (Ersatzanzeige ohne Bildschirm, Zweig `offen/prod-kern`) / 18.12.2026 · geprüft gegen Zweig `claude/project-thread-cb11up` (PR #174) · Beleg: **QEMU/TCG lokal** 18.12.2026
(`tools/kern-test/anzeige-treiber.sh`: `ANZEIGE-TREIBER: ALLES OK`); CI-Lauf, VMware/Cloud-Wirt und Gerät offen.

## Zweck

Der virtio-gpu-Treiber des Kerns (`kernel/ultar-kern/src/drivers/virtio_gpu.rs`) liest in Ring 0 Antworten des
Geräts (Anzeigeliste, EDID) und schreibt Befehle in eine Warteschlange, die das Gerät per DMA liest (SECURITY-AUDIT
V-07). `ultar-anzeigetreiber` treibt das Gerät stattdessen als Prozess über das Geräte-Handle `/dev/ultar/pci`
(`pci-griff.md`); ein Fehler beendet den Prozess, nicht den Kern. Ebenso QEMUs Standard-VGA (`gen-bochs-vga`,
`1234:1111`). Intel- und NVIDIA-Anzeige sowie DisplayLink bleiben vorerst im Kern.

## Aufbau

**Entwurf: der Bildspeicher bleibt beim Kern.** Konsole, Startbild und `/dev/fb0` zeichnen in einen Bildspeicher (`console::framebuffer()`); Programme bilden ihn
ab. Ginge er mit dem Prozess, zeigte jede Abbildung nach einem Absturz auf freigegebene Seiten. Deshalb:

* **Bildspeicher:** `UPCI_FB_ATTACH` nimmt ihn einmal je Gerät (genullte Seiten in der IOMMU-Domäne des Geräts,
  höchstens 32 MiB und ein Achtel des RAM) und gibt ihn nie zurück – wie der Kerntreiber (`KEPT`). Der Prozess bildet
  ihn ab wie einen seiner DMA-Puffer (`mmap` bei `DMA_TAG | adresse`), kann ihn aber nicht freigeben (`EBUSY`).
* **Modi:** Der Prozess meldet die Modi (Wunsch des Wirts zuerst) und die EDID mit `UPCI_FB_MODES`. Der erste Aufruf
  setzt die Konsole auf den Bildspeicher (Anzeige `treiberprozess` in `grafik.rs`); solange ein Programm den
  Bildschirm benutzt, gibt er `EBUSY` und der Prozess fragt jede Sekunde neu (wie die Sperre des Kerntreibers) –
  außer der bisherige „Bildschirm“ ist die Ersatzanzeige (unten): die weicht sofort.
  Spätere Aufrufe melden eine geänderte Anzeige (`change` von fb0 für den Anzeigedienst).
* **Moduswechsel ohne Warten auf den Prozess:** `anzeige 1024x768` oder der Anzeigedienst rufen wie bisher
  `grafik::modus`; die Brücke löscht den Bildspeicher, merkt sich den Wunsch mit Seriennummer und gibt sofort den
  neuen Bildspeicher zurück. Der Prozess liest den Wunsch bei jedem Blick (`UPCI_FB_WANT`) und zeigt ihn. So hängt
  kein Systemaufruf der Konsole an einem Prozess, der gerade neu startet.
* **Bildvergleich im Prozess:** alle 16 ms (bei langsamen Blicken höchstens ein Viertel der Zeit) Bänder zu 16
  Zeilen hashen, geänderte Läufe per `TRANSFER_TO_HOST_2D` und `RESOURCE_FLUSH` senden – dieselbe Regel wie im
  Kern, jetzt ohne Zeitgeber-Unterbrechung. Antworten wartet der Prozess mit Frist 250 ms ab (keine Unterbrechung
  nötig); bleibt eine aus, endet er, init startet ihn neu.
* **Absturz:** Bildspeicher und Konsole bleiben, der Kern stoppt das Gerät (Busmaster aus, ggf. FLR). Bis zum
  Neustart steht das Bild still; der neue Prozess bekommt denselben Bildspeicher und zeigt den Modus der Konsole
  samt dem, was sie inzwischen gezeichnet hat.

**Standard-VGA (Bochs, 18.12.):** kein DMA; das Bild liegt in BAR 0, der Modus in den VBE-DISPI-Registern ab BAR 2 +
0x500. Der Prozess setzt den Modus dort und kopiert geänderte Bänder aus dem Bildspeicher des Kerns nach BAR 0
(`DmaBuffer::copy_to`, 8-Byte-Zugriffe). Busmaster bleibt aus. Ein Gerät ohne Registerfenster (VirtualBox
`80ee:beef` kennt nur die Ports 0x1CE/0x1CF, die das Handle nicht herausgibt) treibt der Prozess nicht.

**Abgabe:** wie USB, Ton und Platten nur, wenn der Inhaber das Gerät in `\ultar\treiberprozess` nennt (`1af4:1050`,
`1234:1111`) **und** der Kern es abschotten kann (eigene VT-d-Domäne und Interrupt Remapping; `drivers/mod.rs`
`user_mode`, Klasse 03). Sonst bindet der Kerntreiber (`virtio-gpu`, `gen-bochs-vga`) – eine VM verliert ihr Bild nicht.

| Teil | Ort | Aufgabe |
|---|---|---|
| Regeln ohne `unsafe` | `system/services/ultar-anzeigetreiber/src/lib.rs` (+ `tests.rs`) | Befehle als Bytes, Prüfung der Antworten (Anzeigeliste, EDID nur ganze Blöcke mit Kopf), Modusliste, Seiten des Bildspeichers, Läufe geänderter Bänder |
| Gerät virtio-gpu | `src/gpu.rs` | Merkmale (EDID), eine Steuerwarteschlange ohne Unterbrechung, Ressource anlegen/anhängen/zeigen/freigeben, Übertragen, „display changed“ |
| Gerät Standard-VGA | `src/bochs.rs` | BAR 0 und DISPI-Register abbilden, Kennung 0xB0C0–0xB0CF prüfen, Modus setzen und zurücklesen, Bänder kopieren |
| Schleife | `src/main.rs` (über `Screen` für beide Geräte) | Binden (`1af4:1050`, sonst `1234:1111`), Bildspeicher, Modi melden, je Blick Wunsch lesen und Bänder senden, alle 16 Blicke Ereignisse und Bericht |
| HAL | `system/hal/ultar-hal-pci/src/anzeige.rs` | `fb_attach`, `fb_modes`, `fb_want`, `fb_shown`, `DmaBuffer::hash`, `DmaBuffer::copy_to` |
| Kern | `svcdev/pci/anzeige.rs` (Brücke, Anzeige `treiberprozess`), `svcdev/pci.rs` (Weiterleitung, Abbau), `drivers/mod.rs` `user_mode` | Bildspeicher, Modi, Wunsch, Zeilen in `/proc/ultar/pci-griffe` und `/proc/ultar/anzeige` (`anzeigebruecke=`) |
| Dienst | `rootfs/etc/ultar/services/anzeigetreiber.toml` | uid 870, nur Recht `device_handle`, Fenster `1af4:1050`, `1234:1111` |

**Anzeigebrücke** (`ioctl` am gebundenen Handle; nur Klasse 03, sonst `EACCES`; ein Gerät, `EBUSY` für ein zweites):

| Aufruf | Nummer | Inhalt |
|---|---|---|
| `UPCI_FB_ATTACH` | `0x5550_431f` | Seiten gewünscht (nur beim ersten Mal); Rückgabe Geräteadresse `\| seiten << 48` des behaltenen Bildspeichers |
| `UPCI_FB_MODES` | `0x5550_4320` | Zeiger auf `[anzahl, edid-länge, anzahl × (breite, höhe), edid]`, höchstens 16 Modi und 1024 Byte EDID; jeder Modus 320×200 bis 4096×4096 und im Bildspeicher, sonst `EINVAL` |
| `UPCI_FB_WANT` | `0x5550_4321` | Modus der Konsole: `breite \| höhe << 16 \| seriennummer << 32` (0: noch keiner) |
| `UPCI_FB_SHOWN` | `0x5550_4322` | Bericht `breite \| höhe << 16 \| bilder << 32` |

### Ohne Bildschirm: die Ersatzanzeige

Gilt für jeden Rechner, nicht nur für den Treiberprozess (`grafik.rs` `ersatz_einrichten`, OFFEN-PLAN 3.26). Hat nach dem
Binden der Treiber weder die Firmware noch ein Treiber ein Bild (kein Monitor am Gerät, `-vga none`), richtet der Kern im
Arbeitsspeicher einen Bildspeicher fester Größe ein: 1920x1080, bei knappem Speicher 1280x800 oder 1024x768, Anzeige
`ohne-bildschirm` in `/proc/ultar/anzeige`. Damit gibt es `/dev/fb0` und die Eingabeknoten `event0`/`event1`; Compositor,
Anmeldung, Apps und Fernzugriff laufen wie mit Bildschirm, Bildschirmfotos liest man wie sonst aus `/dev/fb0`. Vorher
endete der Compositor ohne `/dev/fb0` und mit ihm jede App.

* **Ein Bildschirm kommt später:** der Treiber, der ihn einschaltet, übernimmt `/dev/fb0`, auch während ein Programm ihn
  offen hält. Kann er die Größe der Ersatzanzeige, nimmt er sie (`erste_groesse`) und der Kern kopiert das stehende Bild
  hinüber: Programme merken nichts. Kann er sie nicht, gilt seine bevorzugte Größe; das `change`-Ereignis von fb0
  lässt den Compositor die Größe neu lesen (`ultar-hal-gfx` `FbDev::refresh`, `DisplayEvent::ModeChanged`). Er bleibt derselbe Ausgang
  (`Hotplug::Changed`, seit 24.12.2026): Nummer, Hauptbildschirm und eine gewählte Skalierung bleiben, Fenster und Leisten
  folgen. Vorher wurde der Ausgang entfernt und neu angelegt, und Apps sahen kurz keinen Bildschirm
  (Linux: `platform/ultar-compositor/tests/output_resize.rs`).
* **Nicht abbildbar:** `mmap` der Ersatzanzeige ist `ENODEV` – eine Abbildung zeigte nach dem Wechsel auf den alten
  Speicher. Der Compositor schreibt dann mit `pwrite` statt mit dem Kopierwerk der GPU und versucht es nach dem
  Wechsel neu.
* **Wege:** virtio-gpu im Kern und im Prozess (QEMU belegt); Intel (`intel_display/second.rs` `light_first`): war beim
  Start keine Pipe aktiv, schaltet der Blick auf die Anschlüsse (alle 500 ms) den ersten Monitor ein, der antwortet,
  unter dem Startwächter. **Nur gebaut, am Gerät unbelegt.**
* Wird der Bildschirm im Betrieb gezogen, bleibt `/dev/fb0` auf seinem Bildspeicher (wie bisher); zurück zur
  Ersatzanzeige geht es nicht. Ihr Speicher (8 MiB) bleibt nach der Ablösung belegt.

## Verhalten und Grenzen

* Der Prozess sieht den ganzen Bildschirm – wie jeder Anzeigetreiber. Er kann ihn nicht verlassen: DMA nur in die
  Domäne des Geräts (Bildspeicher, Warteschlange, Befehlsseiten), keine anderen Seiten des Kerns.
* Ein Scanout, nur 2D (wie der Kerntreiber); der Wunsch des Wirts kommt über „display changed“ alle 16 Blicke.
* Ohne Treiber steht das Bild, Moduswechsel melden „der anzeigetreiber laeuft gerade nicht“.
* Der Bildspeicher wird beim ersten Mal nach dem Wunsch des Wirts bemessen (mindestens 1920×1080); ein später
  größerer Wunsch passt nur, wenn er hineinpasst – wie beim Kerntreiber.

## Prüfung

`IMG=1 bash scripts/build-kern.sh`, dann `bash tools/kern-test/anzeige-treiber.sh` (Tor ANZEIGE-TREIBER in
`tools/kern-test/ci.sh`): QEMU hinter `intel-iommu` mit Remapping, `-vga none`; `/bin/tonproz anzeige-warte|anzeige-absturz` wartet im
Gast auf die Brücke und beendet den Treiber; Bildschirmfotos über den QEMU-Monitor (`screendump`) prüfen Größe,
Goldlinie und Titelleiste der Konsole.

| Was | Ergebnis 18.12.2026 (QEMU/TCG lokal) |
|---|---|
| `virtio-gpu-pci` (Bild nur über den Treiber) | gebunden mit nur `device_handle`, Bildspeicher 7 MB, EDID 256 Byte, Konsole auf `treiberprozess 1280x800`, Foto 1280×800 mit Konsole; `anzeige 1024x768` → Foto 1024×768 |
| `SIGKILL` an den Treiber | Brücke „ohne treiber“, Gerät frei; Neustart übernimmt denselben Bildspeicher, zeigt 1024×768, Foto mit der Konsole von vorher |
| `virtio-vga` (Firmwarebild wird ersetzt) | dieselbe Folge grün |
| Standard-VGA (`-device VGA`, Kopie nach BAR 0) | dieselbe Folge grün: Foto 1280×800, 1024×768 nach Wechsel und nach Neustart |
| Gegenprobe ohne IOMMU, Schalter gesetzt (virtio-gpu und Standard-VGA) | `virtio-gpu` und `gen-bochs-vga` im Kern behalten die Geräte, Prozess endet mit „nichts zu tun“, keine Brücke |
| Rechner-Tests | `cargo test -p ultar-anzeigetreiber` (4), `-p ultar-hal-pci` (7), clippy `-D warnings` |

Ohne Bildschirm: `tools/kern-test/ohne-bildschirm.sh` (`OHNE-BILDSCHIRM: ALLES OK`): `-vga none` (Ersatzanzeige, `ersatzbild`),
ein Bildschirm kommt, während ein Programm `/dev/fb0` hält (virtio-gpu im Prozess, Bild von außen fotografiert), Gegenprobe
mit `-vga std`; `SITZUNG=1`: die ganze Desktop-Sitzung ohne Bildschirm (`desktop-e2e.sh` mit `DESK_VGA=none`).

## Offen

* CI unter KVM, ein echter Wirt mit virtio-gpu.
* Abbild mit `ultar-init` und Dienst `anzeigetreiber` (Neustart durch init statt Konsolenbefehl).
* Weitere Anzeigen über dieselbe Brücke: Intel-, NVIDIA-Anzeige, DisplayLink im USB-Prozess; VirtualBox-VGA (nur Ports).
