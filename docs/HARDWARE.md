# Hardware und Treiber

Stand: 26.12.2026 · Grundlage: `main` bca20d3b8 und PR #238 · Für: Kunden, Tester, Treiberentwickler

**Freigegeben ist nur das Referenzgerät Beelink GTi15 Ultra** (Intel Core Ultra 9 285H, intern „G1“). Andere PCs können starten,
sind aber nicht geprüft.

## Voraussetzungen

| Punkt | Anforderung |
|---|---|
| Prozessor | x86-64 mit NX, 64-Bit-UEFI |
| DMA-Schutz | Intel VT-d oder AMD-Vi; ohne ihn bleiben DMA-Geräte auf echter Hardware gesperrt |
| TPM 2.0 | empfohlen; ohne TPM schützt eine Passphrase die Daten |
| Speicher und Platte | Mindestwert nicht festgelegt. Kleinste geprüfte Umgebung: 1 GiB RAM und 2 GiB Platte für die Installation, 3 GiB RAM für alle System-Apps. Android-Programme brauchen 4 GiB RAM |
| Installationsstick | ab 8 GB |

## Treiber

„Prozess“ heißt: außerhalb des Kerns. „Schalter“ heißt: gebaut, aber ab Werk nicht aktiv. „Prüfgerät“ ist das selbst gebaute
[Prüfgerät](#selbst-gebautes-prüfgerät), kein Gerät aus dem Handel.

| Gerät | Ab Werk | Höchster Beleg | Was fehlt |
|---|---|---|---|
| Intel E610 (10 GbE) | Prozess | Gerät, auch Absturz und Neustart | Durchsatz bei 10 Gbit/s ohne Messwert |
| Intel BE200 WLAN | Kern; Prozess mit Schalter | Gerät: 2,4 GHz mit 72 Mbit/s, WPA2 und WPA3, 48 von 48 Beitritten, Stromsparen, eigenes WLAN mit Internet für einen Gast (25.12.2026, Gegenstelle: Prüfgerät); 5 GHz mit WPA2 (18.12.2026) | 5 GHz und 802.11ac mit dem heutigen Stand, WPA3 im Prozess, 802.11ax/be, Wechsel zwischen zwei Zugangspunkten. **Am 25.12.2026 rot:** Startete der Zugangspunkt still neu, kam 65 s lang nichts durch (N-165; behoben, nicht wiederholt). Eigenes WLAN, Wechsel, Stromsparen und Länderregeln sind ab Werk aus |
| Intel BE200 Bluetooth | Dienst `ultar-btd` | Gerät: Tastatur und Maus koppeln, tippen, zeigen, trennen und verbinden (25.12.2026, Prüfgerät); nach einem Neustart und unter wechselnder Adresse in QEMU mit der echten Karte (25.12.2026) | eine Tastatur aus dem Handel; Ausschalten (N-156) ist behoben, am Gerät aber offen; Ton kommt nach 1.0 |
| USB (xHCI) | Kern; Prozess mit Schalter | Gerät, Dauerlauf 2 h | Unterbrechung statt Abfrage: 40 Minuten am Gerät ohne Einfrieren (25.12.2026), ab Werk aus, bis ein zweiter Lauf gut ist |
| Ton Intel HDA | Kern; Prozess mit Schalter | Gerät (meldet sich selbst, statt abgefragt zu werden, 25.12.2026) | Wiedergabe über den Prozess; hören, was das Mikrofon aufnimmt |
| Älterer Ton (AC'97) | Kern; Prozess mit Schalter | QEMU, Wiedergabe und Aufnahme | echte Karte |
| USB-Ton, Kamera (UVC) | Kern; Prozess mit Schalter | Gerät: Logitech C920 (21.12.2026); Kamera-App mit Foto, Video und Ton, Codes, Kamera ohne MJPEG, Headset mit Mikrofon (25.12.2026, Prüfgerät) | eine USB-Tonkarte je Prozess. **Rot:** Das eingebaute Mikrofon des Referenzgeräts liefert nur Stille, auch mit aufgehobener Stummschaltung (26.12.2026, OFFEN-PLAN 4.1a). Musik, die ins Headset umzog, war dort zum größten Teil still (25.12.2026, N-166); mit der Behebung nicht mehr (26.12.2026) |
| NVMe | Kern (Startplatte) | Gerät | Prozess als Vorgabe |
| Intel-Anzeige (Arc 140T) | Kern | Gerät, ein Bildschirm | andere Auflösung, zweiter Bildschirm (beides vermutlich noch nicht möglich, siehe Treiber), HDMI, 4K60; Ton über HDMI/DisplayPort und Notebook-Bildschirm (gebaut, ab Werk aus) |
| Intel-Grafik rechnen | Kern | Gerät (Sprachmodell: 23,5 Token je Sekunde schreiben, 24.12.2026; 296 einlesen, 25.12.2026) | Neustart nach Absturz |
| Helligkeit, Farbprofile und Nachtlicht externer Bildschirme | Dienst `ultar-displayd` | Gerät: Helligkeit und Nachtlicht an einem Monitor (25.12.2026); Farbprofile in QEMU (25.12.2026) | weitere Monitore |
| Intel NPU | Kern; Prozess mit Schalter | Gerät (14.12.2026) | ganzer Dienst; dafür muss der Inhaber Laufzeit und Sprachmodell unterschreiben |
| VT-d | Kern | Gerät (25.12.2026: 31 Bereiche, kein Verstoß) | – |
| AMD-Vi | Kern | QEMU | Gerät |
| Intel e1000/e1000e, igb, vmxnet3, RTL8139 | Prozess, wo der Kern abschottet | QEMU | echte Karten |
| Realtek RTL8168/8111 | Kern | nur Rechner-Tests | echte Karte |
| SATA (AHCI), IDE, SD-Karte | Kern; Prozess mit Schalter | QEMU | echte Geräte |
| Steckkarten im Betrieb wechseln (PCIe-Hotplug) | Kern | QEMU | echtes Gerät |
| USB4/Thunderbolt | Kern; Prozess mit Schalter | Router am Gerät gelesen; Freigabe nach einem Ja in QEMU (25.12.2026) | Dock, Tunnel |
| Grafik in virtuellen Maschinen (virtio-gpu) | Kern; Prozess mit Schalter | QEMU, auch mit zweitem Bildschirm (25.12.2026) | – |
| NVIDIA, Fingerabdruck | – | – | nicht unterstützt; NVIDIA nur Erkennung |

## Nicht unterstützt

Bereitschaft und Ruhezustand, Akku und Thermik, Touchpad über I2C, Bluetooth-Ton, NVIDIA-Grafik, HDMI mit 4K60
(dafür DisplayPort nehmen), Fingerabdruck, Realtek 2,5/5 GbE. IPv6 ist gebaut, aber ausgeschaltet. VPN, Drucken und USB4-Docks sind am Gerät unbelegt.
Ein Start ohne Bildschirm geht in QEMU; am Gerät ist er offen (OFFEN-PLAN 3.26).

## Selbst gebautes Prüfgerät

Was beim Prüfen fehlt, bildet ein Mikrocontroller nach: ein ESP32-S3 mit eigener Firmware (`tools/bios-fern/pruefgeraet`). **Er ist kein Gerät von der
Stange.** Ein Beleg mit ihm zeigt, dass Treiber, Dienst und App mit einem Gerät arbeiten, das sich an die Norm hält. Er zeigt nicht, wie sich eine
bestimmte Kamera, Tastatur oder ein bestimmter Router verhält; das bleibt offen, bis ein solches Gerät geprüft ist.

| Bildet nach | Belegt damit | Grenze |
|---|---|---|
| USB-Tastatur und -Maus | Firmware-Menü und System am Referenzgerät bedient (Gerät, seit 19.12.2026) | US-Belegung |
| USB-Kamera mit Mikrofon: MJPEG 640 × 480 oder nur unkomprimiert (YUY2, 320 × 240) | Bild, Foto mit Zoom und Selbstauslöser, Video mit Ton, Codes, Koppeln über den Code eines zweiten Geräts (Gerät, 25.12.2026) | je eine feste Bildgröße |
| USB-Headset | Musik, Sprachausgabe und Mikrofon, auch nach dem Abziehen und Anstecken mitten in der Musik; dabei fand es die Aussetzer nach dem Umzug (N-166) (Gerät, 25.12.2026) | misst Pegel und Tonhöhe, beurteilt keinen Klang |
| Bluetooth-Tastatur mit Maus (LE) | koppeln, tippen, zeigen, trennen und verbinden (Gerät, 25.12.2026); nach einem Neustart und unter wechselnden Adressen von selbst wiederkommen (QEMU mit der echten Karte BE200, 25.12.2026) | kein klassisches Bluetooth |
| WLAN-Zugangspunkt und WLAN-Gast (2,4 GHz, 802.11n, WPA2 und WPA3) | als Zugangspunkt: 48 Beitritte hintereinander, Wiederfinden auf einem anderen Kanal, eine Verbindung von außen, Regeln je Netz; als Gast im eigenen WLAN des Geräts: Anmeldung mit WPA3 und eine Seite aus dem Internet (Gerät, 25.12.2026) | kein 5 GHz, kein 802.11ac, nicht zwei Zugangspunkte zugleich; sein Netz führt nicht ins Internet |

Befehle und Abläufe: [technik/start-und-update.md](technik/start-und-update.md#prüfen).

## Ein neues Gerät aufnehmen

1. Geräteliste unter Linux sichern: `lspci -nnk`, `lsusb`, `dmidecode`.
2. Kennungen mit `drivers/manifests/` vergleichen; fehlende Treiber als offene Punkte eintragen.
3. Installationsmedium starten und „Ultar OS testen“ wählen – das ändert nichts auf der Platte.
4. Im System Einstellungen › Treiber und Hardware prüfen.
5. Lebenszyklus fahren: `tools/geraet-lebenszyklus/` (Installation, Update, Rückfall, Rettung, Reparatur).
6. Ergebnis mit Datum und Abbild in [STAND.md](STAND.md) eintragen und diese Tabelle ergänzen.

Bau und Regeln eines Treibers: [technik/treiber.md](technik/treiber.md).
