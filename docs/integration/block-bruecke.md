# Platte als Prozess: Blockbrücke und geliehener Prozessor (`ultar-blocktreiber`)

Stand: 25.12.2026 (Treiber der Startplatte, der hängt: Zweig `offen/w4-treiber`, QEMU und QEMU/KVM) / 24.12.2026 (Abbildungen nach der Datei, Zweig `offen/w4-kernb`; `UPCI_BLK_DETACH`, Zweig `offen/w3-kern`) / 23.12.2026 (Punkt 8: NVMe-Abschlusseintrag; Frist je Befehl; Zweig `offen/prod-treiber`, QEMU/KVM) / 21.12.2026 (Punkt 3: `dup2`/`execve`, Zweig `offen/fn3-kern`, gebaut) / 18.12.2026 · geprüft gegen `main` 43627e1b und Zweig `claude/project-thread-cb11up` (Wiederholung beim Treiberwechsel) · Beleg: **QEMU/TCG lokal** 18.12.2026 (`tools/kern-test/platten-treiber.sh`: `PLATTEN-TREIBER: ALLES OK`, `tools/kern-test/start-platte.sh`: `START-PLATTE: ALLES OK`); **CI unter KVM** 18.12.2026: Platten-Tor grün (Lauf 50178591091 und 50189830374), Startplatte in fünf von sechs Läufen grün (Lauf 50189830374, Ursachen danach behoben, neuer KVM-Lauf offen); Gerät offen.

## Zweck

Die Plattentreiber des Kerns (NVMe, AHCI, IDE, virtio-blk, USB-Speicher) verarbeiten in Ring 0, was ein Controller
meldet (SECURITY-AUDIT V-07). Netzkarten, USB und Ton laufen seit TR-1 bis TR-8 als Prozesse hinter dem Geräte-Handle
`/dev/ultar/pci` (`pci-griff.md`); bei Platten ging das bisher nicht, weil die Blockschicht des Kerns nicht auf einen
Prozess warten konnte. Dieser Schritt baut die zwei fehlenden Teile und belegt sie an einer
**zweiten** Platte: `ultar-blocktreiber` treibt virtio-blk, mit `--nvme` einen NVMe-Controller, mit `--ahci` die erste
SATA-Platte eines AHCI-Controllers, mit `--sdhci` die Karte in einem SD-Leser und mit `--ide` das erste
ATA-Laufwerk eines IDE-Controllers. Auch die **Startplatte** kann so laufen, mit einem Kern, der den Treiber in
seinem eigenen Abbild mitbringt (Abschnitt „Startplatte“); im ausgelieferten Kern bleibt sie beim Kerntreiber.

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
| HAL | `system/hal/ultar-hal-pci/src/block.rs` (`blk_attach`, `blk_next`, `blk_done`, `blk_detach`, `BLK_PENDING`), `virtio.rs` `Queue::offer_pair` | die drei Aufrufe der Brücke; Deskriptorkette aus zwei Teilen |
| Regeln ohne `unsafe` | `system/services/ultar-blocktreiber/src/lib.rs` | Auftrag gegen die Platte prüfen (`job`), Kopf und Kette von virtio-blk (`header`, `chain`), Antwort prüfen (`finished`) – 4 Tests |
| NVMe-Regeln ohne `unsafe` | `system/services/ultar-blocktreiber/src/nvme.rs` | `CAP` entschlüsseln und ablehnen (`caps`), Identify (`controller`, `namespace`), Auftrag in Stücke nach `MDTS` (`pieces`), Befehl und Seitenliste (`io`, `page_list`), Abschluss gegen den einen Befehl prüfen (`verdict`) – 7 Tests |
| AHCI-Regeln ohne `unsafe` | `system/services/ultar-blocktreiber/src/ahci.rs` | Befehlstabelle mit Register-FIS und einem Datenbereich (`table`), Befehlskopf (`header`), IDENTIFY entschlüsseln und ablehnen (`identity`), Ende des Befehls gegen die bewegten Bytes prüfen (`state`) – 5 Tests |
| SD-Regeln ohne `unsafe` | `system/services/ultar-blocktreiber/src/sdhci.rs` | Befehlswort (`command`), Takt nach Version des Controllers (`clock`), Betriebsbedingungen (`powered`, `in_blocks`), Größe aus dem CSD Version 1 und 2 und ablehnen (`sectors`), Kartenstatus (`accepted`), Auftrag in Befehle zu höchstens 128 Blöcken, Block- oder Byteadresse (`pieces`), Fehler vor Ereignis (`state`) – 7 Tests |
| IDE-Regeln ohne `unsafe` | `system/services/ultar-blocktreiber/src/ide.rs` | Kanäle nach Schnittstellenbyte und I/O-BARs (`channels`), IDENTIFY entschlüsseln und ablehnen (ATAPI, ohne LBA, große logische Sektoren; `identity`, `text`), Taskfile für LBA28/LBA48 (`task`, `job_task`), Statusbyte (`state`) – 6 Tests |
| Portaufrufe | `kernel/ultar-kern/src/svcdev/pci/port.rs`, HAL `port.rs` | I/O-Ports nur des gebundenen Geräts, je Zugriff ein geprüfter Aufruf (`pci-griff.md`) |
| Treiber | `system/services/ultar-blocktreiber/src/main.rs` (Schleife, `Backend`), `virtio_disk.rs`, `nvme_disk.rs`, `ahci_disk.rs`, `sdhci_disk.rs`, `ide_disk.rs` | virtio 1.x über PCI (`1af4:1042`, `1af4:1001` über die moderne Schnittstelle), eine Warteschlange; mit `--nvme` der erste freie NVMe-Controller (Klasse 01/08/02): Admin- und ein E/A-Schlangenpaar, Namensraum 1, nur 512-Byte-Blöcke, Meldung 0 (MSI-X oder MSI); mit `--ahci` der erste freie AHCI-Controller (Klasse 01/06/01): Controller-Reset beim Start, erster Anschluss mit ATA-Laufwerk, Befehlsplatz 0, 48-Bit-Adressen, nur 512-Byte-Sektoren, eine Meldung (MSI) oder die Leitung; je ein Auftrag zur Zeit |

