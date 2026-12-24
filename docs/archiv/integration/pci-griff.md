# Geräte-Handle `/dev/ultar/pci` – Treiber als Prozess (`ultar-zufallsquelle`, `ultar-netztreiber`, E610, e1000e, 8254x, RTL8139, RTL8168, ixgbe, vmxnet3, igb, USB4)

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 23.12.2026 (Gerätefenster je Familie; Hänger-Wache, Fehlerinjektor: QEMU/KVM) / 19.12.2026 (HW-12: Recovery am Gerät G1, Zweig `offen/hw12-recovery-geraet`) / 13.12.2026 · geprüft gegen Zweig `fix/sa4-nachweis` (SA-4) auf `main` 709e1bd5e · Beleg: **Gerät** (Beelink G1, Laborkern, 13.12.2026): E610-Port `ad:00.1` vom Treiberprozess – Verbindung, DHCP, 100 MB in ~10 s über die Rahmenbrücke, 65 535 TCP-Ports von außen gefiltert, Abbau mit FLR und Neustart mehrmals mit je 100 MB, zwei Ports von zwei Prozessen (Läufe 54/56/59, Logs G1 `/root/hw52/logs/`); QEMU/TCG lokal 13.12.2026 (`tools/kern-test/pci-griff.sh`: `PCI-GRIFF: ALLES OK`, `netz-treiber.sh`: `NETZ-TREIBER: ALLES OK`); Host-Tests `ultar-init`, `ultar-sys`, `ultar-hal-pci`, `ultar-netztreiber` (G2, 13.12.2026); Leitungsunterbrechung, 8254x und RTL8139 (TR-8): QEMU/TCG lokal 17.12.2026 gegen `main` d2ea4c8b (`netz-treiber.sh` mit `KARTE=e1000` und `KARTE=rtl8139` grün, Gegenproben eingeschlossen), echte Karte und CI offen; vmxnet3 und igb (82576) als Prozess: QEMU/TCG lokal 18.12.2026 gegen `main` 77fe1061 (`KARTE=vmxnet3` und `KARTE=igb netz-treiber.sh` grün mit Gegenproben), echtes VMware, echte igb-Karte und CI offen; CI offen

## Zweck

Ein Gerätetreiber im Kern ist Ring 0: ein Fehler beim Lesen dessen, was ein Gerät meldet, übernimmt den Kern
(SECURITY-AUDIT V-07). Der Geräte-Handle ist die Schnittstelle, über die ein Treiber stattdessen als eigener Prozess
läuft – mit genau einem Gerät, ohne weitere Rechte. Stürzt er ab, verliert das System dieses Gerät bis zum Neustart des
Treibers, nicht den Kern. Entscheidung und Reihenfolge: `architecture/adr-treiber-benutzermodus.md`.

## Aufbau

**Kern** (`kernel/ultar-kern/src/svcdev/pci.rs`, Fenster `svcdev/pci/window.rs`):

| Was | Wie |
|---|---|
| Wer öffnet | Recht `DEVICE_HANDLE` (Bit 17, `isolation/rights.rs`) – nicht `LOAD_DRIVER` |
| Welches Gerät | nur `vendor:device` im **Gerätefenster** des Prozesses (`prctl` `0x554c520a`/`…0b`, zwei Kennungen); ohne Fenster keines; einmal gesetzt, danach nur enger, vererbt, über `execve` gehalten |
| Welche Geräte überhaupt | nur solche, die der Kern dem Benutzermodus überlässt (`drivers/mod.rs` `USER_MODE`, heute leer, und der Schalter `\ultar\treiberprozess` auf der Startpartition); `bind_all` bindet ihnen keinen Kerntreiber, Bus-Master aus, Anzeige `benutzermodus`; sysfs-`bind` lehnt ab |
| Schutz vorher | DMA in eigener VT-d-Domäne (`iommu::isolates`) **und** Interrupt Remapping an, sonst `EPERM` (fail-closed) |
| Ein Halter | zweites Binden `EBUSY`; der Halter lebt, solange Deskriptor oder eine Abbildung lebt |
| Register | `mmap` Versatz `bar << 40`: nur Speicher-BARs, seitenausgerichtet, ≥ 4 KiB, ungepuffert (PCD/PWT), nie ausführbar, nie die Seiten der MSI-X-Tabelle oder -PBA (`EACCES`); ein Speicher-BAR **kleiner als eine Seite** (RTL8139: 256 Byte) nur, wenn in seiner Seite kein BAR eines anderen Geräts (oder ein anderer BAR desselben) liegt und die Seite außerhalb 0xfec0_0000–0xfeff_ffff (IOAPIC, HPET, LAPIC) – dann diese eine Seite; `UPCI_INFO` meldet in Bits 12–23 der Merkmale, wo der BAR in ihr beginnt (`svcdev/pci/bar.rs`) |
| DMA | `UPCI_DMA_ALLOC` (≤ 256 Seiten je Puffer, ≤ 16 MiB je Halter) über `iommu::dma_alloc` in die Domäne des Geräts; `mmap` Versatz `1 << 46 \| Adresse`; Freigeben nur ohne Abbildung (`EBUSY`) |
| Unterbrechungen | `UPCI_IRQ n` (≤ 8): MSI-X-Einträge `0..n` oder ein MSI, vom Kern programmiert (Remapping-Eintrag mit Quellprüfung); `read` liefert 8 Byte Maske, wartet per `waitkey`, `poll` meldet `POLLIN`. Geräte ohne MSI: `UPCI_IRQ 1 \| IRQ_LINE` (Bit 9) – Leitungsunterbrechung (INTx), unten |
| Konfigurationsraum | lesen frei; schreiben nur Befehlsregister-Bits 0 (Ports, nur bei einem Gerät mit Ports), 1 (Speicher), 2 (Bus-Master), 10 (INTx aus); dazu bei einem Intel-USB4-Host-Anschluss (Klasse 0c0340) das Register 0xdc, dort nur Force-Power und DMA-Verzögerung (Firmware-Handschlag, `svcdev/pci/cfg.rs`, 18.12.2026) |
| I/O-Ports (18.12.2026) | `UPCI_PORT_IN`/`UPCI_PORT_OUT` (0x5550_4313/14, Breite 1, 2, 4, ausgerichtet) und `UPCI_PORT_STR` (0x5550_4315, bis 256 Wörter durch einen 16-Bit-Port), `svcdev/pci/port.rs`: nur die I/O-BARs des gebundenen Geräts und bei einem IDE-Controller (01/01) mit Kanal im Kompatibilitätsmodus dessen feste Ports (`0x1f0–0x1f7`/`0x3f6`, `0x170–0x177`/`0x376`); alles andere `EPERM`. Der Prozess bekommt keine eigenen Portrechte (kein `iopl`, keine I/O-Bitmap): jeder Zugriff ist ein geprüfter Aufruf |
| Abbau | letzter Bezug weg (Schließen, Ende, Absturz): Bus-Master aus, MSI/MSI-X aus, Vektoren frei, Puffer aus der Domäne (IOTLB geleert, Quarantäne wie `dma_free`), Gerät frei für den nächsten Treiber; `/proc/ultar/pci-griffe` |

