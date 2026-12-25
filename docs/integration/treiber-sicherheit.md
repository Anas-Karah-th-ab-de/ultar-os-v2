# Treiber-Sicherheitsmodell – DMA-Rechte, Zeitgrenzen, Abschalten, Wiederanlauf

Stand: 24.12.2026 (Abmelden aller Kerntreiber, Neustart stiller Netzkarten, von virtio-blk und HDA, PCIe-Fehler, falsche Domäne: Zweig `offen/w4-treiber`, QEMU/TCG und Host-Tests; NVMe und AHCI im Kern: Neustart nach Fehler und ausbleibender Antwort; xHCI im Kern: Abbau und Wiederanlauf, Absturzschleife unter `ultar-init`, vmxnet3-Ringprüfung, Zweig `offen/w3-treiber`, QEMU/KVM) / 23.12.2026 (Fehlertabelle je Treiberklasse, Hänger-Wache, Zweig `offen/prod-treiber`, QEMU/KVM) / 22.12.2026 (Matrix je Treiber, Abgleich mit dem Code, Zweig `offen/inv-kern`) / 19.12.2026 (Fehlersturm eines Treiberprozesses, Zweig `claude/project-thread-8vaxn1`); 06.12.2026 · geprüft gegen `main` 8faa4d00 (Zweig `claude/project-thread-nf9tvo`) · Beleg: Code-Durchsicht 06.12.2026 (alle Kerntreiber unter `kernel/ultar-kern/src/drivers/`); QEMU 06.12.2026 (`tools/kern-test/iommu-fehler.sh`); Host-Tests der Treiber-Crates; am Gerät: Absturz und Neustart von sechs Prozess-Treibern (G1 19.12.2026, `STAND.md` 1.1h), VT-d und Umleitung an (10.12.2026)

## Zweck

Ein Treiber ist die Stelle, an der ein fremdes Stück Hardware (mit eigener Firmware) in den Kern greift. Das Modell
legt fest, was jedes Gerät darf und was der Kern tut, wenn es sich falsch verhält: welchen Speicher es per DMA
erreicht, wie lange der Kern auf es wartet, wie es abgeschaltet und wieder angelaufen wird und welche Prüfungen das
belegen. Es ist Abschnitt 2 des Meilensteins PRE-PRODUCTION-READY (`docs/OFFEN-PLAN.md`); der Beleg am Gerät folgt
in HARDWARE-VALIDATION (`docs/TREIBER-STAND.md` B14).

## Aufbau

Regeln für **jeden** PCI-Treiber des Kerns (Schnittstelle `driver.rs` `Driver`):

1. **DMA nur über die IOMMU.** Eigene Puffer kommen aus `iommu::dma_alloc` (in der Domäne des Geräts eingetragen) und
   gehen über `iommu::dma_free` zurück (erst aus der Domäne, IOTLB geleert, dann an den Allokator; unbestätigt →
   Quarantäne). Fremder Speicher (Programmpuffer von GPU und NPU) nur über `dma_map`/`dma_unmap`; ein unbestätigtes
   oder fehlerhaftes Austragen schaltet den Bus-Master des Geräts ab (`iommu.md`, V2b). Ganze, ausgerichtete
   2-MiB-Blöcke eines Puffers stehen seit 15.12.2026 als ein 2-MiB-Eintrag in der Domäne (weniger IOTLB-Fehltreffer);
   wird nur ein Teil davon ausgetragen, wird der Eintrag erst geteilt – ohne Speicher dafür geht der ganze Block
   (das Gerät verliert dann eher zu viel als zu wenig). Kein Gerät bekommt den ganzen
   RAM. Durchgesetzt von der Regel `dma` in `ultar-check` (`integration/ultar-check.md`): ein Aufruf des
   Seitenallokators (`mem::alloc_pages`, `mem::free_run` …) in `drivers/` oder `svcdev/` ist ein Fehler, außer mit
   einem Kommentar `// NOT-DMA:` (reiner CPU-Speicher; heute zwei Stellen, s. unten).
2. **Jedes Warten auf das Gerät hat eine Zeitgrenze** (`uptime_ms`/`uptime_ns` oder Zähler) und endet mit einem
   Fehler statt zu hängen.
3. **DMA-Fehler des Geräts** meldet die IOMMU per Unterbrechung (`iommu/fault.rs`, V3): die ersten 8 je Gerät
   stehen im Protokoll, ab 32 in einer Sekunde („Fehlersturm“, seit 10.12.2026 je Zeitfenster) wird der Bus-Master
   des Geräts abgeschaltet; eine Flut aller Einheiten maskiert das Fehlerereignis für das Fenster. Hält ein
   **Treiberprozess** das Gerät (`/dev/ultar/pci`), beendet der Kern seit 19.12.2026 diesen Prozess
   (`svcdev/pci/sturm.rs`, OFFEN-PLAN 7.27); der Prozess kann den Bus-Master danach nicht wieder einschalten
   (Konfigurationsschreiben EPERM – vorher möglich, also fail-open). Erst ein erfolgreicher FLR beim Freigeben gibt
   das Gerät dem nächsten Treiber zurück; ohne FLR bleibt es gesperrt.
   Ohne VT-d bindet auf echter Hardware kein PCI-Treiber (fail-closed, Ausnahme bewusst über
   `\ultar\dma-schutz`; `iommu.md`, „Ohne VT-d“).
   **Hänger** eines Treiberprozesses: 30 s ohne Aufruf am Handle, während etwas auf ihn wartet → der Kern beendet
   ihn (`svcdev/pci/haenger.rs`, `pci-griff.md`). **Geräte, die nicht mehr antworten**, erkennt der Treiber selbst und
   endet, damit der Kern zurücksetzt (seit 23.12.2026): Platten nach 8 s je Befehl, Netzkarten, wenn ein Rahmen bei
   bestehender Verbindung 10 s unfertig bleibt (`sendewache.rs`), xHCI nach zwei Befehlen ohne Antwort, Ton, wenn die
   laufende Ausgabe 1 s stillsteht. Vorher liefen diese Treiber weiter und das Gerät war bis zum Neustart des Rechners tot.
