# WLAN (Intel BE200) auf dem Ultar-Kern

Stand 04.12.2026 (WPA/WPA2 gemischt: gebaut, am Gerät noch offen). Am Beelink server3 geprüft: mit dem WLAN „Ak“ (5 GHz, Kanal 149) und mit einem eigenen
Test-Zugangspunkt (hostapd auf dem zweiten Beelink, 2,4 GHz) in den Betriebsarten WPA2, WPA3 und WPA2/WPA3 gemischt.

## Was läuft

| Teil | Stand |
|---|---|
| Start | geprüfte Karten („Wi-Fi 7 BE200“) starten von selbst; `/data/ultar/entwickler/wlan-aus` schaltet ab, `wlan-start` erzwingt den Start anderer Intel-Karten |
| Firmware-Start | Firmware `iwlwifi-gl-c0-fm-c0-c107`, eingebettetes PNVM, INIT_COMPLETE, NVM (2×2), MAC aus den CSR |
| Wiederanlauf | stürzt die Firmware ab, startet der Treiber sie neu (frühestens alle 3 s, höchstens 5-mal in Folge ohne gelungene Verbindung); `netd` verbindet danach wieder |
| Netzsuche | alle Kanäle 2,4 GHz 1–13 und 5 GHz 36–165, DFS-Kanäle nur hörend; bei bestehender Verbindung in Abschnitten (rund 8 s statt 3,5 s), Ping währenddessen 12/12 |
| Verbinden | Authentisierung, Assoziation, Link nach den WMM-Werten des Zugangspunkts; „später erneut“ (Status 30) wird abgewartet; Anmeldung in 50–80 ms |
| WPA2-Personal | Handschlag in `ultar-netd` über den nl80211-Kontroll-Port; CCMP-Schlüssel (paarweise und Gruppe) in der Karte |
| WPA/WPA2 gemischt | Router-Betriebsart „WPA/WPA2-Personal“ (RSN-Element und WPA-Element): Beitritt immer über die WPA2-Hälfte – RSN, AKM PSK, paarweise nur CCMP; das Netz zählt als WPA2-Personal, Kennwort und gespeicherter Schlüssel sind dieselben. Sendet der Zugangspunkt seine Rundsendungen mit TKIP (Gruppen-Chiffre TKIP), entschlüsselt die Firmware sie mit dem TKIP-Gruppenschlüssel (nur Empfang). **Gebaut und in Tests geprüft, am Gerät noch nicht** (siehe „WPA/WPA2 gemischt“ unten) |
| WPA3-Personal | SAE (Gruppe 19) in `ultar-netd`, Authentisierungsrahmen über nl80211 AUTHENTICATE/ASSOCIATE; AKM 8 (KDF-SHA256, AES-CMAC); geschützte Verwaltungsrahmen (BIP-CMAC-128, geschütztes Abmelden, SA Query in beide Richtungen). Mischnetze: WPA3 zuerst, sonst WPA2. Ein falsches Kennwort wird als solches gemeldet |
| 802.11n (Wi-Fi 4) | HT-Raten mit zwei Strömen, kurzem Schutzintervall, LDPC/STBC auf 20 MHz: bis 144 Mbit/s (vom Zugangspunkt in beide Richtungen als MCS 15 gemessen). Ohne HT-Zugangspunkt bleibt es bei 802.11a/g (54 Mbit/s) |
| Adresse | DHCP-Client des Kerns auf `wlan0`, sobald der Port offen ist |
| Datenverkehr | Ping über `wlan0` zum Router und ins Internet, auch nach einer Suche während der Verbindung |
| Trennen und neu verbinden | Abbau in der Reihenfolge des Linux-Treibers; Beitritt über eine bestehende Verbindung; nach Neustart von `netd`; verliert der Zugangspunkt die Verbindung (verpasste Baken, Neustart des Zugangspunkts), endet sie sauber und ein gespeichertes Netz kommt von selbst zurück |
| Einstellungen | `netd` meldet `net.wifi` = verbunden mit Netzname, Signal, Adresse, Router (Weg der Einstellungen-App) |
| Dienst endet | schließt `netd` seinen nl80211-Socket, endet die Verbindung (wie Linux bei `SOCKET_OWNER`) |

## Aufbau

```
Einstellungen ──bus net.join──▶ ultar-netd ──nl80211 (Generic Netlink)──▶ Kern genl.rs
                                 (SAE, WPA2/WPA3-Handschlag,              │
                                  gespeicherte Netze)                     ▼
                                                     drivers/iwl_dev.rs  (Zustand, Rahmenweg, Ereignisse)
                                                     drivers/iwl_link.rs (Verbinden, Schlüssel, Abbau)
                                                     drivers/iwl_keys.rs (Gruppenschlüssel, TKIP-Empfang: Wiederholschutz, Zähler)
                                                     drivers/iwl_ht.rs   (802.11n nach der Assoziation)
                                                     drivers/iwl_trans.rs (Ringe, DMA, Befehle)
                                                     drivers/iwl_boot.rs  (Firmware-Start)
                                                     drivers/kernel/iwl   (ultar-iwl: Befehle, 802.11, RX – rein, getestet)
```

* **ultar-iwl** (`drivers/kernel/iwl`): Nutzlasten der Firmware-Befehle (MAC/Link/Station/PHY/Ratensteuerung/
  Warteschlangen/Schlüssel/Suche v18), 802.11-Rahmen (Bakeninhalt, Authentisierung, Assoziation,
  Ethernet ↔ QoS-Daten, SA Query), 802.11n (`ht.rs`: eigene Fähigkeiten, Werte des Zugangspunkts,
  Ratensteuerung), Empfangsdeskriptoren und Sendeergebnisse. Die Tests prüfen gegen einen Mitschnitt
  des Linux-Treibers mit derselben Karte und Firmware (`src/trace_data.rs`, Schlüssel durch Muster ersetzt).
