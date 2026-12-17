# Platte als Prozess: Blockbrücke und geliehener Prozessor (`ultar-blocktreiber`)

Stand: 17.12.2026 · geprüft gegen Zweig `claude/project-thread-cb11up` (TR-9, NVMe und AHCI nachgezogen) auf `main` eb395bf2 · Beleg: **QEMU/TCG lokal** 17.12.2026 (`tools/kern-test/platten-treiber.sh`: `PLATTEN-TREIBER: ALLES OK`); CI-Lauf unter KVM und Gerät offen.

## Zweck

Die Plattentreiber des Kerns (NVMe, AHCI, IDE, virtio-blk, USB-Speicher) verarbeiten in Ring 0, was ein Controller
meldet (SECURITY-AUDIT V-07). Netzkarten, USB und Ton laufen seit TR-1 bis TR-8 als Prozesse hinter dem Geräte-Handle
`/dev/ultar/pci` (`pci-griff.md`); bei Platten ging das bisher nicht, weil die Blockschicht des Kerns nicht auf einen
Prozess warten konnte. Dieser Schritt baut die zwei fehlenden Teile und belegt sie an einer
**zweiten** Platte: `ultar-blocktreiber` treibt virtio-blk, mit `--nvme` einen NVMe-Controller und mit `--ahci` die erste
SATA-Platte eines AHCI-Controllers. Die Startplatte bleibt beim Kerntreiber (siehe Grenzen).

**Warum die Blockschicht nicht einfach warten kann:** `BlockDev::read/write/flush` laufen synchron unter der Sperre `driver::BLOCK`, aufgerufen aus Pfaden, die weitere
Sperren halten (Dateisysteme, `rawpart`, `verity`, `crypt`, `lvm`) und nicht verlassen und neu betreten werden können.
Ein Systemaufruf wartet im Ultar-Kern sonst nicht an Ort und Stelle, sondern wird neu angesetzt – für halb
ausgeführte Schreibpfade von ext4 ist das nicht sicher. „Ein anderer Kern bedient den Treiber“ verklemmt sich, sobald
dieser Kern selbst auf `BLOCK` wartet, und auf einem Rechner mit einem Kern gibt es keinen anderen.

## Aufbau

| Teil | Ort | Aufgabe |
|---|---|---|
| Geliehener Prozessor | `kernel/ultar-kern/src/proc/lend.rs` | `lend::until(pid, ms, done, poke)`: der wartende Kern lässt den Treiberfaden **auf sich selbst** laufen – ein geschachtelter `ultar_resume` auf dem wartenden Kernstapel –, bis `done` gilt oder die Frist um ist |
| Blockbrücke | `kernel/ultar-kern/src/svcdev/pci/block.rs` | Platte der Blockschicht (`BlockDev`), deren Aufträge der Treiberprozess am Handle holt und meldet |
| Nachträglich einhängen | `kernel/ultar-kern/src/fs_late.rs`, Konsolenbefehl `einhaengen` | Dateisysteme einer Platte, die erst nach dem Start erscheint: unter `/media`, nur lesen |
| HAL | `system/hal/ultar-hal-pci/src/block.rs` (`blk_attach`, `blk_next`, `blk_done`, `BLK_PENDING`), `virtio.rs` `Queue::offer_pair` | die drei Aufrufe der Brücke; Deskriptorkette aus zwei Teilen |
| Regeln ohne `unsafe` | `system/services/ultar-blocktreiber/src/lib.rs` | Auftrag gegen die Platte prüfen (`job`), Kopf und Kette von virtio-blk (`header`, `chain`), Antwort prüfen (`finished`) – 4 Tests |
| NVMe-Regeln ohne `unsafe` | `system/services/ultar-blocktreiber/src/nvme.rs` | `CAP` entschlüsseln und ablehnen (`caps`), Identify (`controller`, `namespace`), Auftrag in Stücke nach `MDTS` (`pieces`), Befehl und Seitenliste (`io`, `page_list`), Abschluss gegen den einen Befehl prüfen (`verdict`) – 7 Tests |
| AHCI-Regeln ohne `unsafe` | `system/services/ultar-blocktreiber/src/ahci.rs` | Befehlstabelle mit Register-FIS und einem Datenbereich (`table`), Befehlskopf (`header`), IDENTIFY entschlüsseln und ablehnen (`identity`), Ende des Befehls gegen die bewegten Bytes prüfen (`state`) – 5 Tests |
| Treiber | `system/services/ultar-blocktreiber/src/main.rs` (Schleife, `Backend`), `virtio_disk.rs`, `nvme_disk.rs`, `ahci_disk.rs` | virtio 1.x über PCI (`1af4:1042`, `1af4:1001` über die moderne Schnittstelle), eine Warteschlange; mit `--nvme` der erste freie NVMe-Controller (Klasse 01/08/02): Admin- und ein E/A-Schlangenpaar, Namensraum 1, nur 512-Byte-Blöcke, Meldung 0 (MSI-X oder MSI); mit `--ahci` der erste freie AHCI-Controller (Klasse 01/06/01): Controller-Reset beim Start, erster Anschluss mit ATA-Laufwerk, Befehlsplatz 0, 48-Bit-Adressen, nur 512-Byte-Sektoren, eine Meldung (MSI) oder die Leitung; je ein Auftrag zur Zeit |