4. **Abschalten:** ein Treiber mit `can_remove`/`remove` setzt das Gerät zurück, danach schaltet die Geräteschicht
   Bus-Master und Dekodierung ab (`devices/mod.rs` `unbind`). Ein Treiber ohne diesen Weg wird nie gelöst. Beim
   Ausschalten und Neustart meldet der Kern den NVMe-Platten das Abschalten (`nvme::herunterfahren`); jeder Neustart
   ist ein Kaltstart über die Firmware (`power.rs`), Geräte laufen also nie in einen neuen Kern hinein.
5. **Fehlgeschlagenes Einrichten:** der Bus-Master bleibt an (ein abgeschaltetes Grafikgerät nähme der
   Firmware-Anzeige das Bild), aber die Domäne enthält nur die Puffer des Treibers und die RMRR des Geräts – es
   erreicht nichts anderes.

Code: `kernel/ultar-kern/src/iommu/dma.rs`, `iommu/fault.rs`, `driver.rs`, `devices/mod.rs`, die Treiber unter
`kernel/ultar-kern/src/drivers/`; Regel: `tools/ultar-check/src/rules/dma.rs`.

## Verhalten und Grenzen

### Matrix: wo ein Treiber läuft und was ein Absturz bedeutet (22.12.2026, am Code gelesen)

Gemeinsam für **jeden Treiber als Prozess** (`svcdev/pci.rs`, `pci/abbau.rs`, Dienstdateien `rootfs/etc/ultar/services/`):
eigener Benutzer, Recht `device_handle` und Gerätefenster (`geraete`), Filter `app`; Binden nur, wenn DMA-Domäne **und**
Interrupt-Remapping (IR) für das Gerät aktiv sind, sonst `EPERM`; Absturz → Bus-Master und Meldungen aus, Warten auf
Ausstehendes, FLR (sonst PM-Reset), Puffer aus der Domäne, Neustart durch `ultar-init` (200 ms bis 30 s, seit 24.12.2026
für Treiber ohne Obergrenze). Gemeinsam für **jeden Treiber im Kern**: volle Kernrechte, eigene DMA-Domäne (auf echter
Hardware ohne IOMMU bindet er nicht), IR nur, wenn jede Einheit es kann; ein Panik-Fehler im Treiber hält **das ganze
System** an, einen Neustart des Treibers gibt es nicht.

Belegstufe: höchste Stufe, auf der **Absturz und Neustart** gelaufen sind (Quelle `TREIBER-STAND.md` Abschnitt 0);
alle Läufe sind älter als der heutige `main`, die QEMU-Läufe wiederholt die CI, soweit dort eingetragen.

| Treiber | Ort in der Vorgabe | als Prozess: Dienst (Benutzer), Gerätefenster | Rechte über `device_handle` hinaus | Beleg Absturz/Neustart |
|---|---|---|---|---|
| Intel E610 | Prozess (fest) | `netztreiber-e610` (857), `-e610-b` (858): `8086:57b0`, `57b1` | – | Gerät |
| e1000e-Familie, igb (82576/I350) | Prozess, wo abgeschottet; sonst Kern (igb: keiner) | `netztreiber-e1000` (861), `-igb` (869): jede Intel-Netzkarte des Benutzermodus | – | QEMU |
| RTL8139, vmxnet3 | Prozess, wo abgeschottet; sonst Kern | `-rtl8139` (867), `-vmxnet3` (868): nur ihre Kennungen | – | QEMU |
| 8254x, virtio-net | Kern; Prozess mit Schalter | `netztreiber-e1000` (861); `netztreiber` (856): `1af4:1041`, `1000` | – | QEMU |
| RTL8168/8169, übrige ixgbe | Kern; Prozess mit Schalter | `-rtl8168` (871), `-ixgbe` (872): jede Netzkarte des Herstellers | – | nicht getestet |
| WLAN BE200 | Kern; Prozess mit Schalter | `wlantreiber` (874): jede Intel-Netzkarte | – | Gerät |
| xHCI und USB-Klassen | Kern; Prozess mit Schalter | `usbtreiber` (862), `-b` (875): jeder Intel-USB-Controller, `1b36:000d` | `input_inject` | Gerät |
| HDA, AC'97 | Kern; Prozess mit Schalter | `tontreiber` (863): jeder Intel-Ton-Controller | – | Gerät (HDA), QEMU |
| NVMe, AHCI, virtio-blk, SDHCI, IDE | Kern; Prozess mit Schalter | kein Dienst: Kernkonsole oder Bau `startplatte` (`block-bruecke.md`) | – | QEMU |
| virtio-gpu, Standard-VGA | Kern; Prozess mit Schalter | `anzeigetreiber` (870): `1af4:1050`, `1234:1111` | – | QEMU |
| Intel NPU | Kern; Prozess mit Schalter | `npu-treiber` (876): `8086:7d1d`, `ad1d` | – | nicht getestet |
| USB4 | Kern; Prozess mit Schalter | `usb4treiber` (873): jeder Intel-USB-Controller | – | nicht getestet |
| virtio-rng | Kern; Prozess mit Schalter | `zufallsquelle` (855): `1af4:1044` | – | QEMU |
| Intel-Anzeige, Intel-Grafik, NVIDIA (Erkennung), SMBus, PS/2 | Kern (Intel-Grafik: begründet, siehe unten) | nicht gebaut | alle Kernrechte | nicht implementiert |

