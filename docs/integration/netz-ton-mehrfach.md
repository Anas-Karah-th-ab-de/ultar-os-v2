# Mehrere Netzkarten und Tonausgaben

Stand 01.12.2026. Plan und Regeln: Projektdokument `NETZ-TON-MEHRFACH.md` (Wegewahl wie Windows, zuerst Netz, dann Ton).

## Was gebaut ist

| Schritt | Stand | Geprüft |
|---|---|---|
| **N1 Routentabelle im Kern** (`kernel/ultar-kern/src/route.rs`) | jede Karte mit Adresse trägt ihr Netz; Standardweg über die Karte mit der kleinsten Metrik; zusätzliche Wege vom Netzdienst; alle Karten werden gelesen, ARP je Karte; eine Verbindung bleibt auf der Karte, mit deren Adresse sie begann | QEMU, zwei Karten in zwei Netzen (`tools/kern-test/netz-zwei.sh`): beide Netze gleichzeitig, Metrik und gezogenes Kabel verschieben den Standardweg; `netz-e2e.sh` (vier Kartentypen) und `zell-netz-e2e.sh` unverändert grün |
| **N2 Automatische Metrik** | Grundwert nach Verbindungsgeschwindigkeit (Tabelle Windows 10+), Funk mit Aufschlag; folgt der Geschwindigkeit laufend; Zähler je Karte in `/proc/net/dev` | im selben Test (Metrik setzen, „auto“ zurück) |
| **N3 Wahl im Netzdienst** (`ultar-netd/src/metric.rs`) | Metrik aus Geschwindigkeit, gemessener Rate, „kein Internet hinter dem Router“ (+1000), getaktet (+100), Energiesparen (WLAN +10), fester Wert; Wechsel erst bei 10 Punkten Vorsprung über 10 s, bei Ausfall sofort; die Internet-Prüfung läuft auf der gewählten Karte, ein Fehlschlag zählt 5 Minuten gegen sie | Unit-Tests |
| **T1 Tonserver: Ausgabe wirklich umschalten** (`ultar-audiod`) | `audio.set_output` schaltet den laufenden Tonstrom auf die gewählte Karte (vorher nur Lautstärke/Stumm); die Ströme der Programme laufen weiter; die Wahl gilt nach einem Neustart wieder | Unit-Test mit zwei Karten |

## Schnittstellen

* `/sys/class/net/<if>/ultar_ipv4` (lesen): zusätzlich `metric=`, `metric_auto=`, `rx_bytes=`, `tx_bytes=`.
* `/sys/class/net/<if>/ultar_ipv4` (schreiben): `metric auto|<n>`, `route add|del <a.b.c.d>/<nn> [router] [metrik]`.
* `/proc/net/ultar_routes`: die Tabelle (`ziel/maske router karte metrik`); `ip route`/`ip addr` über Netlink zeigen alle Karten.
* HAL `Interfaces::set_metric`, `Interfaces::set_route`.

## Offen (ehrlich)

* **N3-Rest**: Quellen für „getaktet“, Energiesparmodus, Datenlimit, Roaming und festen Wert des Nutzers sind in der Regel
  vorgesehen, aber noch nicht an `ultar-settingsd` angebunden; Messung der Internet-Rate fehlt (nur erreichbar/nicht
  erreichbar); mehrere WLAN-Karten im Dienst.
* **N4** Einstellungen (Rolle, Metrik, getaktet je Netz), **N5** Regeln je Zelle und Split-DNS, **N6** Brandmauer je Schnittstelle.
* **N7 Hotspot/Router-Modus, Bündel**: nicht begonnen. Braucht Weiterleiten zwischen Karten mit NAT, einen DHCP-Server,
  den Anmelde-Teil eines Zugangspunkts (WPA2/WPA3) und den AP-Modus im WLAN-Treiber (nur am Gerät prüfbar).
* **Ton**: seit 02.12.2026 hat jede USB-Tonkarte ihren Knoten `/dev/ultar/pcm-usb<N>` (Treiber `gen_xhci/uac.rs`,
  Logik `drivers/kernel/uac`); der Tonserver listet die Knoten als Karten (`nodecards.rs`) und wendet Lautstärke und
  Stumm selbst an. In QEMU geprüft (`usb-ton-e2e.sh`), am Gerät noch nicht. T2 (Standard-/Kommunikationsgerät, Gerät je App), T3–T6 offen.
* Am Gerät (Beelink mit Kabel + WLAN) ist N1–N3 noch nicht gelaufen.