### Die Brücke

| Aufruf | Bedeutung |
|---|---|
| `UPCI_BLK_ATTACH` 0x5550_4310 | Zeiger auf `[Sektoren: u64, Sektorgröße: u64]`; nur Geräte der PCI-Klasse 01 und USB-Host-Controller (0c/03, für USB-Speicher), nur 512 Byte, nur von einem Prozess ohne weitere Fäden (`EACCES`). Antwort: Nummer der Platte. Die Platte heißt `treiberprozess <bb:dd.f vvvv:dddd>` und bleibt für immer in der Liste; ein neuer Prozess desselben Controllers übernimmt sie (gleiche Größe, sonst `EINVAL`), damit sich keine Plattennummer im Kern verschiebt. `EAGAIN`, wenn die Blockschicht gerade belegt ist (ihre Sperre wird nicht abgewartet) |
| `UPCI_BLK_NEXT` 0x5550_4311 | Zeiger auf 48 Byte: der Kern füllt Kennung, Art (0 lesen, 1 schreiben, 2 leeren), ersten Sektor, Sektoren; die letzten zwei Wörter nennen Puffer und Platz des Prozesses – Schreibdaten kopiert der Kern dorthin. `EAGAIN` ohne Auftrag |
| `UPCI_BLK_DONE` 0x5550_4312 | Zeiger auf `[Kennung, Status, Puffer]`; Status 0 = erledigt, der Puffer hält, was ein Lesen ergab |
| Bit 61 der `read`-Maske | ein Auftrag wartet (oder: der Kern bittet den Treiber, nach seinem Gerät zu sehen, s. u.) |

Ein Auftrag zur Zeit (mehr lässt `BLOCK` nicht zu), höchstens 128 KiB; längere Zugriffe gehen in Stücken. Frist je
Auftrag 10 s. Ohne Treiber, nach der Frist, bei Fehlerstatus oder wenn der Prozess endet: der Zugriff endet mit
einem Fehler (`EIO` für das Programm), die Platte bleibt „ohne-treiber“ in der Liste. `/proc/ultar/pci-griffe` zeigt
je Platte `bedient|ohne-treiber`, Aufträge, Fehler, Leihen und vergebliche Waren.

Was der Prozess liefert, wird nur in der Länge geprüft: es ist der Inhalt einer Platte, den jeder Leser darüber
(Dateisystem, GPT) ohnehin als fremde Daten behandelt.

## Verhalten und Grenzen

### Der geliehene Prozessor

`BlockDev`-Aufruf → Auftrag ablegen, Bit setzen → `lend::until`. In der Schleife, mit Unterbrechungen aus:

1. Ist der Treiberfaden bereit, läuft er auf diesem Kern, bis er den Prozessor verlässt (wartet auf sein Gerät,
   Systemaufruf wird aufgeschoben, Frist). Davor gesichert und danach zurückgestellt, weil der Lauf sie für den
   Treiberfaden überschreibt: die Felder je Kern (`current`, `kstack_top` samt TSS, `sched_ctx`, `sys_rip`, `charge`,
   `fallible`, `denied`, `errno`, `undo`, `zuteilfehler`, `user_rsp`), FS-/GS-Basis, Segmente und TLS des wartenden
   Fadens, sein Adressraum, die Marke seines Adressraums (`paging/mark.rs` `park`/`unpark`), Abrechnung,
   `cpuschutz::wechsel`. Der Gleitkommazustand liegt im Rahmen auf dem jeweiligen Kernstapel und bleibt unberührt.