„Schalter“ ist `\ultar\treiberprozess` auf der Startpartition (höchstens vier Kennungen, dazu Wörter für ganze Klassen). Grenzen der Abschottung:
ein Fenster „jede Netzkarte des Herstellers“ lässt einen Netztreiber auch eine **freie** andere Netzkarte desselben
Herstellers binden, die der Kern dem Benutzermodus überlässt (nie eine gehaltene, nie eine des Kerns); ein
Treiberprozess kann wie jeder Dienst Internet-Sockets öffnen (`kernel-isolation.md`, „Firewall“).

### Umstellweg: Treiber als Prozess ab Werk (seit 25.12.2026)

Ein Treiber zieht je **Klasse** um (`netz wlan ton usb usb4 npu anzeige zufall`, `drivers/kernel/ringe/src/prozess.rs`), nicht alle auf einmal.
Was ohne Schalterdatei gilt, steht an einer Stelle: `AB_WERK` in derselben Datei, heute leer. Die Datei `\ultar\treiberprozess` des
Inhabers ersetzt es ganz, das Wort `kern` nimmt also einen einzelnen Rechner zurück.

Was dabei schützt, ist gebaut: ein Gerät geht nur an einen Prozess, wenn der Kern es abschotten kann (eigene DMA-Domäne und
Unterbrechungs-Umleitung), sonst bleibt der Kerntreiber. Hat 60 s nach dem Start der Dienste noch nie ein Prozess mit ihm gearbeitet, nimmt es der
Kerntreiber (`devices/rueckfall.rs`); hat einer gearbeitet, nie mehr – sonst brächte ein Angreifer das Gerät durch einen Absturz zurück in
Ring 0. Ein Prozess, der 30 s nichts tut, obwohl etwas wartet, wird beendet (`svcdev/pci/haenger.rs`), `ultar-init` startet ihn ohne Obergrenze neu.

Schritte je Klasse, jeder umkehrbar:

1. **Ein Rechner:** `sh tools/kern-test/geraet-treiberprozess.sh an "<klasse>"`, Neustart, nach zwei Minuten `… pruefen`: jeder Prozess hält sein
   Gerät, wird einmal beendet und hat es binnen 40 s wieder. Dazu die Funktion selbst (Spalte „dazu prüfen“). Zurück: `… aus`.
2. **24 Stunden im Gebrauch:** `/proc/ultar/pci-griffe` zeigt danach `haenger-beendet:0`, `dma-fehler-beendet:0` und je Gerät `arbeitet`.
3. **Ab Werk:** das Wort in `AB_WERK` aufnehmen. Prüfungen, die den Kerntreiber dieser Klasse meinen, bekommen `kern` in ihr Abbild.
4. **Zurück für alle:** das Wort wieder herausnehmen; der vorige A/B-Platz startet bis dahin mit dem alten Stand.

| Klasse | Beleg als Prozess heute | dazu prüfen | was der Vorgabe noch im Weg steht |
|---|---|---|---|
| `netz` | E610 Gerät (fest als Prozess); e1000e, igb, RTL8139, vmxnet3 QEMU (Prozess, wo abgeschottet) | DHCP, 100 MB, Kabel ziehen | Karten, die nur der Schalter nennt (8254x, RTL8168, ixgbe): kein Beleg an echter Karte |
| `wlan` | Gerät 18./19.12.2026 (BE200: WPA2, Neustart unter Verbindung) | Beitritt, 100 MB, `kill` unter Verbindung | Dauerlauf |
| `ton` | Gerät 19.12.2026 (HDA) | `pcmtest`, Mikrofon | Dauerlauf; der HDA-Controller des G1 kann kein FLR: nach einem DMA-Sturm bleibt er bis zum Neustart aus |
| `usb` | Gerät 19.12.2026 (Tastatur, Maus, Hub) | Tastatur, Maus, Stick, Bluetooth | Bildschirme an DisplayLink-Docks kann nur der Kerntreiber; xHCI des G1 ohne FLR |
| `usb4` | keiner | `geraet-usb4.sh` | Dock fehlt |
| `npu` | über VFIO 19.12.2026 (`ACCELTEST`) | Spracherkennung | Unterbrechung an den Prozess, Lauf unter `ultar-init` |
| `anzeige`, `zufall` | QEMU | – | nur virtuelle Maschinen |

**Empfehlung** (Entscheidung der Sitzung vom 25.12.2026, vom Inhaber änderbar): `AB_WERK` bleibt leer, bis eine Klasse die Schritte 1 und 2 am
Gerät hinter sich hat; zuerst `wlan` (größte Fläche: fremde Funkrahmen, kein Startbedarf), dann `ton`. `usb` erst, wenn der Prozess
DisplayLink kann. Beleg dieses Abschnitts: Kistentests (`ringe`, 38); QEMU am 25.12.2026 (`treiber-prozess.sh`, Stand db52fd16e: ALLES OK –
Rückfall, kein Rückfall nach getaner Arbeit, Neustart, Schalter je Klasse). Startzeit dort, ohne KVM: der USB-Prozess hielt sein Gerät 0,4 s
nach dem Start der Dienste (`ZEITEN=1`). Der Gerätelauf steht aus.