### Die Brücke

| Aufruf | Bedeutung |
|---|---|
| `UPCI_BLK_ATTACH` 0x5550_4310 | Zeiger auf `[Sektoren: u64, Sektorgröße: u64]`; nur Geräte der PCI-Klasse 01, USB-Host-Controller (0c/03, für USB-Speicher) und SD-Host-Controller (08/05), nur 512 Byte, nur von einem Prozess ohne weitere Fäden (`EACCES`). Antwort: Nummer der Platte. Die Platte heißt `treiberprozess <bb:dd.f vvvv:dddd>` und bleibt für immer in der Liste; ein neuer Prozess desselben Controllers übernimmt sie (gleiche Größe, sonst `EINVAL`), damit sich keine Plattennummer im Kern verschiebt. `EAGAIN`, wenn die Blockschicht beim ersten Anmelden gerade belegt ist (ihre Sperre wird nicht abgewartet). Beim Übernehmen nimmt der Kern die Sperre gar nicht: die Nummer steht seit dem ersten Anmelden in der Brücke. Ein Auftrag an genau diese Platte hält die Sperre, während er auf den Nachfolger wartet; ein `EAGAIN` beim Übernehmen hielt deshalb die Startplatte unter KVM fest (Befund 18.12.2026, CI-Lauf 50246523400, `start-platte.sh` alle Arten rot), und vorher nannte ein Übernehmen ohne Sperre Platte 0 statt der wahren Nummer (`usb-treiber.sh` Speicher smp2). |
| `UPCI_BLK_NEXT` 0x5550_4311 | Zeiger auf 48 Byte: der Kern füllt Kennung, Art (0 lesen, 1 schreiben, 2 leeren), ersten Sektor, Sektoren; die letzten zwei Wörter nennen Puffer und Platz des Prozesses – Schreibdaten kopiert der Kern dorthin. `EAGAIN` ohne Auftrag |
| `UPCI_BLK_DONE` 0x5550_4312 | Zeiger auf `[Kennung, Status, Puffer]`; Status 0 = erledigt, der Puffer hält, was ein Lesen ergab |
| `UPCI_BLK_DETACH` 0x5550_432c | Medium abgezogen (nur Datenträger hinter USB- und SD-Host-Controllern, sonst `EPERM`): ein laufender Auftrag scheitert, die Platte behält ihre Nummer, antwortet aber nur noch mit Fehler (`BlockDev::gone`), ihre Einhängungen verschwinden; das nächste `UPCI_BLK_ATTACH` meldet eine neue Platte |
| Bit 61 der `read`-Maske | ein Auftrag wartet (oder: der Kern bittet den Treiber, nach seinem Gerät zu sehen, s. u.) |

Ein Auftrag zur Zeit (mehr lässt `BLOCK` nicht zu), höchstens 128 KiB; längere Zugriffe gehen in Stücken. Frist je
Auftrag 10 s. Ohne Treiber, nach der Frist, bei Fehlerstatus oder wenn der Prozess endet: der Zugriff endet mit
einem Fehler (`EIO` für das Programm), die Platte bleibt „ohne-treiber“ in der Liste. `/proc/ultar/pci-griffe` zeigt
je Platte `bedient|antwortet-nicht|ohne-treiber`, Aufträge, Fehler, Leihen und vergebliche Waren.

**Ein Treiber, der nicht antwortet, kostet die Frist einmal** (25.12.2026): nach einem Auftrag ohne Antwort scheitern
alle weiteren sofort, bis der Treiber wieder an seinen Handle kommt (`UPCI_BLK_NEXT` oder `UPCI_BLK_DONE`; der Kern
weckt ihn dafür). Seit neue Platten von selbst eingehängt werden (9.10), fragt der Kern eine frisch angemeldete siebenmal nach
ihrem Dateisystem; ein stummer Treiber hielt einen Rechner mit einem Kern dafür 70 s an, in denen niemand den
Hardware-Wachhund nachlädt – er startete neu (Tor PLATTEN-TREIBER, `regelbruch-smp1`, CI-Lauf auf `91c1bbad3`). An der
**Startplatte** beendet der Kern einen solchen Treiber, und der Ersatz übernimmt (siehe unten).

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