**Leitungsunterbrechung** (`svcdev/pci/leitung.rs`, TR-8): der Kern treibt keine IOAPIC-Leitung (INTx wird
abgefragt, `iommu/ir.rs`). Für ein Gerät ohne MSI bleibt deshalb die Leitung **am Gerät** aus (Befehlsbit 10, „INTx
disable“, PCI 2.3), solange der Handle sie nutzt – `UPCI_CFG_WRITE` kann sie dann nicht einschalten (`EPERM`). Der
Kern sieht statt dessen das Bit „Unterbrechung steht an“ des Geräts (Status-Bit 3, das das Gerät auch bei
abgeschalteter Leitung führt) auf demselben Weg nach, auf dem er seine eigenen Netzkarten abfragt (`socket::poll`),
und meldet es als Eintrag 0 der `read`-Maske. Wie VFIOs INTx-Maskierung eine Meldung je Warten: danach sieht der Kern
erst wieder nach, wenn der Halter erneut liest – bis dahin hat er die Ursache aus seinem Gerät genommen; steht das Bit
noch, kommt die nächste Meldung sofort (Pegel-Verhalten). Ein Gerät, das Bit 10 nicht hält (vor PCI 2.3) oder keine
Leitung hat (Konfigurationsraum 0x3d = 0), bekommt `EINVAL`. Das Gerät erreicht so nichts außer einem Bit in seinem
eigenen Konfigurationsraum: kein Vektor, keine geteilte Leitung, kein Sturm im Kern; seine Meldungen bleiben wie bei
jedem Handle von der Remapping-Tabelle gesperrt. Zähler `leitungsmeldungen:` in `/proc/ultar/pci-griffe`. Die
Wartezeit ist die der Kern-Abfrage (wie bei den Kerntreibern dieser Karten, die ohnehin abfragen).

**Hänger-Wache** (`svcdev/pci/haenger.rs`, Regel `ultar_iommu::hang`, 23.12.2026, OFFEN-PLAN 7.27 b): ein
Treiberprozess, für den etwas ansteht (Unterbrechung seines Geräts, Auftrag einer Brücke) und der 30 s lang keinen Aufruf an
seinem Handle macht, wird vom Kern beendet („treiberprozess N haengt“); der Abbau setzt das Gerät zurück,
`ultar-init` startet neu. Vorher blieb ein Treiber in einer Endlosschleife oder Verklemmung für immer Halter, und
init sah einen laufenden Dienst. Ein Treiber, auf den nichts wartet, darf beliebig lange schlafen. Nicht beobachtet
werden der Halter der NPU-Brücke (ein Auftrag kann Minuten rechnen; er hat eigene Fristen) und Treiber ohne
Unterbrechung und ohne Brückenauftrag (Anzeige, USB4: sie fragen ab). Zähler `haenger-beendet:` in
`/proc/ultar/pci-griffe`. Nachgesehen wird alle 500 ms im Planer von Kern 0 (`proc::waechter`), auch wenn dort ein
Programm rechnet; dort wertet der Kern seitdem auch die DMA-Fehler aus (vorher nur im Leerlauf von Kern 0: ein rechnendes
Programm konnte den Stopp eines Geräts im Fehlersturm aufhalten).

**Fehlerinjektor** (`svcdev/pci/einspeisen.rs`, 23.12.2026, OFFEN-PLAN 7.27 b, 7.31 a–c): nur in einem Testkern
(`ULTAR_TEST_FEHLER=1`, Kennung `TESTFEHLER=AN`, vom Release-Tor abgelehnt). Er sitzt am Handle, durch das jeder
Treiber geht; die Treiber laufen unverändert. Konsole `testfehler geraet <vvvv:dddd> <art>`: `toetet` (SIGKILL), `mitten`
(SIGKILL direkt nach dem nächsten Aufruf, mit Auftrag oder Rahmen in der Hand), `haengt` (sein Warten kehrt nie zurück),
`unsinn` (jeder DMA-Puffer mit Zufallswörtern überschrieben, dann geweckt), `dma-weg` (Puffer aus der Seitentabelle des
Geräts: der nächste Zugriff ist ein echter DMA-Fehler); `testfehler stand` nennt freien Speicher, Vektoren, Handles,
Prozesse und Fehlfreigaben auf einer Zeile.

**Rahmenbrücke** (`svcdev/pci/netz.rs`): der Treiber einer Netzkarte läuft als Prozess, der Netzstapel bleibt im Kern.

| Was | Wie |
|---|---|
| Anmelden | `UPCI_NET_ATTACH` (Zeiger auf 6 Byte MAC): nur Geräte der PCI-Klasse 02 und USB-Host-Controller (0c/03, deren Treiberprozess einen Netzadapter gefunden hat), keine Gruppen- oder Nulladresse; legt die Schnittstelle `ethN` an (Treibername `treiberprozess`) oder übernimmt die vorhandene desselben Geräts |
| Empfangen | `UPCI_NET_RX` (`Puffer \| Länge << 48`, Bit 63 = weitere folgen): 14 bis 2048 Byte, sonst `EINVAL`; der Rahmen gilt wie einer vom Kabel – der Kern prüft ihn in seinem Stapel, nichts davon wird vertraut |
| Senden | `UPCI_NET_TX` (`Puffer \| Platz << 48`) holt einen Rahmen des Stapels, `EAGAIN` ohne; Bit 63 der `read`-Maske weckt den Treiber |
| Verbindung | `UPCI_NET_LINK` (Bit 0, Mbit/s ab Bit 8); der DHCP-Zustand des Kerns folgt ihr wie bei einem Kerntreiber |
| Grenzen | je Richtung 256 Rahmen, darüber verworfen (Zähler in `/proc/ultar/pci-griffe`) |
| Ende des Treibers | die Schnittstelle bleibt (Nummern im Kern verschieben sich nie), zeigt „keine Verbindung“, Schlangen geleert; der nächste Prozess desselben Geräts übernimmt sie |