### Warum die Intel-Grafik im Kern bleibt (25.12.2026)

Der Schnitt ist entworfen (`architecture/adr-treiber-benutzermodus.md`, „Intel-Grafik und Intel-NPU“), wird aber vorerst nicht gebaut. Er würde kaum
schützen und viel kosten:

* **Der Prozess hielte fast alles, was zu schützen ist.** Er schriebe die Seitentabellen der Grafikeinheit. Wer das kann, erreicht jede Seite in ihrer
  DMA-Domäne: die Bilder aller Programme, den Bildschirm samt Sperre und Systemdialog. Den Rest des Speichers hält schon heute die
  IOMMU von ihr fern, mit und ohne Prozess.
* **Ohne Bild gibt es keinen sicheren Rückfall.** Sperrbildschirm, Systemdialog und die Meldung eines Kernstopps brauchen die Anzeige. Endet der
  Prozess, muss das Gerät zurückgesetzt werden, und der Bildschirm ist bis zum Neustart des Treibers dunkel.
* **Jeder Auftrag an die Grafikeinheit** ginge zweimal durch einen Prozesswechsel; der Dienst für Sprachmodelle reicht viele kleine ein.

Was angreifbar ist, und was dagegen steht:

| Eingang | Gegenmaßnahme |
|---|---|
| Daten des Bildschirms (EDID, DisplayPort-Register, Antworten über DDC/CI) | nur in den Kisten `drivers/kernel/intel-display` und `intel-gt` ausgewertet: `forbid(unsafe_code)`, 201 bzw. 142 Prüfungen, darunter fehlerhafte und abgeschnittene Eingaben |
| Programme über `/dev/dri` | Recht `COMPUTE` oder `RAW_DEVICE`, sonst nicht zu öffnen; eigene Seitentabelle je Programm, Aufträge laufen darin (`BATCH_PPGTT`), nicht im Adressraum des Treibers |
| Auftrag, der hängt | Frist 5 s, dann wird die Warteschlange angehalten |
| Firmware (GuC) | vom Hersteller signiert, die Hardware prüft sie; Längen ihrer Meldungen werden geprüft |
| Gerät schreibt, wohin es nicht soll | eigene DMA-Domäne, nur eingetragene Seiten; DMA-Fehler schaltet das Gerät ab |

**Was bleibt:** rund 6600 Zeilen im Kern mit 19 `unsafe`-Blöcken. Ein Speicherfehler dort hat Kernrechte, ein Panik-Fehler hält das System an.
Neu zu bewerten ist die Ausnahme, wenn dort ein ausnutzbarer Fehler gefunden wird oder die Grafikeinheit getrennt von der Anzeige
zurückgesetzt werden kann, ohne dass das Bild ausfällt.

### Fehler je Treiberklasse (23.12.2026, QEMU/KVM auf server3)

`tools/kern-test/treiber-recovery.sh alle`, Fehler vom Injektor im Testkern (`pci-griff.md`), Treiber wie ausgeliefert. Nach
jedem Fall: Gerät neu gebunden und benutzt, zweiter Treiberprozess (virtio-rng) lief ohne Neustart weiter, kein Kernstopp.
„Treiber“ = er erkannte das kaputte Gerät und endete, „Kern“ = die Hänger-Wache beendete ihn, „heilt“ = Gerät arbeitete weiter.

| Klasse | SIGKILL im Leerlauf | SIGKILL mitten in der Arbeit | Hänger | Unsinn in allen DMA-Puffern | Puffer nicht abgebildet (echte DMA-Fehler) | 6 Abstürze: Speicher |
|---|---|---|---|---|---|---|
| virtio-blk | ok | ok | Kern | Treiber | Treiber | +12 KiB |
| NVMe | ok | ok | Kern | Treiber | Treiber | +8 KiB |
| AHCI | ok | ok | Kern | heilt | Treiber | +20 KiB |
| SDHCI, IDE (ohne DMA) | ok | ok | Kern | – | – | −8, 0 KiB |
| xHCI mit Stick | ok | ok | Kern | Treiber | Treiber | +40 KiB |
| virtio-net | ok | ok | Kern | Treiber | Treiber | +8 KiB |
| e1000e, igb | ok | ok | Kern | Treiber | Treiber | 0, +12 KiB |
| RTL8139 | ok | ok | Kern | heilt | Kern (`dma_fehler`, siehe unten) | +4 KiB |
| vmxnet3 | ok | ok | Kern | wie e1000 | Treiber | +12 KiB |
| HDA | ok | ok | Kern | heilt | Treiber | +32 KiB |

