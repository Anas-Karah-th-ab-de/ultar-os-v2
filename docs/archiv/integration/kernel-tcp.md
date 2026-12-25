# TCP im Ultar-Kern: Fenster, Staukontrolle, Sendeweg

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 25.12.2026 (SACK, Zeitstempel, PAWS, Umlaufzeit nach RFC 6298: Zweig `offen/w4-netz`, Messung mit künstlichem Verlust gegen Linux in QEMU/KVM, Kern a649f361a) / 24.12.2026 („fragmentation needed“ wird gelesen, Zweig `offen/w3-netz`) / 23.12.2026 (Prüfsummen beim Empfang, Ende eines Lauschers, Zweig `offen/prod-kern`) / 22.12.2026 (Handschlag und Bruchstücke, Zweig `offen/inv-kern`) / 17.12.2026 (Pfad-MTU-Schwarzloch, Gerät G1, Zweig `fix/auto-login-wait`) / 13.12.2026 · Segmentgröße aus der MSS der Gegenstelle und Zeitablauf aus der Umlaufzeit: `main` 5ba7aa657 (Gerätebericht HW-9), Gerät G1 13.12. (Laborkern) · davor: geprüft gegen `main` 50e07367 + Zweig `claude/project-thread-sommgv`; `poll`-Fehlermeldung gegen `main` fac2087d + Zweig `claude/project-thread-gqbaia` · Beleg: Linux (Host-Tests `ultar-tcp`, 15 Tests) und QEMU/TCG (12.12.2026: `zell-netz-e2e.sh`, `launcher-e2e.sh`; 10.12.2026: `netz-e2e.sh` virtio, `tcp-tap.sh` mit Linux als Gegenstelle); Gerät unbelegt

## Zweck

Beschreibt, wie viel eine TCP-Verbindung des Ultar-Kerns senden darf, welches Fenster sie ansagt und wie
Segmente zur Netzkarte kommen: Fensterskalierung, Staukontrolle, Bestätigungen, Rückstau zum Sendering.
Verbindungsaufbau, Namensräume und Brandmauer stehen in `kernel/ultar-kern/src/socket.rs` und
`integration/zell-netz.md`.

## Aufbau

* `drivers/kernel/tcp` (Crate `ultar-tcp`, reine Logik, `no_std`, Host-Tests in `ci.sh`):
  `options` – alle Optionen eines Segments lesen und schreiben (Segmentgröße, Fensterskalierung, SACK, Zeitstempel);
  `window` – Fensterfeld in beide Richtungen umrechnen (RFC 7323 §2); `congestion` – Slow Start und Congestion Avoidance
  mit Byte-Zählung (RFC 5681, RFC 3465), Einstieg in die Erholung, NewReno (RFC 6582); `report` – was der
  Empfänger über Daten hinter einer Lücke meldet (RFC 2018 §4, doppelt Empfangenes nach RFC 2883); `loss` – was von dem,
  was im Flug ist, verloren ist und noch einmal hinausgeht, und wie viel wirklich unterwegs ist (RFC 6675);
  `stamp` – Uhren der Zeitstempel, alte Segmente (PAWS), Umlaufzeit und Frist (RFC 7323 §3–§5, RFC 6298);
  `ranges` – Bereiche von Folgenummern ohne Speicheranforderung; `checksum` – Prüfsumme von TCP und UDP (RFC 1071).
* `kernel/ultar-kern/src/socket/way.rs`: was eine Verbindung vom Weg zur Gegenstelle weiß (`Way`: `Loss`, `Report`,
  `Stamps`), und die Wiederholung einzelner Bereiche aus dem Sendepuffer.
* `kernel/ultar-kern/src/socket.rs`: Zustand je Verbindung (`Sock`: `scale`, `cong`, `ack_due`), Empfangspuffer
  und Vorauseilendes (`accept`, `drain_ooo`), Senden (`send`, `send_room`), Bestätigungen (`Sock::acked`,
  `ACK_DUE`, `send_due_acks`), Wiederholung (`retransmit`, `resend_first`), Sendewarteschlange (`flush_queue`).