Konsolenbefehl `treiberprozess <programm> <vvvv:dddd> [<vvvv:dddd>]` (nur offene Kernkonsole: Prüfabbild,
Installationsmedium, Entwicklerzugang): startet einen Treiberprozess im Hintergrund mit dem einen Recht `device_handle`
und dem Gerätefenster – wie init es einem Dienst mit `geraete` gibt (`proc::spawn_treiber`, in
`ultar-init/tests/kernel_started.rs` geführt).

`/dev/random` schreiben mischt die Bytes ohne Anrechnung in den Vorrat des Kerns (`zufall::von_programm`), wie Linux.

**Benutzerseite:** `system/hal/ultar-hal-pci` (das einzige `unsafe`: Systemaufrufe, flüchtige Zugriffe mit
Grenzprüfung) – `Device::bind`, `info`, `config_read`, `set_command`, `map_bar` → `Registers`, `dma` → `DmaBuffer`,
`interrupts`, `wait`, `random_pool`; Rahmenbrücke `net_attach`, `net_fetch`, `net_deliver`, `net_link` (`netz.rs`);
Modul `virtio` (moderner PCI-Transport, Merkmale, geteilte Warteschlangen bis 256 Einträge in DMA-Puffern; jede
Meldung des Geräts geprüft) für virtio-Treiber im Benutzermodus. `ultar-init` (`spec_devices.rs`): Schlüssel `geraete = ["vvvv:dddd"]` nur zusammen
mit dem Recht `device_handle` und nur für die Dienste in `DEVICE_HANDLE_SERVICES`; der Starter setzt das Fenster
(`--geraete`) und prüft es zurück.

**Erster Treiber:** `system/services/ultar-zufallsquelle` – virtio-rng ohne Altschnittstelle (`1af4:1044`): virtio-
Fähigkeiten aus dem Konfigurationsraum, Merkmale `VERSION_1` (+ `ACCESS_PLATFORM`), eine Warteschlange mit 8 Einträgen
in einer DMA-Seite, Puffer in einer zweiten, MSI-X-Eintrag 0; jede Meldung des Geräts geprüft (Kennung < Ringlänge,
Länge ≤ Puffer, höchstens eine Ringlänge je Durchlauf). Dienst `rootfs/etc/ultar/services/zufallsquelle.toml`: uid 855,
nur `device_handle`, Fenster `1af4:1044`, Filter `app`, `restart = "on-failure"`; ohne Gerät oder wenn der Kern es behält
endet er mit 0.

**Netztreiber:** `system/services/ultar-netztreiber` – virtio-net (`1af4:1041`, `1af4:1000` über die moderne
Schnittstelle): Merkmale `MAC`, `STATUS`; zwei Warteschlangen zu 64 Einträgen mit je 2-KiB-Puffern, MSI-X-Eintrag 0
für beide Schlangen, 1 für Konfigurationsänderungen (Verbindung). Empfangene Längen außerhalb 14…1518 Byte kosten den
Rahmen; ein gemeldeter Sendepuffer, der nicht unterwegs war, beendet den Treiber (Gerät nicht mehr vertrauenswürdig).
Dienst `rootfs/etc/ultar/services/netztreiber.toml`: uid 856, nur `device_handle`, Fenster `1af4:1041`/`1af4:1000`,
Filter `app`, `restart = "on-failure"`. Kein Paket kann das Recht nennen (`ultar-launcher` `INTERNAL_RIGHTS`).

**E610 (Beelink GTi15 Ultra, `8086:57b0`, 2 × 10GBASE-T):** steht in `drivers::USER_MODE` – der Kern bindet
`gen_ixgbe` nicht mehr (nur noch für die Kern-Konsole ohne init) und gibt jeden Port über den Handle ab.
`ultar-netztreiber --e610` (`src/e610.rs`, Regeln in `lib.rs` `e610`): Konfiguration nur Speicher + Bus-Master, BAR 0
(0x86000 Byte), Rücksetzen, MAC aus RAL/RAH, je ein Empfangs- und Sendering zu 256 Deskriptoren mit 2-KiB-Puffern in
vier DMA-Puffern, MSI-X-Eintrag 0 (GPIE/IVAR/EITR/EIAC/EIAM/EIMS), Firmware über die Admin-Warteschlange (ACI
`GET_VER`, `GET_LINK`, `RESTART_AN`), Verbindung alle 2 s geprüft. Jeder zurückgemeldete Deskriptor durchläuft
`RxCheck` (Index im Ring, Länge 14…1518, kein Fehlerbit, ein Rahmen je Deskriptor) – die Regeln von `ultar-ringe`,
hier eigenständig, weil `ultar-ringe` ein eigener Arbeitsbereich ist. Zwei Dienste desselben Programms, einer je Port:
`netztreiber-e610.toml` (uid 857), `netztreiber-e610-b.toml` (uid 858), Fenster `8086:57b0`/`8086:57b1`; ohne
`--adresse` bindet jeder den ersten Port, den niemand hält (`EBUSY` → nächster, `EPERM` → Kern behält ihn).
`ultar-hal-pci::find_all` liefert die Ports in Adressreihenfolge. Beide Dienste müssen im Abbild stehen (`make-vmware.sh` `SERVICES_UP`, Bau bricht
sonst ab): ohne sie hat eine Maschine mit E610 kein LAN, weil der Kern die Karte nicht selbst treibt (G1 14.12.2026,
installiertes Abbild ohne die Dienste; mit ihnen zwei Prozesse, DHCP, SSH über `eth1`).

