# Geräte-Handle `/dev/ultar/pci` – Treiber als Prozess (erster: `ultar-zufallsquelle`)

Stand: 13.12.2026 · geprüft gegen Zweig `claude/project-thread-cb11up` auf `main` c7bb193 · Beleg: QEMU/TCG lokal 13.12.2026 (`tools/kern-test/pci-griff.sh`: 35 Prüfungen, `PCI-GRIFF: ALLES OK`; dazu `rechtetest`, `zellbind` grün); Host-Tests `ultar-init`, `ultar-service`, `ultar-sys`, `ultar-hal-pci`, `ultar-zufallsquelle` (13.12.2026); CI und Gerät offen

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
| Register | `mmap` Versatz `bar << 40`: nur Speicher-BARs, seitenausgerichtet, ≥ 4 KiB, ungepuffert (PCD/PWT), nie ausführbar, nie die Seiten der MSI-X-Tabelle oder -PBA (`EACCES`) |
| DMA | `UPCI_DMA_ALLOC` (≤ 256 Seiten je Puffer, ≤ 16 MiB je Halter) über `iommu::dma_alloc` in die Domäne des Geräts; `mmap` Versatz `1 << 46 \| Adresse`; Freigeben nur ohne Abbildung (`EBUSY`) |
| Unterbrechungen | `UPCI_IRQ n` (≤ 8): MSI-X-Einträge `0..n` oder ein MSI, vom Kern programmiert (Remapping-Eintrag mit Quellprüfung); `read` liefert 8 Byte Maske, wartet per `waitkey`, `poll` meldet `POLLIN` |
| Konfigurationsraum | lesen frei; schreiben nur Befehlsregister-Bits 1 (Speicher), 2 (Bus-Master), 10 (INTx aus) |
| Abbau | letzter Bezug weg (Schließen, Ende, Absturz): Bus-Master aus, MSI/MSI-X aus, Vektoren frei, Puffer aus der Domäne (IOTLB geleert, Quarantäne wie `dma_free`), Gerät frei für den nächsten Treiber; `/proc/ultar/pci-griffe` |

`/dev/random` schreiben mischt die Bytes ohne Anrechnung in den Vorrat des Kerns (`zufall::von_programm`), wie Linux.

**Benutzerseite:** `system/hal/ultar-hal-pci` (das einzige `unsafe`: Systemaufrufe, flüchtige Zugriffe mit
Grenzprüfung) – `Device::bind`, `info`, `config_read`, `set_command`, `map_bar` → `Registers`, `dma` → `DmaBuffer`,
`interrupts`, `wait`, `random_pool`. `ultar-init` (`spec_devices.rs`): Schlüssel `geraete = ["vvvv:dddd"]` nur zusammen
mit dem Recht `device_handle` und nur für die Dienste in `DEVICE_HANDLE_SERVICES`; der Starter setzt das Fenster
(`--geraete`) und prüft es zurück.

**Erster Treiber:** `system/services/ultar-zufallsquelle` – virtio-rng ohne Altschnittstelle (`1af4:1044`): virtio-
Fähigkeiten aus dem Konfigurationsraum, Merkmale `VERSION_1` (+ `ACCESS_PLATFORM`), eine Warteschlange mit 8 Einträgen
in einer DMA-Seite, Puffer in einer zweiten, MSI-X-Eintrag 0; jede Meldung des Geräts geprüft (Kennung < Ringlänge,
Länge ≤ Puffer, höchstens eine Ringlänge je Durchlauf). Dienst `rootfs/etc/ultar/services/zufallsquelle.toml`: uid 855,
nur `device_handle`, Fenster `1af4:1044`, Filter `app`, `restart = "on-failure"`; ohne Gerät oder wenn der Kern es behält
endet er mit 0.

## Verhalten und Grenzen

* Ohne den Schalter `\ultar\treiberprozess` behält der Kern virtio-rng (die IOMMU-Prüfungen nutzen es als Testgerät);
  der Dienst endet dann still. Auf echter Hardware gibt es kein virtio-rng: der erste Treiber ist ein Beleg der
  Schnittstelle, nicht schon ein Gewinn am Beelink.
* Die Geräteadresse eines DMA-Puffers ist seine physische Adresse (Domäne bildet identisch ab); der Treiberprozess
  kennt damit physische Adressen seiner eigenen Puffer, erreicht aber nichts außerhalb der Domäne.
* Ein Treiber, der seine Registerseiten einem Systemaufruf als Puffer gibt, lässt den Kern sein eigenes Gerät lesen –
  nur sein Gerät; die GPU nimmt solche Seiten nicht an (`gt_userptr`).
* Kein INTx (nur MSI/MSI-X), kein I/O-Port-Zugriff, kein Function Level Reset beim Abbau (der nächste Treiber setzt
  das Gerät selbst zurück).

## Prüfung

`IMG=1 bash scripts/build-kern.sh && bash tools/kern-test/pci-griff.sh` (QEMU mit `intel-iommu,intremap=on`,
virtio-rng `disable-legacy=on,iommu_platform=on`, e1000 als Gerät des Kerns; Schritt der Kern-CI nach
`iommu-fehler.sh`). `/bin/pcitest` prüft: ohne Fenster `EACCES`; Gerät des Kerns `EPERM`; zweiter Halter `EBUSY`;
BAR-Schreiben und IO-Bit `EPERM`; MSI-X-Seite `EACCES`; ausführbar/außerhalb `EINVAL`; DMA-Puffer genullt,
Freigeben unter Abbildung `EBUSY`; Schließen gibt frei; der Treiber liefert zwei Runden (Unterbrechungen 0 → 2,
1024 Byte in den Vorrat); nach `SIGKILL` ist das Gerät frei (Kern meldet „2 dma-seiten zurueck“) und der Neustart
läuft; ohne Recht `EACCES`; das Fenster wird nur enger. Lokal 13.12.2026 unter TCG: 35/35.

## Offen

`OFFEN-PLAN.md` 7.24 (weitere Treiber, Rahmenbrücke Netz/WLAN, USB-Klassentreiber, Gerätelauf); ADR-Abschnitt „Offen“.