* `kernel/ultar-kern/src/syscall.rs`: `write`/`sendto` auf einem Socket (`sock_send`, `send_pieces`).
* Rückstau: `NetDev::tx_full` (`driver.rs`, `net::tx_full`); das WLAN (`drivers/iwl_net.rs`) meldet seinen
  vollen Datenring, die Kabeltreiber warten je Rahmen selbst und melden nie „voll“.

## Verhalten und Grenzen

* **Fenster:** Empfangspuffer 1 MiB je Verbindung (`TCP_RX`), Sendepuffer 1 MiB (`SND_MAX`), beide dem
  Besitzer des Sockets angerechnet und nur so groß, wie sie gefüllt sind. Unser SYN bietet die Verschiebung 5
  an; skaliert wird nur, wenn auch der SYN der Gegenstelle die Option trägt, sonst bleibt es bei 64 KiB.
  Verbindungen aus SYN-Cookies (SYN-Flut) skalieren nie. Das angesagte Fenster wird abgerundet: die
  Gegenstelle bekommt nie mehr angeboten, als in den Puffer passt. UDP und ICMP behalten 256 KiB.
* **Senden:** im Flug höchstens das Kleinste aus Staufenster, Fenster der Gegenstelle und Sendepuffer;
  Anfangsfenster 10 Segmente (RFC 6928). Segmente höchstens so groß wie die MSS-Option im SYN/SYN-ACK der
  Gegenstelle (höchstens 1460, mindestens 88, ohne Option 536; `ultar_tcp::window::send_mss`): ein Router auf einem
  Weg mit kleinerer MTU klemmt die Option, größere Segmente gehen unterwegs verloren. Klemmt er sie nicht und
  kommt auch „fragmentation needed“ nicht zurück (Pfad-MTU-Schwarzloch, RFC 4821 §7.1): bleibt ein volles
  Segment zweimal unbeantwortet, sendet die Verbindung ab da in Segmenten zu 1200 Byte, und das Ziel wird 10 min
  gemerkt (`PATH_MSS`, 64 Einträge), sodass die nächste Verbindung gleich klein beginnt; Kernzeile `[tcp] segments
  of a connection lowered …` ohne Adresse. Kommt die Meldung (ICMP Typ 3 Code 4,
  RFC 1191; bei IPv6 „packet too big“), sendet die Verbindung sofort kleiner – nur wenn Adressen, Ports und
  Folgenummer zu ihr passen, nie unter 536 Byte (`socket/family.rs` `too_big`, seit 24.12.2026). Ist nichts im Flug, geht mindestens ein Byte hinaus
  (Probe eines geschlossenen Fensters); ist weniger als ein Segment frei, wartet der Schreiber (keine
  Kleinstsegmente). Ein blockierendes `write` kopiert Stücke zu 64 KiB nach, solange jedes ganz hineinpasst,
  und wartet dann auf Platz (`Res::Partial`); ein leeres `write` liefert 0.
* **Verlust mit SACK** (seit 24.12.2026, RFC 2018 und RFC 6675): beide SYN tragen „SACK permitted“ und Zeitstempel, wenn die
  Gegenstelle mitmacht. Der Empfänger meldet jeden Bereich, den er hinter einer Lücke hält (der jüngste zuerst, ein
  doppelt empfangener vorn, RFC 2883); der Sender kennt nach einer Umlaufzeit jede Lücke und schickt genau die
  verlorenen Segmente wieder, neue Daten laufen daneben weiter, soweit das Staufenster Platz für das lässt, was wirklich
  unterwegs ist (`Loss::pipe`). Ein Segment gilt als verloren, wenn drei Segmente dahinter gemeldet sind. Ohne SACK bei
  der Gegenstelle bleibt es bei NewReno: drei doppelte Bestätigungen → das älteste Segment sofort wieder, jede
  Teilbestätigung schickt die nächste Lücke. In beiden Fällen halbiert sich das Staufenster einmal je Erholung.