**Intel-LAN der e1000e-Familie:** 82571–82574, 82583 und I217–I219 (36 Kennungen, `drivers::USER_MODE_ISOLATED`)
gibt der Kern nur dort ab, **wo er die Karte abschotten kann** (eigene VT-d-Domäne und Interrupt-Remapping – die
Bedingung jedes Bindens, hier schon bei der Treiberwahl geprüft). Ohne VT-d (VMware, VT-d in der Firmware aus) behält
der Kerntreiber `gen-intel-eth` die Karte: durch diese Liste verliert keine Maschine ihr LAN. Das Wort `kern` im
Schalter `\ultar\treiberprozess` hält den Kerntreiber überall. `ultar-netztreiber --e1000` (`src/e1000.rs`, Regeln in
`lib.rs` `e1000`): Befehlsregister nur um Speicher + Bus-Master ergänzt, BAR 0 (0x6000 Byte), Rücksetzen wie der
Kerntreiber, MAC aus RAL/RAH oder NVM-Wörtern 0–2, Ringe zu 256 Deskriptoren, **eine MSI** für Empfang und
Verbindungswechsel (`UPCI_IRQ` mit `IRQ_MSI`, auch wo die Karte MSI-X hat – ein Unterbrechungsweg für die ganze
Familie, die PCH-Karten haben kein MSI-X), ICR gelesen und zurückgeschrieben, kurze Rahmen mit Nullen aufgefüllt.
Dienst `netztreiber-e1000.toml` (uid 861), Fenster `8086:fffc`. **Fenster je Familie (seit 23.12.2026,
`svcdev/pci/familien.rs`):** eine Familie passt in keine zwei Plätze, darum stehen fünf Geräteteile für genau die Karten, die
ihr Treiberprozess kennt – `8086:fffc` 8254x und e1000e, `8086:fffb` igb, `8086:fffa` ixgbe ohne E610, `8086:fff9`
Intel-WLAN, `10ec:fff8` RTL8168/8169/8101. Vorher stand `ffff` für **jeden** Netz-Controller des Herstellers: der Prozess
für eine alte LAN-Karte hätte auch die WLAN-Karte oder den 10-GbE-Anschluss binden können; `ffff` bezeichnet jetzt nichts mehr.
Gebunden wird weiter nur, was der Kern dem Benutzermodus überlässt. `ultar-netztreiber/tests/fenster.rs` vergleicht die
Listen mit den Treibern und die Fenster der Dienste mit dem Kern. Nicht in der Liste: 8254x (unten, nur mit Schalter), I210/I211 (igb, unten,
nur mit Schalter) und I225/I226 (anderer Registersatz, in QEMU nicht belegbar). Der Konsolenbefehl `treiberprozess` reicht, was auf `--`
folgt, an das Programm weiter.

**Intel 8254x (TR-8, 17.12.2026):** 82540–82547 (13 Kennungen, `lib.rs` `e1000::DEVICES_8254X`; QEMU `e1000` = 82540EM
`8086:100e`) treibt derselbe Prozess `--e1000` (Dienst `netztreiber-e1000`, Fenster `8086:fffc` umfasst sie) mit der
**Leitungsunterbrechung** statt der MSI und dem älteren NVM-Lesen (`EERD` Adresse ab Bit 8, fertig = Bit 4). Der Kern gibt
eine 8254x **nur ab, wenn der Schalter `\ultar\treiberprozess` sie nennt** (selbst entschieden: viele Kern-Prüfungen –
`pci-griff.sh`, `iommu-fehler.sh`, `devd-qemu.sh`, `angriff-test.sh` – nutzen QEMUs e1000 als Gerät des Kerntreibers;
die Karte ist zudem praktisch nur noch in VMs verbreitet).

**Realtek RTL8139 (TR-8, 17.12.2026):** `10ec:8139`/`10ec:8138` stehen in `USER_MODE_ISOLATED` – abgegeben nur, wo der
Kern abschottet, sonst behält `gen-rtl8139` die Karte; `kern` im Schalter hält überall den Kerntreiber (Klone SMC/D-Link/
Accton bleiben beim Kern). `ultar-netztreiber --rtl8139` (`src/rtl8139.rs`, Regeln `lib.rs` `rtl8139`, dieselben wie
`ultar_ringe::rtl8139`): 256-Byte-Register über die Kleinseiten-Regel oben, Rücksetzen, MAC aus IDR0–5, Empfangsring
8 KiB + Überhang (3 Seiten), vier Sendeplätze zu 2 KiB, beide DMA-Puffer unter 4 GiB (sonst Ende: die Karte adressiert
32 Bit), jeder Kopf im Ring geprüft (unbrauchbar → Empfang neu starten, nicht überspringen), ISR gelesen und gelöscht,
Leitungsunterbrechung. Dienst `netztreiber-rtl8139.toml` (uid 867), Fenster `10ec:8139`, `10ec:8138`; im Abbild
(`make-vmware.sh`), endet ohne Karte mit 0.

**VMware vmxnet3 (18.12.2026):** `15ad:07b0` steht in `USER_MODE_ISOLATED` – abgegeben nur, wo der Kern abschottet
(VMware mit virtueller IOMMU, QEMU mit VT-d), sonst behält der Kerntreiber `vmxnet3` die Karte; `kern` im Schalter hält
ihn überall. `ultar-netztreiber --vmxnet3` (`src/vmxnet3.rs`, Regeln `src/vmxnet3_regeln.rs` = `lib` `vmxnet3`): die
Folge des Kerntreibers (Revision 1, Rücksetzen, eine Sende- und eine Empfangsschlange mit zwei Ringen, Aktivieren),
aber eine Steuerseite für gemeinsamen Bereich, Schlangenbeschreibungen und Ringe, geweckt von MSI-X-Eintrag 0
(Schlangen und Ereignisse; Kabel ab/an über das Ereignisregister, Schlangenfehler beendet den Prozess). Jede
Abschlussmeldung geprüft: Ring 0/1 und Platz im Ring, sonst Ende („nicht vertrauenswürdig“); eine Sendemeldung für einen
Platz, den die Karte nicht hält, ebenso. Dienst `netztreiber-vmxnet3.toml` (uid 868), Fenster `15ad:07b0`; im Abbild
(`make-vmware.sh`), endet ohne Abschottung mit 0.

