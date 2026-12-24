# ADR: Treiber im Benutzermodus – Weg und Reihenfolge

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 13.12.2026 · geprüft gegen Zweig `fix/sa4-nachweis` (SA-4) auf `main` 709e1bd5e · Beleg: erster Treiber auf echter
Hardware **Gerät** (Beelink G1, Laborkern, 13.12.2026: E610-Port als Prozess, 100 MB, Neustart nach FLR,
`integration/pci-griff.md`); Geräte-Handle QEMU/TCG lokal 13.12.2026 (`tools/kern-test/pci-griff.sh`); Ring-Prüfung:
Host-Tests mit Zufalls-Fuzzing `drivers/kernel/ringe` (10.12.2026); CI offen

Status: **angenommen; Grundlage (Geräte-Handle) und erster Treiber gebaut (13.12.2026), Umzug der Gerätetreiber offen** · Befund: SECURITY-AUDIT K-03 · Plan: PRE-PRODUCTION-REMEDIATION-PLAN 4.4 ·
Rahmen: `ARCHITECTURE-DECISION-SECURITY.md` („kein Neuschreiben als Mikrokernel; Treiber wandern hinter die IOMMU nach außen“)

## Befund

Alle PCI-Treiber laufen in Ring 0: rund 22 000 Zeilen unter `kernel/ultar-kern/src/drivers` (Stand 10.12.2026; die größten:
Intel-Anzeige ≈ 11 300, xHCI mit USB-Klassentreibern ≈ 7 800, WLAN `iwl_*` ≈ 2 500, NPU ≈ 1 800, NVIDIA-Anzeige ≈ 1 500).
Isoliert ist heute nur, **wohin** ein Gerät schreibt (VT-d-Domäne je Gerät, Interrupt Remapping; `integration/iommu.md`).
Was ein Gerät **meldet** (Indizes, Längen, Kennungen in DMA-Ringen), liest der Treiber im Kern; ein Fehler dort hält den
Kern an, und es gibt keinen Neustart eines einzelnen Treibers. Der Kern hat keine Schnittstelle, über die ein Prozess
BAR-Seiten, DMA-Puffer oder Unterbrechungen eines Geräts bekäme (kein UIO/VFIO-Gegenstück).

## Entscheidung

1. **Jetzt (gebaut 10.12.2026): Prüfen statt glauben.** Jeder Wert, den ein Gerät über einen Ring meldet und der als
   Index, Länge oder Zuordnung dient, läuft durch eine reine, auf dem Host gefuzzte Prüfung (`ultar-ringe`):
   virtio *used ring* (nur angebotene, offene Köpfe; Länge ≤ beschreibbare Puffer; `used.idx` höchstens eine Ringlänge
   voraus), NVMe-Abschluss (CID, SQ-Kennung, SQ-Kopf; späte Abschlüsse werden übergangen), xHCI-Ereignis (Slot, Endpunkt;
   höchstens ein Ring je Durchlauf, höchstens 256 zurückgelegte Ereignisse), e1000/e1000e/ixgbe-Empfang (DD, EOP,
   Fehlerbits, Länge; geteilte Rahmen ganz verworfen). Neue Treiber nutzen dieselben Prüfungen oder ergänzen das Crate.
2. **Treiber ziehen als eigene Prozesse aus, der Kern behält die Grundlage.** Im Kern bleiben: PCI-Aufzählung,
   IOMMU (Domäne je Gerät), Unterbrechungs-Zuteilung (MSI/MSI-X über Interrupt Remapping), Abschalten eines Geräts
   (Bus-Master aus) und die Treiber, ohne die das System nicht startet. Ein Treiberprozess bekommt über ein
   **Geräte-Handle** genau eines Geräts: dessen BAR-Seiten (ohne Konfigurationsraum-Schreibrecht außer erlaubten
   Feldern), DMA-Puffer aus dessen Domäne (der Kern trägt sie ein und nimmt sie beim Ende zurück) und je Vektor ein
   Warte-Objekt (`architecture/adr-warten-je-objekt.md`).
3. **Rechte statt root.** Das Handle setzt ein eigenes Recht `DEVICE_HANDLE` **und** eine Zuweisung je Gerät voraus
   (Gerätefenster `vendor:device`, aus dem Dienst-Schlüssel `geraete`, nur enger); der Prozess hat sonst keine Rechte
   (Rahmen S1–S8 in `ROADMAP-SECURITY.md`). Geändert am 13.12.2026: nicht `LOAD_DRIVER` – das hieße Kerncode laden und
   kein Dienst behält es (`Rights::INIT`); `DEVICE_HANDLE` erreicht nur Register, Domänen-Puffer und Meldungen eines
   Geräts, und nur die Dienste in `DEVICE_HANDLE_SERVICES` (ultar-init) dürfen es behalten.
