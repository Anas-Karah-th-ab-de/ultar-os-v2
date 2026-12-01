# WLAN (Intel BE200) auf dem Ultar-Kern

Stand 01.12.2026. Am Beelink server3 mit dem WLAN „Ak“ (5 GHz, Kanal 149, WPA2/WPA3-Mischbetrieb) geprüft.

## Was läuft

| Teil | Stand |
|---|---|
| Firmware-Start | Firmware `iwlwifi-gl-c0-fm-c0-c107`, eingebettetes PNVM, INIT_COMPLETE, NVM (2×2), MAC aus den CSR |
| Grundeinstellungen | Antennen, Bluetooth-Koexistenz, SoC, Suche, Gerätestrom, Land „ZZ“ (Weltregeln), MAC- und Link-Kontext |
| Netzsuche | alle Kanäle 2,4 GHz 1–13 und 5 GHz 36–165, DFS-Kanäle nur hörend; 13–22 Netze in Reichweite gefunden |
| Verbinden | offene Authentisierung, Assoziation (klassische QoS-Station, 20 MHz, bis 54 Mbit/s), Link nach den WMM-Werten des Zugangspunkts |
| WPA2-Personal | Handschlag in `ultar-netd` (vorhandener Supplicant aus `ultar-netproto`) über nl80211-Kontroll-Port; CCMP-Schlüssel (paarweise und Gruppe) in der Karte, Ver- und Entschlüsselung in der Hardware |
| Adresse | DHCP-Client des Kerns auf `wlan0`, sobald der Port offen ist (geprüft: 172.25.88.2/24 vom Router des Netzes) |
| Datenverkehr | Ping über `wlan0` zum Router (6 ms) und ins Internet (8.8.8.8, 69–96 ms), auch nach einer Suche während der Verbindung |
| Einstellungen | `netd` meldet `net.wifi` = verbunden mit Netzname, Signal, Adresse, Router (Weg der Einstellungen-App) |
| Dienst endet | schließt `netd` seinen nl80211-Socket, endet die Verbindung (wie Linux bei `SOCKET_OWNER`) |

## Aufbau

```
Einstellungen ──bus net.join──▶ ultar-netd ──nl80211 (Generic Netlink)──▶ Kern genl.rs
                                 (WPA2-Handschlag,                        │
                                  gespeicherte Netze)                     ▼
                                                     drivers/iwl_dev.rs  (Zustand, Rahmenweg, Ereignisse)
                                                     drivers/iwl_link.rs (Verbinden, Schlüssel, Abbau)
                                                     drivers/iwl_trans.rs (Ringe, DMA, Befehle)
                                                     drivers/iwl_boot.rs  (Firmware-Start)
                                                     drivers/kernel/iwl   (ultar-iwl: Befehle, 802.11, RX – rein, getestet)
```

* **ultar-iwl** (`drivers/kernel/iwl`): Nutzlasten der Firmware-Befehle (MAC/Link/Station/PHY/Ratensteuerung/
  Warteschlangen/Schlüssel/Suche v18), 802.11-Rahmen (Bakeninhalt, Authentisierung, Assoziation,
  Ethernet ↔ QoS-Daten), Empfangsdeskriptoren und Sendeergebnisse. Die Tests prüfen gegen einen Mitschnitt
  des Linux-Treibers mit derselben Karte und Firmware (`src/trace_data.rs`, Schlüssel durch Muster ersetzt).
* **Kern**: `iwl_trans.rs` – Empfangsring mit Wiederverwendung der Puffer, Befehlsring, Sende-Warteschlangen
  (TFD, Bytezähler); `iwl_dev.rs`/`iwl_link.rs` – Ablauf; `genl.rs` – Controller und nl80211-Teil
  (GET_INTERFACE, TRIGGER_SCAN, GET_SCAN, CONNECT, DISCONNECT, CONTROL_PORT_FRAME, NEW_KEY, SET_STATION,
  GET_STATION; Ereignisse an die Gruppen `scan`/`mlme`, EAPOL an den Besitzer); `rtnl.rs` – Netlink-Sockets
  mit Gruppen (`NETLINK_ADD_MEMBERSHIP`); `/sys/class/net/wlan0/wireless` wie Linux.
* **netd**: `UltarIp` – auf dem Ultar-Kern holt der Kern die Adresse; `netd` liest sie über die HAL
  (`ultar_ipv4`) zurück statt selbst DHCP zu sprechen.

## Prüfen am Gerät

Voraussetzung: `/data/ultar/entwickler/wlan-start` (der Treiber startet die Karte nur dann).

* `/sys/kernel/ultar/wlan` lesen: Zustand, gefundene Netze, Verlauf.
* Entwickler-Steuerung (schreiben): `scan`, `connect <bssid> <ssid> [wpa2]`, `disconnect`, `ping <a.b.c.d>`.
* Ganzer Weg wie die Einstellungen: `WLAN_KENNWORT=… wlan-beitreten /run/ultar/bus/desktop.sock <ssid>`
  (Beispiel in `system/services/ultar-netd/examples`).

## Offen

* **Neu verbinden nach dem Trennen am Gerät bestätigen**: der Abbau folgt jetzt der Reihenfolge des
  Linux-Treibers (Mitschnitt eines Trennens); vorher stürzte die Firmware beim zweiten Entfernen des
  Sitzungsschutzes ab (UMAC 0x201010a3). Die Korrektur ist gebaut, am Gerät noch nicht gelaufen.
* WPA3 (SAE): `netd` kann nur WPA2-PSK; reine WPA3-Netze werden als „nicht unterstützt“ gemeldet.
* Höhere Raten: HT/VHT/HE/EHT (40–320 MHz, MIMO, A-MPDU/A-MSDU) – erste Stufe ist 802.11a/g.
* Wiederanlauf der Firmware nach einem Absturz (heute: Karte bis zum Neustart aus).
* Stromsparen (Power-Save), Roaming, Hintergrundsuche, Landeskennung aus der Plattform statt „ZZ“.
* Start der Karte ohne Entwickler-Datei (`wlan-start`) – nach dem Wiederanlauf-Baustein.