* **Zeitstempel** (RFC 7323 §3–§5): jedes Segment einer Verbindung, deren beide SYN die Option trugen, sagt seine
  Sendezeit und auf welche Zeit der Gegenstelle es antwortet. Damit misst jede Bestätigung die Umlaufzeit, auch die einer
  Wiederholung, und ein Segment aus einer früheren Runde der Folgenummern wird erkannt und verworfen (PAWS; trägt es
  Daten, antwortet eine Bestätigung). Der Startwert der Uhr ist je Gegenstelle zufällig (kein Rückschluss auf die Laufzeit).
* **Zeitablauf** aus der gemessenen Umlaufzeit
  (RFC 6298: SRTT + 4·RTTVAR; ohne Zeitstempel nach Karn: Antworten auf Wiederholungen messen nicht, je Verbindung ein
  Segment zugleich, auch das SYN), nie unter 400 ms (der alte feste Wert) und nicht über 3 s, je Versuch
  verdoppelt bis höchstens 20 s, nach 8 Versuchen `ETIMEDOUT`. Vorher fest 400 ms: auf Wegen mit längerer
  Umlaufzeit lief jedes Segment ab und jede Wiederholung setzte das Staufenster auf ein Segment (Verdacht zu
  HW-9 T1: Arti gibt einer Tor-Verbindung 5 s für TCP, TLS und Tor-Handshake zusammen); danach Staufenster ein Segment. Beantwortet die Gegenstelle die Proben eines
  geschlossenen Fensters, bleibt die Verbindung (Probe höchstens alle 6,4 s) und das Staufenster unberührt.
* **Halboffen:** solange die Gegenstelle unser SYN-ACK nicht genau bestätigt hat, werden ihre Daten und ihr FIN
  verworfen (RFC 9293 §3.10.7.4, `ultar_tcp::completes_handshake`, seit 22.12.2026). Vorher nahm der Kern sie an; die
  Verbindung stand dann in CLOSE-WAIT, ohne je in die Annahme-Warteschlange zu kommen.
* **IP-Bruchstücke** werden verworfen (seit 22.12.2026): der Kern setzt nicht zusammen. Vorher kam das erste Stück als
  gekürztes Datagramm an.
* **Prüfsummen beim Empfang** (seit 23.12.2026): jedes TCP-Segment und jedes UDP-Datagramm von einer Netzkarte wird
  nachgerechnet, bevor Verbund, Brandmauer und Sockets es sehen; ein falsches wird still verworfen und in
  `/proc/ultar/firewall` als `beschaedigt <n>` gezählt. UDP mit dem Feld 0 gilt als „ohne Prüfsumme“ (RFC 768), TCP mit
  0 nicht. Ein UDP-Längenfeld, das nicht in das Paket passt, ist ebenso beschädigt (vorher wurde es passend gemacht).
  Die DHCP-Antwort geht denselben Weg. Gerechnet wird immer in Software: **kein Treiber verlangt Entlastung beim
  Empfang** (virtio-net handelt `GUEST_CSUM` nicht aus, der Wirt muss also vollständige Summen liefern; vmxnet3 bekommt
  keine `uptFeatures`; e1000/e1000e/igb/ixgbe/E610, rtl und USB-Netz: Meldungen der Karte werden nicht gelesen), und
  dem Kennzeichen eines Treiberprozesses könnte der Kern nicht trauen. Rahmen der Loopback verlassen den Speicher nicht und
  werden bei TCP nicht geprüft.