4. **Neustart statt Stillstand.** Stirbt ein Treiberprozess, schaltet der Kern das Gerät ab (Bus-Master aus, Domäne
   leer, Vektoren frei, Quarantäne wie heute `inval.rs`), `ultar-init` startet den Treiber neu (begrenzt wie andere
   Dienste); Benutzer des Geräts sehen einen Fehler, keinen Kernstillstand.
5. **Reihenfolge des Umzugs** nach Angriffsfläche und Startbedarf:
   1. Treiber ohne Startbedarf mit großer, von außen beeinflussbarer Eingabe: WLAN (`iwl_*`, Funk-Rahmen und Firmware),
      USB-Klassentreiber hinter xHCI (RNDIS, CDC-ECM, UVC, UAC, Bluetooth; Gerätedeskriptoren von fremden Steckern);
   2. große Treiber ohne Startbedarf: NPU, NVIDIA-Anzeige;
   3. zuletzt Netz per Kabel, xHCI-Kern, Intel-Anzeige; Massenspeicher (NVMe, AHCI, virtio-blk) bleibt im Kern, solange
      das Wurzel-Dateisystem davon gelesen wird.

### Umsetzung der Grundlage (13.12.2026)

Gebaut wie oben, mit diesen Festlegungen (nach Sicherheit vor Bequemlichkeit, Anweisung des Inhabers 10.12.):

* **Fail-closed:** ein Gerät geht an einen Prozess nur mit eigener VT-d-Domäne **und** Interrupt Remapping – ohne
  Remapping könnte ein DMA-Deskriptor des Treibers an `0xFEE…` jede Unterbrechung auslösen.
* **MSI-X bleibt beim Kern:** die Seiten der MSI-X-Tabelle und -PBA sind nicht abbildbar, MSI-/MSI-X-Felder im
  Konfigurationsraum nicht schreibbar; geschrieben wird nur das Befehlsregister (Dekodierung, Bus-Master, INTx aus).
* **Welche Geräte:** der Kern überlässt nur Geräte aus `drivers::USER_MODE` (fest; seit 13.12.2026 die E610), aus
  `drivers::USER_MODE_ISOLATED` (seit 17.12.2026 Intel-LAN der e1000e-Familie und Realtek RTL8139 – nur wenn VT-d-Domäne und
  Interrupt-Remapping für das Gerät stehen, sonst bleibt der Kerntreiber: kein Gerät fällt aus, weil die Maschine nicht
  abschotten kann; Schalterwort `kern` hält den Kerntreiber) oder dem Schalter `\ultar\treiberprozess` des Inhabers;
  Geräte eines Kerntreibers nie.
* **Geräte ohne MSI** (seit 17.12.2026, TR-8): keine IOAPIC-Leitung für Prozesse – die Leitung bleibt am Gerät aus
  (Befehlsbit 10), der Kern sieht das Status-Bit „Unterbrechung steht an“ auf seinem Abfrageweg nach und meldet es dem
  Halter, eine Meldung je Warten (`svcdev/pci/leitung.rs`). Gewählt statt echter INTx-Zustellung: der Kern treibt keine
  IOAPIC-Leitung, eine geteilte Leitung bräuchte Maskierung über alle Teilnehmer, und ein Sturm erreicht so nie den Kern.
  Preis: Wartezeit der Kern-Abfrage (wie bei den Kerntreibern dieser Karten). Speicher-BARs kleiner als eine Seite
  (RTL8139) nur, wenn ihre Seite keinem anderen Gerät gehört.
* **Abbau** am letzten Bezug (Deskriptor und Abbildungen), damit kein Prozess nach dem Ende noch Register oder Puffer
  erreicht; Neustart über `ultar-init` (`restart`).
* **Erster Treiber:** virtio-rng (`ultar-zufallsquelle`) statt eines USB-Klassentreibers – virtio-rng ist in QEMU
  vollständig prüfbar (DMA, MSI-X, Absturz). Einzelheiten: `integration/pci-griff.md`. USB zieht seit 17.12.2026 als
  ganzer Controller aus, nicht über eine Endpunkt-Schnittstelle am xHCI des Kerns (`integration/usb-treiber.md`).