**Intel igb (18.12.2026):** 82576 und I350 (12 Kennungen, `lib.rs` `e1000::DEVICES_IGB`; QEMU `igb` = 82576 `10c9`)
stehen in `USER_MODE_ISOLATED` – der Kern hat für sie keinen eigenen Treiber, ohne Abschottung bleibt die Karte
ungenutzt. I210/I211 (`e1000::DEVICES_I210`) treibt weiter `gen-intel-eth`, der Prozess nur, wo der Schalter sie
nennt (an solcher Karte unbelegt). `ultar-netztreiber --igb` nimmt die Folge von `--e1000` (`src/e1000.rs`) mit den
igb-Schritten: PHY-Neuverhandlung über `MDIC` nach dem Rücksetzen (ohne sie meldet QEMUs 82576 nie eine Verbindung),
Pufferlänge und erweiterte Ein-Puffer-Deskriptoren in `SRRCTL` (QEMUs 82576 kennt keine Legacy-Deskriptoren),
Schlange 0 in `RXDCTL`/`TXDCTL` eingeschaltet und abgewartet, bevor das Ende des Empfangsrings vorrückt; Status,
Fehlerbyte und Länge des zurückgeschriebenen Empfangsdeskriptors stehen an anderen Stellen (8, 11, 12) und gehen durch
dieselbe Prüfung `e610::RxCheck`. Eine MSI. Dienst `netztreiber-igb.toml` (uid 869), Fenster `8086:fffb`; im Abbild
(`make-vmware.sh`), endet ohne Karte mit 0.

**Realtek RTL8168/8111, RTL8169, RTL8101 (18.12.2026):** nur wo der Schalter die Karte nennt **und** der Kern sie
abschotten kann, sonst `gen-rtl8168`. `ultar-netztreiber --rtl8168` (`src/rtl8168.rs`) nimmt die Folge des Kerntreibers
(Rücksetzen, MAC, je ein Ring zu 128 Deskriptoren mit 2-KiB-Puffern, C+-Modus, Autonegotiation), geweckt von der MSI
(RTL8169 nur PCI: Leitung); jeder Empfangsdeskriptor geht durch dieselbe Prüfung wie im Kern (`ultar_ringe::rtl8169`,
dafür nimmt der Netztreiber `drivers/kernel/ringe` als Abhängigkeit, `tools/check-layers.toml`). Puffer über 4 GiB
lehnt er für die RTL8101-Reihe ab. Dienst `netztreiber-rtl8168.toml` (uid 871), Fenster `10ec:fff8`. **QEMU hat kein
Modell dieser Karte:** belegt nur mit Rechner-Tests der Regeln, an einer Karte offen.

**Intel 82599, X540, X550/X550EM, X552, X553 (ixgbe ohne E610, 18.12.2026):** nur wo der Schalter die Karte nennt
**und** der Kern sie abschotten kann, sonst `gen-ixgbe`. `ultar-netztreiber --ixgbe` nutzt dieselbe Folge wie der
E610-Prozess (`src/e610.rs`: Rücksetzen, MAC aus Empfangsadresse 0, Legacy-Ringe, MSI-X-Eintrag 0); nur die Verbindung
kommt aus dem Register LINKS statt über ACI (`e610::links`, Geräteliste `e610::DEVICES_LINKS` = Liste von `gen-ixgbe`).
Dienst `netztreiber-ixgbe.toml` (uid 872), Fenster `8086:fffa`. **QEMU hat kein Modell dieser Karten:** belegt nur mit
Rechner-Tests, an einer Karte offen.

**Abgabe einer Netzkarte nur abgeschottet (18.12.2026):** Klasse 02 steht jetzt wie Platten, Ton, USB und Anzeige unter
`needs_isolation` (`drivers/mod.rs` `user_mode`). Vorher gab der Kern eine vom Schalter genannte Karte auch ohne VT-d
ab; der Prozess konnte sie dann nicht binden (fail-closed) und der Rechner stand ohne LAN da. Jetzt behält dort der
Kerntreiber die Karte.

**USB-Controller (17.12.2026):** `ultar-usbtreiber` treibt einen xHCI über dasselbe Handle (`usb-treiber.md`). Dafür
im Kern: der Geräteteil `fffe` im Gerätefenster steht für jeden USB-Host-Controller des Herstellers (`window.rs`
`ANY_USB`); ein vom Schalter `\ultar\treiberprozess` genannter USB-Controller wird nur abgegeben, wenn der Kern ihn
abschotten kann, sonst bindet der Kerntreiber (`drivers::user_mode`); die Kernkonsole gibt mit
`treiberprozess … +eingabe` zusätzlich das Recht `input_inject`. Seit TR-5 meldet der Prozess einen
USB-Netzadapter (CDC-ECM oder RNDIS) über die Rahmenbrücke an.

**Ton-Controller (17.12.2026, TR-7):** `ultar-tontreiber` treibt einen Intel-HDA über dasselbe Handle
(`ton-treiber.md`). Dafür im Kern die Tonbrücke `svcdev/pci/ton.rs` (`UPCI_SND_ATTACH/FETCH/DELIVER/STATE`
0x5550_430c–0f, Bit 62 der `read`-Maske), vor die `svcdev/pcm.rs` den Knoten `/dev/ultar/pcm` legt; der Geräteteil
`fffd` im Gerätefenster steht für jeden HDA-Controller des Herstellers und seit 18.12.2026 auch für jeden AC'97-Controller
(Klasse 04/01; `window.rs` `ANY_SOUND`); wie beim USB-Controller wird ein vom Schalter genannter Ton-Controller nur abgegeben, wenn der Kern ihn abschotten kann. Seit 18.12.2026 hat
die Brücke einen zweiten Platz für die USB-Tonkarte hinter einem USB-Controller als Prozess (`/dev/ultar/pcm-usb0`, seit 21.12.2026 bis
vier Plätze `pcm-usb<N>`, die Kartennummer des Prozesses in Bit 16–19 der Anfrage; Abmelden beim Abziehen mit `UPCI_SND_DETACH` 0x5550_4316; `usb-treiber.md`). Ebenso neu die Kamerabrücke
`svcdev/pci/kamera.rs` (`UPCI_CAM_ATTACH/STATE/DELIVER/DETACH` 0x5550_4317–1a, Bit 60 der `read`-Maske) für die
Kamera hinter einem USB-Controller als Prozess vor `/dev/ultar/kamera`; nur ein USB-Host-Controller darf sie anmelden. Ebenso
die Bluetooth-Brücke `svcdev/pci/hci.rs` (`UPCI_HCI_ATTACH/DELIVER/FETCH/DETACH` 0x5550_431b–1e, Bit 59 der
`read`-Maske) für einen Bluetooth-Controller hinter einem USB-Controller vor `/dev/ultar/hciN`; nur ein
USB-Host-Controller darf ihn anmelden, der Kern prüft jede Aufzeichnung in beiden Richtungen (`usb-treiber.md`).
Ebenso die Anzeigebrücke `svcdev/pci/anzeige.rs` (`UPCI_FB_ATTACH/MODES/WANT/SHOWN` 0x5550_431f–22, ohne Bit der
`read`-Maske: der Prozess schaut alle 16 ms) für ein Anzeigegerät (Klasse 03, zuerst virtio-gpu): der Bildspeicher
der Konsole gehört dem Kern und bleibt über das Ende des Prozesses, der Prozess bildet ihn nur ab
(`anzeige-treiber.md`). Eine vom Schalter genannte Anzeige wird nur abgegeben, wenn der Kern sie abschotten kann.

