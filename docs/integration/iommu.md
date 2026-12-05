# IOMMU (Intel VT-d) – DMA-Schutz im Ultar-Kern

Stand: 05.12.2026 · geprüft gegen `main` 4eee87dd · Beleg: Gerät (05.12.2026: `VT-d 7.0: 2/2 unit(s) on`, DMA-Schutz bis 100 352 MiB)

## Zweck

Ohne IOMMU darf jedes Gerät per Bus-Master in **jeden** physischen Speicher schreiben – der klassische Angriff
eines bösartigen oder fehlerhaften Geräts, auch über Modem-/Chip-Firmware (Sicherheitsziel des Projekts: kein
Datenverkehr am System vorbei). VT-d übersetzt jede Geräte-Adresse über Seitentabellen; was dort nicht abgebildet
ist, löst einen Fehler aus statt eines Zugriffs. Der Kern schaltet VT-d in `main.rs` nach `pci::scan` und vor
`bind_all` ein, also bevor ein Treiber mit DMA beginnt.

## Aufbau

Code: `kernel/ultar-kern/src/iommu.rs` and `kernel/ultar-kern/src/iommu/dmar.rs` (DMAR table); ACPI tables are found by `kernel/ultar-kern/src/acpi.rs`.

- **DMAR** (ACPI): nennt die Remapping-Einheiten (DRHD) mit Registerbasis (`units`). Die erste CAP bestimmt die
  Adressbreite (SAGAW: Bit 9 = 39 Bit/3 Ebenen, Bit 10 = 48 Bit/4 Ebenen).
- **Zweite Ebene** (`build_slpt`): die Arbeitsspeicher-Bereiche der Firmware-Karte (`ram_regions`: Typen 1–7, 9, 10;
  keine Löcher, kein reservierter Speicher, kein MMIO) mit 2-MiB-Großseiten (PS-Bit, an den Rändern aufgerundet),
  Lesen+Schreiben, 1:1; dazu die reservierten Bereiche, die die Firmware für ihre Geräte nennt (RMRR der
  DMAR-Tabelle, `reserved_regions`) – sie bleiben 1:1 erreichbar, wie es die VT-d-Spezifikation verlangt.
- **Geräte-Scopes** (`scopes`, `owner`): je DRHD die PCI-Endpunkte (Typ 1) und Brücken-Hierarchien (Typ 2,
  Busbereich aus der Brücke gelesen) sowie das Flag INCLUDE_PCI_ALL; ein Gerät gehört zur Einheit, die es nennt,
  sonst zur INCLUDE_PCI_ALL-Einheit.
- **Wurzel-/Kontexttabelle** (`build_root`): eine Kontexttabelle, von allen 256 Bussen geteilt; jeder Eintrag
  zeigt auf die zweite Ebene (Domäne 1, TT=00 nur zweite Ebene).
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
| V2 | eine eigene Domäne je Gerät mit **nur seinen** DMA-Puffern (statt des ganzen RAM) | nicht gebaut – der DMA-Zuteiler (`mem::alloc_pages` für Ringe/Puffer) kennt keine Domäne je Treiber |
| V3 | Fehler-Unterbrechung (FECTL/Fault-Event) statt Abfrage | nicht gebaut – Fehler werden nur abgefragt (`report`, `fault_status`) |
| V4 | Prüfung auf echter Hardware (Beelink, 2 Einheiten) | am Gerät belegt (05.12.2026) |

* Stufe 1 bildet den ganzen RAM 1:1 ab: Geräte erreichen weiter ihre Puffer (die im RAM liegen), aber kein Gerät
  erreicht Firmware, SMRAM, die MMIO-Register anderer Geräte oder Speicherlöcher. Alle Geräte teilen eine Domäne:
  ein Gerät kann die Puffer eines anderen erreichen.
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
* Gerät (Beelink, 05.12.2026): `VT-d 7.0: 2/2 unit(s) on`, DMA-Schutz bis 100 352 MiB; das Gerät startet und
  arbeitet damit (`docs/TREIBER-STAND.md`).
* `sicherheit` in der Kern-Konsole zeigt `dma-schutz (vt-d) an` (und „DMA-Fehler gemeldet“, falls FSTS Bit 1),
  sonst `teilweise - geraete abgeschalteter einheiten gesperrt`, `fehlgeschlagen - dma-geraete gesperrt`,
  `keine (kein vt-d auf diesem geraet)` oder `aus (ferntest noiommu)`.
* Fehlersuche am Gerät, wenn eine Einheit nicht einschaltet: Ferntest-Kern mit `noiommu` (nie im ausgelieferten Kern).

## Offen

- siehe OFFEN-PLAN 4.9 – IOMMU V2 und V3.
- V1b am Gerät belegen: eine Einheit künstlich ausfallen lassen → ihre Geräte ohne Treiber, `sicherheit` „teilweise“.
