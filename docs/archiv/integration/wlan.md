# WLAN (Intel BE200) auf dem Ultar-Kern

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 25.12.2026 (Zugangspunkt, Wechsel, Stromsparen, Länderregeln; Zweig `offen/w4-netz`: Linux an der nachgebildeten Karte, an keiner echten gelaufen) / 11.12.2026 · geprüft gegen `main` 5f25456e + Zweig `claude/project-thread-sommgv` · Beleg: Gerät (01./02.12.2026: Suche, WPA2, WPA3, WPA2/WPA3 gemischt, DHCP, 40 MHz; 10.12.2026: WPA2 an `Code-Craft-tech` und DHCP; 10.12.2026 abends mit PR #87: Datenpfad – 1 GiB Download über `wlan0`, eingehende Verbindungen gehen nicht, 4.3l); Station wach und Empfangszähler (4.3l): Unit-Tests, Kernbau, am Gerät nicht

## Zweck

Treiber und Dienstweg für die WLAN-Karte Intel BE200 („Wi-Fi 7 BE200“) auf dem Ultar-Kern: Firmware-Start,
Netzsuche, Anmeldung mit WPA2 und WPA3, Schlüssel in der Karte, 802.11n. Der Handschlag läuft im Netzdienst
`ultar-netd`, der Kern stellt nl80211 über Generic Netlink bereit. Geprüft wurde am Beelink (server3) mit dem WLAN
„Ak“ (5 GHz, Kanal 149) und einem eigenen Test-Zugangspunkt (hostapd auf dem zweiten Beelink, 2,4 GHz).

## Aufbau

```
Einstellungen ──bus net.join──▶ ultar-netd ──nl80211 (Generic Netlink)──▶ Kern genl.rs
                                 (SAE, WPA2/WPA3-Handschlag,              │
                                  gespeicherte Netze)                     ▼
                                                     drivers/wlan.rs (Kern- oder Prozesstreiber)
                                                       │                         │
                                       gen-iwl (Ring 0)│                         │ WLAN-Brücke svcdev/pci/wlan.rs
                                                       ▼                         ▼
                                     drivers/kernel/iwl-pcie (ultar-iwl-pcie – derselbe Code an beiden Orten):
                                                     dev.rs   (Zustand, Rahmenweg, Ereignisse)
                                                     link.rs  (Verbinden, Schlüssel, Abbau)
                                                     keys.rs  (Gruppenschlüssel, TKIP-Empfang: Wiederholschutz, Zähler)
                                                     ht.rs    (802.11n/ac nach der Assoziation)
                                                     ba.rs    (Datenweg: Sendebestätigungen, Block Ack im Empfang)
                                                     trans.rs (Ringe, DMA, Befehle)
                                                     boot.rs  (Firmware-Start)
                                                     wire.rs  (Aufträge, Antworten, Ereignisse der WLAN-Brücke)
                                                     drivers/kernel/iwl   (ultar-iwl: Befehle, 802.11, RX – rein, getestet)
```

**Treiberprozess (seit 18.12.2026, OFFEN-PLAN 7.24 b, Zweig `offen/7.24-ring0-rest`).** Die Hardwarehälfte des
Treibers (früher `kernel/ultar-kern/src/drivers/iwl_*.rs`) liegt im Crate `ultar-iwl-pcie` (`no_std`, ohne
`unsafe`): Register, DMA-Speicher, Zeit, Protokoll und Wiederanlauf kommen über eine `Platform`, die der Ort
setzt, an dem der Treiber läuft. Im Kern ist das `drivers/iwl_os.rs` (BAR 0 identisch abgebildet, `iommu::dma_alloc`);
im Prozess `ultar-wlantreiber` das Geräte-Handle (`/dev/ultar/pci`: BAR 0, DMA-Puffer in der Domäne der Karte, nach
Geräteadresse nachgeschlagen – eine Adresse außerhalb wird verworfen). Nennt der Schalter `\ultar\treiberprozess`
die Karte (`8086:272b`) und kann der Kern sie abschotten, bindet der Kern `gen-iwl` nicht; der Prozess liest die
Firmware aus `/lib/firmware`, startet sie, meldet `wlan0` an (`UPCI_WLAN_ATTACH`, Rahmen dann über die Rahmenbrücke)
und beantwortet die Aufträge von nl80211 (`UPCI_WLAN_NEXT`/`DONE`, Ereignisse `UPCI_WLAN_EVENT`, 0x5550_4323–26,
Bit 58 der `read`-Maske). `genl.rs` und die Entwickler-Steuerung sprechen über `drivers/wlan.rs` mit dem einen oder
dem anderen. Der Kern wartet auf eine Antwort wie die Blockbrücke (`proc::lend`, 3 s; Verbinden/Assoziieren 12 s)
und prüft jede Antwort und jedes Ereignis mit dem Decoder aus `wire.rs` (was nicht bis zum Ende passt, gilt als keine
Antwort). Ein Firmware-Absturz beendet den Prozess (Code 3); der Kern setzt die Karte beim Ende des Handles zurück
(FLR), init startet den Treiber neu. Ohne Schalter oder ohne Abschottung bleibt alles wie zuvor (`gen-iwl`).
Belege: Rechner-Tests `ultar-iwl-pcie` 7 (Format der Brücke in beiden Richtungen, abgeschnittene und überlange
Sätze, Ausführung ohne Karte, Wahl der Firmware, Kürzen der Suchliste), Kernbau, Clippy der Prozessseite – G2
18.12.2026. Gerät G1 18.12.2026 (Schalter `8086:272b`, `STAND.md` 1.1d): Firmware startet im Prozess (ALIVE 172 ms,
980 DMA-Puffer), `wlan0 (wlantreiber)` in den Einstellungen, Suche liefert die Netze der Umgebung; nach einem Ende des
Prozesses setzt der Kern die Karte zurück und der neue Prozess übernimmt `wlan0`. Beitritt WPA2-Personal (5 GHz, Kanal 36,
866 Mbit/s) und Durchsatz über `wlan0`: 11,0 MB/s senden, 10,5 MB/s empfangen (Kerntreiber 10.12.: 8,1 MB/s empfangen).
Die Rahmenbrücke verwarf unter Volllast 123 Empfangsrahmen (Schlange 256); mit 1024 im Dauerlauf 0. Endet der Prozess
unter Verbindung, legt `detach` ein `Disconnected` in die Brücke; ein neuer Prozess übernimmt beim `attach` die
Ereignisse des alten, und `genl` liefert sie auch, solange kein Treiber da ist (G1 18.12.: vorher ging das Trennen
verloren, netd zeigte „verbunden“ ohne Träger). netd selbst beendet eine Verbindung, wenn zwei Signalabfragen
(alle 10 s) keine Station finden (`ENOTCONN`/`ENOENT`), und verbindet ein gespeichertes Netz neu. Zwei Befunde des Geräts sind behoben: die Unterbrechungsursachen (0x2808) liegen in der Seite der
MSI-X-Tabelle, die nie abgebildet wird (jetzt `UPCI_REG_READ/WRITE`), und die Satzlänge muss in 16 Bit passen (0xffff).

* **ultar-iwl** (`drivers/kernel/iwl`): Nutzlasten der Firmware-Befehle (MAC/Link/Station/PHY/Ratensteuerung/
  Warteschlangen/Schlüssel/Suche v18), 802.11-Rahmen (Bakeninhalt, Authentisierung, Assoziation,
  Ethernet ↔ QoS-Daten, SA Query), 802.11n (`ht.rs`: eigene Fähigkeiten, Werte des Zugangspunkts,
  Ratensteuerung), Block Ack (`ba.rs`: ADDBA/DELBA, Umordnungspuffer, Freigabe der Sendeplätze),
  Empfangsdeskriptoren, Sendeergebnisse und Block-Ack-Meldungen. Die Tests prüfen gegen einen Mitschnitt
  des Linux-Treibers mit derselben Karte und Firmware (`src/trace_data.rs`, Schlüssel durch Muster ersetzt).
* **Kern**: `iwl_trans.rs` – Empfangsring mit Wiederverwendung der Puffer, Befehlsring, Sende-Warteschlangen
  (TFD, Bytezähler); `iwl_dev.rs`/`iwl_link.rs` – Ablauf; `genl.rs` – Controller und nl80211-Teil
  (GET_INTERFACE, TRIGGER_SCAN, GET_SCAN, CONNECT, AUTHENTICATE, ASSOCIATE, DISCONNECT,
  CONTROL_PORT_FRAME, NEW_KEY, SET_STATION, GET_STATION; Ereignisse an die Gruppen `scan`/`mlme`, EAPOL und
  Authentisierungsrahmen an den Besitzer – jedes Ereignis weckt wartende `poll()`); `rtnl.rs` – Netlink-Sockets
  mit Gruppen (`NETLINK_ADD_MEMBERSHIP`); `/sys/class/net/wlan0/wireless` wie Linux.
* **netd**: `UltarIp` – auf dem Ultar-Kern holt der Kern die Adresse; `netd` liest sie über die HAL
  (`ultar_ipv4`) zurück statt selbst DHCP zu sprechen: solange die Adresse fehlt alle 250 ms, danach mit der
  Signalabfrage alle 10 s (`Link::deadline`). Bis 11.12.2026 zählte dabei die Frist des eigenen, nie benutzten
  DHCP-Clients mit; sie lag seit dem Beitritt in der Vergangenheit, der WLAN-Faden wachte ohne Pause auf
  (Gerätebericht HW-8d7b36cb ZB3: `ultar-netd` 91 % eines Kerns, fast alles Kernzeit). Beleg: Linux-Test
  `with_the_kernel_running_dhcp_a_joined_link_does_not_wake_the_worker_without_pause`; am Gerät offen (F12).

## Verhalten und Grenzen

### Funktionen

| Teil | Stand |
|---|---|
| Start | geprüfte Karten („Wi-Fi 7 BE200“) starten von selbst; `/data/ultar/entwickler/wlan-aus` schaltet ab, `wlan-start` erzwingt den Start anderer Intel-Karten |
| Firmware-Start | Firmware `iwlwifi-gl-c0-fm-c0-c107`, eingebettetes PNVM, INIT_COMPLETE, NVM (2×2), MAC aus den CSR. Wahl der Datei (Treiber `gen_iwl.rs` und `tools/vm/intel-firmware.sh` gleich): Kernversion `-cNNN` vor API-Nummer, höchstens `c107` (`IWL_CORE_MAX`, der geprüfte Stand); mit `-101.ucode` stürzte die Firmware am Beelink ab (`fw-error lmac 0x71`, 10.12.2026), weil das Skript die `cNNN`-Namen übersprang. Behoben 10.12.2026, Host-Probe des Skripts (101/98/c107/c110 → c107); am Gerät noch nicht belegt. 23.12.2026: Abbilder von Ubuntu-24.04-Rechnern enthielten `c103` (dessen Paket endet dort; MAC_CONFIG Fassung 3 statt 4, STA_CONFIG 2 statt 3) und starteten am G1 kein WLAN; `intel-firmware.sh` holt `c107` jetzt selbst (linux-firmware 20260910, feste SHA-256) |
| Wiederanlauf | stürzt die Firmware ab, startet der Treiber sie neu (frühestens alle 3 s, höchstens 5-mal in Folge ohne gelungene Verbindung); `netd` verbindet danach wieder |
| Netzsuche | alle Kanäle 2,4 GHz 1–13 und 5 GHz 36–165, DFS-Kanäle nur hörend; bei bestehender Verbindung in Abschnitten (rund 8 s statt 3,5 s), Ping währenddessen 12/12 |
| Verbinden | Authentisierung, Assoziation, Link nach den WMM-Werten des Zugangspunkts; „später erneut“ (Status 30) wird abgewartet; Anmeldung in 50–80 ms |
| WPA2-Personal | Handschlag in `ultar-netd` über den nl80211-Kontroll-Port; CCMP-Schlüssel (paarweise und Gruppe) in der Karte. Der MIC von EAPOL-Nachricht 3 wird über die empfangenen Bytes geprüft (bf4385d4, 05.12.2026); vorher scheiterte jede Anmeldung an Zugangspunkten, die in Nachricht 3 das Feld „Key IV“ füllen. Am Gerät belegt 10.12.2026: `Code-Craft-tech` in 2,5 s, DHCP (4.3a erledigt) |
| WPA/WPA2 gemischt | Router-Betriebsart „WPA/WPA2-Personal“ (RSN-Element und WPA-Element): Beitritt immer über die WPA2-Hälfte – RSN, AKM PSK, paarweise nur CCMP; das Netz zählt als WPA2-Personal, Kennwort und gespeicherter Schlüssel sind dieselben. Sendet der Zugangspunkt seine Rundsendungen mit TKIP (Gruppen-Chiffre TKIP), entschlüsselt die Firmware sie mit dem TKIP-Gruppenschlüssel (nur Empfang). **Gebaut und in Tests geprüft, am Gerät noch nicht** (siehe „WPA/WPA2 gemischt“ unten) |
| WPA3-Personal | SAE (Gruppe 19) in `ultar-netd`, Authentisierungsrahmen über nl80211 AUTHENTICATE/ASSOCIATE; AKM 8 (KDF-SHA256, AES-CMAC); geschützte Verwaltungsrahmen (BIP-CMAC-128, geschütztes Abmelden, SA Query in beide Richtungen). Mischnetze: WPA3 zuerst, sonst WPA2. Ein falsches Kennwort wird als solches gemeldet |
| 802.11n (Wi-Fi 4) | HT-Raten mit zwei Strömen, kurzem Schutzintervall, LDPC/STBC auf 20 MHz: bis 144 Mbit/s (vom Zugangspunkt in beide Richtungen als MCS 15 gemessen). Im 5-GHz-Band 40 MHz ohne Entwickler-Datei (a51ad3d7; am Gerät geprüft 01.12.2026: Kanal 36, 300 Mbit/s); im 2,4-GHz-Band 40 MHz nur mit `/data/ultar/entwickler/wlan-40mhz`. Ohne HT-Zugangspunkt bleibt es bei 802.11a/g (54 Mbit/s) |
| Adresse | DHCP-Client des Kerns auf `wlan0`, sobald der Port offen ist |
| Datenverkehr | 01./02.12.2026: Ping des Kerns über `wlan0` zum Router und ins Internet, auch nach einer Suche während der Verbindung. 10.12.2026 (c107, WPA2 an `Code-Craft-tech`): nach Anmeldung und DHCP lief die Sendewarteschlange voll (`tx queue full`). Korrektur unter „Datenpfad“ (4.3h), **am Gerät belegt 10.12.2026 abends**: 1 GiB von .68 vollständig mit 8,1 MB/s (≈ 65 Mbit/s, 802.11ac 80 MHz), HTTP zum Router und zu .68, Ping des Kerns 2 ms. **Eingehende Verbindungen** (`ssh` von .68) liefen in eine Zeitüberschreitung (4.3l, offen) |
| Block Ack (A-MPDU) | Empfang: Sitzungen des Zugangspunkts werden angenommen (Fenster bis 64, ohne A-MSDU im A-MPDU), umgeordnet wird im Kern. Senden: die Firmware bündelt selbst. Seit 4.3h; am Gerät 10.12.2026: 3 Sitzungen angenommen, keine abgelehnt, `730076 aggregated`, `failed 0`, `bad index 0` |
| Energie | Die Station bleibt ab Werk immer wach (Stromsparen mit Schalter: unten, 4.3e) (`MAC_PM_POWER_TABLE` ohne Energiesparen, Fassung nach der Befehlsliste der Firmware – c107: 3; Lebenszeichen alle drei DTIM-Abstände, mindestens 25 s, wie Linux), gesendet nach der Assoziation; Verlauf `power: always awake, keep-alive <n> s`. Vorher sendete der Treiber den Befehl nie. Seit 4.3l, am Gerät nicht belegt |
| ping | ICMP-Echo-Sockets wie Linux: `SOCK_DGRAM`/`IPPROTO_ICMP` für jeden Benutzer, `SOCK_RAW`/`IPPROTO_ICMP` nur für root; beide senden nur Echo-Anfragen und bekommen nur Antworten auf eigene Anfragen (`kernel/ultar-kern/src/socket/icmp.rs`). QEMU/TCG 10.12.2026 (`nettest`). busybox-`ping` kennt nur den Roh-Socket: ohne root `permission denied (are you root?)` (so gewollt). Als root hing er am Gerät nach der ersten Antwort – es fehlte der Zeitgeber `setitimer` (4.3j, behoben; QEMU belegt) |
| Trennen und neu verbinden | Abbau in der Reihenfolge des Linux-Treibers; Beitritt über eine bestehende Verbindung; nach Neustart von `netd`; verliert der Zugangspunkt die Verbindung (verpasste Baken, Neustart des Zugangspunkts), endet sie sauber und ein gespeichertes Netz kommt von selbst zurück |
| Einstellungen | `netd` meldet `net.wifi` = verbunden mit Netzname, Signal, Adresse, Router (Weg der Einstellungen-App) |
| Dienst endet | schließt `netd` seinen nl80211-Socket, enden Verbindung und eigenes Netz (wie Linux bei `SOCKET_OWNER`). Bis 25.12.2026 galt das nur, solange noch ein anderes Programm einen solchen Socket offen hatte; allein lief das Netz weiter. Jetzt sieht die Netzabfrage immer nach, und vor jedem Befehl auch der Kern, damit das Ende nie das Netz des neu gestarteten Dienstes trifft (`tools/fuzz/kern/src/wlan_tests.rs`, am Wirt geprüft) |
| Rechte | Befehle an die Karte nimmt der Kern nur von Programmen mit `net_admin` an (sonst `EPERM`), auch das Lesen der Netze ringsum und des Zugangspunkts der Verbindung: beides verrät den Ort. Frei ist nur `GET_INTERFACE`. Auch die Ereignisgruppen `scan` und `mlme` nehmen sonst niemanden auf, und `/sys/kernel/ultar/wlan` (0600) wie `/proc/ultar/wlan` (0400) liest nur root (`rechtetest.c`). Eine Zelle mit eigenem Netz sieht keine WLAN-Karte (`ENODEV`). Bis 25.12.2026 wurde hier gar kein Recht geprüft (am Wirt geprüft, mit Gegenprobe) |

### WPA/WPA2 gemischt

Es gilt:

| Netz sendet | Einstufung | Beitritt |
|---|---|---|
| RSN (PSK, paarweise CCMP [+TKIP], Gruppe TKIP) + WPA-Element | WPA2-Personal | RSN-Element der Station: Gruppe TKIP, paarweise CCMP, PSK |
| RSN (PSK, paarweise CCMP, Gruppe CCMP) + WPA-Element | WPA2-Personal | wie reines WPA2 |
| nur WPA-Element (kein RSN) | veraltet | nicht unterstützt |
| RSN mit paarweise nur TKIP, Gruppe WEP | anderes | nicht unterstützt |
| WEP, Unternehmen (802.1X) | veraltet / Unternehmen | nicht unterstützt |

* Nie WPA (Version 1) als Protokoll, nie TKIP als paarweise Chiffre, nie WEP; AKM nur 00-0F-AC:2 (SHA-256-PSK
  00-0F-AC:6 kann der Handschlag nicht).
* **Handschlag** (`ultar-netproto`): das RSN-Element der Station nennt die Gruppen-Chiffre des Netzes
  (`supplicant_element_matching`), dasselbe Element in der Assoziation und in Nachricht 2. Der Gruppenschlüssel
  muss die Länge der verlangten Chiffre haben: 32 Byte bei TKIP (Schlüssel 16, Michael-Schlüssel für das, was der
  Zugangspunkt sendet 8, Michael-Schlüssel der Gegenrichtung 8 – Reihenfolge der Norm), 16 bei CCMP; anderes wird
  nicht genommen.
* **Schlüsselübergabe**: `ultar-hal-netlink` gibt den TKIP-Gruppenschlüssel mit `KEY_CIPHER` 00-0F-AC:2 in der
  Reihenfolge von nl80211 weiter (die beiden Michael-Schlüssel tauschen den Platz: Senden bei 16, Empfang bei 24).
  Der Kern (`genl.rs`) nimmt TKIP nur als Gruppenschlüssel mit 32 Byte und Index 1–3 an, nie paarweise; WEP und
  alles andere wird abgelehnt.
* **Karte**: `SEC_KEY_CMD` v1 mit Chiffre TKIP (0x03), „nur Empfang“ und „Gruppe“ (Flags 0x4b); der ganze Schlüssel
  im Schlüsselfeld, die Michael-Schlüssel zusätzlich in `tkip_mic_rx_key` (48) und `tkip_mic_tx_key` (56) – so
  wie der Linux-Treiber `iwlmld` ihn übergibt. Die Firmware entschlüsselt (RC4) und prüft Prüfsumme und Michael.
* **Empfang** (`ultar-iwl` `rx.rs`, Kern `iwl_keys.rs`): ein mit TKIP entschlüsselter Rahmen gilt nur, wenn er ein
  Datenrahmen des verbundenen Zugangspunkts an eine Gruppenadresse ist, unter einem TKIP-Gruppenschlüssel in der
  Karte, mit richtigem Michael und einem Zähler (TSC) über allen bisher genommenen (Start: der Zähler aus dem
  Handschlag). Sonst wird er verworfen und gezählt. Gesendet wird mit TKIP nie (Rundsendungen der Station gehen
  paarweise mit CCMP an den Zugangspunkt).
* **Nicht gebaut**: die TKIP-Gegenmaßnahmen der Norm (Michael-Fehler an den Zugangspunkt melden, nach zwei
  Fehlern in 60 s abmelden). Ein Rahmen mit falschem Michael wird nur verworfen und gezählt; es geht keine
  Meldung hinaus, an der ein Angreifer ablesen könnte, ob sein Rahmen die Prüfsumme bestanden hat.
* **Anzeige**: kein eigener Wert im Bus-Vertrag – die Oberfläche zeigt die Art der Sicherheit nicht an (nur
  „Geschützt“, „Gespeichert“, „Nicht unterstützt“); das Netz erscheint wie jedes WPA2-Netz als „Geschützt“.

### Beitritt gleich nach Trennen oder Suche

Vor jedem Rahmen der Anmeldung stellt der Treiber sicher, dass ein Sitzungsschutz läuft und der Funk auf dem Kanal
steht (`air_time`); ein abgelaufener oder von der Firmware nicht eingeplanter Schutz wird neu angefordert. Die Meldung
SESSION_PROTECTION gilt nur noch bei „Erfolg“ und „Beginn“ als laufend. Am Gerät (server3, WPA3, Test `t16`): 4 Läufe
mit je 12 Beitritten direkt nach Trennen am Dienst vorbei bzw. direkt nach einer Suche – 44 von 48 gut, kein
Firmwarefehler, der Zugangspunkt meldet kein einziges „did not acknowledge authentication response“ mehr, im Kern kein
abgebrochener Versuch. Die 4 fehlgeschlagenen Beitritte scheitern im Dienst, bevor der Kern einen Versuch beginnt
(Ursache noch nicht eingegrenzt; der Test greift am Dienst vorbei in den Kern, was im Betrieb nicht vorkommt).

### Datenpfad: Sendebestätigung und Block Ack

Befund am Gerät (10.12.2026, 4.3h): Anmeldung und DHCP gingen, danach `tx refused (100): tx queue full`, insgesamt
531 Pakete über `wlan0`, jede Block-Ack-Sitzung des Zugangspunkts abgelehnt.

* **Ursache Senden** (Code, Abgleich mit dem Linux-Treiber `iwlmld`): die MLD-Firmware richtet das Bündeln beim
  Senden selbst ein (in Linux `TX_AMPDU_SETUP_IN_HW`; die Station trägt `tx_ampdu_max_size`/`spacing` aus dem
  HT-Element des Zugangspunkts). Gebündelte Rahmen bestätigt sie nicht mit `TX_RESP`, sondern mit `BA_NOTIF`
  (0xc5, „compressed BA“ v7: je Warteschlange der TFD-Index, bis zu dem frei ist). Der Treiber wertete nur
  `TX_RESP` aus und zählte je Meldung einen Platz herunter – gebündelte Plätze wurden nie frei, nach 254 Rahmen
  war die Warteschlange voll. Anmeldung und DHCP gehen ungebündelt und kamen deshalb durch.
* **Korrektur Senden**: Plätze werden wie in Linux (`iwl_pcie_reclaim`) nach dem Index der Firmware freigegeben:
  aus `TX_RESP` die SSN hinter dem Status (frei bis ausschließlich), aus `BA_NOTIF` je TFD-Eintrag. Ein Index, der
  vor dem Lesezeiger oder hinter dem Schreibzeiger liegt, gibt nichts frei und wird gezählt (`bad index`).
  QoS-Datenrahmen (alle über TID 0) zählen ihre Folgenummern getrennt von den Verwaltungsrahmen (eine gemeinsame
  Zählung ließe Lücken im Umordnungspuffer des Zugangspunkts).
* **Block Ack im Empfang**: ADDBA-Anfragen mit „sofortiger“ Bestätigung für TID 0–7 werden angenommen, solange
  die Verbindung HT kann; Fenster höchstens 64 (0 = 64), ohne A-MSDU im A-MPDU. Die Firmware bekommt die Sitzung mit
  `RX_BAID_ALLOCATION_CONFIG_CMD` (Gruppe 0x5, Befehl 0x16) und nennt ihre BAID; eine ungültige oder doppelte BAID
  wird zurückgegeben und die Anfrage abgelehnt (Status 37). Der Kern ordnet die Rahmen einer Sitzung nach dem
  Umordnungswort des Empfangsdeskriptors (SN, NSSN, „alte SN“, Duplikat), hält höchstens zwei Fenster zurück und
  gibt frei, wenn die Firmware `FRAME_RELEASE` (0xc3) oder `BAR_FRAME_RELEASE` (0xc2) meldet. DELBA des
  Zugangspunkts, Abbau der Verbindung und ein neues ADDBA für dieselbe TID beenden die Sitzung; zurückgehaltene
  Rahmen gehen dabei noch nach oben. Block-Ack-Aktionsrahmen sind bei geschützten Verwaltungsrahmen (PMF)
  geschützt und werden nur dann angenommen.
* **Wiederholschutz** (4.3i, wie `iwl_mld_is_dup`/`iwl_mld_check_pn`; die Firmware prüft für Daten weder
  Wiederholungen außerhalb einer Block-Ack-Sitzung noch die Paketnummer): ein Unicast-Datenrahmen des
  Zugangspunkts mit Retry-Bit und derselben Folgenummer wie der letzte seiner TID fällt vor dem Umordnen weg. Nach
  dem Umordnen muss die CCMP-Paketnummer (PN) über der letzten derselben TID liegen – paarweise gegen den
  paarweisen Schlüssel (neu ab 0 mit jedem paarweisen Schlüssel und jeder Verbindung), Gruppenrahmen gegen ihren
  Gruppenschlüssel (ab dem Zähler aus dem Handschlag; unbekannter Gruppenschlüssel: verworfen). Dieselbe PN nur
  für spätere Teilrahmen eines A-MSDU. TKIP-Gruppenrahmen prüft weiter `iwl_keys.rs`.
* **Anzeige** in `/sys/kernel/ultar/wlan` (und `/proc/ultar/wlan`):
  `tx refused … inflight <verwaltung>/<daten>`,
  `tx data done <n> single <n> aggregated, failed <n>, bad index <n>`,
  `block ack tx sent <n> acked <n>; rx sessions <n> accepted <n> declined <n> ended <n>`,
  `rx repeated <n> replayed <n> (group <n> unknown key <n> equal <n> retry <n>)` (seit 11.12.: die verworfenen
  Paketnummern nach Art – an eine Gruppe, unbekannter Gruppenschlüssel, gleich der letzten, Retry-Bit gesetzt; ein
  Rahmen kann in mehreren zählen),
  `rx data unicast <n> group <n> arp <n>, not decrypted <n>` (Datenrahmen des Zugangspunkts, die nach oben gingen:
  an Ultar allein, an eine Gruppe – Rundrufe wie ARP-Fragen anderer Geräte –, davon ARP; verworfen, weil nicht
  entschlüsselt) und je Sitzung
  `tid <t> baid <b> waiting <n> held <n> dropped <n> (repeated <n> late <n> full <n>)` – wiederholt (die Firmware
  kennt den Rahmen schon) und zu spät (hinter dem Fenster) sind der normale Preis von Block Ack auf dem Funk und
  werden in Linux genauso verworfen; `full` hieße, der Sender überrennt den Puffer.

### Eigenheiten der Karte und des Ablaufs

* Schreibzeiger der Sende-Warteschlangen laufen bei 65536 um (nicht bei der Ringgröße), der Befehlsring hat
  128 Plätze – sonst stürzt die Firmware nach einigen Befehlen ab.
* Firmware-Fehler meldet auf dieser Familie Bit 5 der MSI-X-Hardware-Ursachen.
* Abbau: erst MAC „nicht assoziiert“ und Schlüssel entfernen, dann die Station; der Link wird mit seinen
  letzten Werten deaktiviert; der Sitzungsschutz wird nur entfernt, solange er läuft, und erst mit dem Öffnen
  des Ports (vorher hält er den Funk für den Handschlag auf dem Kanal).
* Ereignisse an den nl80211-Besitzer weckten `poll()` nicht: der Handschlag wartete bis zu 4 s.
* Die Karte hält nur einen Integritäts-Gruppenschlüssel: beim Schlüsselwechsel wird der alte zuerst entfernt
  (wie Linux), sonst stürzt die Firmware beim Abbau ab (UMAC 0x20101f54).
* Suche bei bestehender Verbindung: höchstens 120 ms vom Kanal weg, dann 120 ms zurück (Linux „mild“); ohne das
  blieb der Funk sekundenlang weg, Baken und der Schlüsselwechsel des Zugangspunkts gingen verloren.
* Verbindungsverlust wie Linux erst bei 19 verpassten Baken in Folge, davon 6 ohne jeden Empfang, und nie
  während einer Suche.

### Wechsel zwischen Zugangspunkten (4.3d)

Seit 25.12.2026, ab Werk aus (Einstellung `developer.wifi_roaming`), mit zwei echten Zugangspunkten nicht gelaufen. Regeln in
`ultar-netd/src/wifi/roam.rs`: Hört die Station ihren Zugangspunkt schwächer als -70 dBm, sucht sie bei bestehender Verbindung (die
Firmware teilt die Zeit: höchstens 120 ms fort, dann 120 ms Verkehr), zuerst nach 10 s, dann in wachsenden Abständen bis 5 min. Sie
wechselt, wenn ein anderer Zugangspunkt mit demselben Namen **und derselben Sicherheit** 8 dB besser ist oder brauchbares 5 GHz
bietet, und nimmt ihre Adresse mit; danach ruht das 30 s. Nimmt er sie nicht, geht sie sofort zurück und meidet ihn 10 min. Nur bei
gespeicherten Netzen. Tests: `wifi::roam` (4, gegen die gespielten Zugangspunkte von `core_fakes`).

**Belegt, Linux (G1 unter Ubuntu, 25.12.2026):** `tools/geraet-netz/wechsel-hwsim.py` (`WECHSEL-LINUX: ALLES OK`): dieselbe Station über
den nl80211 von Linux zwischen zwei eigenen Zugangspunkten auf Kanal 1 und 6 (drei gedachte Karten; das Skript trägt die Rahmen selbst
von Karte zu Karte und stellt ein, wie stark jeder gehört wird). Von -50 auf -82 dBm gefallen, wechselt sie nach 16 s zum besseren,
mit derselben Adresse und ohne neue DHCP-Frage, je 20 Datagramme gehen vorher und nachher hin und zurück; 2 dB Unterschied sind kein
Grund zur Rückkehr; verstummt der Zugangspunkt, kommt sie über den anderen zurück. Mit ausgeschaltetem Schalter bleibt sie, wo sie ist.

### Stromsparen und Länderregeln (4.3e)

Seit 25.12.2026, beide ab Werk aus, **an keiner echten Karte gelaufen**. `ultar-netd` (`wifi/care.rs`) gibt zwei Einstellungen an jede
Karte weiter, auch an eine, die später kommt. Der Kern merkt sie sich (`drivers/wlan.rs`) und sagt sie jedem neuen Treiberprozess;
im Treiber stehen sie in `ultar-iwl-pcie/src/wish.rs`. Ohne Schalter tut die Karte genau dasselbe wie vorher.

* **Strom sparen** (`developer.wifi_power_save`; nl80211 `SET_POWER_SAVE`): 100 ms nach dem letzten Rahmen schläft die Firmware
  zwischen den Baken und sagt das dem Zugangspunkt selbst. Während der Anmeldung bleibt die Station wach, erst mit dem offenen Port
  darf sie schlafen; ein Umschalten wirkt sofort. Preis: Verbindungen von außen und die erste Antwort nach einer Pause warten bis
  zur nächsten Bake. Befehl wie `iwlmld` ihn sendet (`MAC_PM_POWER_TABLE`, Fassung 3 mit 20, davor 40 Byte).
* **Regeln des Landes** (`developer.wifi_country`; ein eigener Befehl dieses Kerns, Linux hält sich immer daran): Die Firmware kennt
  das Land (sie hört die Baken und trägt die Tabellen aller Länder) und nennt in der Antwort auf `MCC_UPDATE` je Kanal, was erlaubt
  ist. Danach richten sich die Suche (verbotene Kanäle fallen weg; gefragt wird nur, wo man zuerst senden darf), die Breite einer
  Verbindung und der Zugangspunkt: `GET_WIPHY` nennt 5 GHz als frei, wenn das Land es erlaubt, und wie breit. Radar bleibt
  tabu, denn dieser Treiber kann nicht darauf lauschen. Meldet die Firmware ein anderes Land, fragt der Treiber neu; ein eigenes Netz
  auf einem dann verbotenen Kanal endet. Was die Zugangspunkte ringsum in ihren Baken über das Land sagen, kann die Regeln nur
  enger machen, nie weiter – eine Bake kann jeder senden.
* **Ohne Antwort der Firmware** (oder in einer Fassung, die der Treiber nicht kennt) gilt, was ohne Schalter gilt: eigenes Netz nur
  auf 1 bis 11. Das prüft jetzt auch der Kern bei `START_AP`, vorher nur der Netzdienst.
* **Belegt, Tests:** `ultar-iwl` (Befehle, Antwort, Reihenfolge der Kanäle, Baken), `ultar-iwl-pcie` `wish` (7, an der nachgebildeten
  Karte mit einem Zugangspunkt), Kern `tools/fuzz/kern` `wlan_tests` (4), `ultar-hal-netlink` (2), `ultar-netd` `wifi::care` (3) und
  `wifi::host`; 19 eingebaute Fehler, jeder macht einen Test rot. Aufbau der Antwort und Bedeutung der Bits nach den Kopfdateien des
  Linux-Treibers (`fw/api/{power,nvm-reg}.h`), eigener Code. **Eine Antwort dieser Karte ist noch nie aufgezeichnet worden:** mit
  eingeschalteter Einstellung steht sie als `country answer …` in `/sys/kernel/ultar/wlan`.
* **Gerätelauf:** `tools/geraet-netz/netz-geraet.sh land` und `… sparen` (Prüfung, unten). Ob die Firmware 5 GHz für ein eigenes Netz
  überhaupt freigibt, zeigt erst er: Karten von Intel tun das in vielen Ländern nicht.

### 802.11ax (4.3e): was feststeht und was fehlt

`ultar-iwl/src/he.rs` liest, was ein Zugangspunkt mit 802.11ax bietet (Breite bis 160 MHz, Ströme, Modulation, Farbe), und
rechnet die beste Rate, die beide Seiten können. `/sys/kernel/ultar/wlan` nennt es je gefundenem Netz und für die Verbindung („offered
802.11ax …, not used yet“). **Gesendet wird damit nichts:** Der Treiber kündigt 802.11ax nicht an. Die Firmware verlangt dafür andere
Aufbauten von Link, MAC und Ratensteuerung und einen Funkkanal mit 160 MHz; davon gibt es mit dieser Karte keine Aufzeichnung von
Linux, und erfundene Befehle lassen die Firmware abstürzen. Der Weg: auf dem G1 unter Ubuntu eine Verbindung zu einem
802.11ax-Zugangspunkt mit `bpftrace` aufzeichnen (wie am 30.11.2026 für 802.11ac), dann die Befehle danach bauen. Dasselbe gilt für
A-MSDU im A-MPDU.

### Zugangspunkt (4.3f)

Gebaut am 25.12.2026, **an keiner echten Karte gelaufen** und deshalb ab Werk aus (Einstellung `developer.wifi_hotspot`). Die
Karte ist Station oder Zugangspunkt, nie beides: solange ihr Netz in der Luft ist, sucht und verbindet sie sich nicht.

* **Wer was tut** (Aufteilung wie bei hostapd): `ultar-netd/src/wifi/host.rs` führt das Netz über nl80211 – Kanalwahl, Bake,
  Beitritt, Handschlag, Schlüssel, Abschied; wer 5 min nichts von sich hören lässt, wird verabschiedet. Die Regeln dazu sind
  `ultar-netproto/src/ap/` und `wpa/{authenticator,sae_host}.rs`, ohne Sockets und Uhr. Der Kern (`genl/host.rs`) nimmt
  `SET_INTERFACE`, `START_AP`, `STOP_AP`, `FRAME`, `NEW/SET/DEL_STATION`, `NEW_KEY`, `SET_KEY`, `GET_STATION` an und meldet
  `FRAME`, `UNEXPECTED_FRAME`, `CONTROL_PORT_FRAME` und `DISCONNECT`; der Treiber (`iwl/src/ap.rs`, `iwl-pcie/src/host.rs`)
  sendet die Bake, führt je Gast eine Warteschlange und Schlüssel und bündelt mit Block Ack.
* **Anmeldung:** WPA3 (SAE) und WPA2 im selben Netz, Paar- und Gruppenschlüssel CCMP, geschützte Verwaltungsrahmen für WPA3.
* **Schutz im Treiber, nicht im Dienst:** Daten gehen nur an und von Gästen, deren Handschlag fertig ist, nur entschlüsselt, jede
  Paketnummer einmal; ein Rahmen an alle geht nie im Klartext hinaus; ein Rahmen von einem Gast an einen anderen fällt weg.
* **Kanäle:** 1 bis 11 mit 20 MHz, die überall erlaubt sind; genommen wird der leiseste von 1, 6 und 11. 5 GHz gibt es nur mit den
  Regeln des Landes (oben, 4.3e): sonst meldet die Wahl „5 GHz“ `no_access_point`.
* **Belegt, Linux (G1 unter Ubuntu, 25.12.2026):** `tools/geraet-netz/zugangspunkt-hwsim.py` (`ZUGANGSPUNKT-LINUX: ALLES OK`): derselbe
  Zugangspunkt über den nl80211 von Linux (zwei gedachte Karten, `mac80211_hwsim`), Gegenstelle `wpa_supplicant` – WPA2 und WPA3 mit
  Pflicht zu geschützten Verwaltungsrahmen treten bei, je 20 Datagramme von 1200 Byte kommen unter den Schlüsseln hin und zurück, 20
  an alle kommen unter dem Gruppenschlüssel an,
  der Abschied kommt an, ein falsches Kennwort bleibt draußen, danach ist die Karte wieder Station.
* **Belegt, Tests:** die eigene Station dieses Systems tritt dem Netz bei – WPA3, WPA2, falsches Kennwort bleibt draußen, stiller Gast
  geht (`ultar-netd` `wifi::host`, 6 Tests); Befehle, Warteschlangen, Schlüssel und Rahmen an der nachgebildeten Karte
  (`ultar-iwl` `tests_ap.rs`, `ultar-iwl-pcie` `host/tests.rs`, 8 Tests). Aufbau der Befehle nach den Kopfdateien des
  Linux-Treibers (`iwlwifi/fw/api`, `mld`; GPL-2.0 oder BSD-3-Clause nach Wahl), eigener Code.
* **Gerätelauf:** `tools/geraet-netz/netz-geraet.sh hotspot` (Prüfung, unten).

### Grenzen

* **Breite:** 40 MHz im 5-GHz-Band, im 2,4-GHz-Band nur mit der Entwickler-Datei. 80 MHz und mehr gibt es auf
  `main` nicht.
* **Gebündelte Rahmen:** Block Ack im Empfang und das Bündeln der Firmware beim Senden seit 4.3h (am Gerät belegt
  10.12.2026). Fenster höchstens 64; A-MSDU im A-MPDU wird nicht angeboten, einzelne A-MSDU entbündelt die Firmware.
* **802.11ac (VHT, 80 MHz) und die Bevorzugung von 5 GHz** sind seit 05.12. auf `main` (Merge von `fix/wlan-tempo`), am Gerät ungetestet, und sind am Gerät ungetestet. **802.11ax/be (HE/EHT), 160 MHz, 6 GHz** fehlen ganz.
* Stromsparen und Länderregeln sind ab Werk aus (oben, 4.3e). Das Land nennt nur die Firmware; was das BIOS dazu sagt, wird nicht gelesen.
* Beim Binden meldet der Kern `gen-iwl FEHLER: WLAN Stufe W1a: erkannt … Firmware-Ladung (W1b) folgt`
  (`gen_iwl.rs`), obwohl der Treiber danach läuft – die Meldung ist veraltet und kein Fehler.
* `ping` der Einstellungen (`ultar-shell` `sysx.rs`, HAL `IcmpSocket`) öffnet einen Roh-Socket und geht deshalb
  nur als root; Programme wie `iputils-ping` nehmen ohne root den ping-Socket.
* Durchsatz: 10.12.2026 1 GiB Download über `wlan0` mit 8,1 MB/s bei gestecktem Kabel (alles im Netz
  192.168.100.x ging über `wlan0`, der Standardweg über das Kabel). Das passte zu 64 KiB je Umlaufzeit (Schätzung,
  Umlaufzeit nicht gemessen). Seit 10.12. skaliert TCP das Fenster bis 1 MiB, bestätigt je Abfragerunde statt je
  Segment, und ein voller Datenring hält Pakete zurück statt sie zu verwerfen (`integration/kernel-tcp.md`) – am
  Gerät nicht gemessen (OFFEN-PLAN 8.3). Senden großer Mengen über WLAN ist nicht gemessen (ging wegen 4.3k nicht).
* Andere Intel-Karten (AX201) sind nie gelaufen; `wlan-start` erzwingt nur den Versuch.

## Prüfung

### Werkzeuge am Gerät

* `/sys/kernel/ultar/wlan` lesen: Zustand, gefundene Netze, Verlauf.
* Entwickler-Steuerung (schreiben): `scan`, `connect <bssid> <ssid> [wpa2]`, `disconnect`, `ping <a.b.c.d>`.
* Ganzer Weg wie die Einstellungen: `WLAN_KENNWORT=… wlan-beitreten /run/ultar/bus/desktop.sock <ssid>`
  (Beispiel in `system/services/ultar-netd/examples`; `WLAN_MERKEN=1` speichert das Netz).
* Test-Zugangspunkt: hostapd auf einem zweiten Rechner mit BE200 unter Linux (nur 2,4 GHz: die Karte darf auf
  5 GHz nicht von sich aus senden). Geprüft je Betriebsart: vier Anmeldungen (frisch, nach Neustart von `netd`,
  über die bestehende Verbindung, nach Trennen) mit Ping.

### WPA/WPA2 gemischt am Gerät

Ablauf für WPA/WPA2 gemischt (steht aus – am Gerät nie gelaufen):

1. Einstellungen: das gemischte Netz steht als „Geschützt“ in der Liste, nicht als „Nicht unterstützt“.
2. Beitreten; in `/sys/kernel/ultar/wlan` müssen im Verlauf stehen: `pairwise key 0 installed`,
   `tkip group key <1–3> installed`, `port open`; die Zustandszeile `state connected …`, darunter
   `group cipher tkip key <n> frames … michael failures 0 replays … refused 0`.
3. `frames` muss steigen, sobald der Router Rundsendungen schickt (ARP-Anfrage eines anderen Geräts nach der
   Adresse des Ultar-Rechners, z. B. `ping` von einem anderen Rechner im Netz nach `arp -d`). Bleibt `frames` bei 0
   und steigt `michael failures` oder `refused`, liest der Treiber den Empfangsdeskriptor für TKIP falsch – dann
   den Verlauf sichern. Ping zum Router und ins Internet muss in jedem Fall gehen (paarweise CCMP).
4. Verbindung über den Schlüsselwechsel des Routers halten (Gruppenschlüssel-Intervall, oft 3600 s): im Verlauf
   erscheint erneut `tkip group key <n> installed`, die Verbindung bleibt.
5. Trennen und neu verbinden, zum Repeater (reines WPA2) und zurück wechseln: kein Firmwarefehler beim Abbau
   (das Entfernen nennt dieselbe Chiffre wie das Anlegen).

### Datenpfad am Gerät

Nach 4.3h (Kern aus dem Zweig oder `main` nach dem Merge), am Beelink (server3) mit dem WLAN `Code-Craft-tech`,
Gegenstelle .68 im selben Netz; Kabel abziehen, damit alles über `wlan0` geht:

1. Beitreten (`WLAN_KENNWORT=… wlan-beitreten /run/ultar/bus/desktop.sock Code-Craft-tech`), dann
   `cat /sys/kernel/ultar/wlan`: `state connected`, `mode 802.11n …`, im Verlauf `power: always awake, keep-alive …`
   (fehlt die Zeile oder steht `power: command refused`, den Verlauf sichern).
2. `ping -c 20 192.168.100.1` als Benutzer und als root, dann `ping -c 20 1.1.1.1`: 0 % Verlust erwartet. Geht
   `ping` nicht, die Fehlermeldung notieren (ohne root ist ein `Operation not permitted` bzw. bei busybox
   `permission denied (are you root?)` beim Roh-Socket richtig). Ein laufendes `ping` muss mit Strg+C enden.
3. Router-Webseite im Browser oder `curl -sS -o /dev/null -w '%{http_code}\n' http://192.168.100.1/`. Eingehend
   (4.3l): auf Ultar die eigene Adresse lesen – `cat /sys/class/net/wlan0/ultar_ipv4` (`address=`, Zeilen `arp_…`)
   und `cat /sys/kernel/ultar/wlan` (Zeile `rx data … arp …`). Auf .68 mit `ip -br addr` und
   `ip route get <Adresse>` prüfen, über welche Schnittstelle .68 Ultar erreicht, dann
   `sudo tcpdump -eni <if> arp &`, `sudo ip neigh flush dev <if>` und `sudo arping -c 3 -I <if> <Adresse>`;
   danach beide Dateien auf Ultar erneut lesen. Deutung: steigt `arp_requests_for_me` nicht, aber
   `arp_requests_other` mit `arp_last_request` = eine andere Adresse, fragt .68 nach der falschen Adresse;
   steigen `arp_requests_for_me` und `arp_replies_sent`, aber `tcpdump` auf .68 zeigt keine Antwort, geht sie
   auf dem Funk oder im Zugangspunkt verloren (Verlauf sichern); steigt `arp_replies_refused`, hat die Karte
   abgelehnt; steigt nichts, erreicht die Frage den Kern nicht.
4. Durchsatz: eine große Datei laden (z. B. `curl -o /dev/null -w '%{speed_download}\n' <URL>`, auf Ultar
   `wget -O /dev/null <URL>`; `iperf3`, wenn vorhanden), Wert in MB/s notieren. Senden: auf .68
   `nc -l -p 9000 > /dev/null`, auf Ultar `dd if=/dev/zero bs=1M count=512 | nc 192.168.100.68 9000` mit `time`.
5. Danach erneut `cat /sys/kernel/ultar/wlan`: `inflight` bleibt klein (nicht nahe 256), `tx refused` steigt nicht
   mehr mit `tx queue full`, `tx data done … aggregated` > 0 (die Firmware bündelt), `bad index 0`,
   `rx sessions ≥ 1 accepted ≥ 1`, `declined` nur bei Anfragen ohne HT; `replayed` bleibt sehr
   klein (höchstens 0,1 % von `rx data unicast`; Gerät 11.12. unter Last: 431, HW-3 K5) und `unknown key 0`
   (steigt es mit dem Verkehr, verwirft der Wiederholschutz echte Rahmen – Verlauf sichern; `retry` nahe `replayed`
   heißt: Wiederholungen des Zugangspunkts, die Linux ebenso verwirft). Bleibt `aggregated` bei 0 und staut es
   trotzdem, den Verlauf sichern – dann meldet die Firmware die Bestätigungen anders als in Linux.

### Wo es zuletzt lief

* Linux: Tests von `ultar-iwl` gegen den Mitschnitt des Linux-Treibers (`src/trace_data.rs`), Tests von
  `ultar-netproto` und `ultar-netd` (Handschlag, WPA/WPA2 gemischt, MIC von Nachricht 3).
* Gerät (server3, 01./02.12.2026): Suche, WPA2, WPA3, WPA2/WPA3 gemischt, DHCP, Ping, Wiederverbinden, 40 MHz auf
  Kanal 36 mit 300 Mbit/s. Beitritt direkt nach Trennen oder Suche: 44 von 48 (Test `t16`, liegt nicht im
  Repository).
* Gerät (05.12.2026): Firmware und Netzsuche laufen; jede WPA2-Anmeldung an Zugangspunkten mit gefülltem „Key IV“
  scheiterte, behoben in bf4385d4; der Beitritt nach der Korrektur ist seit 10.12.2026 belegt (nächster Punkt).
* WPA/WPA2 gemischt mit TKIP-Gruppenschlüssel: gebaut und in Tests geprüft, am Gerät nicht.
* Gerät (10.12.2026, c107): WPA2 an `Code-Craft-tech` in 2,5 s, DHCP; danach staute der Datenverkehr (4.3h).
  Korrektur: Tests von `ultar-iwl` (Block-Ack-Meldung, Umordnen, Firmware-Befehle, Wiederholschutz), Kernbau, QEMU/TCG `nettest`
  (ping-Sockets, `netz-e2e.sh`).
* Gerät (10.12.2026 abends, Kern mit PR #87, Inhaber): 1 GiB über `wlan0` mit 8,1 MB/s, HTTP zum Router und zu .68,
  Ping des Kerns; `ssh` von .68 zu Ultar: Zeitüberschreitung (4.3l); busybox-`ping` als root hing (4.3j), `nc`
  brach nach 64 KB ab (4.3k). Logs auf .68 unter `/root/hwv-pr87/logs/`. Station wach und Zähler (4.3l): Tests
  von `ultar-iwl`, Kernbau – am Gerät nicht.
* Gerät (10.12.2026 spät, `main` 50e07367, Inhaber): 1 GiB Download mit 9,1 MB/s, 256 MiB Senden mit `nc` mit
  9,0 MB/s (Gegenstelle .68 selbst im WLAN), `ping` als root 20/20; Block Ack 2/2, 0 nicht entschlüsselt, alle
  verworfenen Rahmen auf `tid 0` sind Wiederholungen. `ssh` von .68 zu Ultar über WLAN: „No route to host“ (4.3l).

## Offen

* siehe OFFEN-PLAN 7.24 b – WLAN als Treiberprozess: Beleg am Gerät (Suche, Beitritt, Durchsatz, Absturz und
  Neustart des Prozesses), danach Vorgabe statt Schalter.
* siehe OFFEN-PLAN 4.3b – „4 von 48“ fehlgeschlagene Beitritte nachmessen.
* siehe OFFEN-PLAN 4.3c – 5 GHz bevorzugen, 802.11ac mit 80 MHz (auf `main` seit 05.12., am Gerät ungetestet).
* siehe OFFEN-PLAN 4.3d – gebündelte Rahmen (A-MPDU).
* siehe OFFEN-PLAN 4.3e – Stromsparen und Länderregeln am Gerät; 802.11ax/be, 160 MHz, 6 GHz (erst Aufzeichnung).
* siehe OFFEN-PLAN 4.3f – Zugangspunkt und Wechsel zwischen Zugangspunkten am Gerät.
* siehe OFFEN-PLAN 4.3g – veraltete Meldung „gen-iwl FEHLER … W1a“.
* siehe OFFEN-PLAN 4.3l – eingehende Verbindungen über `wlan0` (ARP-Zähler je Schnittstelle am Gerät lesen).
* siehe OFFEN-PLAN 4.3m – Kabel und WLAN zugleich: SSH gestört (Gerätebeleg; Pakete einer getrennten Karte).
* siehe OFFEN-PLAN B4 – Testreste und Test-Zugangspunkt auf .8.

## Verlauf

* 01.12.2026: Sitzungsschutz vor jedem Rahmen der Anmeldung (`air_time`); 40 MHz im 5-GHz-Band (a51ad3d7).
* 04.12.2026: WPA/WPA2 gemischt – Anlass war ein Router, dessen RSN-Element als Gruppen-Chiffre TKIP nennt und der
  deshalb als „nicht unterstützt“ in der Liste stand.
* 05.12.2026: MIC von EAPOL-Nachricht 3 über die empfangenen Bytes (bf4385d4).
* 10.12.2026: Datenpfad (4.3h) – Sendeplätze nach dem Index der Firmware frei (`BA_NOTIF`, SSN aus `TX_RESP`),
  eigene Folgenummern der Daten-TID, Block Ack im Empfang angenommen, ICMP-Echo-Sockets für `ping`;
  Wiederholschutz für empfangene Daten (4.3i: wiederholte Rahmen, CCMP-Paketnummer je TID).
* 10.12.2026 abends: Gerätebefund zu PR #87 – Datenpfad belegt (4.3h erledigt); Station bleibt wach
  (`MAC_PM_POWER_TABLE`, 4.3l), Empfangszähler für Rundrufe/ARP, verworfene Rahmen im Umordnen nach Grund;
  im Kern `setitimer`/`alarm` (4.3j) und blockierendes Senden auf Sockets (4.3k).
* 11.12.2026: `wlan0` meldet bei belegter Karte den letzten Verbindungsstand statt „getrennt“ (4.3m); vorher fiel
  `wlan0` dabei kurz aus der Wegetabelle und DHCP begann neu.