* **Fristen** (seit 23.12.2026): `SO_RCVTIMEO` gilt für Lesen und `accept`, `SO_SNDTIMEO` für Schreiben und `connect`
  (danach `EAGAIN` bzw. die schon gesendete Zahl, bei `connect` `EINPROGRESS`), auch bei UDP und ICMP; `getsockopt` liest
  sie zurück. Vorher meldete `setsockopt` Erfolg, ohne etwas zu tun: ein Lesen mit Frist wartete ohne Ende, wenn die
  Gegenstelle schwieg. `accept` an einem Socket, der nicht lauscht, ist `EINVAL` (vorher Warten ohne Ende); `shutdown`
  eines Lauschers beendet das Lauschen und weckt ein wartendes `accept`; `SO_TYPE` unterscheidet UDP von TCP.
  Andere Optionen (`sockopt.rs`): ein Wunsch, von dem nichts abhängt (Puffer, `TCP_NODELAY`, Keep-Alive, TOS …), gilt als
  gesetzt; was bestimmt, was wohin geht oder hereinkommt und der Kern nicht tut, ist `ENOPROTOOPT` – `TCP_ULP` (das
  Programm schickte seine TLS-Daten sonst im Klartext), `SO_BINDTODEVICE`, `SO_ATTACH_FILTER`, `SO_MARK`, `SO_ZEROCOPY`,
  unbekannte Nummern; kein Socket `ENOTSOCK`. Vorher meldete jede Option Erfolg (7.33, K-4). `SO_PASSCRED` wirkt
  (`kernel-identities.md`). Was die Programme des Systems und ihre Bibliotheken
  setzen, steht Name für Name in `tools/fuzz/kern/src/sockopt_tests.rs`; Fristen an Unix- und Netlink-Sockets:
  `kernel-xsave-unix-sockets.md`.
* **Ende eines Lauschers** (seit 23.12.2026): schließt ein Programm seinen lauschenden Socket (oder endet es), werden
  alle Verbindungen, die niemand mit `accept` genommen hat – fertige in der Warteschlange und halboffene – mit RST beendet
  und vergessen. Vorher blieben sie bis zum nächsten Start in der Tabelle: unerreichbar, mit ihren Puffern, auf
  die Zahl der Gruppe angerechnet, die Gegenstelle ohne Antwort. Angenommene Verbindungen laufen weiter. Läuft eine
  angenommene ab, liest das Programm `ETIMEDOUT` (vorher verschwand sie unter seinem Griff: `EBADF`).
* **Bestätigen:** Daten in Reihenfolge bestätigt eine Bestätigung am Ende jeder Runde der Netzabfrage
  (`poll_network`, bis 64 Rahmen je Karte) – wie ein Empfänger, der Segmente zusammenfasst; ein Segment
  nach einer Lücke, eine Wiederholung, das Schließen einer Lücke und FIN sofort (RFC 5681 §4.2). Öffnet ein
  Leser das Fenster wieder über ein Viertel, geht sofort eine Fenster-Meldung hinaus.
* **Sendeweg:** Pakete stehen in einer Warteschlange des Kerns (1024 Pakete, 4 MiB). Meldet eine Karte
  „voll“, warten ihre Pakete in Reihenfolge auf die nächste Runde, höchstens eine Sekunde. Das WLAN gibt
  Plätze erst frei, wenn die Abfrage die Meldungen der Firmware liest (`BA_NOTIF`).
* **`poll` meldet Fehler wie Linux:** `POLLERR`, solange ein Fehler auf `SO_ERROR` wartet, `POLLHUP`, sobald eine
  TCP-Verbindung mit Gegenstelle geschlossen ist – ungefragt (`socket::error_hangup`). Ein abgelehntes,
  zurückgesetztes oder abgelaufenes nicht-blockierendes `connect` ist damit beschreibbar *und* fehlerhaft; vorher
  kam nur `POLLOUT`, und Aufrufer, die nur `revents` lesen (Rusts `connect_timeout`, mio, tokio), hielten den
  Versuch für verbunden. Prüfung: `zellnetz` („a refused non-blocking connect shows in poll“).
* Der Netzstapel läuft ohne Unterbrechungen der Karten: je Runde des Planers und bei jedem Socket-Aufruf;
  ein Kern im Leerlauf weckt mit 100 Hz. Die Umlaufzeit eines blockierten Lesers oder Schreibers ist deshalb
  bis zu 10 ms – mit 64 KiB je Umlauf war das die Grenze (≈ 6,5 MB/s), mit 1 MiB ist es keine mehr.

## Prüfung

