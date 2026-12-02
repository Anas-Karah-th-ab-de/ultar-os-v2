# Treiber – geprüfter Stand

Stand 02.12.2026 · `main` 45b662a · KM Code Craft

Was an Treibern **abgeschlossen** ist und was nicht – nachgesehen im Code (`kernel/ultar-kern/src/drivers`,
`drivers/kernel/*`), im CI-Lauf auf .8 vom 02.12. (`main` 8829054, bis SETTINGS) und in dem, was am Beelink (server3)
gelaufen ist. Was zu tun bleibt, steht nach Wichtigkeit in `docs/OFFEN-PLAN.md` Abschnitt 4.

Belege: **CI** = in QEMU im CI-Lauf vom 02.12. grün · **Gerät** = am Beelink beobachtet (von wem/wann steht dabei) ·
**Doku** = steht im Fachdokument, am 02.12. nicht nachgeprüft · **Code** = nur im Quelltext gesehen.
server3 war beim Abgleich unter Ultar nicht erreichbar; es wurde nichts neu am Gerät gemessen.

## 1. Abgeschlossen (gebaut und belegt)

| Treiber | Umfang | Beleg |
|---|---|---|
| virtio-blk, virtio-net, virtio-rng | Platte (lesen/schreiben), Netz, Zufall in VMs | CI (Start, NETZ virtio) |
| `gen-intel-eth` (e1000/e1000e) | DHCP, DNS, TCP, statisch, Kabel raus/rein | CI (NETZ e1000, e1000e) – echter I219 (ThinkPad) nie |
| `vmxnet3` | wie oben | CI (NETZ vmxnet3, von QEMU nachgebildet) – in echtem VMware nicht von mir belegt |
| Zwei Netzkarten zugleich | Metrik, Routenwechsel, Kabel raus/rein | CI (NETZ-ZWEI) |
| NVMe | lesen, schreiben, Flush | CI (q35-nvme, ext4-Prüfungen) – Schreibtest am Gerät nicht belegt |
| AHCI (SATA) | lesen, schreiben, Flush | CI (q35-ahci) – echte SATA-Platte nie |
| xHCI (USB) | Tastatur, Maus/Tablet, Hubs bis 5 Ebenen, Sticks/Platten, Ein-/Ausstecken | CI (VMWARE-INPUT usb, GERAETETEST-USB) · Gerät: Tastatur/Maus/Dock am Beelink (Doku 30.11.) |
| USB-Kamera (UVC) | 320×240 und 1280×720 MJPEG, wiederholtes Öffnen | Gerät: Logitech C920, 14,5 Bilder/s (diese Sitzung, 02.12.) |
| USB-Netz RNDIS | DHCP, TCP, Aus-/Einstecken | CI (USBNET) – echter Dongle nie |
| PS/2-Tastatur und -Maus | – | CI (VMWARE-INPUT ps2) |
| Bochs-/Standard-VGA | Auflösungen, Firmware-Modus zuerst | CI (VMWARE-INPUT usb-hd, usb-xga) |
| **WLAN Intel BE200** (`gen-iwl`) | Firmware, Suche, WPA2, WPA3, gemischt, 802.11n 40 MHz (300 Mbit/s), Wiederverbinden, DHCP | Gerät (01./02.12., `integration/wlan.md`) – Rest siehe 2 |
| **Intel-Anzeige (Arc 140T)** | Übernahme vom Firmware-Bild, Modus, 60–144 Hz aus den Einstellungen, Startwache | Gerät (Doku 30.11., `integration/intel-display.md`) – Rest siehe 2 |
| HDA-Ton | Wiedergabe 48 kHz Stereo, Ströme für Programme | CI-Prüfung `pcm-e2e` liegt hinter SETTINGS (02.12. noch nicht gelaufen) · Gerät: Wiedergabe am Beelink (diese Sitzung) |
| Hardware-Wachhund (Intel TCO) | startet den Rechner neu, wenn der Kern hängt | Gerät (Doku 29.11.) |
| Bluetooth über `uinput` (Tastaturen/Mäuse) | virtuelle Eingabegeräte von `ultar-btd` | CI (BTTEST-UINPUT, VMWARE-INPUT bt) – ohne echten Funk, siehe 3 |

## 2. Gebaut, aber nicht fertig

