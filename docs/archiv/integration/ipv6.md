# IPv6 im Ultar-Kern

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 25.12.2026 (DHCPv6, feste Adressen, Netzdienst: Zweig `offen/w4-netz`) · geprüft gegen `main` 2fa720c9e + Zweig `offen/w3-netz` · Beleg: Linux (Host-Tests `ultar-ip6`, `ultar-firewall`, `ultar-tcp`, `ultar-netd`); QEMU/KVM (`ipv6-e2e.sh` mit virtio-net und e1000e, 25.12.2026); Gerät unbelegt

## Zweck

Beschreibt, wie der Kern IPv6 spricht und warum keine Schutzmaßnahme, die für IPv4 gilt, über IPv6 umgangen werden
kann. **IPv6 ist ausgeschaltet**, solange `/etc/ultar/firewall` (oder `/proc/ultar/firewall`) nicht `ipv6 an` sagt:
dann gibt es keinen Socket (`socket(AF_INET6)` → `EAFNOSUPPORT` wie bisher), keine Adresse, und kein Rahmen wird
angesehen. Die ausgelieferte Datei schaltet es nicht ein. Schalter ist die Einstellung `network.ipv6` (Verwalter, ab Werk
aus; Entscheidung der Sitzung vom 24.12.2026, vom Inhaber änderbar: aus, bis der Gerätelauf bestanden ist): der
Netzdienst schreibt die Zeile für sie.

## Aufbau

| Teil | Ort |
|---|---|
| Reine Logik (`ultar-ip6`, `no_std`, ohne `unsafe`): Adresstyp `Ip`, Kopf und Erweiterungsköpfe, Nachbarsuche, Autokonfiguration, DHCPv6-Client (`dhcp6.rs`), feste Adresse (`iface/given.rs`), Nachbartabelle, „wo liegt das Ziel“ für die Sperre | `drivers/kernel/ip6` |
| Regeln der Brandmauer für IPv6 | `drivers/kernel/firewall` (`eingehend6`, `ausgehend`, `Sperre::Ziel6`) |
| Eine Schnittstelle je Netzkarte, Wegewahl, ICMPv6, Senden und Empfangen | `kernel/ultar-kern/src/ip6.rs` |
| Was `AF_INET6` von `AF_INET` unterscheidet: Socketadressen, `bind`, `IPV6_V6ONLY`, Segmentgröße | `kernel/ultar-kern/src/socket/family.rs` |
| Sockets, UDP, TCP | dieselben wie für IPv4: `socket.rs` rechnet überall mit `Ip` |
| Namensräume und Sperre „nur Internet“ | `isolation/net.rs` (`may_reach6`) |
| Schalter, feste Adressen nach einem Neustart, Namensserver in `resolv.conf`, Thema `net.ipv6`, Aufruf `net.set_ipv6` | `system/services/ultar-netd/src/ipv6.rs`; HAL `ultar-hal-linux/src/net_ipv6.rs` |

Der Adresstyp ist die eigentliche Absicherung: `Sock`, Sperre und Brandmauer nehmen nur `Ip`. Eine Stelle, die für
IPv6 keine Antwort hat, übersetzt nicht.

## Verhalten und Grenzen

* **Adressen** (RFC 4862, 8981): je Karte eine link-lokale und je angekündigtem /64 eine öffentliche. Die Kennung ist
  immer zufällig – nie aus der Netzkarten-Adresse –, nach jedem Netzwechsel neu, die öffentliche nach einem Tag
  ersetzt (die alte gilt noch einen Tag). Vor dem Gebrauch wird nach einem Doppelten gesucht; nach drei Doppelten in
  Folge gibt die Karte auf. Ein kurzer Ablauf in einer Ankündigung beendet eine Adresse frühestens nach zwei Stunden.
* **DHCPv6** (RFC 8415): fragt nur, wenn ein Router es sagt – Kennzeichen `M`: eine Adresse und die Namensserver, `O`: nur
  die Namensserver. Eine Adresse je Karte (`/128`: was am Kabel liegt, sagen nur die Router), vor dem Gebrauch gesucht wie
  jede andere, bei einem Doppelten abgelehnt (DECLINE), erneuert bei T1, von jedem Server bei T2. Die Kennung des Clients
  (DUID) ist zufällig und gilt bis zum nächsten Start des Kerns oder Wechsel der Netzkarten-Adresse; kein Name, kein Hersteller.
  Eine Antwort zählt nur mit der Nummer der Frage, der eigenen Kennung, einem Server und einem link-lokalen Absender; sie wird wie bei
  IPv4 vor der Brandmauer gelesen. Nicht gebaut: Reconfigure, Präfix-Zuteilung (IA_PD), Rapid Commit.
* **Feste Adresse:** `static <adresse>/<nn> [router|-] [dns[,…]]` nach `/sys/class/net/<if>/ultar_ipv6`, `auto` zurück. Mit ihr
  sagen die Ankündigungen der Router nur noch die MTU, und kein DHCPv6-Server wird gefragt; sie bleibt über
  Kabel aus/ein und solange IPv6 aus ist. Hat ein anderes Gerät sie, steht sie als `duplicate` da, wird nicht benutzt und
  jede Minute neu gesucht. Über den Bus nur für Kabel (`net.set_ipv6`), wie bei IPv4.
* **Namensserver:** der Netzdienst schreibt sie hinter die von IPv4 (höchstens drei Zeilen, eine davon IPv4, wenn es eine
  gibt); ein link-lokaler steht mit seiner Karte da (`fe80::1%eth0`).
