# Bluetooth Intel – Transport, Firmware und Stack

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 05.12.2026 · geprüft gegen `main` 4eee87dd · Beleg: Gerät (05.12.2026: Firmware geladen, `hci0` offen, eine Kopplung im Dienstprotokoll; Tastatur/Maus am Gerät unbelegt)

## Zweck

Beschreibt den Weg eines USB-Bluetooth-Controllers (am Beelink: Intel BE200, `8087:0036`) vom Kern bis zum
Dienst: den HCI-Transport im xHCI-Treiber, das Laden der Intel-Firmware und den Stack in `ultar-btd`.
Intel-Controller starten im **Bootloader** ohne Funk und brauchen zuerst ihre Firmware.

## Aufbau

| Teil | Wo | Inhalt |
|---|---|---|
| HCI-Transport | `kernel/ultar-kern/src/drivers/gen_xhci/bt.rs`, Knoten `svcdev/hci.rs` | jede Schnittstelle der Klasse `E0/01/01` wird gebunden und als roher HCI-Knoten `/dev/ultar/hciN` angeboten: Befehle als Klassenanfrage auf Endpunkt 0, Ereignisse vom Interrupt-IN-, ACL vom Bulk-IN/OUT-Endpunkt; Pakete mit H4-Typ-Oktett (`0x04` Ereignis, `0x02` ACL). SCO (isochron, Schnittstelle 1) wird nicht angeboten |
| Erkennung im Kern | `bt.rs` (`intel_version`, `parse_version`) | HCI „Intel Read Version“ (TLV, 0xFC05 mit Parameter 0xFF) auf EP0, Command-Complete lesen, TLVs auswerten (CNVI/CNVR_TOP, CNVI_BT-Variante, Image-Typ), Firmware-Name `intel/ibt-<cnvi>-<cnvr>.sfi` bilden |
| Firmware laden | `system/services/ultar-btd/src/intel.rs` | Version lesen, signiertes Abbild in Stücken senden („Intel Secure Send“ 0xFC09), „Intel Reset“ 0xFC01 startet es, danach die Gerätekonfiguration `.ddc` (0xFC8B). Ablauf nach der Beschreibung im Linux-Treiber `btintel` |
| Firmware im Abbild | `tools/vm/bt-firmware.sh`, `tools/vm/make-vmware.sh` (`BT_FIRMWARE`, `BT_FIRMWARE_GLOB`) | kopiert `intel/ibt-*.sfi` und `.ddc` aus einem linux-firmware-Baum unverändert nach `/lib/firmware/intel/` |
| Stack | `system/services/ultar-btd/src/stack/` | HCI, L2CAP, SMP, ATT, HID – LE und klassisch (`hci.rs`, `l2cap.rs`, `smp.rs`, `att.rs`, `hid.rs`, `link.rs`, `bonds.rs`, `crypto.rs`) |
| Dienst | `ultar-btd` (`runner.rs`, `service.rs`) | Hauptschleife, Bus-Vertrag, virtuelle Eingabegeräte über `uinput` |

### Secure-Send-Ablauf (nach `btintel`)

CSS-Version bei Offset 8 (RSA 0x00010000 / Hybrid 0x00069700); je nach Variante RSA-, ECDSA- oder Hybrid-Kopf
senden (Secure-Send-Typen 0x00 Kopf, 0x03 öffentlicher Schlüssel, 0x02 Signatur, 0x04/0x05 LMS), dann die Nutzlast
(HCI-Befehle, 4-Byte-ausgerichtet) als Typ-0x01-Fragmente; Nutzlast-Offset 644 (RSA) / 964 (RSA+ECDSA) / 2116
(Hybrid). Danach „Intel Reset“ mit dem Boot-Parameter aus `Write Boot Params` (0xFC0E) im `.sfi`. Nach dem Reset
meldet sich das USB-Gerät neu an.

## Verhalten und Grenzen

* Der Lade-Name hängt vom Modus ab: nur im Bootloader-Modus meldet die Version die Werte für den Dateinamen (am
  Beelink `ibt-0040-0041.sfi`); im operativen Modus meldet sie den Bau der laufenden Firmware (dort 0291).
  QEMUs `usb-host` setzt den Controller nicht kalt zurück – die Firmware im RAM bleibt („operativ“).
* Der Transport hat keine Unterbrechung: der Ereignis-Endpunkt wird je USB-Paket gelesen (wie Linux `btusb`),
  mehrere Übertragungen sind zugleich eingereiht, der Treiber wird alle paar Millisekunden gepumpt.
* **Kein Ton über Bluetooth:** im Stack gibt es kein SDP, A2DP, AVRCP, HFP und kein SCO. Kopfhörer mit BR/EDR und
  LE werden nicht über LE gekoppelt; der Desktop zeigt „kein Ton“.
* `ultar-btd` fragt in einer Schleife ab: die Hauptschleife wartet höchstens 50 ms auf ein Paket
  (`runner.rs`, `Duration::from_millis(50)`). Am Gerät gemessen (05.12.2026): rund 125 Weckungen je Sekunde im
  Leerlauf; warum es mehr als die 20 je Sekunde der Schleife sind, ist ungeprüft.

## Prüfung

* Linux: Unit-Tests des Stacks und `ultar-btd/tests/` (`classic.rs`, `headset.rs`, `sim.rs`, `scan.rs`,
  `process.rs`, `live.rs`), `intel_tests.rs`.
* QEMU, ohne echten Funk: `tools/kern-test/bt-e2e.sh` und der Lauf `bt` von `tools/vm/vmware-input-e2e.sh` mit dem
  nachgestellten USB-Controller `tools/kern-test/bt-usb.py` (BTTEST-UINPUT).
* Gerät: Erkennung am echten BE200 über USB-Durchreichung („Variante 0x1c, Modus operativ“, 28.11.2026);
  Firmware-Ladung gebaut 03.12.2026, Gerätesuche laut Inhaber in Ordnung (03.12.); 05.12.2026: Firmware
  „bereits geladen (operativ)“, `hci0`, eine Kopplung im Dienstprotokoll (`btd.paired`, laut Inhaber ein Headset
  über LE). Eine gekoppelte Tastatur oder Maus am Gerät ist nicht belegt.

## Offen

* siehe OFFEN-PLAN 4.2a – Tastatur/Maus am Gerät koppeln, benutzen, Wiederverbinden nach Neustart.
* siehe OFFEN-PLAN 4.2b – Weckungen von `ultar-btd` im Leerlauf (Warten ohne Zeitgrenze).
* siehe OFFEN-PLAN 4.2c – Ton über Bluetooth, zurückgestellt (Abschnitt D).