**DMA-Fehler, die der Treiber nicht merkt (7.27):** die RTL8139 meldet Rahmen als gesendet, auch wenn ihr Zugriff an der IOMMU
scheitert. Der Kern beendet deshalb den Prozess selbst, wenn die DMA-Fehler seines Geräts anhalten (`ultar_iommu::persist`:
nicht ein einzelner Stoß; vergessen nach einer Minute Ruhe; `svcdev/pci/sturm.rs::dma_fehler`), gezählt als
`dma-fehler-beendet:` in `/proc/ultar/pci-griffe`. Der Fehlersturm (32 je Sekunde) stoppt weiter zusätzlich den Bus-Master.
**igb, Unsinn in den Puffern (23.12.2026):** trug der nächste Sendeplatz Zufallswörter ohne Fertig-Bit, wartete der Treiber für immer auf ihn,
während alle übergebenen Rahmen als fertig galten: kein Netz, kein Ende. Seitdem endet er nach 10 s ohne freien Sendeplatz
(`sendewache.rs` `blocked`; e1000-Familie, E610, RTL8168).
**e1000e „1 von 7 ohne Netz“: Ursache gefunden (23.12.2026), es war nicht die Karte.** Der Ausfall kam auch vor jedem Fehler vor.
Der `ping` des Kerns wartete selbst an der Karte auf die Antwort; läuft gleichzeitig ein Programm auf einem anderen Kern
(der Treiberprozess, der seine Rahmen übergibt), holte `socket::poll` die Antwort vorher ab und warf sie weg. Je nach Zeit traf es
jede Netzkarte (RTL8139 nach „unsinn“: 14 von 21 Pings ohne Antwort, Karte in Ordnung). Seitdem bekommt jeder wartende Ping
auch, was `socket::poll` holt (`net.rs` `overheard`). Ohne `alle` (CI) laufen acht Klassen; e1000e, igb, SDHCI und IDE nur mit `alle` (Laufzeit). Vektoren, Handles, Prozesse und Fehlfreigaben waren in jeder Klasse vor und nach den sechs Neustarts gleich (Grenze für Speicher
192 KiB, ein Treiber hält 200 KiB bis 2 MiB). Die Obergrenze einer Absturzschleife setzt `ultar-init` (zehn kurze Läufe,
`cargo test -p ultar-init`); in der VM prüft sie `init-schleife.sh`: ein Treiberdienst, dessen Gerät bei jedem Start außerhalb seiner
Domäne schreibt, wird zehnmal vom Kern beendet und zurückgesetzt, `ultar-init` gibt auf (`reason=crash_loop`), ein zweiter Dienst läuft ohne
Neustart weiter, und danach übernimmt ein heiler Treiber das Gerät. Nicht in der Tabelle: Anzeige, AC'97, Zufallsquelle (eigene Tore), E610, BE200, NPU,
RTL8168 (QEMU hat kein Modell).

### Kerntreiber im Einzelnen

Stand je Treiber (Code-Durchsicht 06.12.2026; „Fehlerfälle“ = Host-Tests, deren Name einen Fehler, eine
Zeitüberschreitung oder eine Ablehnung prüft):