**WLAN (18.12.2026, 7.24 b):** `ultar-wlantreiber` treibt die Intel-WLAN-Karte (BE200 und Verwandte) mit dem Code
des Kerntreibers (`ultar-iwl-pcie`). Dafür im Kern die WLAN-Brücke `svcdev/pci/wlan.rs` (`UPCI_WLAN_ATTACH/NEXT/DONE/EVENT`
0x5550_4323–26, Bit 58 der `read`-Maske): `wlan0` über die Rahmenbrücke (`netz::attach_named`), Suche, Verbinden und
Schlüssel als Aufträge von nl80211, die der Prozess beantwortet (`wlan.md` „Treiberprozess“). Nur mit Schalter und
Abschottung; nur ein Netz-Controller (Klasse 02) darf eine Karte anmelden. Neu dafür `svcdev/pci/reg.rs` (`UPCI_REG_READ/WRITE`
0x5550_4327–28): ein einzelnes 32-Bit-Register einer Speicher-BAR, das in einer Seite mit der MSI-X-Tabelle oder den
Pending-Bits liegt (solche Seiten bildet der Kern nie ab) – der Kern greift selbst zu und verweigert die
MSI-X-Strukturen selbst (`EPERM`). Die WLAN-Karte hat ihre Unterbrechungsursachen bei 0x2808 von BAR 0, in der Seite
ihrer Tabelle (0x2000): Gerät G1 18.12. – ohne diesen Weg beendete sich der Prozess beim Abbilden von BAR 0.

**NPU (19.12.2026, OFFEN-PLAN 7.24 e):** `ultar-npu-treiber` treibt die Intel-NPU über das Handle; im Kern die
NPU-Brücke `svcdev/pci/npu.rs` (`UPCI_NPU_ATTACH/NEXT/DONE` 0x5550_4329–2b, Bit 57 der `read`-Maske, Satz über einen
Deskriptor `{puffer, länge}` bis 4 MiB, weil eine Abbildung die Läufe eines ganzen Puffers trägt). `/dev/accel/accel0`
bleibt beim Kern (`svcdev/accel_proc.rs`); die Seiten der Programme trägt der Kern in die Domäne des gehaltenen Geräts
ein. Ein Beschleuniger (Klasse 12) wird nur abgeschottet abgegeben und bekommt größere DMA-Puffer (bis 2048 Seiten,
zusammen 49 152); wer die NPU-Brücke hält, darf ohne eigene Unterbrechungen in `read` auf Aufträge warten (`intel-npu.md`
„Driver process“, Gerät G1 über VFIO 19.12.).

**Platten (17.12.2026, TR-9):** `ultar-blocktreiber` treibt virtio-blk über dasselbe Handle (`block-bruecke.md`).
Dafür im Kern die Blockbrücke `svcdev/pci/block.rs` (`UPCI_BLK_ATTACH/NEXT/DONE` 0x5550_4310–12, Bit 61 der
`read`-Maske) und `proc/lend.rs`: der Kern, der auf die Antwort wartet, lässt den Treiberfaden auf sich selbst laufen.
Eine vom Schalter genannte Platte (Klasse 01) wird nur abgegeben, wenn der Kern sie abschotten kann.

## Verhalten und Grenzen

* Ohne Schalter bleibt jede Karte außer der E610 (`USER_MODE`) und der abgeschotteten e1000e-Familie und RTL8139
  (`USER_MODE_ISOLATED`) beim Kerntreiber, die virtio-Dienste enden
  still mit 0 (Gegenprobe 13.12.2026: `netz-e2e.sh` virtio und e1000 grün auf demselben Kern).
* Die Rahmenbrücke kopiert jeden Rahmen zweimal (Gerätepuffer → Prozess → Kern) und kostet einen Systemaufruf je
  Rahmen; Durchsatz nicht gemessen. Für schnelle Karten ist ein geteilter Ring der nächste Schritt.
* Der Treiberprozess sieht und formt allen Verkehr seiner Karte – wie der Kerntreiber zuvor; neu ist nur, dass ein
  Fehler in ihm den Kern nicht mehr trifft. Prüfsummen- und Segmentierungs-Auslagerung handelt er nicht aus.

* Ohne den Schalter `\ultar\treiberprozess` behält der Kern virtio-rng (die IOMMU-Prüfungen nutzen es als Testgerät);
  der Dienst endet dann still. Auf echter Hardware gibt es kein virtio-rng: der erste Treiber ist ein Beleg der
  Schnittstelle, nicht schon ein Gewinn am Beelink.
* Die Geräteadresse eines DMA-Puffers ist seine physische Adresse (Domäne bildet identisch ab); der Treiberprozess
  kennt damit physische Adressen seiner eigenen Puffer, erreicht aber nichts außerhalb der Domäne.
* Ein Treiber, der seine Registerseiten einem Systemaufruf als Puffer gibt, lässt den Kern sein eigenes Gerät lesen –
  nur sein Gerät; die GPU nimmt solche Seiten nicht an (`gt_userptr`).
* INTx nur als nachgesehenes Bit (oben), nie als Leitung. I/O-Ports nur über die drei Aufrufe (oben), einer je
  Zugriff – für Geräte mit wenigen Zugriffen (IDE im PIO-Betrieb: ein Aufruf je Sektor für die Daten); eine Karte,
  die viel über Ports spricht, wäre so langsam. Ein `read` am Handle wartet auch ohne eigene Unterbrechung, solange
  der Handle eine Platte der Blockbrücke treibt (Aufträge wecken ihn).
