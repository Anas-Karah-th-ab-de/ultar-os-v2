# Mehrere Netzkarten und Tonausgaben

Stand: 23.12.2026 (N4 Regel je Netz im Netzdienst, Zweig `offen/prod-fremd`, Linux) / 21.12.2026 (N3 Energiesparen, N7 DHCP-Server: Zweig `offen/fn6-verbund-netz`, Linux) / 11.12.2026 · geprüft gegen `main` 5f25456e (21.12.: `main` 93c369e mit dem Zweig) · Beleg: QEMU (Netz N1/N2: `netz-zwei.sh`, `zwei-netze-tap.sh`); Gerät nur für USB-Tonkarten (02.12.2026) – N1–N3 mit zwei Netzen am Gerät unbelegt

## Zweck

Beschreibt, wie das System mit mehreren Netzkarten und mehreren Tonausgaben zugleich umgeht: Routentabelle und
Metrik im Kern, Wahl der Karte im Netzdienst, Umschalten der Ausgabe im Tonserver. Plan und Regeln (Wegewahl wie
Windows, zuerst Netz, dann Ton) stehen im Projektdokument `claude/NETZ-TON-MEHRFACH.md` außerhalb des
Repositories; von dort stammen die Schrittnamen N1–N7 und T1–T2.

## Aufbau

| Schritt | Wo | Inhalt |
|---|---|---|
| **N1 Routentabelle im Kern** | `kernel/ultar-kern/src/route.rs` | jede Karte mit Adresse trägt ihr Netz; Standardweg über die Karte mit der kleinsten Metrik; zusätzliche Wege vom Netzdienst; alle Karten werden gelesen, ARP je Karte; eine Verbindung bleibt auf der Karte, mit deren Adresse sie begann |
| **N1b Mehrere Wege ins Internet zugleich** | `route.rs` `spread_from`, `socket.rs` `connect` | haben mehrere Karten einen Standardweg (Metrik höchstens 100 über der besten, also nicht „kein Internet“ oder getaktet), nehmen neue TCP-Verbindungen ins Internet sie reihum (WLAN und Kabel zusammen); bleiben zwei SYN über einen solchen Weg unbeantwortet, geht der Aufbau über den besten Weg und die Karte setzt eine Minute aus; Ziele im eigenen Netz, UDP und gebundene Sockets wie bisher (17.12.2026) |
| **N2 Automatische Metrik** | Kern | Grundwert nach Verbindungsgeschwindigkeit (Tabelle Windows 10+), Funk mit Aufschlag; folgt der Geschwindigkeit laufend; Zähler je Karte in `/proc/net/dev` |
| **N3 Wahl im Netzdienst** | `system/services/ultar-netd/src/metric.rs` | Metrik aus Geschwindigkeit, gemessener Rate, „kein Internet hinter dem Router“ (+1000), getaktet (+100), Energiesparen (WLAN +10), fester Wert; Wechsel erst bei 10 Punkten Vorsprung über 10 s, bei Ausfall sofort; die Internet-Prüfung läuft auf der gewählten Karte, ein Fehlschlag zählt 5 Minuten gegen sie |
| **T1 Ausgabe umschalten** | `ultar-audiod` | `audio.set_output` schaltet den laufenden Tonstrom auf die gewählte Karte; die Ströme der Programme laufen weiter; die Wahl gilt nach einem Neustart wieder |
| **T2 Gerät für Anrufe und je App** | `ultar-audiod/src/engine/sides.rs`, `src/routes.rs` | seit 24.12.2026: Anrufe (und ihr Klingeln) haben auf Wunsch eine eigene Ausgabe und ein eigenes Mikrofon, eine App eine eigene Ausgabe; mehrere Karten spielen zugleich, jede mit eigenem Mischer. Einstellungen › Ton |
| **USB-Tonkarten** | Treiber `kernel/ultar-kern/src/drivers/gen_xhci/uac.rs`, Logik `drivers/kernel/uac`, Tonserver `ultar-audiod/src/nodecards.rs` | jede USB-Tonkarte (Audio-Klasse 1.0) hat ihren Knoten `/dev/ultar/pcm-usb<N>`; der Tonserver listet die Knoten als Karten und wendet Lautstärke und Stumm selbst an; reine Mikrofone heißen `mic-usb<N>` |

### Schnittstellen

* `/sys/class/net/<if>/ultar_ipv4` (lesen): zusätzlich `metric=`, `metric_auto=`, `rx_bytes=`, `tx_bytes=`.
* `/sys/class/net/<if>/ultar_ipv4` (schreiben): `metric auto|<n>`, `route add|del <a.b.c.d>/<nn> [router] [metrik]`.
* `/proc/net/ultar_routes`: die Tabelle (`ziel/maske router karte metrik`); `ip route`/`ip addr` über Netlink zeigen
  alle Karten.
* HAL `Interfaces::set_metric`, `Interfaces::set_route`.

## Verhalten und Grenzen

* Verbindungszustand: eine Karte gilt nur als getrennt, wenn ihr Treiber das sagt – eine belegte WLAN-Karte oder
  eine unbeantwortete Frage an die E610-Firmware behält den letzten Stand (4.3m). Verliert eine Karte die Verbindung,
  fallen ihre Wege aus der Tabelle; Pakete ihrer Verbindungen nehmen dann die Standardroute einer anderen Karte.
* N3: die Regel kennt „getaktet“, Energiesparen, Datenlimit, Roaming und einen festen Wert des Nutzers. Angebunden
  ist seit 21.12.2026 Energiesparen: `ultar-netd` abonniert `power.state` (Regel in `bus-policy.toml`); im Profil
  „Sparen“ (von der Person oder vom Sparmodus bei schwacher Batterie gesetzt) bekommt WLAN den Aufschlag
  (`Mode::of_power`, `metric.rs`). „Getaktet“ und der feste Wert kommen seit 23.12.2026 aus der Regel des Netzes
  (N4, unten). Die
  Internet-Rate wird nicht gemessen (nur erreichbar / nicht erreichbar). Mehrere WLAN-Karten im Dienst: nicht gebaut.