| Treiber | DMA-Rechte | Zeitgrenzen | Abschalten | Reset/Wiederanlauf | Prüfung mit Fehlern |
|---|---|---|---|---|---|
| NVMe (`nvme.rs`) | eigene Domäne, Warteschlangen und Datenpuffer aus `dma_alloc` | CSTS mit CAP.TO, Befehle mit `poll(end)`, Unterbrechung mit Frist (`irqwait.rs`) | `remove` (23.12.2026); Shutdown-Meldung beim Ausschalten (3 s) | keine Antwort → Controller aus und an, Befehl noch einmal; Startwächter für die Unterbrechung (`disk_irq.rs`) | QEMU (q35-nvme, Wächter `trying`→`failed`) |
| AHCI (`gen_ahci.rs`) | eigene Domäne, `dma_alloc` | `wait(cond, ms)` | `remove` (23.12.2026) | Port-Neustart nach jedem Fehlschlag, ohne Antwort Befehl noch einmal | QEMU (q35-ahci) |
| virtio blk/net/rng/gpu | eigene Domäne, `dma_alloc`; ACCESS_PLATFORM | `wait`/`wait_for` mit ms; Status-Reset höchstens 10⁶ Lesungen | blk, net, gpu: `remove` (Reset, bestätigt); rng: keiner | blk: keine Antwort in 10 s → Gerät zurückgesetzt, Auftrag wiederholt (`virtio_blk.rs` `neustart`); net: steht oder vergisst alles → neu gebunden (`NetDev::stuck`); sonst keiner | QEMU: `iommu-fehler.sh` (rng: Zugriff außerhalb blockiert und gemeldet, unbestätigtes Austragen → Bus-Master aus) |
| e1000/e1000e (`gen_intel_eth.rs`) | eigene Domäne, `dma_alloc`; seit 06.12. auch Rückgabe über `dma_free` (vorher am IOMMU vorbei, s. unten) | `wait` mit ms | `remove`: RX/TX aus, Unterbrechungen maskiert, Gerätereset (500 ms) | 10 s kein Rahmen fertig oder Register lesen Einsen → Reset und neu gebunden, gleicher Name und Adresse | QEMU (NETZ e1000/e1000e, Kabel raus/rein) |
| vmxnet3 | eigene Domäne, `dma_alloc` | Senden mit Frist | `remove` (Reset) | keiner | QEMU (NETZ vmxnet3) |
| E610 (`gen_ixgbe.rs`) | eigene Domäne, `dma_alloc` | alle Warteschleifen mit Frist | `remove` (`ultar_ixgbe::halt`): Ringe aus, Zugriffe beendet, Reset, Karte an ihre Firmware zurück | Verbindung neu aushandeln; steht die Karte, wie e1000 | kein QEMU-Modell; Karte aus Registern (14 Host-Tests); Gerät (VFIO) |
| WLAN (`gen_iwl`, `iwl_*.rs`) | eigene Domäne, `dma_alloc` | alle Warteschleifen mit Frist | `remove` (`ultar_iwl_pcie::halt`): Verbindung endet, Zugriffe bestätigt aus, Reset, Speicher zurück | Firmware-Wiederanlauf nach Absturz (`gen_iwl::restart`), seit 24.12.2026 ohne Speicherverlust (vorher blieben je Wiederanlauf alle Puffer des alten Laufs liegen) | Karte aus Registern mit spielender Firmware (Start, Befehle, Absturz, Abmelden); Gerät |
| HDA (`gen_hda.rs`) | eigene Domäne, `dma_alloc` | mit Frist | `remove` (Ströme an, `CRST`) | laufende Ausgabe steht 1 s → Karte an Ort neu eingerichtet, das Programm spielt weiter (`gen_hda/neustart.rs`) | QEMU (intel-hda) |
| xHCI + USB-Klassen | **eine** Domäne für alle USB-Geräte des Controllers, `dma_alloc` | `wait_for` mit ms | USB-Geräte: Abbau je Klasse beim Abziehen (`dma_free`); Controller: `remove` (Halt, Reset, alle Geräte ab) | Controller gibt auf (HSE/HCE) → Reset und Neueinrichtung; Port-Reset; Bluetooth setzt angehaltene Endpunkte zurück (`bt::recover`) | QEMU (Abziehen/Anstecken über den Monitor, GERAETETEST-USB) |
| USB4 (`usb4.rs`) | eigene Domäne, `dma_alloc` | mit Frist | `remove`: Tunnel ab, Ringe aus und so zurückgelesen | keiner | Host 25 Tests (6 Fehlerfälle, auch Verschwinden an jeder Stelle) |
| Intel-Grafik (`intel_display/`) | eigene Domäne: GuC-/GGTT-Puffer und Seitentabellen aus `dma_alloc`, Programmspeicher über `dma_map`/`dma_unmap` (fail-closed), Stolen Memory über RMRR | Schritt 0,5 s, Stopp 3 s, Auftrag 5 s; vblank mit Frist | GT-Stopp gibt allen Programmspeicher aus der Domäne zurück (`gt_vm::free_all`), dann Reset der ganzen GT; Anzeige: `remove` (24.12.2026): Bildwege zurück auf die Fläche der Firmware oder aus, nur bestätigt freie Puffer gehen zurück | Auftrag über 5 s → Warteschlange angehalten, Speicherauszug (`gt_hang.rs`); Startwächter | Host 142 (`intel-gt`, 23 Fehlerfälle) + 167 (`intel-display`, 22) |
| NPU (`intel_npu/`) | eigene Domäne: Firmware-/Kernpuffer aus `dma_alloc`, Programmpuffer über `dma_map`; ein überschriebener alter Eintrag wird ausgetragen, sonst NPU-DMA aus | `Hw::wait` und `wait_job` mit Frist | Abschalten gibt den Speicher zurück (außer Puffern offener Programme); `remove`: IP-Reset und Takt aus bestätigt, solange kein Programm sie benutzt | Firmware-Neustart (0,45 s, Puffer bleiben); Fehlzugriff eines Programms bricht den Auftrag ab; Startwächter | Host 41 (8 Fehlerfälle); Gerät über VFIO (03.12.) |
| NVIDIA (`nvidia/`, `nvidia_display.rs`) | eigene Domäne, `dma_alloc` | mit Frist | – (nur Erkennung, schreibt kein Register) | – | Code |
| SD-Karte (`gen_sdhci.rs`) | kein DMA (PIO) | mit Frist | `remove` (Reset, Karte stromlos) | Controller-Reset beim Einrichten | – |

* **Lücke vom 06.12. geschlossen:** `gen_intel_eth` gab seine Ringe und Puffer (aus `dma_alloc`) beim Abbau mit
  `mem::free_run` zurück – die Seiten blieben in der Domäne des Geräts eingetragen und gingen trotzdem an den
  Allokator (nächster Besitzer per DMA erreichbar). Jetzt `iommu::dma_free`. Gefunden mit der neuen Regel `dma`.
  Ebenso (Commit eeb9848b) die bekannten Pfade der GPU (`gt_mem.rs`: GGTT-Puffer und Seitentabellen) und der NPU
  (`intel_npu/hw.rs` `KMem`).
* **Begründete Ausnahmen der Regel `dma`:** `virtio_rng.rs` `dma_probe` (eine Seite absichtlich außerhalb der
  Domäne – die Prüfung belegt, dass das Gerät sie nicht erreicht; wird nie zurückgegeben); `gen_xhci/dl3/mirror.rs`
  `picture` (Bildspeicher, den nur die CPU liest).
* **Zeitgrenzen:** alle 62 `while`/`loop` der Kerntreiber durchgesehen. Warten auf Hardware hat überall eine Frist.
  Ohne Frist sind nur Schleifen über Ringe, deren Ende der Treiber oder ein Zähler des Geräts bestimmt
  (`vmxnet3` `reap_tx`/`recv`, `ps2maus` `abholen` über die VMware-Hintertür): seit 24.12.2026 je Aufruf begrenzt
  (ein Ring, zwei Ringe, 256 Pakete). `iwl_trans` `take` liest den Schreibzeiger einmal und endet nach höchstens einem Ring.