2. Wartet der Treiber auf sein Gerät, schläft der Kern (`sti; hlt; cli`) im Wartemodus von `irqwait`: nur Behandler,
   die bloß zählen, laufen – die Vektoren der Handles sind dafür als sicher markiert –, alles andere wird nachgeholt.
   Der Zeitgeber läuft solange schnell (250 µs). Endet ein Schlaf, ohne dass der Treiber bereit wurde, setzt der Kern
   das Bit der Brücke noch einmal: der Treiber sieht nach seinem Gerät, auch wenn dessen Unterbrechung auf einen
   Kern zielt, der sie gerade nicht annimmt (er dreht mit Unterbrechungen aus an einer Sperre, die dieser Pfad hält).
3. Läuft der Treiber auf einem anderen Kern, dreht dieser Kern kurz; `UPCI_BLK_DONE` weckt den Wartenden per IPI.

Was das sicher hält – der wartende Pfad hält seine Sperren weiter:

* **Systemaufrufe des geliehenen Fadens** sind auf eine kurze Liste beschränkt (`lend::may`): `read` nur
  auf dem Geräte-Handle, `ioctl` dort und auf einem offenen Knoten für virtuelle Eingabegeräte, `write` nur auf die
  eigene Ausgabe und auf einen solchen Knoten, `close` nur für einen solchen Knoten (der USB-Prozess reicht
  Tastendrücke weiter; dieser Weg nimmt keine Sperre des Wartenden), Speicher ohne Datei (`mmap` anonym, `munmap`,
  `mprotect`, `brk`, `madvise`), Zeit und Warten (`clock_gettime`, `nanosleep`, `futex`, `sched_yield`), Signalmaske,
  `getpid`/`gettid`, `getrandom`, `exit`. Jeder andere Aufruf wird **nicht** hier ausgeführt: der Faden verlässt den
  Prozessor mit dem Aufruf noch vor sich und macht ihn, wenn ein Scheduler ihn laufen lässt; bis dahin wird er nicht
  wieder geliehen.
* **Nur einfädige Treiberprozesse:** Fäden eines Adressraums warten im Kern aufeinander (`paging/mark.rs`) und auf
  die anderen Kerne; ein Prozess mit Fäden kann keine Platte anmelden, und einer, der später Fäden bekommt, wird
  nicht mehr geliehen (seine Aufträge scheitern). Befund aus dem Bau des USB-Speichers: mit einem zweiten Faden im
  Treiber lief ein Auftrag in die Frist und einmal startete die Maschine neu (zwei Kerne, in etwa zehn Läufen;
  Ursache vermutet, nicht belegt).
* **Die Prozesstabelle** wird vor dem Leihen nur mit `try_lock` genommen: ein Pfad, der sie schon hält, bekommt nach
  der Frist einen Fehler, statt an sich selbst zu hängen.
* **Seitenfehler des Treibers** brauchen keine Platte: Programme liegen beim Start ganz im Speicher, Fehler gibt es
  nur für anonymen Speicher.
* **Der Zeitgeber** beendet im Wartemodus nur einen geliehenen Faden, dessen Frist um ist.

Regel für Treiber (steht in `ultar-hal-pci/src/block.rs`): zwischen `blk_next` und `blk_done` nur das Geräte-Handle
und eigener Speicher – nichts öffnen, nichts ausgeben. `ultar-blocktreiber` legt allen Speicher vor dem Anmelden an.

### Abgabe

Wie beim USB- und Ton-Controller: der Kern gibt eine Platte nur ab, wenn der Inhaber sie in `\ultar\treiberprozess`
nennt (`vvvv:dddd`) **und** der Kern sie abschotten kann (eigene VT-d-Domäne, Interrupt-Remapping). Sonst bindet der
Kerntreiber – eine genannte Platte ohne Abschottung wäre sonst ganz weg (`drivers::user_mode`, Klasse 01).
Keine Vorgabe, kein Dienst im Abbild: gestartet wird von der Kernkonsole (`treiberprozess /bin/ultar-blocktreiber
1af4:1042`), eingehängt mit `einhaengen`.

## Prüfung

QEMU/TCG lokal, 17.12.2026.

`tools/kern-test/platten-treiber.sh` (in `ci.sh` als 5o8): Startplatte am Kerntreiber (`1af4:1001`), zweite Platte
`1af4:1042` hinter `intel-iommu` mit Remapping, 64 MiB ext4 mit drei Dateien. Je mit **einem** und mit **zwei** Kernen:

