# Mehrere Netzkarten und Tonausgaben

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 25.12.2026 (N3 Internet-Rate und mehrere WLAN-Karten, N5 Regeln je App und getrennte Namensauflösung, N6 Brandmauer je Karte, Rolle je Netz, N7 Internet teilen: Zweig `offen/w4-netz`, Linux und QEMU/KVM) / 23.12.2026 (N4 Regel je Netz im Netzdienst, Zweig `offen/prod-fremd`, Linux) / 21.12.2026 (N3 Energiesparen, N7 DHCP-Server: Zweig `offen/fn6-verbund-netz`, Linux) / 11.12.2026 · geprüft gegen `main` 5f25456e (21.12.: `main` 93c369e mit dem Zweig) · Beleg: QEMU (Netz N1/N2: `netz-zwei.sh`, `zwei-netze-tap.sh`); Gerät nur für USB-Tonkarten (02.12.2026) – N1–N3 mit zwei Netzen am Gerät unbelegt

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
| **N3 Internet-Rate** | `ultar-netd/src/rate.rs`, `internet.rs` | die Rate einer vollen Leitung aus dem, was ohnehin geladen wird (unten); `net.rates` |
| **N3 mehrere WLAN-Karten** | `ultar-netd/src/wifi/cards.rs`, `wifi_cards.rs` | je Karte ein eigener WLAN-Kern, gemeinsame gespeicherte Netze; `net.wifi_cards`, `net.leave` |
| **N4 Rolle je Netz** | `ultar-netd/src/rules.rs`, `metric.rs` | `net.set_rule`: getaktet, feste Metrik, Rolle, Vertrauen, Namensendungen je Netz |
| **N5 Regeln je App** | Kern `karten.rs`, `drivers/kernel/firewall/src/karte.rs` (`nutzer <uid> nur …\|aus`); Dienst `guard.rs` | welche Netze eine App benutzt: `net.set_app_rule` |
| **N5 getrennte Namensauflösung** | Dienst `names.rs` (`127.0.0.53`), Kern `socket/names.rs`, Protokoll `ultar-netproto/src/names.rs` | Namen einer Endung fragt das Netz, dem sie gehören; eine App fragt nur in ihren Netzen |
| **N6 Brandmauer je Karte** | Kern `karten.rs` (`karte <name> zu`); Dienst `guard.rs` | ein fremdes Netz erreicht nichts, auch keinen geöffneten Port |
| **N7 Internet teilen** | Kern `weiter.rs` mit `drivers/kernel/nat`; Dienst `ultar-netd/src/hotspot.rs`, `hotspot/{desk,subnet,air}.rs`, `names.rs`; Oberfläche `apps/ultar-settings/src/view/net_share.rs` | Geräte hinter einer Karte nutzen das Internet dieses Geräts: Adressen, Namen und Weg hinaus (unten); `net.set_hotspot`, `net.hotspot` |
| **T1 Ausgabe umschalten** | `ultar-audiod` | `audio.set_output` schaltet den laufenden Tonstrom auf die gewählte Karte; die Ströme der Programme laufen weiter; die Wahl gilt nach einem Neustart wieder |
| **T2 Gerät für Anrufe und je App** | `ultar-audiod/src/engine/sides.rs`, `src/routes.rs` | seit 24.12.2026: Anrufe (und ihr Klingeln) haben auf Wunsch eine eigene Ausgabe und ein eigenes Mikrofon, eine App eine eigene Ausgabe; mehrere Karten spielen zugleich, jede mit eigenem Mischer. Einstellungen › Ton |
| **USB-Tonkarten** | Treiber `kernel/ultar-kern/src/drivers/gen_xhci/uac.rs`, Logik `drivers/kernel/uac`, Tonserver `ultar-audiod/src/nodecards.rs` | jede USB-Tonkarte (Audio-Klasse 1.0) hat ihren Knoten `/dev/ultar/pcm-usb<N>`; der Tonserver listet die Knoten als Karten und wendet Lautstärke und Stumm selbst an; reine Mikrofone heißen `mic-usb<N>` |

### Schnittstellen

