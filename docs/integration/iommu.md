# IOMMU (Intel VT-d) – DMA-Schutz im Ultar-Kern

Stand: 05.12.2026 · geprüft gegen `main` 4eee87dd · Beleg: Gerät (05.12.2026: `VT-d 7.0: 2/2 unit(s) on`, DMA-Schutz bis 100 352 MiB)

## Zweck

Ohne IOMMU darf jedes Gerät per Bus-Master in **jeden** physischen Speicher schreiben – der klassische Angriff
eines bösartigen oder fehlerhaften Geräts, auch über Modem-/Chip-Firmware (Sicherheitsziel des Projekts: kein
Datenverkehr am System vorbei). VT-d übersetzt jede Geräte-Adresse über Seitentabellen; was dort nicht abgebildet
ist, löst einen Fehler aus statt eines Zugriffs. Der Kern schaltet VT-d in `main.rs` nach `pci::scan` und vor
`bind_all` ein, also bevor ein Treiber mit DMA beginnt.

## Aufbau

Code: `kernel/ultar-kern/src/iommu.rs`.

- **DMAR** (ACPI): nennt die Remapping-Einheiten (DRHD) mit Registerbasis (`units`). Die erste CAP bestimmt die
  Adressbreite (SAGAW: Bit 9 = 39 Bit/3 Ebenen, Bit 10 = 48 Bit/4 Ebenen).
- **Zweite Ebene** (`build_slpt`): `[0, RAM-Spitze)` mit 2-MiB-Großseiten (PS-Bit), Lesen+Schreiben, 1:1; dazu die
  reservierten Bereiche, die die Firmware für ihre Geräte nennt (RMRR der DMAR-Tabelle, `reserved_regions`) – sie
  bleiben 1:1 erreichbar, wie es die VT-d-Spezifikation verlangt.
- **Wurzel-/Kontexttabelle** (`build_root`): eine Kontexttabelle, von allen 256 Bussen geteilt; jeder Eintrag
  zeigt auf die zweite Ebene (Domäne 1, TT=00 nur zweite Ebene).
- **Geschützte Bereiche der Firmware** (`protection_ranges_off`, Register PMEN): werden abgeschaltet, wenn die
  Firmware sie eingeschaltet hinterlassen hat.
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
| V1 | DMAR lesen, jede Remapping-Einheit einschalten; eine gemeinsame zweite Übersetzungsebene bildet nur den nutzbaren RAM (und die RMRR-Bereiche) 1:1 ab, sonst nichts; Standard-Domäne für alle Bus/Gerät/Funktion | gebaut; QEMU und Gerät |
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
* `sicherheit` in der Kern-Konsole zeigt `dma-schutz (vt-d) an` (und „DMA-Fehler gemeldet“, falls FSTS Bit 1).

## Offen

Die Stufen V2 (Domäne je Gerät) und V3 (Fehler-Unterbrechung) stehen in `docs/OFFEN-PLAN.md` nicht als eigene
Punkte; dort ist nur der Beleg am Gerät als erledigt geführt (4.8c).
- siehe OFFEN-PLAN 4.9 – IOMMU V2 und V3.
