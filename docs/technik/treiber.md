# Treiber

Stand: 25.12.2026 · Grundlage: `main` 14af5f05 · Für: Treiberentwickler, Sicherheitsprüfer

## Zweck

Ein Treiber verarbeitet Daten fremder Hardware. Ein Fehler darin soll nur dieses Gerät betreffen, nicht den Kern.

## Zwei Bauweisen

| | Kerntreiber | Treiberprozess |
|---|---|---|
| Ort | `kernel/ultar-kern/src/drivers/`, Logik in `drivers/kernel/` | `system/services/ultar-*treiber` |
| Fehler | hält schlimmstenfalls den Kern an | Prozess endet, Gerät wird zurückgesetzt, Neustart |
| Zugriff | alles im Kern | ein Gerät über `/dev/ultar/pci` |
| Ziel | nur, was zum Start nötig ist | alles andere |

## Der Geräte-Handle

- Öffnen verlangt das Recht `device_handle` und ein Gerätefenster mit den erlaubten Kennungen (`geraete` in der Dienstdatei).
- DMA-Puffer liegen nur in der eigenen IOMMU-Domäne. Ohne IOMMU und Interrupt-Umleitung verweigert der Kern den Handle.
- Register sind abbildbar, nie ausführbar; der Konfigurationsraum ist fast nur lesbar.
- Endet der Prozess, schaltet der Kern das Gerät ab, setzt es zurück und nimmt die Puffer zurück.

Welche Geräte außerhalb des Kerns laufen, legen `drivers::USER_MODE` und die Datei `\ultar\treiberprozess` auf der Startpartition fest.
Diese Datei wird gemessen: Nach einer Änderung gibt das TPM den Datenschlüssel nicht mehr frei.

Antwortet ein NVMe-, AHCI- oder xHCI-Gerät nicht in der Frist, startet der Kerntreiber es neu, bevor ein Puffer wieder verwendet wird
(QEMU, 24.12.2026). Für HDA und Netzkarten fehlt das noch (OFFEN-PLAN 7.18).

## WLAN (Intel BE200)

Der Kern oder der Prozess `ultar-wlantreiber` treibt die Karte mit demselben Code (`drivers/kernel/iwl`, `iwl-pcie`); über Netze,
Kennwörter und Schlüssel entscheidet `ultar-netd` über nl80211. Der Kern nimmt diese Befehle nur von Programmen mit dem Recht `net_admin`
an; auch die Netze ringsum bekommt sonst niemand zu lesen, weil sie den Ort verraten. Endet `ultar-netd`, endet auch sein Netz.

Vier Teile sind gebaut, aber ab Werk aus, weil sie an keiner echten Karte belegt sind; jeder hat einen Entwicklerschalter:

| Schalter | Wirkung | Belegt mit |
|---|---|---|
| `developer.wifi_hotspot` | die Karte ist Zugangspunkt für „Internet teilen“ | Linux: `tools/geraet-netz/zugangspunkt-hwsim.py` (25.12.2026) |
| `developer.wifi_roaming` | Wechsel zum besseren Zugangspunkt desselben Netzes | Linux: `tools/geraet-netz/wechsel-hwsim.py` (25.12.2026) |
| `developer.wifi_power_save` | die Station schläft zwischen den Baken | Tests an der nachgebildeten Karte |
| `developer.wifi_country` | Kanäle und Breite nach dem Land, das die Firmware nennt | Tests an der nachgebildeten Karte |

802.11ax wird nur gelesen (`/sys/kernel/ultar/wlan` nennt, was ein Zugangspunkt böte), nicht genutzt: Die Befehle der Firmware dafür sind mit
dieser Karte noch nicht aufgezeichnet. Am Gerät prüft `tools/geraet-netz/netz-geraet.sh`.

## Einen Treiber bauen

1. Gerätelogik als eigenes Crate ohne `unsafe` unter `drivers/kernel/<name>`, mit Tests auf dem Host.
2. Jeden vom Gerät gemeldeten Index und jede Länge mit `ultar-ringe` prüfen.
3. Jedes Warten auf Hardware bekommt eine Frist.
4. Prozess in `system/services/` und Dienstdatei mit `rights = ["device_handle"]`, `geraete`, `netz = "aus"` anlegen.
5. Manifest in `drivers/manifests/` ergänzen (Kennungen, Rückfall).
6. Prüfskript mit Absturz, Hänger und DMA-Fehler schreiben (Vorbild `treiber-recovery.sh`).
7. Tabelle in [HARDWARE.md](../HARDWARE.md) ergänzen.

Vorlagen aus anderen Systemen nur mit verträglicher Lizenz und Eintrag in `drivers/kernel/THIRD-PARTY.md`. GPL-Code kommt nicht in den
ausgelieferten Kern (`tools/release/check-kern-gpl.sh`).

## Treiberpakete

`.utr` ist ein signiertes Paket mit Manifest. `ultar-devd` wählt zur Laufzeit: probieren, prüfen, Rückfall, Fehlgeschlagenes sperren.
Das Depot auf dem Installationsmedium baut `drivers/depot/build.sh`.

## Prüfen

```bash
tools/kern-test/pci-griff.sh          # Geräte-Handle, auch mit AMD-Vi
tools/kern-test/iommu-fehler.sh       # DMA-Fehler
tools/kern-test/treiber-recovery.sh   # Absturz, Hänger, Unsinn, Leck
tools/kern-test/treiber-abbau.sh      # Treiber abmelden und wieder anmelden
tools/kern-test/platten-fehler.sh     # Neustart nach Zeitablauf
tools/kern-test/netz-treiber.sh       # ebenso usb-, ton-, platten-, anzeige-treiber.sh
```

## Vertiefung im Archiv

[Geräte-Handle](../archiv/integration/pci-griff.md) · [IOMMU](../archiv/integration/iommu.md) ·
[Sicherheitsmodell](../archiv/integration/treiber-sicherheit.md) · [Treiberstand je Gerät](../archiv/TREIBER-STAND.md) ·
[WLAN](../archiv/integration/wlan.md) · [USB](../archiv/integration/usb-treiber.md) · [Ton](../archiv/integration/ton-treiber.md) ·
[Platten](../archiv/integration/block-bruecke.md) · [Intel-Anzeige](../archiv/integration/intel-display.md) ·
[Intel-Grafik](../archiv/integration/intel-gt.md) · [NPU](../archiv/integration/intel-npu.md) · [USB4](../archiv/integration/usb4.md)