### Startplatte

Das Treiberprogramm kann nicht von der Platte kommen, die es treiben soll. Ein Kern, der mit dem Merkmal
`startplatte` gebaut ist (`KERN_FEATURES=startplatte bash scripts/build-kern.sh`), trägt deshalb das statisch
gebundene `ultar-blocktreiber` in seinem Abbild (`proc/carried.rs`); Secure Boot und die Messung des Kerns decken es
mit ab. Ablauf beim Start, gleich nach dem Binden der Kerntreiber und **vor** der Suche nach Dateisystemen:

1. Für jeden Controller der Klasse 01, den der Kern nach der Regel unter „Abgabe“ abgegeben hat (Schalter **und**
   Abschottung), startet er das mitgebrachte Programm mit dem einen Recht `device_handle` und dem Gerätefenster
   genau dieses Controllers. Die Art (`--nvme`, `--ahci`, virtio) liest der Kern aus Klasse und Kennung.
2. Er wartet höchstens 8 s darauf, dass der Prozess die Platte anmeldet. Meldet er keine (Art, die der Treiber
   nicht kann, etwa NVMe mit 4-KiB-Blöcken), beendet der Kern ihn und bindet den **Kerntreiber** nach
   (`driver::bind_late`, Zeile `kerntreiber … uebernimmt`): lieber Ring 0 als ein System, das nicht startet.
3. `/`, `/data` und alles Weitere werden danach wie sonst eingehängt; jeder Blockzugriff geht über die Brücke.

**Ein Ersatzprozess steht bereit.** Stirbt der Treiber der Platte, auf der `/` liegt, kann kein neuer gestartet
werden: schon das Anlaufen eines Programms (Pfade auflösen, `/proc/self/exe`, `/sys`) braucht Sperren des
Dateisystems, die ein wartender Plattenauftrag hält. Deshalb hält der Kern je Startplatte einen zweiten Prozess
desselben Programms (`--ersatz`): er hat den Geräteknoten schon offen und versucht alle 250 ms `UPCI_BIND`, was
scheitert, solange der erste lebt. Beim Ende des Treibers nimmt er den Controller, setzt ihn zurück und meldet die
Platte neu – dafür braucht er nur Aufrufe am Handle und anonymen Speicher, die auch auf einem geliehenen Prozessor
erlaubt sind. Ein Auftrag, dessen Treiber starb, leiht seinen Kern bis zu 5 s dem Ersatz und wird dann **einmal
wiederholt** (Zähler `wiederholt:` in `/proc/ultar/pci-griffe`); der Aufrufer sieht keinen Fehler. Der Scheduler
rückt den Ersatz zum Treiber auf und startet einen neuen Ersatz, sobald die Platte wieder bedient wird (höchstens
fünf je Minute). Ein Treiber, der nicht endet, aber einen Auftrag 10 s lang nicht beantwortet, wird dafür beendet
(`carried::end_hung`, 25.12.2026); auch dann sieht der Aufrufer nur die Wartezeit.

**Dabei gefundener Fehler im Kern:** `write` auf eine Datei tat die Dateisystemarbeit unter der Prozesssperre
`PROCS`. Ein wartender Plattenauftrag leiht mit `PROCS.try_lock`; hält ein zweiter Kern `PROCS` und wartet selbst
auf die Sperre des Dateisystems, stehen beide (mit zwei Kernen bis zum Neustart durch den Wächter). Der Schreibpfad
arbeitet jetzt nach dem Lösen der Sperre (`syscall.rs`, `Out::File`). Danach am Code durchgesehen und ebenso
umgestellt: Schreiben des Kerns an eine Datei (`write_bytes`: `sendfile`, `sendmsg`), `ftruncate` (`fs::grow` fragt
die Einhängetabelle), `msync` und das Sichern beim `munmap` (`filemap::sync_range`). `open`, `fsync`, `close`,
`rename` und `link` speichern schon immer ohne die Sperre. Was bleibt, steht unter „Offen“.

## Prüfung

QEMU/TCG lokal, 17.12.2026.

`tools/kern-test/platten-treiber.sh` (Tor in `ci.sh`): Startplatte am Kerntreiber (`1af4:1001`), zweite Platte
`1af4:1042` hinter `intel-iommu` mit Remapping, 64 MiB ext4 mit drei Dateien. Je mit **einem** und mit **zwei** Kernen:

| Was | Ergebnis |
|---|---|
| `platten probe 1` von der Konsole (kein Faden wartet) | 192 KiB in Stücken gelesen, letzter Sektor umgekehrt geschrieben, geleert, zurückgelesen, wiederhergestellt: 5–29 ms; das Abbild ist danach unverändert (`cmp`) |
| `einhaengen`, dann `plattenproz lies` (zwei Fäden lesen zugleich 700 000 und 300 001 Byte, Summen stimmen) | Fäden warten in Systemaufrufen und leihen ihren Kern: 0,05–0,06 s |
| `plattenproz absturz` (SIGKILL) | Platte bleibt, „ohne-treiber“; Lesen einer nie gelesenen Datei endet sofort mit `EIO`; neu gestarteter Treiber übernimmt dieselbe Platte, Datei liest, Probe wieder grün |
| Regelbruch (`plattenproz treiber frech`: unerlaubter Systemaufruf mit Auftrag in der Hand; `haengt`: rechnet über die Frist) | ein Kern: beide Aufträge enden mit „antwortet nicht“ (der erste nach 10 s, die folgenden sofort), Konsole und Programme laufen weiter; zwei Kerne: den aufgeschobenen Aufruf macht der andere Kern, der Auftrag wird beantwortet |
| Gegenprobe ohne IOMMU | `1af4:1042 -> virtio-blk`, der Prozess findet nichts („behält der Kern“) |

Dieselben Läufe mit einem NVMe-Controller als zweiter Platte (QEMU `nvme`, `1b36:0010`, Start mit
`treiberprozess /bin/ultar-blocktreiber 1b36:0010 -- --nvme`): Probe 17–21 ms, Dateien lesen, Absturz und Neustart,
Gegenprobe ohne IOMMU (`[nvme] nvme0n1` beim Kerntreiber) grün. Zusatzlauf mit `mdts=1`: der Treiber meldet
„hoechstens 8 KiB je befehl“, jeder größere Auftrag geht in Stücken, die Dateien lesen mit richtigen Summen.

Und mit einer SATA-Platte am AHCI-Controller der q35-Maschine (`8086:2922`, `ide-hd`, Start mit
`treiberprozess /bin/ultar-blocktreiber 8086:2922 -- --ahci`): Probe 6–19 ms, Dateien lesen, Absturz und Neustart
(der Controller kann kein FLR, der Treiber setzt ihn beim Start selbst zurück), Gegenprobe ohne IOMMU
(`[ahci] sata0` beim Kerntreiber) grün.

Zusatzlauf `virtio-layout` (18.12.2026): dasselbe ext4 mit 1-KiB-Blöcken und 256-Byte-Inodes, wie es ein älteres
`mkfs.ext4` anlegt (CI-Runner 1). Lesen, Absturz, `open` einer nie gelesenen Datei endet mit `EIO` (nicht `ENOENT`),
Neustart, Datei liest.

Und mit einer SD-Karte im Leser `sdhci-pci` von QEMU (`1b36:0007`, Klasse 08/05, Start mit
`treiberprozess /bin/ultar-blocktreiber 1b36:0007 -- --sdhci`, 18.12.2026): Die Daten gehen Wort für Wort durch das
Pufferregister, der Controller bekommt keinen Speicher und kein Bus-Mastering – auch ein falscher Controller kann
nichts beschreiben. Er hat kein MSI, der Treiber nimmt die Leitungsunterbrechung. 64-MiB-Karte (SDSC,
Byteadressen, CSD 1) mit einem und zwei Kernen: Probe 93–97 ms, Dateien lesen, Absturz und Neustart; 4-GiB-Karte
(SDHC, Blockadressen, CSD 2) mit zwei Kernen: Probe und Dateien; Gegenprobe ohne IOMMU (`[sdhci] sd…` beim
Kerntreiber) grün.

Und mit einem ATA-Laufwerk am IDE-Controller PIIX3 von QEMU im Kompatibilitätsmodus (`8086:7010`, Ports
`0x1f0`/`0x3f6`, Start mit `treiberprozess /bin/ultar-blocktreiber 8086:7010 -- --ide`, 18.12.2026): kein DMA, keine
Unterbrechung, jeder Portzugriff ein geprüfter Aufruf. Probe 30–40 ms, Dateien lesen, Absturz und Neustart, ein und
zwei Kerne, Gegenprobe ohne IOMMU (`[ide] ide0` beim Kerntreiber) grün. Lauf `ide-ports` (`plattenproz ports`):
ungebunden kein Port; Status und Steuerports beider Kanäle erreichbar; Tastatur-Controller `0x60`, Neustart über
`0x64`, PCI-Konfiguration `0xcf8`, `0x1f8` gleich hinter dem Kanal, `0x3f7` neben dem Steuerport, über das Kanalende
reichende, ungerade und dreibreite Zugriffe, eine Wortfolge an `0x60` abgewiesen (`EPERM`), mehr als ein Sektor
(`EINVAL`), Ziel in fremdem Speicher (`EFAULT`).

**Startplatte:** `tools/kern-test/start-platte.sh` (Tor `START-PLATTE`) baut den Kern mit `startplatte` in
einen eigenen Bauordner (`kernel/ultar-kern/target/startplatte`) und eine GPT-Platte mit der Startpartition und einem ext4 `ultar-data`
(`/data`). Je mit virtio-blk (`1af4:1042`), NVMe (`1b36:0010`) und AHCI (`8086:2922`), je mit einem und zwei Kernen,
hinter `intel-iommu` mit Remapping – 85 Prüfungen:

| Was | Ergebnis |
|---|---|
| Start | kein Kerntreiber an der Platte, `/` und `/data` über die Brücke; `kerntest` und `zelltest` laufen von ihr |
| `plattenproz wechsel` (16 MiB und 8 MiB): Treiber wird mit `SIGKILL` beendet, während ein Programm schreibt und `fsync` ruft | der Ersatz übernimmt, kein Aufruf scheitert, ein anderer Prozess bedient danach, die Datei liest zurück wie geschrieben; zweimal hintereinander; `fehler:0–2 wiederholt:0–2` bei rund 6900 Aufträgen je Lauf |
| `plattenproz wechsel … haengt` (seit 25.12.2026): der Treiber endet nicht, seine Gruppe wird angehalten (`cgroup.freeze`) | nach 10 s beendet ihn der Kern, der Ersatz übernimmt, kein Aufruf scheitert, die Datei liest zurück wie geschrieben (QEMU 25.12.2026, Stand 9f998d248: 21 Läufe am G1 ohne KVM und 8 auf server1 mit KVM, je zwei Kerne, alle ALLES OK; vorher fragte die Prüfung nur einmal, ob der alte Prozess weg ist, und war in 2 von 15 Läufen rot) |
| Platte danach auf dem Host | beide Dateien tragen das geschriebene Muster (`debugfs dump`), `e2fsck -fn` ohne Befund |
| Rückfall: zweite NVMe-Platte mit 4096-Byte-Blöcken | `kerntreiber nvme uebernimmt`, der Start geht weiter |
| Gegenprobe ohne IOMMU | der Kern behält die Startplatte trotz Schalter |

Dazu nach den Kernänderungen wiederholt: `usb-treiber.sh`, `netz-treiber.sh` (virtio und e1000e), `pci-griff.sh`,
`ton-treiber.sh`, `platten-treiber.sh`. Befund aus dem Bau: unter TCG kommt im Fenster `sti; pause; cli` keine Unterbrechung an (jeder
Auftrag dauerte 1 s bis zum Nachsehen des Schedulers) – deshalb `sti; hlt; cli`.

### CI unter KVM (18.12.2026)

| Lauf | Ergebnis |
|---|---|
| `main` da17f2ad, Lauf 50178591091, Runner 2, KVM | `PLATTEN-TREIBER: ALLES OK` (virtio-blk, NVMe, AHCI, ein und zwei Kerne) – erster Beleg des geliehenen Prozessors unter KVM |
| `main` 43627e1b, Lauf 50189830374, Runner 2, KVM | `PLATTEN-TREIBER: ALLES OK`; `START-PLATTE`: virtio-blk, NVMe je ein und zwei Kerne und AHCI mit einem Kern grün, Rückfall und Gegenprobe grün; **AHCI mit zwei Kernen rot**: der erste Treiberwechsel ließ `open` scheitern (`fehler:2 wiederholt:1`), der zweite gelang |
| PR-Läufe 50162423136 (abc5fe8b) und 50210328042 (db35c8aa), Runner 1, KVM | `START-PLATTE: ALLES OK` auf db35c8aa (erster KVM-Beleg nach den drei Berichtigungen unten). `PLATTEN-TREIBER` rot, in allen sechs Läufen dieselbe Prüfung: nach dem Ende des Treibers meldet `open` einer noch nie gelesenen Datei „nicht vorhanden“ statt E/A-Fehler (Ursache 4). Ton- und AMD-Vi-Tor auf diesem Runner ebenfalls rot (nicht Blockbrücke: das Tonprogramm passt nicht ins Testabbild, „Disk full“) |

**Ursachen, behoben (`block.rs`, `proc.rs`):**

1. *Abmelden und Fehlschlagen waren zwei Schritte.* `detach` nahm der Platte erst den Halter und schlug danach den
   laufenden Auftrag fehl. Dazwischen konnte ein wiederholter Auftrag schon beim nächsten Treiber liegen und wurde
   an seiner Stelle fehlgeschlagen („treiberprozess meldet einen fehler“, `fehler:2 wiederholt:1` – das Bild des
   roten KVM-Laufs; lokal in einem von sechs Wiederholungsläufen nachgestellt). Beides geschieht jetzt unter der
   Sperre des Auftrags.
2. *Wiederholt wurde nur, wenn die Platte gerade ohne Halter war.* Ein Auftrag sieht den Treiber enden, bevor ein
   anderer Kern dessen Handle schließt; war der alte Halter noch eingetragen oder der Ersatz schon gebunden, ging der
   Fehler an den Aufrufer. Jetzt merkt sich der Auftrag den Halter, an den er ging, lässt bis zu 500 ms die
   Nachfolger auf seinem Kern laufen und wird wiederholt, sobald ein anderer Halter eingetragen ist; bleibt
   derselbe Treiber, hat er den Fehler selbst gemeldet.
