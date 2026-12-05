# IOMMU (Intel VT-d) – DMA-Schutz im Ultar-Kern

Stand: 05.12.2026 · geprüft gegen `main` ddef2a80 (Zweig `fix/iommu-isolation`) · Beleg: Gerät für V1 (05.12.2026: `VT-d 7.0: 2/2 unit(s) on`, DMA-Schutz bis 100 352 MiB); QEMU für V1c (05.12.2026)

## Zweck

Ohne IOMMU darf jedes Gerät per Bus-Master in **jeden** physischen Speicher schreiben – der klassische Angriff
eines bösartigen oder fehlerhaften Geräts, auch über Modem-/Chip-Firmware (Sicherheitsziel des Projekts: kein
Datenverkehr am System vorbei). VT-d übersetzt jede Geräte-Adresse über Seitentabellen; was dort nicht abgebildet
ist, löst einen Fehler aus statt eines Zugriffs. Der Kern schaltet VT-d in `main.rs` nach `pci::scan` und vor
`bind_all` ein, also bevor ein Treiber mit DMA beginnt.

## Aufbau

Code: `kernel/ultar-kern/src/iommu.rs` (Hardware, Tabellen im Speicher) und `kernel/ultar-kern/src/iommu/dmar.rs`
(DMAR-Tabelle lesen: Einheiten, Geräte-Scopes, RMRR, zuständige Einheit); ACPI-Tabellen findet
`kernel/ultar-kern/src/acpi.rs`. Die Rechnung als reine, host-getestete Funktionen in `drivers/kernel/iommu` (Crate
`ultar-iommu`: `normalize`, `Pages`, `context_entry`, `domains_supported`, `device_domain`, `outcome`).

- **DMAR** (ACPI): nennt die Remapping-Einheiten (DRHD) mit Registerbasis (`units`, ohne feste Obergrenze – die
  Länge der Tabelle begrenzt sie). Die erste CAP bestimmt die Adressbreite (SAGAW: Bit 9 = 39 Bit/3 Ebenen, Bit 10 =
  48 Bit/4 Ebenen), die kleinste CAP.ND aller Einheiten die Zahl der Domain-IDs. Eingeschaltet werden höchstens
  64 Einheiten (`MAX_UNITS`); nennt die DMAR mehr, bleiben die übrigen aus, ihre Geräte ohne Treiber, und der
  Zustand ist `Partial`, nie `Complete` (`ultar_iommu::outcome`: „vollständig“ nur, wenn jede genannte Einheit
  übersetzt; keine eingeschaltet → `Failed`).
- **Zweite Ebene** (`build_slpt`): die Arbeitsspeicher-Bereiche der Firmware-Karte (`ram_regions`: Typen 1–7, 9, 10;
  keine Löcher, kein reservierter Speicher, kein MMIO) und die reservierten Bereiche, die die Firmware für ihre
  Geräte nennt (RMRR der DMAR-Tabelle, `reserved_regions`, ohne feste Obergrenze) – sie bleiben 1:1 erreichbar, wie
  es die VT-d-Spezifikation verlangt. Beide zusammen werden auf ganze 4-KiB-Seiten gebracht, sortiert,
  zusammengelegt und an der Grenze der Tabelle abgeschnitten (`normalize`); danach deckt `Pages` jeden Bereich
  **genau** ab: 2-MiB-Großseiten (Ebene 2, PS-Bit) nur für 2-MiB-Blöcke, die ganz im Bereich liegen, sonst
  4-KiB-Seiten (Ebene 1). Ein Loch, MMIO oder reservierter Speicher im selben 2-MiB-Block wie RAM bleibt
  unabgebildet (bis 05.12.2026 rundete `build_slpt` jeden Bereich auf 2-MiB-Grenzen aus und bildete solche Stellen
  mit ab – Befund eines externen Audits).
- **Selbstprüfung der Tabellen** (`check_edges`, `translates`): vor dem Einschalten läuft der Kern jede gebaute
  Tabelle ab – erstes und letztes Byte jedes Bereichs müssen übersetzt werden, das Byte davor und danach nicht;
  sonst bleibt alles gesperrt (`[iommu] table check …`).
- **Geräte-Scopes** (`scopes`, `owner`): je DRHD die PCI-Endpunkte (Typ 1) und Brücken-Hierarchien (Typ 2,
  Busbereich aus der Brücke gelesen) sowie das Flag INCLUDE_PCI_ALL; ein Gerät gehört zur Einheit, die es nennt,
  sonst zur INCLUDE_PCI_ALL-Einheit.