* **Nachbarn und Router:** jede Nachricht muss alle Prüfungen von RFC 4861 bestehen (Sprungzahl 255: niemand hinter
  einem Router kommt herein). Eine ungefragte Behauptung ändert keinen Eintrag, sie löst nur eine Nachfrage aus. Ein
  Router, der nicht antwortet, wird 60 s übergangen. Umleitungen (Redirect) werden nie befolgt. Grenzen: 16 Adressen,
  8 Router, 16 Netze, 4 Namensserver, 256 Nachbarn je Karte.
* **Brandmauer:** dieselben Regeln, mit einem Unterschied. `offen <port>` öffnet über IPv6 **nur für das eigene
  Netz** (link-lokal, `fc00::/7`, angekündigte Netze am Kabel): über IPv4 steht zu Hause meist noch ein Router davor,
  eine IPv6-Adresse ist weltweit erreichbar. `sperre ziel` nimmt auch IPv6-Netze; eine Sperre eines IPv4-Ziels gilt
  auch für den Umweg dorthin (NAT64, 6to4); `sperre ziel 0.0.0.0/0` sperrt beides. Der alte Verbund spricht nur IPv4.
* **Sperre einer Zelle** (`zell-netz.md`): „nur Internet“ schließt `::1`, jede eigene Adresse, Gruppen, link-lokale und
  private Adressen, Tunnelformen (6to4, Teredo, `::a.b.c.d`) – und das **eigene /48**: zu Hause hat jedes Gerät eine
  öffentliche Adresse, „privat oder nicht“ sagt dort nichts. „Mit lokalem Netz“ öffnet das eigene Netz, nie das Gerät
  selbst. Namensserver, die der Router nennt, sind auf Port 53 offen. NAT64-Ziele gelten als das IPv4-Ziel dahinter.
* **Kein Netz für einen Dienst** (`netz = "aus"`): auch `socket(AF_INET6)` ist `EACCES`.
* **Beide Familien an einem Socket:** ohne `IPV6_V6ONLY` nimmt `[::]` auch IPv4 an. `::ffff:a.b.c.d` wird an der Tür zur
  IPv4-Adresse; alle IPv4-Regeln gelten.
* **Link-lokale Adressen** tragen im Kern die Nummer ihrer Karte (Bytes 2 und 3); ein Programm nennt sie als
  `sin6_scope_id`. Ohne sie: `ENETUNREACH`.
* **MTU:** eine Meldung „zu groß“ verkleinert die Segmente einer Verbindung nur, wenn Adressen, Ports und Folgenummer
  zu ihr passen, nie unter 1280. Bruchstücke werden verworfen wie bei IPv4; ein Datagramm über der MTU: `EMSGSIZE`.
* **Netzkarten:** Nachbarsuche geht an Gruppen. Bis 24.12.2026 nahmen Intel- (e1000/igb/ixgbe/E610) und
  Realtek-Karten (RTL8139/8168) keine Gruppenrahmen an, im Kern und in den Treiberprozessen – auch die mDNS-Antworten
  für die Druckersuche kamen dort nicht an. Jetzt nehmen sie alle Gruppen.
* **Vom Gerät selbst** ist ein Dienst auf der eigenen Adresse auch ohne geöffneten Port zu erreichen (`zell-netz.md`, „Limits“).
* Sichtbar: `/sys/class/net/<if>/ultar_ipv6` (je Adresse Zustand und Herkunft `auto`, `dhcp`, `static`), `/proc/net/tcp6`,
  `ip -6 addr` und `ip -6 route` (nur lesen); am Bus `net.ipv6` und `NetLink.ipv6` in `net.state`.

IPv6 im VPN-Tunnel: `vpn-sperre.md`. Nicht gebaut: Fragmente, Verteilung über mehrere Karten.

## Prüfung

* Linux: `cargo test` in `drivers/kernel/ip6` (46: Textform, Zonen, Nachrichten, Autokonfiguration gegen einen
  gespielten Router, DHCPv6 gegen einen gespielten Server, feste Adressen, Nachbarn, 200 000 zufällige Pakete, 100 000
  zufällige Serverantworten), `firewall` (`tests/ipv6.rs`), `tcp`; alle in `ci.sh`. `ultar-netd` `ipv6_tests.rs`, `dns.rs`.
* QEMU: `tools/kern-test/ipv6-e2e.sh` (Urteil `IPV6-E2E: ALLES OK`, in `ci.sh`, ohne root). `ipv6-netz.py` ist das ganze Netz der
  Maschine (25.12.2026 mit virtio-net und e1000e, je 112 Prüfungen im Gast): Router, Nachbarn, ein Stück Internet hinter einer MTU von 1280, ein Angreifer. `ip6test.c` prüft im Gast
  Sockets, beide Familien, große Übertragungen, Sperren, Namensräume, beide Formen der Sperre, „kein Netz“; danach eine Adresse
  vom DHCPv6-Server samt Erneuerung, während ein Angreifer mit geratener Nummer schneller antwortet, und eine feste Adresse.
  Gegenprobe: ohne die Regel „eigenes Netz“ in Sperre und Brandmauer und ohne „zu groß“ fallen genau diese Prüfungen.
* Gerät: nie gelaufen. WLAN: der Treiber lässt Gruppen durch (`MCAST_FILTER`), IPv6 darüber ist unbelegt.

## Offen

* siehe OFFEN-PLAN 3.18, 8.5.

## Verlauf

* 24.12.2026: gebaut (Zweig `offen/w3-netz`).
* 24.12.2026: DHCPv6, feste Adressen, Schalter und Anzeige im Netzdienst (Zweig `offen/w4-netz`).