* **Ring-Meldungen geprüft** (seit 10.12.2026, Plan 4.4, Crate `drivers/kernel/ringe`): was ein Gerät über einen
  Ring meldet, glaubt der Kern erst nach einer reinen, auf dem Host gefuzzten Prüfung. virtio (`virtio.rs`
  `Queue::poll`): nur Köpfe, die gerade beim Gerät sind, Länge ≤ beschreibbare Puffer, `used.idx` höchstens eine
  Ringlänge voraus, höchstens eine Ringlänge verworfener Einträge je Aufruf, `wait_for` hält auch bei fremden
  Abschlüssen die Frist; Zähler `virtio::REJECTED`. NVMe (`nvme.rs` `Q::run`): CID, SQ-Kennung und SQ-Kopf des
  Abschlusses; späte Abschlüsse früherer Befehle werden übergangen (`nvme::STALE`), unmögliche brechen ab. xHCI
  (`gen_xhci.rs` `pump`): Slot und Endpunkt jedes Ereignisses, höchstens ein Ring je Durchlauf, höchstens 256
  zurückgelegte Ereignisse (`gen_xhci::DROPPED`). e1000/e1000e/ixgbe (`recv`): DD, EOP, Fehlerbits, Länge 1..=Puffer;
  ein über mehrere Deskriptoren geteilter Rahmen wird ganz verworfen. vmxnet3 (seit 24.12.2026, `ultar_ringe::vmxnet3`): Ringplatz und Länge jedes Abschlusses – vorher nahm der Kerntreiber den
  Platz des Geräts ungeprüft (12 Bit bei 32 Plätzen): ein bösartiger Wirt konnte bis 8 MiB hinter den Puffern lesen lassen. Nicht geprüft: Deskriptoren aus
  USB-Steuerübertragungen, AHCI, WLAN, virtio-gpu. Plan für Treiber im Benutzermodus:
  `architecture/adr-treiber-benutzermodus.md`.
* **Abschalten zur Laufzeit** (Kerntreiber, `kernel-device-interfaces.md`, Teardown) gibt es seit 24.12.2026 für jeden Treiber eines Geräts mit
  Funktion; ohne sind nur virtio-rng, die Brücken und die reine NVIDIA-Erkennung. Bestätigt ein Gerät das Stilllegen nicht, setzt der Kern es über
  PCIe zurück (`svcdev/pci/reset.rs` `by_force`); hilft auch das nicht, bleiben seine Puffer für immer in seiner Domäne.
* **Reset zur Laufzeit** im Kerntreiber (Gerät hängt, Treiber setzt es zurück und richtet es neu ein) gibt es für WLAN-Firmware,
  NPU-Firmware, GPU-Warteschlangen, xHCI (`devices/recover.rs`, höchstens dreimal in zehn Minuten; `kernel-device-interfaces.md`), NVMe und
  AHCI (nächster Punkt) und seit 24.12.2026 für die Netzkarten, virtio-blk und HDA. Vorher füllte eine Karte, die nichts mehr sendete, ihren Ring,
  bis der Rechner neu gestartet wurde.
* **Geräte ohne QEMU-Modell** (E610/ixgbe, BE200, USB4, NPU, Intel-Grafik) prüft die CI seit 24.12.2026 an Karten aus Registern
  (`sim.rs` der Kisten in `drivers/kernel`), die auch verweigern, hängen oder nach jedem einzelnen Zugriff verschwinden: Start und Abbau enden immer in
  begrenzter Zeit, und Speicher geht nur nach einer Bestätigung zurück. Das ersetzt keine Prüfung am Gerät.
* **Reste alter Rahmen auf der Leitung (behoben 24.12.2026):** E610 und ixgbe, im Kern und als Prozess, schickten Rahmen unter 60 Byte mit der Länge 60 ab,
  ohne die fehlenden Bytes zu füllen; dort standen Reste eines älteren Rahmens. Jetzt Nullen, wie bei allen anderen Karten.
* **Platten, die nicht antworten** (seit 24.12.2026): ein Befehl, dessen Frist ablief, gehört noch dem Laufwerk – es kann den
  Lesepuffer später füllen oder die Daten eines Schreibbefehls erst holen, wenn dort schon die des nächsten stehen. Vorher
  gaben NVMe und AHCI den Puffer trotzdem weiter: falsche Daten ohne Fehlermeldung waren möglich. Jetzt wird der NVMe-Controller
  (`nvme/start.rs`: aus, bestätigt, leere Schlangen, an) oder der SATA-Port (`gen_ahci.rs` `port_neu`, notfalls COMRESET) neu gestartet
  und der Befehl einmal wiederholt, höchstens dreimal in zehn Minuten; bestätigt das Gerät den Halt nicht, schlägt jeder weitere
  Zugriff fehl, ohne einen Puffer anzufassen. Frist je Befehl 8 s (NVMe, vorher 3) und 10 s (AHCI, vorher 5).
* **Lesefehler einer SATA-Platte:** der Controller hält danach die Befehlsliste an (AHCI 1.3.1, 6.2.2). Vorher startete sie niemand
  wieder; nach der Norm schlüge an echter Hardware jeder weitere Zugriff bis zum Neustart fehl (QEMU hält die Liste nicht an, dort
  gingen die nächsten Zugriffe auch vorher; am Gerät unbelegt, G1 hat kein SATA). Jetzt wird der Port neu gestartet, nur der eine
  Zugriff meldet den Fehler. QEMU 8.2 stürzt selbst ab, wenn der Port bei laufender Übertragung angehalten wird; `platten-fehler.sh`
  prüft SATA ohne Antwort deshalb erst ab QEMU 11 (belegt mit 11.0.3, dazwischen nicht probiert).