3. *Prozessende unter der Prozesssperre.* `end_group` schloss die Dateien des beendeten Prozesses unter `PROCS`; eine
   geschriebene Datei wird dabei gespeichert. Endet ein Prozess, während ein anderer auf die Platte wartet (im
   Prüfprogramm das Kind, das den Treiber beendet und die offene Datei geerbt hat), stehen beide bis zur Frist von
   10 s („treiberprozess antwortet nicht“, lokal in einem von sieben Läufen). Jetzt legt `end_group` die Dateien
   beiseite; der Scheduler jedes Kerns schließt sie ohne Sperre, bevor er einen Faden wählt (`proc::bury`), und
   `reboot` vor dem Ausschalten. Bis dahin halten die Beschreibungen den Inhalt: ein `open` desselben Pfads liest,
   was geschrieben wurde. Pipes, Sockets und der Speicher gehen wie bisher sofort. Dieselbe Lage hatten zwei
   weitere Wege (gefunden 21.12.2026, OFFEN-PLAN 3.9 (d)): `dup2`/`dup3` über einen offenen Deskriptor und `execve`
   mit close-on-exec ließen die Beschreibung unter `PROCS` fallen – jetzt nach dem Lösen der Sperre (`fdtest`
   Teil 6 prüft, dass die Datei dabei gespeichert wird; gebaut, QEMU nicht gelaufen). `fsync` einer stückweise
   geschriebenen Datei schreibt ebenfalls ohne `PROCS`.

4. *Lesefehler bei der Namensauflösung galt als „nicht vorhanden“.* Runner 1 hat ein älteres `mkfs.ext4`: 1-KiB-Blöcke
   und 256-Byte-Inodes. Dort liegt der Inode einer noch nie gelesenen Datei nicht im Speicher; fehlt der Treiber,
   scheitert das Lesen, und `ext4`-`lookup` gab das als „kein Eintrag“ weiter (`ENOENT`). Ein Programm kann so nicht
   unterscheiden, ob eine Datei fehlt oder die Platte ausfällt, und legt sie womöglich neu an. Jetzt zählt `ext4.rs`
   abgewiesene Lesezugriffe je Platte (`read_errors`), und `fs::mnt_open` meldet `EIO`, wenn die Auflösung leer
   ausging und dabei gelesen werden musste. Lokal nachgestellt mit `mkfs.ext4 -b 1024 -I 256` (vorher rot, danach
   grün); `platten-treiber.sh` prüft dieses Layout seitdem in jedem Lauf (`virtio-layout`).

5. *Prüfskript, nicht Kern:* `start-platte.sh` legte den üblichen Kern nach seinem Bau über die Datei zurück, die
   cargo als harten Verweis auf sein aufbewahrtes Ergebnis führt, und überschrieb damit dieses Ergebnis. Der nächste
   Lauf mit unveränderten Quellen (CI-Neustart des Laufs 50215954279) prüfte so den üblichen Kern unter dem Namen
   des Startplatten-Kerns: alle 63 Prüfungen rot. Jetzt wird der Verweis vor dem Zurücklegen entfernt; ein so
   überschriebenes Ergebnis erkennt das Skript (dem Kern fehlt die Zeile aus `proc/carried.rs`) und baut neu.
6. *Nachschlagen der Ersatzprozesse mit `try_lock` (21.12.2026, CI-Lauf 50757296787, virtio mit zwei Kernen).* Ob der
   fragende Faden selbst ein Treiber der Startplatte ist (`carried::own`) und welche Prozesse sie übernehmen
   (`carried::successors`), las der Plattenauftrag mit `KEPT.try_lock`. Hielt der Scheduler des anderen Kerns `KEPT`
   gerade in `carried::watch` – das tut er gleich nach dem Ende des Treibers, `lost` weckt ihn –, galt die Sperre als
   Antwort: der Faden „sei Treiber“. Ein Auftrag während des Wechsels scheiterte dann sofort mit „kein treiberprozess“
   oder wurde nicht wiederholt; der Aufrufer bekam einen Schreibfehler, ext4 verlor einen Metadatenblock („ext4
   damaged“). Ein Diagnosekern meldete in jedem Lauf mit diesem Fehlerbild (3 von 3) „KEPT besetzt“ unmittelbar davor. Jetzt stehen
   Adresse, Treiber und Ersatz je Startplatte zusätzlich in Atomics (`SEEN`), die nur unter `KEPT` geschrieben und ohne
   Sperre gelesen werden; die Lesereihenfolge (Ersatz vor Treiber) verliert den Ersatz auch beim Aufrücken nicht.
   Wiederholungsläufe auf dem Build-Server (nur virtio, zwei Kerne, QEMU/TCG): dieses Fehlerbild ohne Behebung in 5 von 150 Läufen (unveränderter `main` 2/50, Diagnosekern 3/100), mit Behebung in 0 von 178 Läufen (die übrigen 176 grün: Dateien wie geschrieben, `e2fsck` sauber).
