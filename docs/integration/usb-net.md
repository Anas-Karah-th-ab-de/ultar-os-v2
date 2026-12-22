# USB-Netzwerk (RNDIS, CDC-ECM, CDC-NCM)

Stand: 21.12.2026 (CDC-NCM und AX88179-Logik, Zweig `offen/fn4-treiber`, Linux; RNDIS-Steuerschnittstelle auch E0/01/03 und EF/04/01, Zweig `offen/hw13-geraet-teil2`) / 05.12.2026 · geprüft gegen `main` 93c369e (NCM) bzw. 4eee87dd · Beleg: Linux (NCM-Bündel, AX88179-Köpfe: `drivers/kernel/usbnetz`); QEMU (RNDIS: `tools/kern-test/usb-net-e2e.sh`); CDC-ECM nur gebaut

## Zweck

Ein Ultar-Gerät per USB-C ans Netz bringen – Handy-USB-Tethering (RNDIS) und USB-C-zu-Ethernet-Dongles
(CDC-ECM) – und darüber per SSH mit dem Gerät arbeiten (`docs/integration/ssh.md`).

## Aufbau

Code: `kernel/ultar-kern/src/drivers/gen_xhci/{rndis,cdc_ecm,net_common}.rs`.

- `net_common.rs`: gemeinsamer Unterbau beider Treiber – dauerhaft armierte Bulk-IN-Übertragungen (`InEp`, je
  eine DMA-Seite pro Übertragung) und die 8/16/32-Bit-Zugriffe auf DMA-Puffer.
- `rndis.rs`: Remote NDIS (Steuerung als eingekapselte Befehle auf EP0, Ethernet-Rahmen mit 44-Byte-RNDIS-Kopf
  über Bulk-IN/OUT). Der Weg für Android-USB-Tethering und QEMUs `usb-net`.
- `cdc_ecm.rs`: Ethernet Networking Control Model (Steuer-Schnittstelle CDC/0x06, rohe Ethernet-Rahmen über die
  Bulk-Endpunkte der Daten-Schnittstelle). Wählt per `SET_INTERFACE` die Daten-Alternative, MAC aus dem
  „Ethernet Networking Functional Descriptor“ (iMACAddress-Zeichenkette), Linkzustand/Geschwindigkeit aus
  Interrupt-Meldungen (`NETWORK_CONNECTION`/`SPEED_CHANGE`).
- Konfigurationswahl in `gen_xhci.rs`: pro Gerät werden bis zu zwei Konfigurationen gelesen; gewählt wird zuerst
  eine RNDIS-Konfiguration, sonst eine ECM-Konfiguration (0x02/0x06), sonst die erste – wie Linux, wenn ein Gerät
  (QEMU `usb-net`) beide anbietet. RNDIS-Steuerschnittstelle (`rndis::is_ctrl_iface`): 0x02/0x02/0xFF (Microsoft,
  QEMU), 0xE0/0x01/0x03 („Wireless“, Android-Tethering) und 0xEF/0x04/0x01 (Misc) – dieselben drei wie
  `ultar-usbtreiber` (`ecm.rs`). Bis 21.12.2026 kannte der Kern nur die erste: das Motorola moto g86 5G
  (`22b8:2e25`, IF0 E0/01/03 „RNDIS Communications Control“, IF1 0A/00/00, IF2 FF/42/01 ADB) hing am G1 hinter
  dem Hub ohne Netzkarte (Kernprotokoll nur „Port 4.1: 22b8:2e25“); Ubuntu bindet es als `rndis_host`.
- Abziehen: `rndis::remove`/`cdc_ecm::remove` nehmen die Netzkarte aus `NET` (ein Platzhalter `NetGone` hält den
  Listenplatz, `driver::remove_net`) und geben die DMA-Seiten frei. Die abgezogene Karte gibt ihre Adresse ab
  (`dhcp::tick`), damit die Standardroute auf eine vorhandene Karte wechselt. Ein erneutes Anstecken bindet eine
  neue Karte (`usb1`, `usb2`, …).

## Verhalten und Grenzen

| Teil | Stand |
|---|---|
| RNDIS: Binden, Steuerung, Senden, Empfang | QEMU: `usb0: RNDIS`, DHCP-Lease 10.0.2.15, DNS-Antwort, TCP zum Wirt, statische Adresse, erneutes DHCP – `NETTEST: ALLES OK` |
| Abziehen / Anstecken | QEMU: `device_del` → „usb0: entfernt“, `device_add` → `usb1: RNDIS`, Lease und Standardroute auf `usb1`, zweites `NETTEST: ALLES OK` |
| CDC-ECM im Treiberprozess | 17.12.2026, QEMU/TCG lokal: `ultar-usbtreiber` wählt an QEMUs `usb-net` die ECM-Konfiguration und trägt die Rahmen über die Rahmenbrücke – `tools/kern-test/usb-treiber.sh`, dreimal `NETTEST: ALLES OK` (`usb-treiber.md`); ebenso RNDIS im Prozess (zweimal grün); das belegt den Prozess, nicht `cdc_ecm.rs` im Kern |
| CDC-ECM | gebaut (Bind, Daten-Alternative, MAC-Zeichenkette, Interrupt-Meldungen); in QEMU nicht prüfbar, weil QEMUs `usb-net` zuerst die RNDIS-Konfiguration anbietet – unbelegt, braucht einen echten ECM-Dongle |

