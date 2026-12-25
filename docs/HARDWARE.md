# Hardware und Treiber

Stand: 25.12.2026 · Grundlage: `main` 14af5f05 · Für: Kunden, Tester, Treiberentwickler

**Freigegeben ist nur das Referenzgerät Beelink GTi15 Ultra** (Intel Core Ultra 9 285H, intern „G1“). Andere PCs können starten,
sind aber nicht geprüft.

## Voraussetzungen

| Punkt | Anforderung |
|---|---|
| Prozessor | x86-64 mit NX, 64-Bit-UEFI |
| DMA-Schutz | Intel VT-d oder AMD-Vi; ohne ihn bleiben DMA-Geräte auf echter Hardware gesperrt |
| TPM 2.0 | empfohlen; ohne TPM schützt eine Passphrase die Daten |
| Speicher und Platte | Mindestwert nicht festgelegt. Kleinste geprüfte Umgebung: 1 GiB RAM und 2 GiB Platte für die Installation, 3 GiB RAM für alle System-Apps |
| Installationsstick | ab 8 GB |

## Treiber

„Prozess“ heißt: außerhalb des Kerns. „Schalter“ heißt: gebaut, aber ab Werk nicht aktiv.

| Gerät | Ab Werk | Höchster Beleg | Was fehlt |
|---|---|---|---|
| Intel E610 (10 GbE) | Prozess | Gerät, auch Absturz und Neustart | Durchsatz bei 10 Gbit/s ohne Messwert |
| Intel BE200 WLAN | Kern; Prozess mit Schalter | Gerät (WPA2, 5 GHz) | WPA3 im Prozess, eingehende Verbindungen, 802.11ax/be |
| Intel BE200 Bluetooth | Dienst `ultar-btd` | Gerät (Firmware, eine Kopplung) | Tastatur und Maus über Funk; Ton nicht gebaut |
| USB (xHCI) | Kern; Prozess mit Schalter | Gerät, Dauerlauf 2 h | Unterbrechung statt Abfrage (gebaut, ab Werk aus) |
| Ton Intel HDA | Kern; Prozess mit Schalter | Gerät | Wiedergabe über den Prozess |
| Älterer Ton (AC'97) | Kern; Prozess mit Schalter | QEMU, Wiedergabe und Aufnahme | echte Karte |
| USB-Ton, Kamera (UVC) | Kern; Prozess mit Schalter | Gerät | eine USB-Tonkarte je Prozess |
| NVMe | Kern (Startplatte) | Gerät | Prozess als Vorgabe |
| Intel-Anzeige (Arc 140T) | Kern | Gerät, ein Bildschirm | zweiter Bildschirm, HDMI, 4K60; Ton über HDMI/DisplayPort und Notebook-Bildschirm (gebaut, ab Werk aus) |
| Intel-Grafik rechnen | Kern | Gerät | Neustart nach Absturz |
| Intel NPU | Kern; Prozess mit Schalter | Gerät | ganzer Dienst mit Modell |
| VT-d | Kern | Gerät | – |
| AMD-Vi | Kern | QEMU | Gerät |
| Intel e1000/e1000e, igb, vmxnet3, RTL8139 | Prozess, wo der Kern abschottet | QEMU | echte Karten |
| Realtek RTL8168/8111 | Kern | nur Rechner-Tests | echte Karte |
| SATA (AHCI), IDE, SD-Karte | Kern; Prozess mit Schalter | QEMU | echte Geräte |
| Steckkarten im Betrieb wechseln (PCIe-Hotplug) | Kern | QEMU | echtes Gerät |
| USB4/Thunderbolt | Kern; Prozess mit Schalter | Router gelesen | Dock, Tunnel, Hotplug |
| NVIDIA, Fingerabdruck | – | – | nicht unterstützt; NVIDIA nur Erkennung |

## Nicht unterstützt

Bereitschaft und Ruhezustand, Akku und Thermik, Touchpad über I2C, Bluetooth-Ton, NVIDIA-Grafik, HDMI mit 4K60,
Fingerabdruck, Realtek 2,5/5 GbE. IPv6 ist gebaut, aber ausgeschaltet. VPN, Drucken und USB4-Docks sind am Gerät unbelegt.

## Ein neues Gerät aufnehmen

1. Geräteliste unter Linux sichern: `lspci -nnk`, `lsusb`, `dmidecode`.
2. Kennungen mit `drivers/manifests/` vergleichen; fehlende Treiber als offene Punkte eintragen.
3. Installationsmedium starten und „Ultar OS testen“ wählen – das ändert nichts auf der Platte.
4. Im System Einstellungen › Treiber und Hardware prüfen.
5. Lebenszyklus fahren: `tools/geraet-lebenszyklus/` (Installation, Update, Rückfall, Rettung, Reparatur).
6. Ergebnis mit Datum und Abbild in [STAND.md](STAND.md) eintragen und diese Tabelle ergänzen.

Bau und Regeln eines Treibers: [technik/treiber.md](technik/treiber.md).