## Folgen

* Bis zum Umzug gilt: ein Fehler in einem Treiber kann den Kern anhalten; die Ring-Prüfung nimmt Geräten die
  einfachsten Wege dahin (falscher Index, falsche Länge, endlose Ereignisse), ersetzt aber keine Isolation.
* Das Fuzzing in `ultar-ringe` ist zufallsbasiert (eigener Generator, `FUZZ_ITERS`, `FUZZ_SEED`), nicht
  abdeckungsgeführt; abdeckungsgeführtes Fuzzing mit cargo-fuzz ist PRE-PRODUCTION-REMEDIATION-PLAN 6.1.
* Nicht geprüft bleiben Deskriptoren, die Klassentreiber aus Steuerübertragungen lesen (USB-Konfigurations-,
  HID-Berichts-, UVC-Formatdeskriptoren), und die Ringe von AHCI, WLAN und virtio-gpu; sie sind Kandidaten
  für dieselbe Prüfung, bevor ihr Treiber auszieht. Die Abschlussmeldungen von vmxnet3 prüft der Treiberprozess
  (`ultar-netztreiber` `vmxnet3::rx_done`/`tx_done`, Host-Tests, 18.12.2026).
* Leistung: ein Treiberprozess kostet je Unterbrechung einen Wechsel; für Netz und Speicher ist das der Grund, sie
  zuletzt oder nicht umzuziehen.

## Offen

* Geräte-Handle im Kern – gebaut 13.12.2026 (`integration/pci-griff.md`); CI-Lauf und Gerät offen.
* Rahmenbrücke Treiberprozess ↔ Netzstapel und virtio-net als Prozess – gebaut 13.12.2026 (QEMU/TCG lokal,
  `tools/kern-test/netz-treiber.sh`); WLAN, USB-Klassentreiber, Blockgeräte offen.
* Intel-LAN der e1000e-Familie als Prozess (`ultar-netztreiber --e1000`, eine MSI) – gebaut 17.12.2026, QEMU/TCG
  lokal (`KARTE=e1000e netz-treiber.sh` mit Gegenproben ohne IOMMU und mit Schalterwort `kern`); echte Karte offen.
* Karten ohne MSI über die Leitungsunterbrechung – gebaut 17.12.2026 (TR-8): Intel 8254x (`--e1000`, nur mit
  Schalter, weil Kern-Prüfungen QEMUs e1000 als Kerngerät nutzen) und Realtek RTL8139 (`--rtl8139`, abgeschottet ohne
  Schalter); QEMU/TCG lokal (`KARTE=e1000`/`KARTE=rtl8139 netz-treiber.sh` mit Gegenproben); echte Karten und CI offen.
  Im Kern bleiben vom LAN: I210/I211 (ohne Schalter) und I225/I226 (`gen-intel-eth`), RTL8111/8168 und ixgbe ohne Schalter.
* VMware vmxnet3 – gebaut 18.12.2026 (`--vmxnet3`, MSI-X, abgeschottet ohne Schalter; ohne virtuelle IOMMU behält der
  Kerntreiber die Karte); QEMU/TCG lokal (`KARTE=vmxnet3 netz-treiber.sh` mit Gegenproben); echtes VMware und CI offen.
* Realtek RTL8168/8111/8169/8101 – gebaut 18.12.2026 (`--rtl8168`, MSI, nur mit Schalter und Abschottung); QEMU hat kein
  Modell, belegt nur mit Rechner-Tests. Seit 18.12.2026 gibt der Kern eine Netzkarte (Klasse 02) nur abgeschottet ab.
* USB4/Thunderbolt-Host-Anschlüsse – gebaut 18.12.2026 (`ultar-usb4treiber`, Verbindungsverwalter des Kerntreibers,
  nur USB3- und DP-Tunnel, PCIe-Tunnel bleiben beim Kern; nur mit Schalter und Abschottung). Für den Firmware-Handschlag
  erlaubt der Geräte-Handle genau das Register 0xdc eines Intel-USB4-Anschlusses. QEMU hat kein Modell, nur Rechner-Tests.
* Intel ixgbe 82599/X540/X550/X552/X553 – gebaut 18.12.2026 (`--ixgbe`, Folge des E610-Prozesses, Verbindung aus
  LINKS, MSI-X, nur mit Schalter und Abschottung); QEMU hat kein Modell, belegt nur mit Rechner-Tests.