* Abbau (SA-3 N-05, seit HW-11 19.12.2026 `svcdev/pci/abbau.rs`): Bus-Master aus (zurückgelesen) und Meldungen
  aus; dann wartet der Kern bis 1 s, bis das Gerät keine Transaktion mehr aussteht (PCIe Device Status Bit 5);
  danach **Reset**: Function Level Reset, wo das Gerät ihn kann (DevCap Bit 28, wie bisher bei jedem Abbau); ohne FLR
  nur dann ein Power-Management-Reset (D3hot → D0, je 10 ms, nur bei PMCSR `No_Soft_Reset` = 0; wie Linux
  `pci_pm_reset`), wenn das Gerät noch Transaktionen aussteht oder der Kern seinen DMA gestoppt hat – ein normaler
  Abbau eines Geräts ohne FLR bleibt, wie er war (am Gerät nie mit D3hot geprüft). Beide Wege sichern Kopf 0x0c–0x3c und Command vorher und schreiben sie zurück, Bus-Master bleibt
  aus (wie Linux `pci_save_state`/`pci_restore_state`; ohne das Zurückschreiben las der nächste Treiber BAR 0 als
  `0xffffffff`, Gerät, Lauf 54). Nach dem Reset muss das Gerät binnen 1 s wieder antworten (Kennung weder
  `0xffff` noch `0x0001`). Erst dann gehen Vektoren, Brücken und DMA-Puffer. Die Entscheidung ist
  `ultar_iommu::stop::decide` (host-getestet): ein Gerät, das **ohne Reset** noch Transaktionen aussteht oder **nach
  dem Reset** nicht antwortet, behält seine Puffer für immer in seiner Domäne (`iommu::keep`, nie wieder vergeben)
  und gilt als hängend – kein neues Binden bis zum Neustart. Protokoll: `freigegeben: bus-master aus, meldungen aus,
  flr|pm-reset|ohne reset (geraet kann es nicht)[, transaktionen ausstehend], N dma-seiten zurueck|behalten[, dma
  gestoppt (…) - kein neues binden bis zum neustart]`.
* DMA-Stopp mit Grund (`iommu/stopp.rs`, `ultar_iommu::stop`): stoppt der Kern den Bus-Master eines Geräts
  (Fehlersturm von 32 DMA-Fehlern je Sekunde, unbestätigte Invalidierung, hängendes Gerät), bekommt sein
  Treiberprozess `EIO` beim Warten (`read`, `poll` meldet bereit) und für alles, was das Gerät wieder arbeiten ließe
  (Bus-Master, DMA-Puffer, Unterbrechungen, Brücken) – nur `UPCI_INFO` und Lesen des Konfigurationsraums gehen noch.
  Der Prozess endet, `ultar-init` startet ihn neu; das neue Binden gelingt nur, wenn der Abbau den Stopp aufheben
  durfte: **nur ein Fehlersturm**, nur nach einem vollständigen Reset (FLR oder PM, Gerät antwortet) und nur ohne
  zurückgehaltene Puffer der Domäne. Unbestätigte Invalidierung und hängendes Gerät bleiben bis zum Neustart
  gestoppt (`abgelehnt: dma gestoppt (…) - kein neues binden bis zum neustart`, `EIO`). Sichtbar in
  `/proc/ultar/iommu` (`dma gestoppt (bus-master aus): bb:dd.f (grund)`, `behalten (haengende geraete)`). Prüfbefehl
  der Konsole: `iommu stopp <bb:dd.f|vvvv:dddd> [sturm|fest]`.
* **Anhaltende DMA-Fehler unter der Sturmgrenze (7.27, 23.12.2026):** `sturm.rs::dma_fehler` beendet den Treiberprozess, wenn
  sein Gerät länger als 500 ms nach dem ersten Fehler weiter Fehler macht (`ultar_iommu::persist`; eine Minute Ruhe vergisst
  sie). Eine RTL8139 meldet jeden Rahmen als gesendet und merkt es selbst nicht. Zähler `dma-fehler-beendet:` in
  `/proc/ultar/pci-griffe`.

## Prüfung

`IMG=1 bash scripts/build-kern.sh && bash tools/kern-test/pci-griff.sh` (QEMU mit `intel-iommu,intremap=on`,
virtio-rng `disable-legacy=on,iommu_platform=on`, e1000 als Gerät des Kerns; Schritt der Kern-CI nach
`iommu-fehler.sh`). `/bin/pcitest` prüft: ohne Fenster `EACCES`; Gerät des Kerns `EPERM`; zweiter Halter `EBUSY`;
BAR-Schreiben und IO-Bit `EPERM`; MSI-X-Seite `EACCES`; ausführbar/außerhalb `EINVAL`; DMA-Puffer genullt,
Freigeben unter Abbildung `EBUSY`; Schließen gibt frei; der Treiber liefert zwei Runden (Unterbrechungen 0 → 2,
1024 Byte in den Vorrat); nach `SIGKILL` ist das Gerät frei (Kern meldet „2 dma-seiten zurueck“) und der Neustart
läuft; ohne Recht `EACCES`; das Fenster wird nur enger. Lokal 13.12.2026 unter TCG: 35/35; 17.12.2026 nach TR-8
wiederholt: `PCI-GRIFF: ALLES OK`.

Recovery (7.27 und HW-11, im selben Skript): `pcitest` lässt `ultar-zufallsquelle --dma-fehler` das Gerät außerhalb
seiner Domäne schreiben, bis der Kern einen Fehlersturm sieht – Bus-Master aus (`dma gestoppt: fehlersturm`), der
Treiberprozess endet (`sturm.rs` beendet ihn; kommt `EIO` zuerst, endet er selbst), am Wurzelbus ohne Reset bleibt das
Gerät gestoppt und neues Binden gibt `EIO`; mit `FLR=1` (Gerät hinter einem PCIe-Wurzelport, eigener Schritt der
Kern-CI) setzt der Abbau es mit FLR zurück, `dma-stopp aufgehoben nach reset`, der Neustart läuft. Ein zweiter Start
(nur ohne `FLR=1`, Protokoll `…-stopp.log`) stoppt das Gerät hinter dem Wurzelport über die Konsole: Sturm →
`FEHLER: warten: Input/output error`, Abbau mit `flr`, aufgehoben, Neustart liefert wieder `runde 1`; dann `fest`
(unbestätigte Invalidierung): Abbau mit FLR, Stopp bleibt, neuer Treiber `abgelehnt … (EIO)`.