* **PCIe:** Fehlermeldungen (AER) werden seit 24.12.2026 ausgewertet, benannt, gezählt und behoben (Treiber neu, Verbindung zurückgesetzt, sonst abgemeldet), Steckplätze zur
  Laufzeit benutzt; `kernel-device-interfaces.md`, „PCI hot plug“ und „PCI Express errors“.
* **Falsche Domäne (7.27, 24.12.2026):** der Eintrag, der ein Gerät auf seine Seitentabelle zeigt, wird vor jedem Binden, beim Zurückgeben, bei jedem DMA-Fehler und
  einmal je Sekunde mit dem Geschriebenen verglichen (`iommu/kontext.rs`, `iommu.md`); ein falscher wird ersetzt, der Treiberprozess endet.
* **Unterbrechungs-Umleitung** (VT-d Interrupt Remapping): seit 10.12.2026 an, wenn jede Einheit sie bietet;
  ein Gerät löst nur seine eigenen Einträge aus (`iommu.md`). Am Beelink eingeschaltet abgelesen (10.12.2026); dass sie
  dort eine fremde Nachricht abweist, ist nicht belegt.

## Prüfung

```bash
cargo run --locked -p ultar-check -- dma        # keine Seite am IOMMU vorbei (Teil von `all` in der CI)
bash tools/kern-test/init-schleife.sh           # QEMU: Absturzschleife eines Treiberdienstes unter ultar-init
bash tools/kern-test/pci-hotplug.sh             # QEMU: Stecken, Abziehen, PCIe-Fehler, Karten, die alles vergessen
bash tools/kern-test/platten-fehler.sh          # QEMU: unlesbarer Sektor und Laufwerk ohne Antwort, NVMe und SATA
bash tools/kern-test/xhci-kern.sh               # QEMU: xHCI-Kerntreiber mit Unterbrechung, Controller gibt auf
bash tools/kern-test/iommu-fehler.sh            # QEMU mit intel-iommu: IOMMU-FEHLER: ALLES OK (Teil von ci.sh)
cargo test --manifest-path drivers/kernel/iommu/Cargo.toml   # 57 Tests, u. a. Fehlerspeicher, Fehlersturm je Zeit, Sperre ohne VT-d
cargo test --manifest-path drivers/kernel/ringe/Cargo.toml   # Ring-Prüfungen; FUZZ_ITERS/FUZZ_SEED für längere Zufallsläufe (ci.sh: 20 Mio.)
```

* 06.12.2026, `ultar-check all`: ok (Regel `dma` ohne Befund nach dem Fix in `gen_intel_eth` und den zwei
  `NOT-DMA`-Begründungen); Test `drivers_take_device_memory_only_from_the_iommu` in `tests/code_rules.rs`.
* 06.12.2026, QEMU (TCG, `intel-iommu,intremap=off,caching-mode=on`, virtio mit `iommu_platform=on`):
  `iommu-fehler.sh` → `IOMMU-FEHLER: ALLES OK` (Einzelheiten `iommu.md`, Prüfung); darin der Abbau der e1000
  (zweimal lösen und binden): die Zahl der eingetragenen DMA-Puffer bleibt gleich. Gegenprobe mit dem alten Abbau
  (`mem::free_run`): 24 → 32 Puffer, die Prüfung schlägt an.
* 10.12.2026, QEMU (TCG, lokal): `iommu-fehler.sh` mit den vier Starts ohne VT-d und `iommu grenze` →
  `IOMMU-FEHLER: ALLES OK` (`iommu.md`, Prüfung).
* 10.12.2026, Ring-Prüfungen: `ultar-ringe` 9 Tests, Zufalls-Fuzz 20 Mio. Eingaben je Prüfung (Saat 7) ohne Befund;
  QEMU (TCG, lokal) mit dem geprüften Kern: `netz-e2e.sh` (e1000, virtio-net, e1000e, vmxnet3) `NETZ: ALLES OK`,
  `vmware-like.sh` (AHCI/NVMe, xHCI, e1000) ok. Ein bösartiges Gerät wurde nicht nachgestellt (QEMU-Geräte melden
  nur Gültiges) – die Ablehnungspfade sind nur auf dem Host belegt.
* 19.12.2026, DMA-Fehlersturm eines Treiberprozesses (QEMU/TCG, Cloud): `ultar-zufallsquelle --dma-fehler N` lässt
  das Gerät außerhalb seiner Domäne schreiben; `pci-griff.sh` `PCI-GRIFF: ALLES OK` mit VT-d auf dem Wurzelbus (kein
  FLR: Gerät bleibt gestoppt, Neustart abgelehnt, Bus-Master EPERM), mit `FLR=1` hinter einem Root-Port (Neustart nach
  FLR) und mit `IOMMU=amd` (ohne Sturmteil: QEMU 8.2 schreibt unter AMD-Vi kein Ereignisprotokoll).
* Nicht belegt: Ereignisflut in QEMU – nur Host-Test; Gerätefehler-Simulation je Treiber (Gerät antwortet
  nicht, falsche Länge, Endlos-Ring) außer den Host-Tests von GPU, NPU, USB4, WLAN.

## Offen

- OFFEN-PLAN 7.18 – Abbau, Reset zur Laufzeit und Gerätefehler-Simulation je Treiber; Endlos-Ringe begrenzen; AER
  auswerten.
- OFFEN-PLAN 7.12 – Beleg am Gerät (B14).