* Intel igb 82576/I350 – gebaut 18.12.2026 (`--igb`, MSI, abgeschottet ohne Schalter; der Kern hat keinen Treiber für
  sie), I210/I211 nur mit Schalter; QEMU/TCG lokal (`KARTE=igb netz-treiber.sh`); echte Karte und CI offen.
* Erster Treiber im Benutzermodus – `ultar-zufallsquelle` (virtio-rng), QEMU 13.12.2026.
* Erster Treiber auf echter Hardware – E610 (`ultar-netztreiber --e610`, zwei Dienste), fest in `USER_MODE`; am Gerät
  mit Laborkern belegt 13.12.2026, unter init im Abbild am Gerät offen.
* USB-Controller als Prozess, erster Schritt (`ultar-usbtreiber`: xHCI über das Handle, Boot-Tastatur und -Maus an
  den Wurzelanschlüssen über `/dev/ultar/uinput`) – gebaut 17.12.2026, QEMU/TCG lokal (`usb-treiber.sh`); nur mit
  Schalter des Inhabers und Abschottung, sonst Kerntreiber (`integration/usb-treiber.md`); Gerät und CI offen.
* Ton als Prozess (`ultar-tontreiber`: Intel-HDA über das Handle, Tonbrücke `svcdev/pci/ton.rs` hinter
  `/dev/ultar/pcm`) – gebaut 17.12.2026, QEMU/TCG lokal (`ton-treiber.sh`: Ausgabe und Aufnahme, 440 Hz im WAV,
  Absturz und Neustart, Gegenprobe ohne IOMMU); nur mit Schalter des Inhabers und Abschottung, sonst `gen-hda`
  (`integration/ton-treiber.md`); Gerät und CI offen.
* Bildschirm als Prozess (`ultar-anzeigetreiber`: virtio-gpu über das Handle, Anzeigebrücke `svcdev/pci/anzeige.rs`)
  – gebaut 18.12.2026, QEMU/TCG lokal (`anzeige-treiber.sh`: virtio-gpu-pci und virtio-vga, Moduswechsel, Absturz und
  Neustart mit erhaltener Konsole, Gegenprobe ohne IOMMU). Entscheidung: der Bildspeicher bleibt beim Kern (Konsole
  und `/dev/fb0`-Abbildungen überleben den Prozess), ein Moduswechsel wartet nicht auf den Prozess (Wunsch mit
  Seriennummer, der Prozess schaut alle 16 ms). Nur mit Schalter und Abschottung, sonst `virtio-gpu` im Kern
  (`integration/anzeige-treiber.md`); Gerät und CI offen. Ebenso QEMUs Standard-VGA (Bochs, kein DMA: der Prozess
  kopiert in BAR 0). Intel-, NVIDIA-Anzeige und DisplayLink folgen.
* Intel-WLAN als Prozess (`ultar-wlantreiber`) – gebaut und am Gerät G1 belegt 18.12.2026: derselbe Code wie der
  Kerntreiber (Crate `ultar-iwl-pcie`, Register und DMA über eine `Platform`), WLAN-Brücke für nl80211, Register neben der
  MSI-X-Tabelle über `UPCI_REG_READ/WRITE`; Beitritt WPA2, 11 MB/s (`integration/wlan.md`, `STAND.md` 1.1d). Nur mit
  Schalter und Abschottung.
* **Intel-NPU als Prozess (19.12.2026, gebaut nach dem Entwurf unten).** `ultar-npu-treiber` über das Handle, die
  NPU-Brücke `svcdev/pci/npu.rs`; Knoten, Prüfung, Programmpuffer und das Eintragen fremder Seiten bleiben im Kern
  (`svcdev/accel_proc.rs`). Gerät G1 über VFIO hinter emulierter VT-d: `ACCELTEST: ALLES OK` (`intel-npu.md` „Driver
  process“). Offen: unter `ultar-init` im Abbild, Unterbrechung der NPU an den Prozess, dann Vorgabe.