`bash tools/kern-test/netz-treiber.sh` (Schritt der Kern-CI danach; virtio-net `disable-legacy=on,iommu_platform=on`
hinter VT-d mit Remapping, Schalter `1af4:1041`): die Konsole startet den Treiber nur mit `device_handle`;
`/bin/netzproz warte` (Verbindung da, ein zweites Programm bekommt die Karte nicht: `EBUSY`); `/bin/nettest
treiberprozess` – die ganze Prüfung von `netz-e2e.sh` über die Brücke (DHCP, DNS, TCP zum Wirt, Ping, 512 KiB in einem
Schreiben, 3 MiB an einen späten Leser, Firewall, Erneuern, feste Adresse); Kabel ziehen und stecken; `/bin/netzproz
absturz` (`SIGKILL`: Schnittstelle bleibt ohne Verbindung und Treiber, Karte frei); neu gestarteter Treiber, `nettest`
noch einmal. Lokal 13.12.2026 unter TCG grün.

`KARTE=e1000e bash tools/kern-test/netz-treiber.sh` (Schritt der Kern-CI danach): dieselbe Folge über eine Intel
82574L (QEMU `e1000e`) ohne Schalterdatei – Kernmeldung `8086:10d3 -> benutzermodus`, Treiber mit Fenster `8086:ffff` (heute `8086:fffc`)
und `--e1000`; dazu zwei Gegenproben: ohne IOMMU bindet `gen-intel-eth`, der Prozess endet mit „behaelt der kern“,
`nettest gen-intel-eth` grün; mit IOMMU und Schalterwort `kern` ebenso. Lokal 17.12.2026 unter TCG grün (Lauf mit
`netz-treiber.sh` virtio und `pci-griff.sh` auf demselben Kern: grün). Echte Karte (I219 eines Notebooks): nicht geprüft.

`KARTE=e1000 …` und `KARTE=rtl8139 …` (TR-8, Schritt 5o5b der Kern-CI): dieselbe Folge über eine 82540EM (Schalter
`8086:100e`) bzw. eine RTL8139 (ohne Schalter), beide nur mit der Leitungsunterbrechung; zusätzlich muss
`leitungsmeldungen:` in `/proc/ultar/pci-griffe` über 0 stehen. Gegenproben: e1000 ohne Schalter → `gen-intel-eth`,
Prozess „behaelt der kern“; RTL8139 ohne IOMMU und mit `kern` → `gen-rtl8139`, `nettest gen-rtl8139` grün. Lokal
17.12.2026 unter TCG gegen `main` d2ea4c8b: beide `NETZ-TREIBER: ALLES OK` (RTL8139: 82 Leitungsmeldungen im Lauf);
auf demselben Kern wiederholt grün: `netz-treiber.sh` virtio und `KARTE=e1000e`, `pci-griff.sh`, `usb-treiber.sh`.
Echte Karten: nicht geprüft.

Am Gerät (Beelink G1, Laborkern mit `ferntest`, `ultar/pruefung.sh` auf der ESP; Skripte des Laufs auf dem PC des
Inhabers `ultar-pruefung/pruefung5{4,6,7}.sh`): Lauf 54/56 mit Schalter `8086:57b0`, Treiber über `fenster-start`
(setzt das Gerätefenster, dann `execv`): Port `ad:00.1` gebunden als `eth1`, Firmware 7.8.18 API 1.7, DHCP, 100 MB
von G2 in 10,1 s (100-Mbit/s-Anschluss), Router-Seite; nmap von G2 über alle 65 535 TCP-Ports: alle gefiltert;
`kill` → `[pci-griff] ad:00.1 8086:57b0 freigegeben: bus-master aus, meldungen aus, flr, 258 dma-seiten zurueck`;
zweiter und dritter Start je mit 100 MB. Lauf 59 ohne Schalter (USER_MODE, Kern-Meldung `[treiber] ad:00.x 8086:57b0 -> benutzermodus`): zwei
Prozesse `--e610` nehmen `ad:00.0` und `ad:00.1`, 100 MB über `eth2` in 10,1 s, ein dritter findet keinen freien Port
und endet mit 0, nach `kill` nimmt der Neustart wieder `ad:00.1` (100 MB).

Recovery am Gerät (HW-12, G1 19.12.2026, STAND 1.1h; Laborkern mit `ferntest`, der aus
`/data/ultar/ferntest/befehl` genau `iommu stopp <bdf> [sturm|fest]` annimmt; Skripte `ultar-pruefung/pruefung-hw12{,b}.sh`):
`kill -9` jedes Prozess-Treibers, Neustart durch `ultar-init` – BE200 und beide E610-Ports `flr`, HDA und beide xHCI
`ohne reset (geraet kann es nicht)`, jedes Gerät danach wieder gebunden. `iommu stopp … sturm` an E610 und BE200: der
Treiber endet mit `EIO`, Abbau mit FLR, `dma-stopp aufgehoben nach reset`, Neustart bindet; an HDA (ohne FLR): Abbau
ohne Reset, Stopp bleibt, jeder Neustart `abgelehnt`; `fest` an E610: FLR, Stopp bleibt, `abgelehnt`. Zwei Befunde
dabei, behoben: (1) ein HDA-Controller ohne Reset läuft nach dem Ende des Prozesses weiter – `ultar-tontreiber`
schaltet Bus-Master deshalb erst nach dem Anhalten der Ströme, CORB/RIRB, DPLBASE und dem Controller-Reset ein (vorher
IOMMU-Fehler an der alten Adresse, kein Treiber nach dem Neustart); (2) `ultar-netztreiber` überspringt einen Port mit
`EIO` (gestoppt) und nimmt den nächsten (vorher endete er am gestoppten Port, `eth0` blieb ohne Treiber).

`bash tools/kern-test/treiber-recovery.sh [<Klasse> … | alle]` (Kern-CI, Block 2; 23.12.2026): der Injektor oben gegen jede
Treiberklasse, je Klasse eine VM. Ohne Angabe acht Klassen (virtio-blk, NVMe, AHCI, xHCI, virtio-net, RTL8139, vmxnet3, HDA),
mit `alle` dazu SDHCI, IDE, e1000e und igb. Ergebnisse: `treiber-sicherheit.md`, Tabelle „Fehler je Treiberklasse“; am Gerät nicht gelaufen.

## Offen

`OFFEN-PLAN.md` 7.24 (E610 als Dienst unter init im Abbild am Gerät, e1000e-Familie an echter Karte, I225/RTL8111/8168/ixgbe und WLAN als Prozess, vmxnet3 in echtem VMware, igb an echter Karte, 8254x/RTL8139 an echter Karte über die Rahmenbrücke, USB-Klassentreiber, NVMe/AHCI über eine Blockbrücke, Gerätelauf); ADR-Abschnitt „Offen“.
