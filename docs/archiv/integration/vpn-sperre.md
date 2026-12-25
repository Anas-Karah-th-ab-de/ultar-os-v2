# Tunnel und VPN-Sperre im Ultar-Kern

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 25.12.2026 (IPv6 im Tunnel, Server mit IPv6-Adresse: Zweig `offen/w4-netz`) / 24.12.2026 · geprüft gegen `main` 2fa720c9e + Zweig `offen/w4-netz` · Beleg: Linux (Host-Tests `ultar-firewall`, `ultar-ip6`, `ultar-vpnd`); QEMU/KVM (`vpn-sperre.sh`, `vpn-e2e.sh`, 25.12.2026); Gerät unbelegt

## Zweck

Das WireGuard-VPN (`ultar-vpnd`, im Netzdienst) meldete auf dem Ultar-Kern immer `NoTun`: der Kern hatte keine
Tunnel-Schnittstelle. Dieses Dokument beschreibt sie und die Sperre („Kill-Switch“), die nichts an einem vollen Tunnel
vorbeilässt.

## Aufbau

| Teil | Ort |
|---|---|
| `/dev/net/tun` (Linux: `TUNSETIFF` mit `IFF_TUN\|IFF_NO_PI`), Recht `net_admin`, ein Tunnel zugleich | `kernel/ultar-kern/src/svcdev/tun.rs` |
| Regeln der Sperre, rein | `drivers/kernel/firewall/src/vpn.rs` |
| IPv6-Seite des Tunnels, rein (Adresse und Netze, keine Nachbarsuche, keine Router, kein DHCPv6) | `drivers/kernel/ip6/src/iface/tunnel.rs` |
| Sperre gegen Wege und Pakete, `/sys/kernel/ultar/vpn` | `kernel/ultar-kern/src/vpn.rs` |
| Einrichten auf dem Ultar-Kern | `system/services/ultar-vpnd/src/ultar.rs` |

Der Tunnel ist im Kern eine Netzkarte, die jede ARP-Frage selbst beantwortet; so gelten Wege, Brandmauer und Sockets
unverändert. Adresse, MTU (`mtu <n>`, nur für einen Tunnel) und Wege kommen über `/sys/class/net/ultar-vpn0/ultar_ipv4`,
für IPv6 über `ultar_ipv6` derselben Schnittstelle: `tunnel <adresse> [<netz>/<länge>[,…]]`, `auto` nimmt beides zurück.

## Verhalten und Grenzen

* **Volle Tunnel sperren von selbst** (`AllowedIPs = 0.0.0.0/0`): vor der Namensauflösung des Servers `dns` (nur
  Namensfragen dürfen hinaus), danach `nur <ip> <port>`. Hinaus dürfen dann der Tunnel, die UDP-Pakete zum Server und das
  eigene Netz ohne Namensfragen (Drucker, andere Geräte). Nennt die Einstellung keinen Namensserver, bleibt der des
  eigenen Netzes erlaubt (`… namen`), sonst fände kein Programm mehr eine Adresse.
* **Der Stand gehört dem Kern:** er bleibt, wenn der Tunnel abbricht, der Netzdienst endet oder das Netz wechselt. Nur
  „VPN aus“ oder das Löschen des Tunnels öffnet ihn; war das VPN beim Start des Dienstes nicht gewünscht, öffnet er ihn auch.
* **Er überlebt das Ausschalten** (Befund N-3, seit 24.12.2026): solange die Sperre an ist, steht die Firmware-Variable
  `UltarVpnSperre` da. Der Kern liest sie vor dem ersten Paket und beginnt dann mit der Stufe `start`: nur das eigene Netz,
  keine Namensfrage, bis der Netzdienst `aus`, `dns` oder `nur …` schreibt. Dasselbe gilt, wenn die Firmware die Frage mit
  einem Fehler beantwortet. Vorher war bis zum Start des Netzdienstes alles offen. Geschrieben wird nur beim Wechsel an/aus;
  nimmt die Firmware die Variable nicht, sagt es das Kernprotokoll und `/sys/kernel/ultar/vpn` zeigt `gemerkt nein`. Ein
  Installationsmedium beachtet und ändert sie nicht. Wer das Gerät in der Hand hat, kann sie in der Firmware löschen.