7. *Der Treiber las seine eigene Platte (22.12.2026).* In denselben Läufen endete selten ein Auftrag an einen lebenden
   Treiber nach `ANSWER_MS` mit „treiberprozess antwortet nicht“. Der Zeitgeber ruft auf Kern 0 im Faden, den er gerade
   trifft, `socket::poll` und damit `devices::poll`; dort sucht `usb4::poll` in den ersten 60 s nach dem Start alle
   20 ms die Datei `ultar/usb4` auf der Startpartition. Traf es den Plattentreiber, wartete er im Kern auf die Sperren
   des Dateisystems, deren Halter auf ihn wartete, und danach auf seinen eigenen Auftrag. Belegt mit einer Marke um
   dieses Lesen: in jedem Fehlerlauf stand der Treiberfaden auf Kern 0 darin, ohne Systemaufruf, LBA 2080 (FAT der
   Startpartition). `fs_late::poll` hatte die Prüfung schon, `usb4::poll` nicht. Jetzt kehrt `devices::poll` im Faden eines
   Plattentreibers oder des Ersatzes (`block::on_driver`) sofort um; der nächste Takt in einem anderen Faden sieht nach.
   Wiederholungsläufe (virtio, zwei Kerne, je Runde 3 TCG- und 3 KVM-VMs gleichzeitig, beide Kerne im Wechsel):
   am 22.12. abgebrochen, Gegenbeleg steht aus (normal und verschärft: beide Kerne sehen bei jedem Takt nach).
   Als Netz bleibt: `ask_once` lehnt einen Auftrag des eigenen Treibers sofort ab und protokolliert ihn
   (`[blockbruecke] … aus dem treiber selbst`), `lend::until` schreibt bei Fristablauf den Zustand (`[leihen] …`).

8. *NVMe: der Abschlusseintrag wurde in der falschen Reihenfolge gelesen (23.12.2026, `nvme-stuecke`, nachts 4 von 5;
   „meldet einen befehl, der nicht unterwegs war“).* `nvme_disk.rs` las die vier Wörter des Eintrags aufsteigend und
   prüfte danach das Phasenbit in Wort 3. Kam der Eintrag zwischen Wort 2 und Wort 3 an, standen Warteschlange und Kopf
   des alten Inhalts (beim ersten Umlauf Nullen, also Warteschlange 0) neben der neuen Phase: der Treiber hielt eine
   gute Antwort für unmöglich und beendete sich, die Platte war ohne Treiber. Der Fall trifft `nvme-stuecke`, weil dort
   jeder Auftrag in viele Befehle zerfällt. Jetzt liest `nvme::take` zuerst das Wort mit der Phase und den Rest nur,
   wenn sie neu ist (der Controller schreibt sie zuletzt); der Kerntreiber `nvme.rs` tat das schon. Belege: Rechner-Test
   `an_entry_that_arrives_while_it_is_read_is_never_mixed` (Ankunft an jeder Stelle); zwei Fäden auf server3, 20 Mio.
   Einträge: alte Reihenfolge 53 gemischt, neue 0. In der VM trat der Fehler von selbst nicht auf (15 Läufe und
   rund 385 000 Befehle mit 14 rechnenden Prozessen daneben); mit einer Pause von 200 `pause` zwischen den Wörtern bricht der alte
   Treiber in 2 von 5 Läufen mit genau dieser Meldung ab, der neue mit derselben Pause in keinem (Zahlen unter „Prüfung“).
   Keine Frist wurde geändert.
9. *Ein Gerät, das nicht mehr antwortet, hielt den Treiber für immer fest (23.12.2026).* NVMe, AHCI, virtio-blk und SDHCI
   warteten ohne Frist auf ihren Abschluss. Ging er verloren, scheiterte der Auftrag im Kern nach 10 s, der Treiber
   wartete weiter, und jeder folgende Auftrag lief ebenso ab. Jetzt endet der Treiber nach 8 s ohne Antwort
   (`main.rs` `Reply`, „geraet antwortet nicht“); der Kern setzt das Gerät zurück, der nächste Treiber übernimmt.

Lauf 50215954279 (8c1c5848, KVM), erster Versuch: `PLATTEN-TREIBER`, `START-PLATTE`, Ton, AMD-Vi, USB grün.

Der Wettlauf aus 1 und 2 hängt an echter Gleichzeitigkeit; der Lauf 50210328042 (KVM, sechs Kerne) ist der erste
Beleg, dass er weg ist. Ursache 4 ist lokal belegt, unter KVM erst mit dem nächsten CI-Lauf.

### Letzte Abbildung einer beschriebenen Datei beim Prozessende (18.12.2026)

Der Adressraum eines endenden Prozesses wird unter `PROCS` freigegeben. Fiel dabei die letzte gemeinsame
Abbildung einer beschriebenen Datei weg (`Backing::drop` → `filemap::unmapped`), wurde die Datei dort
gespeichert, also unter der Sperre, die ein Plattenauftrag an einen Treiberprozess zum Leihen braucht. Jetzt
merkt `unmapped` nur vor; `filemap::settle` speichert ohne Sperre, aufgerufen von `proc::bury` im Planer jedes
Kerns (wie die Dateien aus `GRAVE`) und vor dem Ausschalten. Bis dahin bleibt das Objekt der Inhalt der Datei
(`read` sieht es über `filemap::live`); erst nach dem Speichern wird es vergessen, und nur wenn es niemand neu
abgebildet hat. Nebenbei: die Abbildung wird jetzt nach den Dateibeschreibungen des Prozesses gespeichert,
gewinnt also gegen eine ältere Kopie in einem gleichzeitig offenen Deskriptor. Seit 24.12.2026 gehört das Objekt zur
Datei (`ofile::Node`), nicht zu ihrem Pfad: gespeichert wird unter dem Namen, den sie dann hat, und nicht mehr, wenn sie
gelöscht oder ersetzt wurde (`kernel-ext4.md`, „Ein Deskriptor steht für die Datei“).

