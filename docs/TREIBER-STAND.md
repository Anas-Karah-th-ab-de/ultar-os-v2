# Treiber – geprüfter Stand

Stand 02.12.2026 · `main` nach USB-Tonkarten · KM Code Craft

**Nachtrag 05.12.2026 (Beelink, Abbild `1e1526d`):** am Gerät belegt sind der Start, NVMe mit Unterbrechungen
(MSI-X) samt Startwächter, die Type-C-Erkennung der Anzeige ohne Dock (`tc=…6:legacy`) und das Laden der
Bluetooth-Firmware (sie ist im Release-Bau). Weiter offen am Gerät: Unterbrechungen für xHCI, AHCI, HDA; der
Hänger in der Geräteerkennung (Ursache ungeklärt); Thunderbolt-Modus mit Dock; Koppeln/Verbinden über Bluetooth.
Wo die Tabellen unten älteres sagen, gilt dieser Nachtrag; Gesamtstand: `docs/STAND.md`.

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
| **virtio-gpu** (2D, neu 04.12.) | `virtio-gpu-pci` und `virtio-vga`: Bild, Auflösungen (Wunsch des Wirts zuerst), EDID, „display changed“; Abfragen statt Unterbrechungen, Bildvergleich statt Schadbereichen, ein Scanout | QEMU: `virtio-gpu.sh` (VIRTIO-GPU: ALLES OK, 04.12.), Kern-Grundprüfung mit `virtio-gpu-pci`, Desktop-Sitzung auf \`-vga virtio\` (DESKTOP: ALLES OK) – in `ci.sh` eingetragen, ganzer CI-Lauf damit noch nicht gelaufen; nie auf einem Cloud-Wirt (`integration/virtio-gpu.md`) |
| **WLAN Intel BE200** (`gen-iwl`) | Firmware, Suche, WPA2, WPA3, gemischt, 802.11n 40 MHz (300 Mbit/s), Wiederverbinden, DHCP | Gerät (01./02.12., `integration/wlan.md`) – Rest siehe 2 |
| **Intel-Anzeige (Arc 140T)** | Übernahme vom Firmware-Bild, Modus, 60–144 Hz aus den Einstellungen, Startwache | Gerät (Doku 30.11., `integration/intel-display.md`) – Rest siehe 2 |
| HDA-Ton | Wiedergabe 48 kHz Stereo, Ströme für Programme | CI-Prüfung `pcm-e2e` liegt hinter SETTINGS (02.12. noch nicht gelaufen) · Gerät: Wiedergabe am Beelink (diese Sitzung) |
| Hardware-Wachhund (Intel TCO) | startet den Rechner neu, wenn der Kern hängt | Gerät (Doku 29.11.) |
| Bluetooth über `uinput` (Tastaturen/Mäuse) | virtuelle Eingabegeräte von `ultar-btd` | CI (BTTEST-UINPUT, VMWARE-INPUT bt) – ohne echten Funk, siehe 3 |

## 2. Gebaut, aber nicht fertig

| Treiber | Was geht | Was fehlt | Beleg |
|---|---|---|---|
| WLAN BE200 | siehe 1 | VHT/HE, A-MPDU, AP-Modus; Beitritt schlägt in etwa 4 von 48 Versuchen fehl; AX201 nie | Gerät / Code |
| Intel-Anzeige | siehe 1 | HDMI, zweiter Bildschirm, Hotplug, „Projizieren“: gebaut – ein Beleg vom Gerät war nicht zu finden; Thunderbolt-Modus der Type-C-Ports: **gebaut 04.12.2026, am Gerät/Dock nicht belegt** (Host-Tests, Kern baut; Registerablauf für Display 14 teils Annahme – `docs/integration/intel-display.md` §3a); HDMI über 340 MHz, InfoFrames, Ton über HDMI/DP | Code / Doku |
| Intel-Grafik rechnen (`intel-gt`) | GuC, Render-Knoten, Vulkan/llama.cpp auf der iGPU (Doku) | GPU-Kopie für den Compositor gebaut, am Gerät ungemessen; Energiesteuerung (SLPC) aus; keine Unterbrechungen; Video-Dekodierung fehlt | CI (141 Einheitstests) / Doku `claude/PAKETBAU.md` |
| Intel NPU | Einschalten, MMU, Firmware-Start, Heartbeat, Rechenaufträge; **Schnittstelle für Programme `/dev/accel/accel0` (Linux-`ivpu`-Anfragen: Puffer, mmap, Auftrag, Warten; ein Kontext je geöffneter Datei; Recht `compute`) am Gerät belegt** (03.12., NPU von .8 über VFIO: `NPUTEST: ALLES OK`, `ACCELTEST: ALLES OK`; Auftrag mit Interrupt 0,12 ms im Mittel (vorher 1 ms mit Abfrage), Fehlzugriff eines Programms → Auftrag abgebrochen, Neustart der Firmware in 0,45 s mit erhaltenen Puffern) | **keine Inferenz**: Intels Laufzeit Level Zero läuft (ZETEST 03.12.: Treiber findet die NPU, Kontext, Puffer – sechs Schritte ok), ein Netz über Compiler-Bibliothek und OpenVINO ist nicht gelaufen (N4b); nicht direkt auf einem Gerät gestartet | CI (41 Einheitstests) / Gerät über VFIO |
| USB4/Thunderbolt | Host-Router am Gerät gelesen und konfiguriert (VFIO auf .8) | Dock/Bildschirm nie; Tunnel nur in der Simulation; Bonding, TMU, MSI-X | CI (22 Einheitstests) / Doku |
| E610 10 GbE (`gen-ixgbe`) | Erkennung, interne Schleife, MSI-X am Gerät (VFIO) | Verbindung mit Gegenstelle und Durchsatz nie | Doku |
| SD-Kartenleser (`gen-sdhci`) | Hochfahren am echten O2 Micro, Lesen; **Schreiben gebaut 03.12.** (CMD24/25 in Stücken von 128 Blöcken, Schreibschutz-Schalter, Warten auf das Ende des Programmierens) | mit eingelegter Karte nie geprüft – weder Lesen noch Schreiben | Code / Doku |
| HDA | siehe 1 | Codec-Wege echter Laptops, Kopfhörer-Erkennung; Aufnahme am Gerät nicht belegt | Code |
| USB-Netz CDC-ECM | Treiber vorhanden | in QEMU nur „TEILWEISE“ (QEMU bindet RNDIS); echter Dongle nie; AX88179/RTL8153 fehlen | CI |
| SMBus/SPD | Speicherriegel-Kennungen lesen | Sensoren fehlen | Code (QEMU laut Kopf) |
| IOMMU (VT-d) | DMA-Schutz Stufe 1 | eigene Domäne je Gerät; echte Hardware mit 2 Einheiten | Doku |
| MSI/MSI-X | Rahmen vorhanden; E610, **NPU** (am Gerät belegt 03.12.) und **xHCI** (gebaut 03.12., `gen_xhci/irq.rs`: Eingabeberichte kommen mit dem Interrupt, das schnelle Abfragen entfällt, solange er liefert; findet der Zeitgeber dreimal Berichte ohne Interrupt, gilt er als defekt und es wird wieder abgefragt) | **NVMe und AHCI (gebaut 03.12.)**: der Kern, der auf eine Antwort der Platte wartet, hält an, bis der Interrupt kommt, statt in einer Schleife zu lesen (`irqwait.rs`; erst nach 4 gesehenen Interrupts; jedes Warten hat seine Zeitgrenze und sieht nach jedem Aufwachen – spätestens beim nächsten Zeitgeber-Takt – selbst in die Warteschlange, ein verlorener Interrupt kostet also Zeit, hängt aber nicht; nach 16 Antworten in Folge ohne Interrupt, oder dauerhaft mehr als jeder dritten, wieder Schleife). NVMe: MSI-X, sonst MSI, sonst Abfragen, für Admin- und E/A-Warteschlange (Vektor 0); AHCI: MSI-X/MSI, Port-IS und HBA-IS werden nach jedem Befehl quittiert. **Schalter und Startwächter (04.12., `drivers/disk_irq.rs`)**: Datei `\ultar\disk-irq` auf der Startpartition mit `nvme=<Wort>` und `ahci=<Wort>` – `auto` (Vorgabe: der Kern schreibt vor dem Start `trying` und nach dem Einhängen der Dateisysteme wieder `auto`; bleibt `trying` stehen, schreibt der nächste Start `failed` und fragt ab, bis jemand `auto` setzt), `on`, `off`; Konsole `platten irq` (Bericht: Unterbrechungen, Antworten ohne Unterbrechung) und `platten irq nvme=auto|on|off`; Startoptionen `ultar.nvme_irq=on|off`, `ultar.ahci_irq=on|off` für einen Start. Ohne schreibbare Datei (kein Ordner `\ultar`) gibt es keinen Wächter, die Unterbrechungen bleiben an. Achtung: auch ein aus anderem Grund nicht beendeter Start (Strom weg vor dem Einhängen) hinterlässt `trying` und schaltet beide Treiber auf Abfragen. Der wartende Faden gibt den Kern dabei nicht für andere Fäden frei – das bleibt dem Umbau der Dateischicht. **HDA (gebaut 03.12.)**: jeder fertige Ringteil eines laufenden Stroms meldet sich und weckt wartende Programme. xHCI, NVMe, AHCI, HDA: nicht am Gerät geprüft; NVMe/AHCI in QEMU geprüft 04.12. (q35, KVM 4 Kerne und TCG 2 Kerne: `[nvme] MSI-X vector …`, `[ahci] MSI vector …`, 300 MiB schreiben/zurücklesen, je 5 Starts, Schalter `off`, Wächter `trying`→`failed`, Kern-Gate auf virtio/NVMe/AHCI) | Code / CI |
| **USB-Tonkarten** (`uac`, Audio-Klasse 1.0, neu 02.12.) | Wiedergabe und Aufnahme, 16 Bit, Mono/Stereo, Umrechnung auf 48 kHz; Knoten `/dev/ultar/pcm-usb<N>`; Tonserver listet die Karten, Lautstärke und Stumm je Karte | Aufnahme und echte Karten (Headset, Kamera-Mikrofon) am Gerät nie gelaufen – QEMU hat kein USB-Mikrofon; Audio-Klasse 2.0 wird nicht gebunden; Mikrofon getrennt von der Ausgabe wählen | CI-Prüfung `usb-ton-e2e` (QEMU, 440 Hz ohne Lücken, 02.12. auf .8 grün) / 12 Einheitstests |
| NVIDIA (Quadro RTX 4000) | nur Erkennung und Vorprüfung, schreibt kein NVIDIA-Register | Start der Karte (GSP-Firmware), Modus, Rechnen | Code |

## 3. Fehlt ganz

| Was | Folge |
|---|---|
| **Bluetooth (BE200)** | Firmware-Laden gebaut 03.12.; laut Inhaber (03.12.) funktioniert die Gerätesuche am Testrechner. Koppeln/Verbinden am Gerät noch nicht belegt |
| Touch/Touchpad über I2C (HID over I2C) | Laptops mit I2C-Touchpad nicht bedienbar |
| ACPI-AML, EC | Akku, Deckel, Helligkeits-/Lautstärketasten, Thermik, Lüfter |
| Energie (C-Zustände, Schlafen S3/s2idle, RAPL) | kein Stromsparen, kein Ruhezustand |
| TPM 2.0 | Verschlüsselung nur mit Passwort, keine Messung beim Start |
| USB-Netz-Vendor-Treiber (AX88179, RTL8153) | viele USB-C-Netz-Dongles gehen nicht |
| Mobilfunk/Handy-Hardware auf dem Ultar-Kern | A30 nie gestartet (ARM64 nur gebaut) |

## Freigabe Beelink – was dafür an Hardware noch fehlt

Der ThinkPad ist auf Wunsch des Inhabers (02.12.) **ganz zurückgestellt**: Touchpad über I2C, ACPI-AML/Akku, AX201,
I219, NVIDIA zählen nicht für die Freigabe.

| # | Was | Stand | Braucht |
|---|---|---|---|
| B1 | USB-Tonkarten am Gerät | **erledigt 02.12. (server3)**: Headset 1038:12e5 spielt (hörbar bestätigt) und nimmt auf (48 kHz), C920 (32 kHz) und 1d6b:a4a7 (16 kHz) nehmen auf, 0 Fehler in je ~2000 Übertragungen; reine Mikrofone heißen `mic-usb<N>` und stehen nicht mehr als Ausgabe zur Wahl; `audio.outputs`/`set_output` über den Bus (`tontest`) | – |
| B2 | Lautstärke und Stumm der eingebauten Karte und der USB-Karte | **erledigt 02.12. (server3)**: `audio.state present=true`, `set_volume` 30/80 und `set_mute` je Karte über den Bus bestätigt (`tontest`: ALLES OK, 2 Ausgaben). Nicht gemessen: ob die Dämpfung hörbar stimmt | Hörprobe |
| B3 | Bluetooth-Firmware laden (BE200) | **gebaut 03.12.; Gerätesuche am Gerät laut Inhaber in Ordnung (03.12.)**: `ultar-btd` liest die Version des Controllers, sendet das signierte Abbild in Stücken (RSA oder ECDSA, ein- oder zweistufig), startet es und sendet die Gerätekonfiguration (`intel.rs`, 5 Tests gegen einen nachgebauten Urlader); der Kern schickt die Stücke über den Bulk-Endpunkt und nimmt Ereignisse des Urladers auch von dort (`gen_xhci/bt.rs`). Dateien: `/lib/firmware/intel/ibt-<cnvi>-<cnvr>.sfi` und `.ddc` (entpackt; seit 04.12. legt `tools/vm/bt-firmware.sh` sie beim Bau des Systemabbilds dort ab – aufgerufen von `tools/vm/make-vmware.sh`, Quelle `FIRMWARE_DIR`, Standard `/lib/firmware` des Baurechners mit `linux-firmware`; fehlt die Quelle, warnt der Bau, mit `BT_FIRMWARE=1` bricht er ab. Trockenlauf gegen ein Testverzeichnis: 113 Dateien, 41 MiB; ein Abbild-Bau damit ist noch nicht gelaufen) | Kaltstart am Gerät; ob der Dateiname für den BE200 stimmt (erwartet `ibt-0291-0291`), zeigt die Meldung des Dienstes |
| B4 | WLAN: Beitritt schlägt in etwa 4 von 48 Versuchen fehl | **geändert 03.12., am Gerät nicht nachgemessen.** Die Fehlschläge entstehen im Dienst, bevor der Kern einen Versuch beginnt. Dort gab es drei Stellen, die sofort aufgaben: die Suche gleich nach dem Trennen schlägt fehl, eine einzelne Suche sieht den Zugangspunkt nicht, der Treiber lehnt den Verbindungsbefehl ab. In allen dreien sucht der Dienst jetzt nach 0,4 s einmal neu, bevor er antwortet (`ultar-netd` `wifi/join.rs`, `scan_again_or`). Ob das die 4 von 48 sind, zeigt nur der Lauf am Gerät | Gerät: Test `t16` wiederholen |
| B5 | Belege: HDMI, zweiter Bildschirm, Hotplug | gebaut, kein Beleg | Gerät + zweiter Bildschirm |
| B6 | Belege: NVMe-Schreiben, SD mit Karte (SD-Schreiben fehlt), 10 GbE mit Gegenstelle | **NVMe-Schreiben belegt 02.12. (server3):** 3 Dateien mit zusammen 491 MB nach `/data/ultar/models` geschrieben, jede mit gleicher Prüfsumme zurückgelesen, nach einem Neustart erneut gleich. Grenze dabei gefunden: eine Datei, die geschrieben wird, liegt bis zum Schließen ganz im Speicher – höchstens 256 MiB je Datei (vorher 64 MiB; `syscall.rs`, `max_file_bytes`); stückweises Schreiben beliebig großer Dateien fehlt. SD und 10 GbE: weiter offen | SD-Karte, Kabel/Gegenstelle |
| B7 | Unterbrechungen statt Abfragen (NVMe, xHCI, AHCI, HDA) | **alle vier gebaut 03.12.** (siehe MSI/MSI-X oben), NPU erledigt; **NVMe/AHCI 04.12. in QEMU belegt**, mit Schalter und Startwächter `\ultar\disk-irq`. Am Gerät steht der Beleg für xHCI, NVMe, AHCI, HDA aus (dort blieb ein Kern mit den neuen Unterbrechungen zeitweise in der Geräteerkennung stehen, Ursache offen) | Gerät |
| B8 | Mikrofon getrennt von der Ausgabe wählen (Kamera-Mikrofon mit Lautsprecher der eingebauten Karte) | **gebaut 03.12.**: `audio.inputs` und `audio.set_input` über den Bus; ohne Wahl nimmt der Tonserver ein reines Mikrofon (`mic-usb<N>`), wenn eines steckt, sonst die Karte, die spielt (`ultar-audiod` `inputs.rs`, `SplitDevice`; 2 Tests). Die Wahl wird nicht über einen Neustart gemerkt; in den Einstellungen gibt es noch keine Auswahl | Gerät (Kamera + Lautsprecher) |
| B9 | Xe-Kopie für den Compositor messen; NPU-Inferenz; USB4 mit Dock (Thunderbolt-Modus der Anzeige) | **Grafikkern startet seit 02.12. auch direkt auf dem Beelink** (vorher nur über VFIO): `GuC 70.53.0 running with command buffers`, `/dev/dri/renderD128`, in fünf Starts nacheinander gesehen. Ursache des Fehlschlags („production key check failed“): die Attributbits der GGTT-Einträge kamen vom Bild der Firmware, das direkt auf dem Gerät im gestohlenen Speicher liegt (Bit 1, „Gerätespeicher“) – der Lader des GuC las das Firmware-Abbild dort statt aus unseren Seiten (`gt_mem.rs`, `ram_attrs`). **Rechnen direkt auf dem Gerät gemessen 03.12.** (`llama-bench` aus dem Paket `llama`, Vulkan, Qwen3.6-35B-A3B Q4_K_XL ganz auf der Grafikeinheit, Pakete und Modell von der Ubuntu-Platte des Geräts): Einlesen 64 Token 92,2 Token/s, 512 Token 204,1 Token/s, Erzeugen 17,3 Token/s (je 2 Läufe). Das ist beim Einlesen rund 20 % unter dem Lauf über VFIO vom 25.11. (114,6 / 257,8 / 18,7); Ursache nicht untersucht. Offen: ob das Bild mit laufendem Grafikkern stimmt, ist am Gerät nicht angesehen (die Kamera zeigt nicht auf den Bildschirm); „GGTT read-back failed once“ tritt bei jedem Start mehrfach auf; Kopie für den Compositor messen; NPU; USB4 | Gerät, Dock |
| B13 | Ubuntu-Platte (LVM) unter Ultar sehen | **gebaut und am Gerät belegt 03.12. (server3):** der Kern liest das Etikett des LVM-Datenträgers und die Beschreibung der Volume-Gruppe (`drivers/kernel/lvm`, 6 Tests) und hängt jedes Volume mit ext4 **nur lesend** unter `/media/<gruppe>-<volume>` ein – auch eines in mehreren Stücken (`lvm.rs`, `Runs`). Am Gerät: `ubuntu-vg-ubuntu-lv` (643 540 MiB in 2 Stücken) und `ubuntu-vg-driverlab` (307 200 MiB); von dort wurden Pakete und ein 21-GB-Modell gelesen. Nicht abgebildet: Spiegel, RAID, Thin, mehrere Platten; geschrieben wird nie | – |
| B12 | DMA-Schutz: reservierte Bereiche der Firmware (RMRR der DMAR-Tabelle) | **gebaut 02.12.** – sie bleiben 1:1 erreichbar, wie es die VT-d-Spezifikation verlangt (`iommu.rs`, `reserved_regions`). Der Beelink nennt keine; dort ohne Wirkung, am Gerät ohne Fehler gestartet | – |
| B11 | USB-Maus träge, Klicks gehen verloren (Logitech-Empfänger 046d:c52b, direkt und am Dock) | **behoben 02.12., am Gerät gemessen und vom Inhaber bestätigt.** Ursache: Anforderung über 64 Byte statt über ein Paket des Endpunkts – der Bericht füllt sein 8-Byte-Paket, also kamen 8 Berichte auf einmal alle 64 ms und nur der erste wurde gelesen (`gen_xhci/pointer.rs`). Messung: vorher rund 15 Berichte/s (Abstand 58–70 ms), nachher 742 Berichte in 10 s. Dazu: Kern 0 fragt Eingabegeräte alle 250 µs ab, solange sie benutzt werden, und weckt schlafende Kerne sofort (`input::hot`, `apic::tick`). Gleiche Fehlerklasse in den anderen USB-Treibern am Quelltext geprüft: Tastatur, Bluetooth-Ereignisse, CDC-ECM lesen je ein Paket; Bulk und isochron sind nicht betroffen. Offen: Messung mit der Maus am Dock | Gerät |
| B10 | Dock am Beelink (Dell D3100: VIA-Hubs + 2× DisplayLink DL-3x00 17e9:436e, per USB) | **Tastatur: behoben 02.12.** (Hub-Abfrage, `gen_xhci/hub.rs`). **Bildschirme: Treiber `dl3` in `main` seit 02.12.** – Sitzung, HDCP 2.2, versiegelter Kanal, EDID, Modus 1920×1080@60, Testbild auf beiden Bildschirmen am Gerät gesehen (Inhaber, USB-Kamera). **Am Gerät gesehen 02.12. (USB-Kamera): beide Dock-Bildschirme zeigen den Sperrbildschirm von Ultar** – ohne eigenen Bildschirm am Rechner werden sie seine Anzeige (`/dev/fb0`, Bildspeicher im RAM), gesendet werden nur geänderte Streifen; beide zeigten dasselbe Bild. **Gebaut 03.12., am Gerät noch nicht geprüft:** jeder Dock-Bildschirm ist ein eigener Bildschirm mit eigenem Bildspeicher (`/dev/fb2`, `/dev/fb3`; ohne eigenen Bildschirm am Rechner ist der erste Dock-Bildschirm `/dev/fb0`) – Einstellungen und Super+P sehen sie als Bildschirm 2 und 3 (`dl3/mirror.rs`). Offen: Bedienung/Bildrate messen, Name aus dem EDID in den Einstellungen, Modi aus dem EDID, Abziehen/Einstecken, Schlafen; Ton (Audio-Klasse 2.0) und Netz (CDC-NCM) des Docks. **Vor Auslieferung klären:** `drivers/kernel/dl3` ist GPL-2.0 (Protokoll und Codec nach dem Vino-Treiber), Patentansprüche von Synaptics. Einzelheiten: `claude/DISPLAYLINK-DL3.md` | Gerät |

## Was daraus folgt

Für **VMs** (QEMU, VMware-artig) ist der Treibersatz abgeschlossen. Am **Beelink** laufen Anzeige, WLAN, USB,
Kamera, Ton (HDA) und der Wachhund; es fehlen dort Bluetooth, der Gerätetest der USB-Tonkarten und die Belege für zweiten
Bildschirm/HDMI, NVMe-Schreiben und 10 GbE mit Gegenstelle. Der **ThinkPad** ist zurückgestellt (nie gestartet; bräuchte Touchpad über I2C, ACPI-AML und Energie).