* **Ist nicht zu lesen, was gewünscht war** (beschädigte Datei des Dienstes, gelöschter Tunnel), bleibt es zu und der Zustand
  heißt „fehlgeschlagen“; „VPN aus“ öffnet.
* **Geprüft wird zweimal:** beim Verbinden (`ENETUNREACH` sofort) und bei jedem Paket, das das Gerät verlässt – auch für
  Verbindungen von vorher und für IPv6.
* **IPv6 im Tunnel** (seit 25.12.2026): nennt die Einstellung eine IPv6-Adresse und Netze (`AllowedIPs = …, ::/0`), gehen sie durch
  den Tunnel, solange `network.ipv6` an ist; schaltet die Person IPv6 während der Verbindung an oder aus, folgt der Dienst
  innerhalb einer Viertelsekunde. Ist IPv6 aus, nennt der Dienst nur Namensserver mit IPv4-Adresse. Trägt der Tunnel kein IPv6,
  ist IPv6 bei vollem Tunnel gesperrt (`ENETUNREACH`), nicht daran vorbei. Segmente passen in den Tunnel (MTU 1420: 1380 über
  IPv4, 1360 über IPv6). Pakete an Adressen aus dem Tunnelnetz gelten nie als „aus dem eigenen Netz“ (geöffnete Ports).
* **Server mit IPv6-Adresse:** der Name des Servers wird in beiden Familien aufgelöst; genommen wird die erste Adresse, zu der
  es einen Weg gibt. Die Sperre nennt dann diese (`nur <ip> <port>` nimmt beide Familien).
* **Kein Schalter „VPN ohne Sperre“** (Entscheidung der Sitzung vom 24.12.2026, vom Inhaber änderbar): ein voller Tunnel sperrt
  immer. Wer etwas am VPN vorbei erreichen will, nimmt einen Teiltunnel.
* **Kein Kreis:** zum Server führt nie ein Weg durch den Tunnel, gleich über welche Karte das Gerät gerade geht. Meldet sich der Server
  (mit gültigem Schlüssel) von einer neuen Adresse, folgt die Sperre.
* **Teiltunnel** (nur einige Netze) sperren nichts; ihr Einschalten hebt eine Sperre von vorher auf (sonst fände der Dienst
  den Namen seines Servers nie).
* Fehlt beim Start das Netz (Name nicht auflösbar), versucht der Dienst es alle 10 s wieder und meldet `Connecting`.

## Prüfung

* Linux: `ultar-firewall` `tests/vpn.rs`, `ultar-ip6` `tests/tunnel.rs`, `ultar-vpnd` `ultar.rs` und `tunnel.rs`.
* QEMU: `tools/kern-test/vpn-sperre.sh` (Urteil `VPN-SPERRE: ALLES OK`, in `ci.sh`, ohne root): `tuntest.c` spielt das VPN;
  danach drei Starts derselben Maschine mit denselben Firmware-Variablen: gemerkt, zu ab dem Start, wieder offen. Teil `six()`:
  Datagramm und SYN über IPv6 im Tunnel, Sperre, abgebrochener Tunnel, Server mit IPv6-Adresse, Tunnel nur für IPv6.
* QEMU: `tools/kern-test/vpn-e2e.sh` (Urteil `VPN-E2E: ALLES OK`, in `ci.sh`, ohne root): der Dienst selbst gegen eine echte
  WireGuard-Gegenstelle auf dem Wirt (`examples/vpnprobe.rs`), mit Absturz des Dienstes dazwischen, über IPv4 und IPv6
  (IPv6 im laufenden Tunnel an- und ausgeschaltet).
* Gerät: nicht gelaufen.

## Offen

* siehe OFFEN-PLAN 8.5.

## Verlauf

* 24.12.2026: gebaut (Zweig `offen/w3-netz`).
* 24.12.2026: die Sperre gilt ab dem Einschalten (Zweig `offen/w4-netz`).
* 25.12.2026: IPv6 im Tunnel und Server mit IPv6-Adresse (Zweig `offen/w4-netz`).
