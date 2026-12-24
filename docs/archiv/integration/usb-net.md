# USB-Netzwerk (RNDIS, CDC-ECM, CDC-NCM, AX88179, RTL8153)

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 22.12.2026 (HWX-1, Zweig `offen/hwx1-ohne-geraet`: NTB32, CRC-Tabellen, Bündeln beim Senden, Treiber AX88179 und RTL8153 im Kern und im USB-Treiberprozess; Linux, Kernbau) / 21.12.2026 (CDC-NCM, FN-4; RNDIS-Steuerschnittstelle auch E0/01/03 und EF/04/01, Zweig `offen/hw13-geraet-teil2`) / 05.12.2026 · geprüft gegen `main` 15e8f08 · Beleg: Linux (`drivers/kernel/usbnetz` 28 Tests mit nachgebauten Deskriptoren und Rahmen-Fuzzing); QEMU nur RNDIS/ECM (`usb-net-e2e.sh`, `usb-treiber.sh`, in der CI); CDC-ECM/NCM, AX88179, RTL8153 nie an echter Hardware – **Gerätetest entfällt** für NCM, AX88179 und RTL8153 (keine Hardware beim Inhaber, Entscheidung 21.12.2026)

## Zweck

Ein Ultar-Gerät per USB-C ans Netz bringen – Handy-USB-Tethering (RNDIS, NCM), USB-C-zu-Ethernet-Dongles
(CDC-ECM, CDC-NCM) und die verbreiteten Gigabit-Adapter mit eigenem Protokoll (ASIX AX88179, Realtek RTL8153) – und
darüber per SSH mit dem Gerät arbeiten (`docs/integration/ssh.md`).

## Aufbau

Code: `kernel/ultar-kern/src/drivers/gen_xhci/{rndis,cdc_ecm,usbchip,net_common}.rs`.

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
  im USB-Treiberprozess (`ultar-usbtreiber` `ecm.rs`/`netz.rs`, Protokoll `cdc-ncm`). Der Kern sendet einen Rahmen
  je Bündel, mit Nullpaket nach §3.8.2: der Netzstapel übergibt ihm jeden Rahmen einzeln und wartet auf das Ende der
  Übertragung, es gibt also nichts zu sammeln. Der Prozess (seit 22.12.2026, HWX-1) **bündelt beim Senden** (`ultar_usbnetz::buendler`: Rahmen auf
  `n·wNdpOutDivisor + wNdpOutPayloadRemainder`, Tabelle auf `wNdpOutAlignment`, höchstens `wNtbOutMaxDatagrams`
  bzw. 32 Rahmen und die größte Bündellänge des Geräts – im Prozess höchstens eine Seite; abgeschickt, wenn der
  nächste Rahmen nicht mehr passt oder die Runde der Schleife endet; Nullpaket nach §3.8.2) und **liest NTB32**
  (`ultar_usbnetz::ntb32`, Kopf `ncmh`, Tabellen `ncm0` mit 32-Bit-Feldern; ein Gerät spricht es nur auf
  `SET_NTB_FORMAT`, das der Treiber nicht schickt – gelesen wird es trotzdem, nach der Kennung; Kern und Prozess). Die Tabellen mit Prüfsumme
  (`NCM1`/`ncm1`, seit 22.12.2026) werden gelesen: die CRC-32 steht hinter jedem Rahmen und zählt zu seiner Länge; ein
  Rahmen mit falscher Prüfsumme verwirft das Bündel (gezählt). Gesendet wird ohne Prüfsumme (`NCM0`).