* N4, Dienstseite gebaut (23.12.2026, `ultar-netd/src/rules.rs`): `net.set_rule` hält je Netz „getaktet“ und eine
  feste Metrik (1–999), `net.rules` nennt sie. Ein WLAN gilt nach seinem Namen (der Hotspot des Telefons bleibt
  getaktet, gleich über welche Karte), ein Kabel nach seiner Schnittstelle; „nicht getaktet, automatisch“ ist kein
  Eintrag, `net.forget` nimmt die Regel des WLANs mit, höchstens 128. Wirkung: `net.state.metered` sagt es für das Netz,
  das das Internet trägt (Updates und der Store warten damit), die Wahl der Karte rechnet +100 bzw. den festen Wert.
  Aufrufen darf es die Einstellungen-App; **eine Bedienung dafür gibt es nicht** (keine Tafel). Eine „Rolle“ je Netz ist
  nicht gebaut.
* N5 (Regeln je Zelle, Split-DNS) und N6 (Brandmauer je Schnittstelle): nicht gebaut.
* N7 (Hotspot/Router-Modus, Bündel): gebaut ist seit 21.12.2026 nur der DHCP-Server als Protokoll ohne Sockets
  (`ultar-netproto` `dhcp::server`: ein Netz, ein Bereich, das Gerät als Router und Namensserver; Angebot 60 s,
  abgelehntes Angebot bei Wahl eines anderen Servers, NAK für fremde oder besetzte Adressen, Schweigen für
  unbekannte Clients mit freier Adresse nach RFC 2131 4.3.2, DECLINE sperrt 10 min, RELEASE gibt frei, der Bereich
  begrenzt die Zahl der Clients). Kein Dienst nutzt ihn. Es fehlen Weiterleiten zwischen Karten mit NAT, der
  Anmelde-Teil eines Zugangspunkts (WPA2/WPA3), der AP-Modus im WLAN-Treiber (4.3f) und Bus/Einstellung.
* Ton T2 (24.12.2026): `audio.routes` nennt die Wahl, `audio.set_call_device`, `audio.set_app_output` setzen sie
  (`ultar-audiod.md`, „Mehrere Ausgaben“). Ein gewähltes Gerät, das nicht steckt, zählt nicht; der Ton läuft dann über die
  Standardausgabe weiter. Höchstens 4 Ausgaben neben der Standardausgabe zugleich. Die Schritte T3–T6 sind gestrichen
  (Entscheidung der Sitzung vom 24.12.2026, vom Inhaber änderbar; sie waren in diesem Repository nie definiert). USB-Audio-Klasse 2.0 wird seit 21./22.12.2026 gebunden (Taktquellen, 16/24/32 Bit; Rückmeldung asynchroner
  Ausgaben im Kern und im USB-Treiberprozess), nur mit Rechner-Tests belegt (`usb-treiber.md`).

## Prüfung

* QEMU: `tools/kern-test/netz-zwei.sh` (zwei Karten in zwei Netzen: beide Netze gleichzeitig, Metrik und gezogenes
  Kabel verschieben den Standardweg, Metrik setzen und „auto“ zurück); `zwei-netze-tap.sh` (Linux als Router und
  Gegenstelle über tap: zwei Netze oder ein gemeinsames, Verbindungen direkt und über den Router, 11.12.2026 grün);
  `netz-e2e.sh` (vier Kartentypen),
  `zell-netz-e2e.sh`; `usb-ton-e2e.sh` (USB-Tonkarten).
* Linux: Unit-Tests zu N3 (`metric.rs`, seit 21.12.2026 mit `the_power_saver_makes_wifi_dearer_and_cable_wins`) und
  T1 (Tonserver mit zwei Karten); T2 `ultar-audiod --lib` `engine_sides_tests` (7) und `--test routes_process` (2, echter
  Prozess, 24.12.2026); DHCP-Server `ultar-netproto` `dhcp::server` 7 Tests gegen den eigenen Client des
  Crates (Adresse, Router, Namensserver, Erneuerung, Bereich voll, Freigabe, Ablauf, DECLINE, NAK, anderer Server,
  Müll, falsche Konfiguration; Gegenprobe ohne DECLINE-Sperre rot), 21.12.2026.
* Gerät (Beelink, 02.12.2026, `docs/TREIBER-STAND.md` B1): USB-Headset spielt und nimmt auf, Kamera- und reines
  Mikrofon nehmen auf. N1–N3 mit Kabel und WLAN zugleich sowie das Umschalten der Ausgabe (T1) sind am Gerät
  nicht gelaufen.

## Offen

* siehe OFFEN-PLAN 8.2a – N3-Rest (Rate, mehrere WLAN-Karten).
* siehe OFFEN-PLAN 8.2b – N4–N6.
* siehe OFFEN-PLAN 8.1 – Hotspot (N7), nicht begonnen.
* siehe OFFEN-PLAN 8.2c – Ton T2 am Gerät mit zwei Tonkarten.
* siehe OFFEN-PLAN 4.1a – Mikrofonwahl speichern (4.1b USB-Audio-Klasse 2.0: Erledigt, Gerätetest entfällt).
* siehe OFFEN-PLAN 1.2b – zwei Netze und Ton-Ausgabe am Gerät prüfen.
* siehe OFFEN-PLAN 4.3m – Kabel und WLAN zugleich am Gerät (SSH gestört).