| Treiber | Was geht | Was fehlt | Beleg |
|---|---|---|---|
| WLAN BE200 | siehe 1 | VHT/HE, A-MPDU, AP-Modus; Beitritt schlägt in etwa 4 von 48 Versuchen fehl; AX201 nie | Gerät / Code |
| Intel-Anzeige | siehe 1 | HDMI, zweiter Bildschirm, Hotplug, „Projizieren“: gebaut – ein Beleg vom Gerät war nicht zu finden; Thunderbolt-Modus der Type-C-Ports fehlt; HDMI über 340 MHz, InfoFrames, Ton über HDMI/DP | Code / Doku |
| Intel-Grafik rechnen (`intel-gt`) | GuC, Render-Knoten, Vulkan/llama.cpp auf der iGPU (Doku) | GPU-Kopie für den Compositor gebaut, am Gerät ungemessen; Energiesteuerung (SLPC) aus; keine Unterbrechungen; Video-Dekodierung fehlt | CI (141 Einheitstests) / Doku `claude/PAKETBAU.md` |
| Intel NPU | Einschalten (am Gerät über VFIO, 24.11.), MMU/Firmware/IPC/Jobs als Code | Firmware-Start und Job am Gerät nicht belegt, **keine Inferenz** | CI (28 Einheitstests) / Doku |
| USB4/Thunderbolt | Host-Router am Gerät gelesen und konfiguriert (VFIO auf .8) | Dock/Bildschirm nie; Tunnel nur in der Simulation; Bonding, TMU, MSI-X | CI (22 Einheitstests) / Doku |
| E610 10 GbE (`gen-ixgbe`) | Erkennung, interne Schleife, MSI-X am Gerät (VFIO) | Verbindung mit Gegenstelle und Durchsatz nie | Doku |
| SD-Kartenleser (`gen-sdhci`) | Hochfahren am echten O2 Micro, Lesen als Code | **Schreiben fehlt**; mit eingelegter Karte nie geprüft | Code / Doku |
| HDA | siehe 1 | Codec-Wege echter Laptops, Kopfhörer-Erkennung; Aufnahme am Gerät nicht belegt | Code |
| USB-Netz CDC-ECM | Treiber vorhanden | in QEMU nur „TEILWEISE“ (QEMU bindet RNDIS); echter Dongle nie; AX88179/RTL8153 fehlen | CI |
| SMBus/SPD | Speicherriegel-Kennungen lesen | Sensoren fehlen | Code (QEMU laut Kopf) |
| IOMMU (VT-d) | DMA-Schutz Stufe 1 | eigene Domäne je Gerät; echte Hardware mit 2 Einheiten | Doku |
| MSI/MSI-X | Rahmen vorhanden | **nur E610 nutzt ihn**: NVMe, AHCI, xHCI und HDA fragen ab statt unterbrochen zu werden | Code |
| NVIDIA (Quadro RTX 4000) | nur Erkennung und Vorprüfung, schreibt kein NVIDIA-Register | Start der Karte (GSP-Firmware), Modus, Rechnen | Code |

## 3. Fehlt ganz

| Was | Folge |
|---|---|
| **USB-Audio-Klasse** | USB-Mikrofone, Headsets, zweite Tonkarte, Ton der Kamera gehen nicht |
| **Bluetooth-Firmware** (Intel Secure Send + Reset) | BE200 erkannt, aber ohne Funk – kein echtes Bluetooth |
| virtio-gpu | VMs laufen über Firmware-Bild oder Bochs |
| Touch/Touchpad über I2C (HID over I2C) | Laptops mit I2C-Touchpad nicht bedienbar |
| ACPI-AML, EC | Akku, Deckel, Helligkeits-/Lautstärketasten, Thermik, Lüfter |
| Energie (C-Zustände, Schlafen S3/s2idle, RAPL) | kein Stromsparen, kein Ruhezustand |
| TPM 2.0 | Verschlüsselung nur mit Passwort, keine Messung beim Start |
| USB-Netz-Vendor-Treiber (AX88179, RTL8153) | viele USB-C-Netz-Dongles gehen nicht |
| Mobilfunk/Handy-Hardware auf dem Ultar-Kern | A30 nie gestartet (ARM64 nur gebaut) |

## Was daraus folgt

Für **VMs** (QEMU, VMware-artig) ist der Treibersatz abgeschlossen. Am **Beelink** laufen Anzeige, WLAN, USB,
Kamera, Ton (HDA) und der Wachhund; es fehlen dort Bluetooth, USB-Audio und die Belege für zweiten
Bildschirm/HDMI, NVMe-Schreiben und 10 GbE mit Gegenstelle. Ein **Laptop** (ThinkPad) ist nicht benutzbar, bevor
Touchpad (I2C), ACPI-AML und Energie da sind – er wurde nie gestartet.