Wer die Datei öffnet, während sie so gespeichert wird, liest vom Dateisystem noch die Bytes von vorher. Seit der Umstellung vom
24.12.2026 bekamen nur Beschreibungen, die schon vor dem Speichern offen waren, die neuen; ein Programm, das gleich nach dem Ende
des abbildenden Prozesses öffnete, las nach dem Vergessen des Objekts Nullen, und hätte es geschrieben, wären die Bytes der Abbildung
verloren gewesen (`START-PLATTE` mit zwei Kernen auf dem G1, drei von drei Fällen, 25.12.2026). Jetzt sucht `Node::store_mapped` die
offene Datei nach dem Speichern und zählt vorher weiter (`stored_mappings`); `open` vergleicht den Zähler, nachdem die Datei eingetragen
ist, und liest noch einmal, wenn er sich bewegt hat. Eine von beiden Seiten sieht die andere immer.

Prüfung: `plattenproz abbild /data/m.bin 4` (ein Kind schreibt 4 MB über `MAP_SHARED` und endet ohne `msync`
und `munmap`) in `start-platte.sh`; die Datei muss gelesen und auf der Platte wie geschrieben stehen.
Lokal unter TCG grün (18.12.2026, virtio und AHCI, je ein und zwei Kerne). Das Skript baut ein behaltenes
Startplatten-Abbild neu, wenn eine Quelle des Kerns oder der Gastprogramme jünger ist.

## Offen

* **Startplatte nur mit eigenem Kernbau, nicht ausgeliefert.** Der Auslieferungskern ist ohne `startplatte`
  gebaut. Vor einer Vorgabe fehlen: Beleg unter KVM und am Gerät, Start über A/B-Slot, verity und verschlüsselte
  Daten durch die Brücke, mehr als zwei Kerne, Durchsatz (zwei Kopien je Auftrag), Wiederholungsläufe gegen
  seltene Wettläufe. Der Ersatzprozess wacht viermal je Sekunde auf. Fällt der Treiber aus, bevor ein Ersatz
  steht, endet der Auftrag nach der Wiederholung mit Fehler.
* **Einhängen** einer späten Platte nur von Hand (`einhaengen`), nur lesen, kein Dienst.
* **virtio-blk, NVMe, AHCI, SD-Karten und IDE.** NVMe: nur Namensraum 1, nur 512-Byte-Blöcke (eine Platte mit 4-KiB-Blöcken lehnt
  der Treiber ab), ein Befehl zur Zeit. AHCI: nur das erste ATA-Laufwerk eines Controllers (die Brücke kennt eine
  Platte je Controller), kein NCQ, kein ATAPI, kein An- und Abstecken im Betrieb. Kein echter Controller geprüft.
  SD: nur die Karte im ersten Steckplatz, 3,3 V und 25 MHz (keine schnelleren Modi, kein 1,8 V), Daten über das
  Pufferregister statt DMA, SDUC (über 2 TiB) abgelehnt, kein Wechsel der Karte im Betrieb (der Treiber endet,
  wenn sie entnommen wird). Nur QEMUs `sdhci-pci` geprüft, nicht der O2-Micro-Leser des Beelink. IDE: nur das erste ATA-Laufwerk (Master vor
  Slave, erster Kanal vor dem zweiten), PIO ohne Unterbrechung und ohne Bus-Master-DMA, ein Portaufruf je Register
  und je Sektor (Durchsatz nicht gemessen); ATAPI übergangen. Nur QEMUs PIIX3 im Kompatibilitätsmodus geprüft. USB-Speicher treibt der USB-Prozess über dieselbe Brücke (`usb-treiber.md`).
* **Ein Auftrag zur Zeit, zwei Kopien je Auftrag** (Kern ↔ Prozess ↔ DMA-Puffer); Durchsatz nicht gemessen.
* **Schreiben aus einem Systemaufruf** ist nicht geprüft (spät eingehängte Dateisysteme sind nur lesbar); Schreiben
  und Leeren nur über `platten probe`.
* **Zustand der CPU unter KVM** (Segmente, MSRs, Adressraum nach dem Leihen) zeigt erst der CI-Kern-Job; am Gerät
  nichts geprüft. Mehr als zwei Kerne, Last auf anderen Kernen während des Leihens und eine Unterbrechung, die
  wirklich auf einen blockierten Kern zielt, sind nicht geprüft (der Weg dafür – Nachsehen im Takt – ist gebaut).
* Ein Programm im Hintergrund, das nur rechnet, lässt auf einem Rechner mit einem Kern die Kernkonsole warten
  (schon vorher so; beim Prüfen des hängenden Treibers aufgefallen).