* RNDIS-`SET` (Paketfilter): nach RNDIS zählt `InformationBufferOffset` ab der RequestID (+8); der Kopf ist
  28 Byte lang (mit `DeviceVcHandle`), der Filter steht bei Byte 28, der Befehl ist 32 Byte lang. Mit einem
  kürzeren Befehl weist QEMU ihn ab, `rndis_state` bleibt `INITIALIZED`, und jeder Rahmen vom Wirt wird verworfen
  („Slirp: Failed to send packet“).
* Abzieh-Erkennung im Leerlauf: die Kern-Konsole bemerkt Ein- und Abstecken erst beim nächsten Abfragen des Netzes
  (z. B. einem Befehl); mit laufenden Diensten wird regelmäßig abgefragt.
* CDC-NCM (Unterklasse 0x0D, seit 21.12.2026): gleicher Aufbau wie ECM, die Rahmen liegen in Bündeln NTB16. Die
  reine Logik steht in `drivers/kernel/usbnetz` (`ultar_usbnetz::ncm`: Bündel lesen – Kopf `NCMH`, Tabellen `NCM0`,
  jede Länge und jeder Versatz gegen das Bündel geprüft, Schleifen und mehr als 8 Tabellen/64 Rahmen abgewiesen –,
  Bündel mit einem Rahmen bauen, `GET_NTB_PARAMETERS` lesen). Beim Anbinden setzt der Treiber die Größe der
  Empfangsbündel mit `SET_NTB_INPUT_SIZE` auf eine Übertragung (Kern 4096, Prozess 2048 Byte), solange die
  Daten-Schnittstelle noch auf Alternative 0 steht; ein Gerät ohne NTB16 oder mit Bündeln unter 2048 Byte wird nicht
  gebunden. Gebunden im Kern (`cdc_ecm.rs`, Treibername `usb-ncm`, verworfene Bündel beim Abziehen im Protokoll) und
  im USB-Treiberprozess (`ultar-usbtreiber` `ecm.rs`/`netz.rs`, Protokoll `cdc-ncm`). Gesendet wird ein Rahmen je
  Bündel (keine Sammlung mehrerer Rahmen); NTB32 und die CRC-Tabellen `NCM1` werden nicht verstanden.
* ASIX AX88179/AX88178A (herstellereigen, kein CDC): Empfangsbündel mit Kopfliste am Ende, Sendekopf, Verbindung aus
  dem PHY-Register und die Registerfolge zum Einrichten stehen als reine Logik in `ultar_usbnetz::ax88179`; **ein
  Treiber, der sie benutzt, fehlt** (weder Kern noch Prozess binden 0b95:1790). Realtek RTL8153 hat nichts.
* Der Kerntreiber wurde hier nicht gebaut (kein nightly/`rust-src` in der Cloud); der CI-Job `kernel` baut ihn.
* Der xHCI-Controller wird abgefragt; seine Unterbrechung ist im Code abgeschaltet (`gen_xhci.rs`,
  `USE_INTERRUPT = false`).

## Prüfung

```bash
IMG=out/ultar-kern-esp.img tools/kern-test/usb-net-e2e.sh
#   RNDIS: bind, MAC, DHCP, DNS, ping 10.0.2.2, TCP zum Host (nettest), device_del/device_add, zweiter nettest
#   CDC-ECM: in QEMU übersprungen → Schlusszeile "USBNET: TEILWEISE cdc-ecm (…)"
tools/kern-test/usb-net-qemu.sh            # interaktiv: dhcp/netz in der Kern-Konsole
```

Rechner-Tests der reinen Logik (21.12.2026 grün, 10 Tests; auch Schritt in `tools/kern-test/ci.sh`):

```bash
cargo test --manifest-path drivers/kernel/usbnetz/Cargo.toml   # NTB16 lesen/bauen, Zufallsbündel, AX88179-Köpfe
cargo test -p ultar-usbtreiber ecm                              # NCM-Funktion im Konfigurationsdeskriptor
```

Schlusszeile: `USBNET: ALLES OK` nur wenn alles lief; sonst `USBNET: TEILWEISE <liste>`. `usb-net-e2e.sh` und
`usb-net-qemu.sh` liegen im Repository; `qtest.py` kennt dafür `PREARGS` (Geräte, die vor der Netzkarte stehen
müssen – hier der USB-Controller). `ci.sh` ruft `usb-net-e2e.sh` auf.

An echter Hardware bis 21.12.2026 nicht gebunden (siehe oben, moto g86 am G1); Ablauf:

1. **Android-USB-Tethering (RNDIS)**: Handy per USB-C an einen Ultar-Rechner, USB-Tethering an; `netz`/`dhcp` in
   der Kern-Konsole, danach `ssh -p 2222 root@<adresse>` vom PC.
2. **ECM-Dongle**: `usb0` erscheint als `CDC-ECM`, MAC stimmt mit dem Aufkleber, `dhcp` holt eine Lease.
3. **NCM-Dongle oder Handy mit NCM-Tethering** (viele Realtek-RTL8156-Dongles, neuere Android-Geräte): Protokoll
   `CDC-NCM (slot …)` bzw. im Prozess `netzadapter eth… (cdc-ncm)`, `dhcp`, danach 100 MB über die Schnittstelle
   laden; beim Abziehen `0 verworfene NCM-Bündel`.

## Offen

* siehe OFFEN-PLAN B5 – USB-Netz-Dongle (RNDIS/CDC-ECM) am Gerät anschließen und belegen.
* siehe OFFEN-PLAN 4.7b – xHCI mit Unterbrechung.
* siehe OFFEN-PLAN 4.11 – USB-Netz.
* siehe OFFEN-PLAN 1.2a – Abgleich von 1.2a mit `TREIBER-STAND.md` B7.