* `/sys/class/net/<if>/ultar_ipv4` (lesen): zusätzlich `metric=`, `metric_auto=`, `rx_bytes=`, `tx_bytes=`.
* `/sys/class/net/<if>/ultar_ipv4` (schreiben): `metric auto|<n>`, `route add|del <a.b.c.d>/<nn> [router] [metrik]`,
  `internet an|aus` (gelesen als `internet=an|aus`): ist der Router dieses Netzes ein Weg ins Internet?
* `/proc/ultar/firewall`: `karte <name> zu|offen`, `nutzer <uid> nur <karte>[,…]|aus|frei` (höchstens 16 Karten, 256 Benutzer,
  8 Karten je Benutzer). Jede geschriebene Zeile gilt sofort, eine falsche wird dem Schreiber gemeldet (`EINVAL`).
* Bus: `net.rules`/`net.set_rule` (`NetworkRule`, Version 2), `net.app_rules`/`net.set_app_rule`, `net.rates`, `net.wifi_cards`,
  `net.leave`. Aufrufen darf sie die Einstellungen-App.
* `/run/ultar/launcher/app-ids.toml`: der Starter schreibt, welche App welcher Benutzer ist (`20003 = "photos"`); der Netzdienst
  nimmt die Liste nur von Benutzer 805 oder root, wenn niemand sonst sie schreiben darf, und nur Nummern der Apps.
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
  (N4, unten).
* **Internet-Rate (N3):** gemessen wird nie mit eigenem Verkehr – auf einem getakteten Netz verbietet sich das. Der Dienst
  zählt, was über die gewählte Karte kommt (alle 3 s). Läuft ein Download gleichmäßig (drei Fenster in 20 %, ab 1 Mbit/s),
  fragt er die Dauer einer Verbindung zur Prüfadresse: dauert sie deutlich länger als auf der ruhigen Leitung (20 ms und um die
  Hälfte), warten andere an der vollen Leitung, und die Rate ist ihre Grenze. Sonst sagt der Download nur etwas über
  die Gegenstelle und zählt nicht. Kommt später mehr, gilt das; nach einem Tag ist sie vergessen (nur im Speicher). Zwei
  Karten hinter demselben Router teilen sie. In der Wahl zählt sie, wenn sie unter der Verbindungsgeschwindigkeit liegt.
  Grenze: eine Leitung, deren Router die Warteschlange kurz hält, bleibt unbekannt.
* **Mehrere WLAN-Karten (N3):** jede bekommt ihren WLAN-Kern (höchstens 4), alle auf einem Faden, mit denselben gespeicherten
  Netzen. Ein Beitritt geht an die Karte, die schon in diesem Netz ist, sonst an eine freie, die es sieht, sonst an die, die es am
  besten hört. Keine zwei Karten treten demselben Netz bei; was die Person an einer Karte verlässt (`net.leave`), nimmt keine
  andere von selbst. `net.wifi` und `net.state` zeigen die Karte, die das Internet trägt, sonst die erste verbundene;
  `net.wifi_cards` alle. Eine gesteckte oder gezogene Karte bemerkt der Dienst beim nächsten Blick (3 s). Der Kern selbst
  treibt heute genau eine WLAN-Karte (`wlan.md`): mit zweien ist es nur gegen gespielte Karten geprüft.
* N4, Dienstseite gebaut (23.12.2026, `ultar-netd/src/rules.rs`): `net.set_rule` hält je Netz „getaktet“ und eine
  feste Metrik (1–999), `net.rules` nennt sie. Ein WLAN gilt nach seinem Namen (der Hotspot des Telefons bleibt
  getaktet, gleich über welche Karte), ein Kabel nach seiner Schnittstelle; „nicht getaktet, automatisch“ ist kein
  Eintrag, `net.forget` nimmt die Regel des WLANs mit, höchstens 128. Wirkung: `net.state.metered` sagt es für das Netz,
  das das Internet trägt (Updates und der Store warten damit), die Wahl der Karte rechnet +100 bzw. den festen Wert.
  Aufrufen darf es die Einstellungen-App; die Bedienung baut der Bereich „ober“.