* **Kern**: `iwl_trans.rs` – Empfangsring mit Wiederverwendung der Puffer, Befehlsring, Sende-Warteschlangen
  (TFD, Bytezähler); `iwl_dev.rs`/`iwl_link.rs` – Ablauf; `genl.rs` – Controller und nl80211-Teil
  (GET_INTERFACE, TRIGGER_SCAN, GET_SCAN, CONNECT, AUTHENTICATE, ASSOCIATE, DISCONNECT,
  CONTROL_PORT_FRAME, NEW_KEY, SET_STATION, GET_STATION; Ereignisse an die Gruppen `scan`/`mlme`, EAPOL und
  Authentisierungsrahmen an den Besitzer – jedes Ereignis weckt wartende `poll()`); `rtnl.rs` – Netlink-Sockets
  mit Gruppen (`NETLINK_ADD_MEMBERSHIP`); `/sys/class/net/wlan0/wireless` wie Linux.
* **netd**: `UltarIp` – auf dem Ultar-Kern holt der Kern die Adresse; `netd` liest sie über die HAL
  (`ultar_ipv4`) zurück statt selbst DHCP zu sprechen.

## Prüfen am Gerät

* `/sys/kernel/ultar/wlan` lesen: Zustand, gefundene Netze, Verlauf.
* Entwickler-Steuerung (schreiben): `scan`, `connect <bssid> <ssid> [wpa2]`, `disconnect`, `ping <a.b.c.d>`.
* Ganzer Weg wie die Einstellungen: `WLAN_KENNWORT=… wlan-beitreten /run/ultar/bus/desktop.sock <ssid>`
  (Beispiel in `system/services/ultar-netd/examples`; `WLAN_MERKEN=1` speichert das Netz).
* Test-Zugangspunkt: hostapd auf einem zweiten Rechner mit BE200 unter Linux (nur 2,4 GHz: die Karte darf auf
  5 GHz nicht von sich aus senden). Geprüft je Betriebsart: vier Anmeldungen (frisch, nach Neustart von `netd`,
  über die bestehende Verbindung, nach Trennen) mit Ping.

## Fehler, die auf dem Weg lagen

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

## Offen

* **40 MHz (und breiter)**: gebaut für 802.11n (Kanal des Links, Ratensteuerung), aber an keinem Zugangspunkt
  geprüft – der Test-Zugangspunkt darf im vollen 2,4-GHz-Band nicht auf 40 MHz gehen und auf 5 GHz nicht
  senden. Bis dahin bleibt es bei 20 MHz; `/data/ultar/entwickler/wlan-40mhz` schaltet 40 MHz zum Prüfen ein.
* **Gebündelte Rahmen (A-MPDU, Block Ack)**: Sitzungen des Zugangspunkts werden abgelehnt, Rahmen gehen einzeln –
  die HT-Raten gelten, der Durchsatz bleibt darunter. Dazu fehlt das Umordnen im Empfang.
* **802.11ac/ax/be (VHT/HE/EHT)**, A-MSDU.
* Stromsparen (Power-Save), Roaming, Hintergrundsuche, Landeskennung aus der Plattform statt „ZZ“.
* Durchsatzmessung über TCP: der Kern leitet Sockets über die aktive Netzkarte; mit Kabel am Gerät geht nur
  der Ping des Kerns gezielt über `wlan0`.

## Beitritt gleich nach Trennen oder Suche (01.12.2026)

Vor jedem Rahmen der Anmeldung stellt der Treiber sicher, dass ein Sitzungsschutz läuft und der Funk auf dem Kanal
steht (`air_time`); ein abgelaufener oder von der Firmware nicht eingeplanter Schutz wird neu angefordert. Die Meldung
SESSION_PROTECTION gilt nur noch bei „Erfolg“ und „Beginn“ als laufend. Am Gerät (server3, WPA3, Test `t16`): 4 Läufe
mit je 12 Beitritten direkt nach Trennen am Dienst vorbei bzw. direkt nach einer Suche – 44 von 48 gut, kein
Firmwarefehler, der Zugangspunkt meldet kein einziges „did not acknowledge authentication response“ mehr, im Kern kein
abgebrochener Versuch. Die 4 fehlgeschlagenen Beitritte scheitern im Dienst, bevor der Kern einen Versuch beginnt
(Ursache noch nicht eingegrenzt; der Test greift am Dienst vorbei in den Kern, was im Betrieb nicht vorkommt).

## WPA/WPA2 gemischt (04.12.2026)

Anlass: das WLAN eines D-Link-Routers in der Betriebsart „WPA/WPA2-Personal“ stand als „nicht unterstützt“ in der
Liste. Ursache: sein RSN-Element nennt als Gruppen-Chiffre TKIP (die alten WPA-Geräte müssen die Rundsendungen
lesen können), und `ultar-netproto` ließ als WPA2-Personal nur die Gruppen-Chiffre CCMP gelten.

Was jetzt gilt:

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

Prüfen am Gerät (steht aus – hier lief weder die Karte noch ein Funk-Test):

1. Einstellungen: „Code-Craft-tech“ steht als „Geschützt“ in der Liste, nicht mehr als „Nicht unterstützt“.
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