- **Domäne je Gerät** (`Domain`, `DOMAINS`, `build_root`): jedes Gerät des PCI-Scans (`init(…, devs)`) bekommt
  eine eigene Domain-ID (2, 3, … in Scan-Reihenfolge, `device_domain`; reicht CAP.ND nicht, bleibt das Gerät in
  der gemeinsamen Domäne) und eine eigene zweite Ebene; sein Kontexteintrag (TT=00, nur zweite Ebene) trägt beides.
  Busse mit solchen Geräten haben eine eigene Kontexttabelle. **Jede andere** Bus/Gerät/Funktion (später
  eingesteckte Geräte, DMA-Aliasse, leere Steckplätze) zeigt auf die gemeinsame zweite Ebene (Domäne 1). Stufe 1
  füllt **jede** Domäne mit derselben Abbildung (RAM + RMRR) – die Trennung wirkt also noch nicht auf den
  erreichbaren Speicher (OFFEN-PLAN 7.12). `domain_of` nennt die Domäne eines Geräts; `report` schreibt sie zu
  jedem aufgezeichneten DMA-Fehler.
- **Geschützte Bereiche der Firmware** (`pmr_off`, Register PMEN): werden abgeschaltet, wenn die Firmware sie
  eingeschaltet hinterlassen hat; bestätigt die Einheit das Abschalten nicht (Zeitüberschreitung), gilt sie als
  nicht eingeschaltet.
- **Fail-closed** (`State`, `dma_blocked`): „Schutz an“ (`active`) nur, wenn **jede** Einheit übersetzt. Hat die
  Maschine VT-d, bekommt ein Gerät in `driver::bind_all` keinen Treiber, wenn seine Einheit nicht eingeschaltet
  ist, keine Einheit es abdeckt oder die Tabellen nicht gebaut werden konnten (`[treiber] … GESPERRT`). Ohne
  DMAR/Einheit (kein VT-d) startet alles; `sicherheit` meldet „keine (kein vt-d auf diesem geraet)“.
- **Einschalten** (`enable_unit`): RTADDR setzen → GCMD.SRTP (warten auf GSTS.RTPS), Kontext- und
  IOTLB-Zwischenspeicher global leeren (CCMD CIRG=01 in Bit 62:61; IOTLB IIRG=01 in Bit 61:60), GCMD.TE (warten
  auf GSTS.TES).
- **Fehler** (`report`, `fault_status`): nach dem Start der Treiber liest der Kern den Fehlerstatus (FSTS) und die
  aufgezeichneten Fehler (Gerät, Adresse, Grund) und schreibt sie ins Protokoll.

Quelle: Intel® Virtualization Technology for Directed I/O, Architecture Specification (öffentlich): Kapitel
Root/Context-Entry, Second-Level Translation, Register (CAP/ECAP/GCMD/GSTS/RTADDR/CCMD/IOTLB).

## Verhalten und Grenzen

| Stufe | Inhalt | Stand |
|---|---|---|
| V1 | DMAR lesen, jede Remapping-Einheit einschalten; eine gemeinsame zweite Übersetzungsebene bildet nur den RAM der Firmware-Karte (und die RMRR-Bereiche) 1:1 ab, sonst nichts; Standard-Domäne für alle Bus/Gerät/Funktion | gebaut; QEMU und Gerät |
| V1b | Fail-closed (Audit 05.12.2026): Geräte-Scopes, Zuordnung Gerät → Einheit, Treiber nur hinter eingeschalteter Einheit, „an“ nur bei allen Einheiten, PMR-Zeitüberschreitung als Fehler, RAM-Bereiche statt `[0, RAM-Spitze)` | gebaut; QEMU (05.12.2026: 8 Scopes, alle Geräte gebunden, DHCP); am Gerät noch zu bestätigen |
| V1c | Audit 05.12.2026: 4-KiB-Seiten an unausgerichteten Rändern statt aufgerundeter 2-MiB-Seiten; eigene Domain-ID und eigene zweite Ebene je Gerät des Scans (gemeinsame Domäne 1 für den Rest); keine Obergrenze von 8 Einheiten mehr (höchstens 64 eingeschaltet, darüber `Partial`); RMRR ohne Obergrenze; Selbstprüfung der Tabellenränder | gebaut; Linux (15 Tests `ultar-iommu`); QEMU (05.12.2026, s. Prüfung); am Gerät noch zu bestätigen |
| V2 | eine eigene Domäne je Gerät mit **nur seinen** DMA-Puffern (statt des ganzen RAM) | Infrastruktur gebaut (V1c), Befüllung nicht – die Treiber teilen ihre DMA-Puffer mit `mem::alloc_pages` ohne Gerätebezug zu (rund 100 Aufrufe in `drivers/`), Bildschirmtreiber lesen zudem Puffer aus fremdem Speicher (OFFEN-PLAN 7.12) |
| V3 | Fehler-Unterbrechung (FECTL/Fault-Event) statt Abfrage | nicht gebaut – Fehler werden nur abgefragt (`report`, `fault_status`) |
| V4 | Prüfung auf echter Hardware (Beelink, 2 Einheiten) | am Gerät belegt (05.12.2026) |