```bash
cargo test --manifest-path drivers/kernel/tcp/Cargo.toml          # 41 Tests: Optionen, Umrechnung, Staukontrolle, Handschlag, Prüfsummen,
                                                                   # Zeitstempel und PAWS, dazu gespielte Übertragungen mit Verlust (tests/transfer.rs)
IMG=out/ultar-kern-esp.img bash tools/kern-test/tcp-verlust.sh     # Tor TCP-VERLUST: gegen Linux mit künstlichem Verlust, ohne root
cargo +nightly fuzz run tcp                                        # tools/fuzz: beliebige Segmente und Optionen gegen einen gespielten Empfänger
NETZ_NICS=virtio bash tools/kern-test/netz-e2e.sh                  # u. a. 512 KiB in einem write, 3 MiB an einen späten Leser, Ende eines Lauschers
bash tools/kern-test/angriff-test.sh                               # u. a. falsche Prüfsummen, Lauscher schließt mit 30 wartenden Verbindungen
IMG=out/ultar-kern-esp.img TAG=a [LOSS=1] [BUF_US=5000] bash tools/kern-test/tcp-tap.sh   # Linux als Gegenstelle, root
```

`tcp-tap.sh` braucht root, `/dev/net/tun`, iproute2, dnsmasq-base, iptables und busybox im Abbild; QEMU über
tap7, `filter-buffer` hält Rahmen 5 ms (Umlaufzeit), `LOSS` verwirft Datensegmente des Gastes.

**Verlust gegen Linux** (`tcp-verlust.py`, QEMU/KVM auf server1, 25.12.2026; 10 ms Verzögerung je Richtung, immer dieselben
Segmente fallen aus; „alt“ = Kern ohne SACK und Zeitstempel, gleiche Prüfung):

| Übertragung | alt | neu |
|---|---|---|
| 8 Lücken im letzten Fenster | 15,3 und 18,7 Umlaufzeiten (zwei Läufe) | 2,8 Umlaufzeiten, genau die 8 wiederholt |
| Senden, 1 % Verlust | 38,0 s, 5 Zeitablauf-Pausen | 33,3 s, keine Pause, 113 verloren = 113 wiederholt |
| Senden, 5 % Verlust | 19,1 s, 17 Zeitablauf-Pausen | 11,2 s, 1 Pause, 100 verloren = 100 wiederholt |
| Empfangen, 1 % Verlust | Linux wiederholt 233 Segmente für 127 verlorene | 127 für 127 |
| Empfangen, 5 % Verlust | 12,9 s | 10,3 s |

Bei 1 % Verlust begrenzt das halbierte Staufenster den Durchsatz (Reno), nicht mehr das Warten; deshalb ist der Abstand dort
klein. Gegenprobe: der alte Kern fällt in vier Urteilen durch (SACK ausgehandelt, 8 Lücken, Pausen, unnötige Wiederholung).
Fuzz-Ziel `tcp`: 3 000 000 zufällige Eingaben ohne Befund (Linux, 24.12.2026, als Test ohne Sanitizer).

Ergebnisse 10.12.2026 (QEMU/TCG, SMP 2, virtio-net, Linux 6.18.44-fc-v1478 als Gegenstelle, +5 ms); alter Stand = Kopf von PR #90
(1ec55a3a, gleicher Kern wie `main` 50e07367):

| Messung | alter Stand | neu |
|---|---|---|
| Download 64 MiB (`wget` im Gast) | 4,2 MB/s, höchstens 88 KB im Flug | 45 MB/s, bis 960 KB im Flug, Verschiebung 5/10 ausgehandelt |
| Upload 32 MiB (Host holt von `httpd` im Gast) | 4,3 MB/s, Grenze 64 KiB im Flug | 10–12 MB/s (Grenze: `httpd` schreibt 8 KiB je Aufruf unter TCG) |
| Upload mit 1 % Verlust | 0,3 MB/s, 134 Zeitablauf-Pausen (54,7 s von 60 s) | 1,1 MB/s, 2 Zeitablauf-Pausen, 272 Verluste schnell wiederholt |
| Bestätigungen des Gastes beim Download (QEMU-Benutzernetz, ohne Skalierung) | 47 628 | 2 893 |
| 3 MiB an einen Leser, der 1 s wartet (`netz-e2e.sh`, Loopback) | – | 1,36 s, vollständig |