* ASIX AX88179/AX88178A und Realtek RTL8153 (herstellereigen, kein CDC; Verhalten nach den öffentlichen
  Linux-Treibern `ax88179_178a` und `r8152`, kein Code übernommen): seit 22.12.2026 **Treiber im
  Kern** (`gen_xhci/usbchip.rs`, Treibernamen `usb-ax88179`/`usb-rtl8153`) **und im USB-Treiberprozess**
  (`ultar-usbtreiber` `netz_chip.rs`); beide führen dieselbe Logik aus (`ultar_usbnetz::start`, dazu
  `ax88179`/`rtl8153`/`hersteller`).
  Gebunden, wenn die gewählte Konfiguration keine CDC-/RNDIS-Funktion hat, aber eine Schnittstelle der Klasse 0xff
  mit Bulk-IN/-OUT, und die Kennung einen der Bausteine nennt (AX88179 0b95:1790/178a; RTL8153 0bda:8153 und unter
  den Kennungen von Samsung, Lenovo, TP-Link). Ablauf: MAC lesen (AX `NODE_ID`, RTL `PLA_IDR`; Gruppen- oder
  Nulladresse → nicht gebunden), Einrichtungsfolge (AX: Strom, Takte, MAC, Empfangsbündel, Pausegrenzen,
  Empfangsfilter; RTL: Empfang sperren, Baustein zurücksetzen, aus dem Betrieb ohne Rechner (OOB) holen, Paketspeicher
  und größte Rahmenlänge, Bündeln des Empfangs aus, Filter, Empfang/Senden an, Sperre zuletzt lösen; die Folge und
  die Register sind am 22.12.2026 gegen den öffentlichen Linux-Treiber v6.12 nachgelesen; nicht gebaut:
  Energiesparen (U1/U2, ALDPS, EEE), Prüfsummen im Baustein, PHY-Nachbesserungen je Ausgabe), Empfangspuffer am Stück
  ohne 64-KiB-Grenze (Prozess 24 KiB über `Arena::block`, Kern 32 KiB),
  Rahmen mit Kopf (AX 8 Byte, RTL 8 Byte Beschreibung) senden, Bündel lesen (AX Kopfliste am Ende, RTL
  24-Byte-Beschreibung je Rahmen). Die Verbindung wird nie angenommen: nach dem Start und wenn der Baustein am
  Interrupt-Endpunkt eine Änderung meldet, liest der Treiber die PHY (AX `PHY_STATUS`, dazu die Betriebsart; RTL
  `PLA_PHYSTATUS`) und meldet sie (der Prozess dem Kern). RTL8153-Adapter mit einer zweiten, CDC-ECM-Konfiguration laufen über ECM
  (die Konfigurationswahl bevorzugt den Standard). Der Kern bindet sie selbst, weil der Treiberprozess nicht der Regelfall ist: er bedient
  einen Controller nur mit `\ultar\treiberprozess` und VT-d (`usb-treiber.md`).
* Kern gebaut am 22.12.2026 auf .163 (`scripts/build-kern.sh`); das belegt den Bau, nicht das Verhalten an einem
  Adapter.
* Der xHCI-Controller wird abgefragt; seine Unterbrechung ist im Code abgeschaltet (`gen_xhci.rs`,
  `USE_INTERRUPT = false`).

## Prüfung

```bash
IMG=out/ultar-kern-esp.img tools/kern-test/usb-net-e2e.sh
#   RNDIS: bind, MAC, DHCP, DNS, ping 10.0.2.2, TCP zum Host (nettest), device_del/device_add, zweiter nettest
#   CDC-ECM: in QEMU übersprungen → Schlusszeile "USBNET: TEILWEISE cdc-ecm (…)"
tools/kern-test/usb-net-qemu.sh            # interaktiv: dhcp/netz in der Kern-Konsole
```

Rechner-Tests der reinen Logik (22.12.2026 grün, 28 Tests; auch Schritt in `tools/kern-test/ci.sh`) und das
Fuzz-Ziel `usb` (`tools/fuzz/src/usb.rs`: NCM-Bündel beider Formate, AX88179- und RTL8153-Bündel, herstellereigene
Schnittstelle, Senderichtung aus `GET_NTB_PARAMETERS`):

```bash
cargo test --manifest-path drivers/kernel/usbnetz/Cargo.toml
#   NTB16/NTB32 lesen und bauen, kaputte und zufällig veränderte Bündel (40 000), Bündeln mit Teiler/Rest/
#   Ausrichtung/Höchstzahl (3000 zufällige Parameter: jedes Bündel passt und wird zurückgelesen), AX88179-Köpfe,
#   CRC-Tabellen (richtige, falsche, zu kurze Prüfsumme), die Einrichtungsfolgen an nachgebauten Registern
#   (`start_tests.rs`), RTL8153-Register mit Byte-Freigaben, Empfang (50 000 verfälschte Bündel), PHY-Zustand, Kennungen und die
#   Schnittstelle eines AX88179 nach `lsusb -v` (mit Gegenproben: CDC statt 0xff, ohne Bulk-OUT)
cargo test -p ultar-usbtreiber ecm                              # NCM-Funktion im Konfigurationsdeskriptor
```

QEMU hat nur `usb-net` (RNDIS und ECM): NCM, AX88179 und RTL8153 laufen dort nicht. Die CI fährt `usb-net-e2e.sh`
und `usb-treiber.sh` als Regression der vorhandenen Wege; ein Beleg der neuen ist das nicht.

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
4. **AX88179- oder RTL8153-Adapter** (Kern: `netz` zeigt die Karte; mit `\ultar\treiberprozess`): Protokoll `netzadapter eth… (ax88179)` bzw.
   `(rtl8153)`, `verbindung da` nach dem Kabel, `dhcp`, 100 MB laden, Kabel ziehen → `verbindung weg`.

Für NCM, AX88179 und RTL8153 entfällt dieser Gerätetest (keine Hardware beim Inhaber, Entscheidung 21.12.2026); die
Schritte bleiben für den Fall, dass doch ein Adapter kommt.

## Offen

* siehe OFFEN-PLAN B5 – USB-Netz-Dongle (RNDIS/CDC-ECM) am Gerät anschließen und belegen.
* siehe OFFEN-PLAN 4.7b – xHCI mit Unterbrechung.
* siehe OFFEN-PLAN 1.2a – Abgleich von 1.2a mit `TREIBER-STAND.md` B7.