| Was | Ergebnis |
|---|---|
| `platten probe 1` von der Konsole (kein Faden wartet) | 192 KiB in Stücken gelesen, letzter Sektor umgekehrt geschrieben, geleert, zurückgelesen, wiederhergestellt: 5–29 ms; das Abbild ist danach unverändert (`cmp`) |
| `einhaengen`, dann `plattenproz lies` (zwei Fäden lesen zugleich 700 000 und 300 001 Byte, Summen stimmen) | Fäden warten in Systemaufrufen und leihen ihren Kern: 0,05–0,06 s |
| `plattenproz absturz` (SIGKILL) | Platte bleibt, „ohne-treiber“; Lesen einer nie gelesenen Datei endet sofort mit `EIO`; neu gestarteter Treiber übernimmt dieselbe Platte, Datei liest, Probe wieder grün |
| Regelbruch (`plattenproz treiber frech`: unerlaubter Systemaufruf mit Auftrag in der Hand; `haengt`: rechnet über die Frist) | ein Kern: beide Aufträge enden nach 10 s mit „antwortet nicht“, Konsole und Programme laufen weiter; zwei Kerne: den aufgeschobenen Aufruf macht der andere Kern, der Auftrag wird beantwortet |
| Gegenprobe ohne IOMMU | `1af4:1042 -> virtio-blk`, der Prozess findet nichts („behält der Kern“) |

Dieselben Läufe mit einem NVMe-Controller als zweiter Platte (QEMU `nvme`, `1b36:0010`, Start mit
`treiberprozess /bin/ultar-blocktreiber 1b36:0010 -- --nvme`): Probe 17–21 ms, Dateien lesen, Absturz und Neustart,
Gegenprobe ohne IOMMU (`[nvme] nvme0n1` beim Kerntreiber) grün. Zusatzlauf mit `mdts=1`: der Treiber meldet
„hoechstens 8 KiB je befehl“, jeder größere Auftrag geht in Stücken, die Dateien lesen mit richtigen Summen.

Und mit einer SATA-Platte am AHCI-Controller der q35-Maschine (`8086:2922`, `ide-hd`, Start mit
`treiberprozess /bin/ultar-blocktreiber 8086:2922 -- --ahci`): Probe 6–19 ms, Dateien lesen, Absturz und Neustart
(der Controller kann kein FLR, der Treiber setzt ihn beim Start selbst zurück), Gegenprobe ohne IOMMU
(`[ahci] sata0` beim Kerntreiber) grün.

Dazu nach den Kernänderungen wiederholt: `usb-treiber.sh`, `netz-treiber.sh` (virtio und e1000e), `pci-griff.sh`,
`ton-treiber.sh`. Befund aus dem Bau: unter TCG kommt im Fenster `sti; pause; cli` keine Unterbrechung an (jeder
Auftrag dauerte 1 s bis zum Nachsehen des Schedulers) – deshalb `sti; hlt; cli`.

## Offen

* **Startplatte:** nicht möglich, solange das Treiberprogramm von der Platte geladen wird, die es treiben soll, und
  Dateisysteme nur beim Start eingehängt werden. Nötig: Treiberprogramme, die vor der Platte im Speicher liegen
  (vom Lader mitgegeben), und das Einhängen von `/` nach dem Start des Treibers.
* **Einhängen** einer späten Platte nur von Hand (`einhaengen`), nur lesen, kein Dienst.
* **Nur virtio-blk, NVMe und AHCI.** NVMe: nur Namensraum 1, nur 512-Byte-Blöcke (eine Platte mit 4-KiB-Blöcken lehnt
  der Treiber ab), ein Befehl zur Zeit. AHCI: nur das erste ATA-Laufwerk eines Controllers (die Brücke kennt eine
  Platte je Controller), kein NCQ, kein ATAPI, kein An- und Abstecken im Betrieb. Kein echter Controller geprüft.
  IDE und SD-Leser bleiben im Kern. USB-Speicher treibt der USB-Prozess über dieselbe Brücke (`usb-treiber.md`).
* **Ein Auftrag zur Zeit, zwei Kopien je Auftrag** (Kern ↔ Prozess ↔ DMA-Puffer); Durchsatz nicht gemessen.
* **Schreiben aus einem Systemaufruf** ist nicht geprüft (spät eingehängte Dateisysteme sind nur lesbar); Schreiben
  und Leeren nur über `platten probe`.
* **Zustand der CPU unter KVM** (Segmente, MSRs, Adressraum nach dem Leihen) zeigt erst der CI-Kern-Job; am Gerät
  nichts geprüft. Mehr als zwei Kerne, Last auf anderen Kernen während des Leihens und eine Unterbrechung, die
  wirklich auf einen blockierten Kern zielt, sind nicht geprüft (der Weg dafür – Nachsehen im Takt – ist gebaut).
* Ein Programm im Hintergrund, das nur rechnet, lässt auf einem Rechner mit einem Kern die Kernkonsole warten
  (schon vorher so; beim Prüfen des hängenden Treibers aufgefallen).