Das QEMU-Benutzernetz (slirp) kennt keine Fensterskalierung; dort zählt nur die Bestätigung je Runde
(Download 16 → 32 MB/s, Sekundenauflösung).

## Offen

* siehe OFFEN-PLAN 8.3 – Durchsatz am Gerät (WLAN, 10G, USB-C) nicht gemessen; der Rückstau zum WLAN-Ring ist nur
  am Gerät prüfbar.
* `sendfile` auf einen Socket liefert `EBADF` (`write_bytes` kennt keine Sockets); Programme fallen auf
  `read`/`write` zurück.
* Empfang: höchstens 64 Rahmen je Karte und Runde; ohne Unterbrechungen der Karten bleibt die Umlaufzeit eines
  wartenden Prozesses an den 100-Hz-Takt gebunden.

## Verlauf

* 24.12.2026: SACK, Zeitstempel, PAWS und Umlaufzeit aus jeder Bestätigung (`loss`, `report`, `options`, `stamp`, `socket/way.rs`);
  Fuzz-Ziel `tcp`, Tor `TCP-VERLUST`. Dabei gefunden: eine Bestätigung, die überholt wurde, setzte das Fenster der Gegenstelle
  zurück.
* 25.12.2026: das SYN einer Verbindung über IPv6 bietet die Segmentgröße des Weges an (im VPN-Tunnel 1360 statt 1440); ein
  Verbindungsversuch an einen geschlossenen Port einer anderen Loopback-Adresse als `127.0.0.1` wird abgelehnt statt zu
  warten (die Abweisung kam von `127.0.0.1`).
* 10.12.2026: Fensterskalierung, Staukontrolle, Bestätigung je Runde, Rückstau zum Sendering, `write` in Stücken
  (Crate `ultar-tcp`); vorher höchstens 64 KiB unbestätigt, Fenster ≤ 65535, Bestätigung je Segment, Wiederholung
  nur nach Zeitablauf.
* 13.12.2026: Segmentgröße aus der MSS der Gegenstelle (HW-9 T1). Vorher immer 1460 Byte: über das WLAN des
  Prüfplatzes kam keine Anfrage über einem Segment an – der 1,5-KiB-ClientHello jeder Tor-Verbindung blieb
  unbeantwortet (`ChanTimeout`), kleine HTTP-Anfragen und Downloads gingen. Gerät G1 (Laborkern): Hello 1563 B
  von 5/5 Relais beantwortet (vorher 0/5), `ultar-tor` über WLAN `bootstrapped`.
* 17.12.2026: Pfad-MTU-Schwarzloch: volle Segmente nach zwei Wiederholungen auf 1200 Byte, je Ziel gemerkt. Im
  Kabelnetz des Prüfplatzes kommen 1500-Byte-Pakete nicht an, ohne Klemmung und ohne ICMP. Das Browser-Gate fasst
  WebKits kleine Schreibvorgänge zu ~1500 Byte zusammen: YouTube-Anfragen kamen nie an (Spur: Handshake ja,
  Antwort nein, nach 64 s geschlossen). Gerät G1 (Laborabbild f328930): `shot` mit Gate lädt YouTube und zeigt
  das Video (182 Bilder, Verbindungen über 1 MB), dreimal `[tcp] … lowered to 1200`; in der App lädt die Seite
  vollständig. QEMU `CI-KERN: ALLES OK` (175).
* 12.12.2026: `poll`/`epoll` melden `POLLERR`/`POLLHUP` für TCP-Sockets (Befund des Angriffstests AT-2: die
  bösartige Test-App „erreichte“ mit `connect_timeout` einen Dienst auf dem Loopback des Rechners, den ein
  blockierendes `connect` aus ihrer Zelle richtig abgelehnt bekam).