* **Intel-Grafik und Intel-NPU – Entwurf (18.12.2026, für die NPU gebaut 19.12.).** Anders als Netz, Ton oder Platten haben beide eine
  eigene Programmschnittstelle im Kern: `/dev/dri` (GEM-Puffer, PPGTT-Binden fremder Programmpuffer, Ausführung auf GuC)
  und `/dev/accel` (Linux-`ivpu`-Anfragen für Level Zero, Programmpuffer über `hw::map_foreign` in die NPU-Domäne).
  Entscheidung für den Schritt: die **Knoten und ihre Prüfung bleiben im Kern** (Rechte `COMPUTE`/`RAW_DEVICE`,
  Ablehnung falscher Anfragen, Eigentum an Puffern und Kontexten je Öffnung), ebenso das **Eintragen fremder
  Programmseiten in die Domäne des Geräts** – ein Treiberprozess darf nie die Seiten eines anderen Programms abbilden.
  In den Prozess wandert, was Firmware und Gerätespeicher berührt: Firmware-Start (GuC/NPU-Firmware), Ringe,
  Doorbells, Leistungs- und Fehlerzustände, Seitentabellen des Geräts (PPGTT, NPU-MMU) aus den Geräteadressen, die der
  Kern nennt. Brücke wie Block/WLAN: der Kern legt einen Auftrag (Kontext anlegen, Puffer binden mit Geräteadressen,
  Auftrag einreichen, warten, Kontext beenden) in eine Schlange, der Prozess antwortet; Unterbrechungen bekommt der
  Prozess über das Handle (MSI). Reihenfolge: zuerst die NPU (≈900 Zeilen im Kern, reine Logik schon in
  `drivers/kernel/intel-npu`), dann die GT-Ausführung, zuletzt die Anzeige (Konsole und `/dev/fb0` bleiben wie bei
  virtio-gpu beim Kern). NVIDIA: im Kern nur Erkennung (ohne Schalter nur lesend); `drivers/nvidia/` hat keinen
  Aufrufer – kein Ring-0-Code, der Geräte steuert.