* Stufe 1 bildet den ganzen RAM 1:1 ab: Geräte erreichen weiter ihre Puffer (die im RAM liegen), aber kein Gerät
  erreicht Firmware, SMRAM, die MMIO-Register anderer Geräte oder Speicherlöcher – seit V1c auch nicht, wenn diese
  im selben 2-MiB-Block wie RAM liegen (in QEMU z. B. `0xa0000..=0xfffff` und `0x3faed000..=0x3fb6cfff`). Jedes
  Gerät hat zwar eine eigene Domäne, aber jede bildet denselben RAM ab: **ein Gerät kann die Puffer eines anderen
  und den Kernspeicher weiter erreichen.**
* Die eigenen zweiten Ebenen kosten Speicher je Gerät (in QEMU mit 1 GiB 9 Domänen; die Zahl der Tabellenseiten
  wächst mit dem RAM: je 1 GiB eine Ebene-2-Seite, dazu Ebene-1-Seiten an unausgerichteten Rändern).
* Unterbrechungs-Umleitung bleibt **aus** – die MSI (`msi`) behalten das einfache Format.
* Der Beelink nennt keine RMRR-Bereiche; die Behandlung ist dort ohne Wirkung.
* Über VFIO lässt sich die Stufe nicht prüfen (die Gast-VT-d lässt sich nicht über die echte DMAR schachteln).

## Prüfung

```bash
# QEMU mit emulierter IOMMU: Geräte müssen durch VT-d weiter funktionieren
qemu-system-x86_64 -machine q35 -device intel-iommu,intremap=off,caching-mode=on ... \
  -device virtio-blk-pci,... -device virtio-net-pci,... -serial file:log
grep iommu log   # [iommu] VT-d 1.0: 1/1 unit(s) on, DMA protection for RAM up to … MiB (…-level table)
grep DHCP  log   # Adresse geholt -> RX/TX-DMA läuft durch die IOMMU
```

* QEMU (28.11.2026, von Hand; kein Schritt in `tools/kern-test/ci.sh`): alle Geräte (virtio-blk, virtio-net)
  arbeiten durch die eingeschaltete IOMMU, DHCP holt eine Adresse, keine vIOMMU-Fehler.
* Host-Tests der Rechnung (05.12.2026, 15 bestanden; auch Schritt in `tools/kern-test/ci.sh`):
  `cargo test --manifest-path drivers/kernel/iommu/Cargo.toml` – ausgerichtete und unausgerichtete Ränder, Bereiche
  innerhalb eines 2-MiB-Blocks, ein Byte, leere Bereiche, angrenzende/überlappende/eine Seite getrennte Bereiche,
  Ende des Adressraums ohne Überlauf, Schnitt an der Tabellengrenze, Kontexteintrag mit Domain-ID, CAP.ND,
  Zustand bei mehr Einheiten als eingeschaltet.
* QEMU (05.12.2026, V1c, von Hand, TCG): `PREARGS="-device intel-iommu,intremap=off,caching-mode=on"
  QARGS="-device qemu-xhci -device usb-kbd -netdev user,id=n2 -device e1000,netdev=n2"
  python3 tools/kern-test/qtest.py out/ultar-kern-esp.img sicherheit /bin/kerntest` →
  `9 device domain(s), the rest in domain 1: 00:00.0=2 … 00:1f.3=10`, `table check: 110 range edges exact … 0x0..=0x9ffff
  0x100000..=0x3faecfff 0x3fb6d000..=0x3fffffff`, `1/1 unit(s) on`, alle 9 Geräte gebunden (virtio-blk, virtio-net,
  xHCI, e1000, AHCI …), DHCP, `fault status 0x0`, `dma-schutz (vt-d) an`, `kerntest` „ALLES OK“. Belegt damit: die
  Geräte arbeiten mit eigener Domain-ID und 4-KiB-Rändern; nicht belegt: ein Gerät, das außerhalb abgebildeten
  Speichers zugreift, und mehr als 8 bzw. 64 Einheiten (beides nur in der Rechnung getestet).
* Gerät (Beelink, 05.12.2026): `VT-d 7.0: 2/2 unit(s) on`, DMA-Schutz bis 100 352 MiB; das Gerät startet und
  arbeitet damit (`docs/TREIBER-STAND.md`).
* `sicherheit` in der Kern-Konsole zeigt `dma-schutz (vt-d) an` (und „DMA-Fehler gemeldet“, falls FSTS Bit 1),
  sonst `teilweise - geraete abgeschalteter einheiten gesperrt`, `fehlgeschlagen - dma-geraete gesperrt`,
  `keine (kein vt-d auf diesem geraet)` oder `aus (ferntest noiommu)`.
* Fehlersuche am Gerät, wenn eine Einheit nicht einschaltet: Ferntest-Kern mit `noiommu` (nie im ausgelieferten Kern).

## Offen

- siehe OFFEN-PLAN 4.9 – IOMMU V2 und V3; 7.12 – Domänen je Gerät nur mit dessen Puffern füllen.
- V1c am Gerät belegen (Beelink, 2 Einheiten): Kernprotokoll `[iommu] … device domain(s)` und `table check`, alle
  Treiber wie vorher.
- V1b am Gerät belegen: eine Einheit künstlich ausfallen lassen → ihre Geräte ohne Treiber, `sicherheit` „teilweise“.