* **Rolle je Netz (N4, seit 25.12.2026):** `Auto`; `Internet` – das Internet geht hierüber, sooft es dieses Netz hat (kein anderes
  teilt sich die Verbindungen); `Backup` – nur solange kein anderes es trägt (+500); `LocalOnly` – nur seine eigenen Geräte
  (Maschinen, Kameras): der Kern nimmt seinen Router nicht als Weg (`internet aus`), seine Namensserver gelten nicht für alle.
* **Vertrauen (N6):** `Public` schließt die Karte: nichts Ungefragtes kommt herein, auch kein geöffneter Port (Verbund,
  Entwicklerzugang, Druckersuche) und kein Ping; Antworten auf eigene Verbindungen kommen. `Auto` hält ein **offenes WLAN** für
  fremd, alles andere für das eigene; `Home` öffnet auch ein offenes WLAN. Die Regel hängt am Netz, der Dienst rechnet sie bei
  jedem Wechsel auf die Karte um.
* **Regeln je App (N5):** `Any`, `Unmetered` (nicht über ein getaktetes Netz), `Only([…])`, `Blocked`. Jede App ist ein eigener
  Benutzer, so hält der Kern sie: ein Socket der App verlässt das Gerät nur über ihre Karten – auch wenn das Internet anders geht,
  auch bei Verbindungen von vor der Regel (sie enden mit `ENETUNREACH`), auch aus einer Zelle oder einem Benutzer-Namensraum. Ist
  keines ihrer Netze da, hat sie keines. Die Loopback bleibt. Das VPN zählt als das Netz, über das es geht, oder für sich
  (`NetworkId::Vpn`). Eine neu installierte App nimmt ihre Regel mit. `net.app_rules` sagt mit `enforced`, ob der Kern sie hält.
* **Namen (N5):** `domains` einer Regel (`firma.example`, auch `*.firma.example`): diese Endungen fragt das Gerät im Netz der Regel,
  gleich welches das Internet trägt; auch für das VPN. Eine App mit eigenen Netzen fragt nur dort (sonst verriete ihr Name, was sie
  tut, an ein Netz, das sie nicht benutzen darf). Nur solange eine solche Regel gilt, läuft dafür der Namensdienst
  `127.0.0.53:53` im Netzdienst und steht in `resolv.conf`; sonst fragen die Programme die Server des Netzes selbst. Der Kern lässt jede
  Zelle mit Netz an diese eine Adresse und schreibt in die Absenderadresse, wer fragt (`127.128.0.0/9` + Benutzer); nur wer
  `NET_ADMIN` hat, kann dort lauschen. Jede Frage geht mit eigener Nummer und eigenem Port hinaus; nichts wird gespeichert oder
  protokolliert. Grenze: über IPv6 kann die Karte nicht mit gewählt werden, gefragt wird dort nur ohne IPv4-Server.
* **Internet teilen (N7, seit 25.12.2026):** `teilen an|lan|aus` in `/sys/class/net/<karte>/ultar_ipv4` macht eine Karte zu
  einer mit Gästen. Der Kern übersetzt ihre Adressen (`ultar-nat`: TCP, UDP, Echo; IPv4) und führt sie nach den Regeln einer
  App mit „nur Internet“: weder auf dieses Gerät noch in seine Netze (`lan`: diese doch), nicht an einer Sperre und nicht am VPN
  vorbei; steht der Tunnel, gehen sie hindurch. Als Heimnetz gilt auch, was mit öffentlichen Adressen am Netz einer Karte hängt.
  Von außen kommen nur Antworten herein. Teile von Datagrammen und IPv6 gehen nicht weiter.
  * **Kein zweiter Router:** Vor dem Teilen fragt der Kern an diesem Kabel 8 s lang selbst nach einer Adresse. Antwortet jemand,
    bleibt das Kabel, wie es ist (`other_router`). Ein gezogenes Kabel wird neu gefragt.
  * **Adressen und Namen:** ein `/24`, das keines der eigenen Netze berührt (zuerst `10.42.0.0/24`, bei einem Zusammenstoß ziehen die
    Gäste um); DHCP-Server `ultar-netproto` `dhcp::server`, Namen über den Namensdienst dieses Geräts. Nur diese Ports nimmt die
    Karte der Gäste an (`karte <name> nimmt …`), an der Adresse des Dienstes und nur für seinen Benutzer.
  * **WLAN:** Die Karte wird erst geteilt und bekommt ihre Adresse, dann kommt ihr Netz in die Luft (`wlan.md`, „Zugangspunkt“):
    Niemand, der hereinkommt, ist je mehr als ein Gast. Ab Werk aus (`developer.wifi_hotspot`), bis ein Zugangspunkt mit einer
    echten Karte belegt ist. Ohne Wahl heißt das Netz „Ultar“ mit den letzten vier Stellen der Kartenadresse, das Kennwort denkt
    sich der Dienst aus (12 Zeichen).
  * Ob geteilt wird, übersteht einen Neustart des Dienstes, nicht das Ausschalten (außer „Beim Start einschalten“).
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
* QEMU/KVM, 25.12.2026: `karten-e2e.sh` (Urteil `KARTEN-E2E: ALLES OK`) – der Kernteil mit zwei gespielten Netzen, was ein
  Programm erreicht und was an jedem Kabel ankam; `regeln-e2e.sh` (`REGELN-E2E: ALLES OK`) – dieselben Regeln am Bus durch den
  ausgelieferten Netzdienst: Rolle, Vertrauen, Namen je Netz, Regeln je App. Beide ohne root (`gespielt.py`), beide in `ci.sh`.