* Nächste Schritte (`OFFEN-PLAN.md` 7.24), Reihenfolge nach Abhängigkeit (Befund 17.12.2026 am Code):
  1. **USB als ganzer Controller-Prozess**, nicht als Endpunkt-Schnittstelle: der xHCI ist ein PCI-Gerät (Handle,
     eigene Domäne, eine Unterbrechung genügen), und was fremde Geräte liefern, wird vor allem in `gen_xhci.rs` selbst
     verarbeitet (Ereignisring, Deskriptoren, 45 `unsafe` im USB-Teil). Eingabe samt Tablett, Hubs und Netzadapter (CDC-ECM und RNDIS
     über die Rahmenbrücke, 17.12.2026), Speicher (Blockbrücke, 17.12.2026) und Tonkarten der Audio-Klasse 1.0
     (Tonbrücke, 18.12.2026), Kameras (Kamerabrücke, 18.12.2026, ohne Gerätebeleg des Stroms) und Bluetooth
     (Bluetooth-Brücke, 18.12.2026, ohne Gerätebeleg) stehen; es fehlt DisplayLink (`gen_xhci/dl3`, Dock-Bildschirme;
     CDC-NCM hat auch der Kern nicht). Solange etwas fehlt, gingen
     Funktionen verloren – deshalb Schalter des Inhabers, keine Vorgabe.
  2. **Blockschicht, die auf einen Prozess warten kann.** `BlockDev::read/write` laufen heute synchron unter
     `BLOCK.lock()` (Dateisysteme, `rawpart`, `verity`, `crypt`, `lvm`, rund 48 Stellen), und ein Systemaufruf wartet
     im Kern nicht an Ort und Stelle, sondern wird neu angesetzt (`proc::switch_out`). Ein „Auftrag an den Treiber,
     Aufruf wiederholen“ ist für Schreibpfade von ext4 nicht sicher (halb ausgeführte Aufrufe), und „ein anderer Kern
     bedient den Treiber“ verklemmt sich, sobald dieser Kern selbst auf `BLOCK` wartet. Der tragfähige Weg ist ein
     geschachtelter Lauf im Scheduler: der wartende Kern leiht seine CPU dem Treiberprozess, bis der Auftrag fertig
     ist (`ultar_resume`/`ultar_back` mit eigenem Kontext). Das greift in Scheduler, Zustände je Kern (KPTI/PCID,
     Heap-Kontext, Abrechnung) und Sperrreihenfolge ein und ist ein eigener Schritt; dazu müssen die Treiberprogramme
     der Startplatte vor ihr geladen sein (Firmware-Phase). Voraussetzung für NVMe/AHCI/virtio-blk **und** USB-Speicher.
     **Gebaut 17.12.2026 (TR-9)** wie unten entworfen, belegt mit virtio-blk, NVMe und AHCI an einer zweiten Platte in QEMU
     (`integration/block-bruecke.md`); gegenüber dem Entwurf dazugekommen: die Liste erlaubter Systemaufrufe des
     geliehenen Fadens (alles andere wird aufgeschoben), Schlafen mit schnellem Zeitgeber und Nachsehen im Takt statt
     Vertrauen auf die Geräteunterbrechung, Weck-IPI bei der Antwort. NVMe, AHCI und USB-Speicher folgten am selben Tag.
     **Startplatte (17.12.2026):** entschieden für einen Treiber im Kernabbild (Merkmal `startplatte`, von Secure
     Boot und Messung gedeckt) statt eines vom Lader gereichten Programms; für einen bereitstehenden Ersatzprozess
     statt eines Neustarts des Treibers, weil ein Programmstart das Dateisystem braucht, das gerade wartet; und für
     den Rückfall auf den Kerntreiber, wenn der Prozess die Platte nicht anmeldet (Verfügbarkeit vor Herauslösung).
     Nicht Vorgabe, bis KVM, Gerät, A/B-Slot und verity belegt sind. Offen bleibt der Beleg unter KVM.
     Entwurf (17.12.2026, am Code geprüft): `proc::lend(pid)` lässt genau den Treiberfaden auf
     dem wartenden Kern laufen, bis er den Prozessor einmal verlässt; die Blockbrücke am Geräte-Handle ruft es, bis
     der Auftrag erledigt ist. Vor dem Leihen zu sichern und danach wiederherzustellen, weil der Lauf sie für den
     Treiberfaden überschreibt: `percpu` (`current`, `kstack_top` samt TSS, `sched_ctx`, `sys_rip`, `charge`,
     `fallible`, `denied`, `errno`, `undo`, `zuteilfehler`), FS-/GS-Basis und Segmente des wartenden Fadens (stehen
     nur in den Registern), sein Adressraum (`activate`, PCID), die Marke seines Adressraums (`paging/mark.rs`: der
     Platz je Kern wird sonst von `clear` geleert), Heap-Kontext, Abrechnung (`acct`), `cpuschutz::wechsel`.
     Gefahren, die vor dem Bau zu klären sind: (a) der wartende Faden hält Sperren (`BLOCK`, Dateisystem) – alles,
     was während des Leihens auf diesem Kern läuft, darf keine davon brauchen: Systemaufrufe des Treibers, seine
     Seitenfehler (Programm muss ganz im Speicher liegen), Unterbrechungsbehandler und `irqwait::replay` (im Leihen
     auszusetzen wie in `irqwait::in_wait`); (b) hält ein Pfad beim Blockzugriff die Prozesssperre `PROCS`, kann nicht
     geliehen werden – mit `try_lock` erkennen und den Auftrag mit Fehler beenden statt zu verklemmen; (c) Fehler
     hier zeigen sich erst unter KVM (Zustand der CPU), nicht unter TCG – Beleg nur mit dem CI-Kern-Job. Erster
     Abnehmer: virtio-blk als Prozess an einer **zweiten** Platte; die Startplatte bleibt beim Kerntreiber.
  3. WLAN (`iwl_*`) über die Rahmenbrücke – nur am Gerät prüfbar.
  4. Grafik, NPU, PS/2 – je eine Brücke (Ton: gebaut, s. o.; Grafik: virtio-gpu und Standard-VGA gebaut 18.12.2026 über
     die Anzeigebrücke); übrige LAN-Treiber, soweit ihre Karte MSI hat und abschottbar ist.
     **Entscheidung 18.12.2026: PS/2 und SMBus bleiben im Kern.** PS/2 (`ps2kbd`, `ps2maus`) hat kein DMA und keine
     Unterbrechung (Abfrage), sein Parser liest wenige Bytes einer eingebauten Tastatur oder Maus. Als Prozess bräuchte
     er die i8042-Ports 0x60/0x64, über die auch Neustart (0xFE) und das A20-Tor gehen; ein Portfilter dafür wäre mehr
     angreifbare Fläche als der Parser, und die Notfallkonsole verlöre ihre Tastatur, sobald der Prozess fehlt. SMBus
     (`gen_smbus`) hat keinen Abnehmer außerhalb des Kerns; ein Prozess könnte die SPD-EEPROMs der Speicherriegel
     beschreiben, verhindern ließe es nur ein eigener Lesefilter. Beides wird neu bewertet, wenn ein Befund es verlangt.