* QEMU, 25.12.2026: `hotspot-e2e.sh` (`HOTSPOT-E2E: ALLES OK`, auch als Tor in `ci.sh`) – Kernteil mit 60 Prüfungen an gespielten Gästen
  und einem gespielten Internet (Weg hinaus und zurück, Sperren, VPN, Heimnetz, falsche Absender, Zelle), Dienstteil mit dem
  ausgelieferten Netzdienst an drei Kabeln (fremder Router, Adresse, Namen, Heimnetz auf Wunsch, Ende). Gegenprobe in
  `gegenproben.toml`. Linux: `ultar-nat` 12, `ultar-netd` `hotspot` 12 und `wifi::cards_host` 2 Tests.
* Linux: `ultar-netd` `rules_tests.rs`, `service_rules_tests.rs`, `guard.rs`, `names_tests.rs`, `rate.rs`, `wifi/cards_tests.rs`;
  `ultar-firewall` `tests/karten.rs`; `ultar-netproto` `names.rs`.
* Linux: Unit-Tests zu N3 (`metric.rs`, seit 21.12.2026 mit `the_power_saver_makes_wifi_dearer_and_cable_wins`) und
  T1 (Tonserver mit zwei Karten); T2 `ultar-audiod --lib` `engine_sides_tests` (7) und `--test routes_process` (2, echter
  Prozess, 24.12.2026); DHCP-Server `ultar-netproto` `dhcp::server` 7 Tests gegen den eigenen Client des
  Crates (Adresse, Router, Namensserver, Erneuerung, Bereich voll, Freigabe, Ablauf, DECLINE, NAK, anderer Server,
  Müll, falsche Konfiguration; Gegenprobe ohne DECLINE-Sperre rot), 21.12.2026.
* Gerät (Beelink, 02.12.2026, `docs/TREIBER-STAND.md` B1): USB-Headset spielt und nimmt auf, Kamera- und reines
  Mikrofon nehmen auf. N1–N3 mit Kabel und WLAN zugleich sowie das Umschalten der Ausgabe (T1) sind am Gerät
  nicht gelaufen.

## Offen

* siehe OFFEN-PLAN 8.2a – Gerätelauf mit Kabel und WLAN zugleich.
* siehe OFFEN-PLAN 8.2b – Oberfläche zu N4–N6, Gerätelauf.
* siehe OFFEN-PLAN 8.1 – Hotspot über WLAN mit einer echten Karte (Zugangspunkt, 4.3f).
* siehe OFFEN-PLAN 8.2c – Ton T2 am Gerät mit zwei Tonkarten.
* siehe OFFEN-PLAN 4.1a – Mikrofonwahl speichern (4.1b USB-Audio-Klasse 2.0: Erledigt, Gerätetest entfällt).
* siehe OFFEN-PLAN 1.2b – zwei Netze und Ton-Ausgabe am Gerät prüfen.
* siehe OFFEN-PLAN 4.3m – Kabel und WLAN zugleich am Gerät (SSH gestört).
