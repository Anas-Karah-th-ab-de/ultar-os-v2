# ADR: Warten je Objekt statt globalem Ereigniszähler

Stand: 05.12.2026 · geprüft gegen `main` 4eee87dd · Beleg: Gerät (05.12.2026: Leerlauf ≈ 97 % über 16 Kerne, `weckziel` zweimal bestanden); QEMU/KVM (16 Kerne: 37,2 % → 99,81 %)

Status: **angenommen und gebaut** · Code:
`kernel/ultar-kern/src/waitkey.rs`, `proc.rs` (`wake_inner`, `poll_wakes`, `net_wakes`), `proc/nap.rs`, `pipe.rs`,
`syscall.rs` (`watch_fds`), Prüfung `user/weckziel.c`, Messung `tools/kern-test/leerlauf-mess.sh`

## Befund

Am Beelink (16 Kerne, Desktop im Leerlauf) waren die Kerne zu ~86 % beschäftigt, `ultar-busd` brauchte ~90 % eines
Kerns, fast alles Kernzeit; rund 12.800 poll-Weckungen/s bei ~1.650 echten Systemaufrufen/s. Ursache: Jeder Faden in
`read`, `accept`, `poll`, `select`, `epoll_wait` wartete auf **einen** Zähler für das ganze System (`socket::gen`).
Jedes Ereignis – Rohr beschrieben, Signal, fertiges USB-Paket, TCP-Segment, Deskriptor geschlossen – machte jeden
dieser Fäden bereit; er lief an, fand nichts und blockierte wieder.

In QEMU fehlt die Quelle (keine Ton-/Bluetooth-/Kamera-Ströme). Die Messung stellt sie nach: `weckziel stoerer`
schreibt und liest ~700-mal je Sekunde ein **eigenes** eventfd, auf das niemand wartet. Das genügte, um das Bild des
Geräts zu erzeugen (Tabelle unten).

## Entscheidung

1. **Tabelle von Generationen** (`waitkey::GENS`, 4096 Zähler) und ein **Schlüssel** (`Key`) je Ereignisquelle:
   - Objekt: Schlüssel = Hash seiner Adresse (`Key::of`). Rohr (damit beide Richtungen eines Unix-Sockets, Pty,
     netlink- und uevent-Warteschlangen), lauschender Unix-Socket, eventfd, timerfd, epoll-Liste. Teilen zwei Objekte
     einen Schlüssel, schaut ein Wartender einmal vergeblich nach – mehr nicht.
   - Geräteklasse, fester Schlüssel: Eingabeknoten, Bluetooth, Ton, Kamera; dazu Signale und „neuer Deskriptor“.
   - `Key::UNSORTED`: Quellen ohne eigenen Schlüssel (TCP/UDP). `Key::ANY`: zählt bei jedem Ereignis mit.
2. **Wartender merkt sich, was er sah** (`Seen`): blockierendes Lesen/Schreiben/accept die Generation eines
   Schlüssels; `poll`/`select`/`epoll_wait` die Schlüssel aller Deskriptoren in `Proc::watch` und die **Summe** ihrer
   Generationen. Der Weckdurchlauf rechnet nur nach, ohne den Faden bereit zu machen.
3. **Kein verlorenes Wecken:** Wartender liest die Generation, *dann* prüft er das Objekt, dann blockiert er mit dem
   Gelesenen; die Quelle ändert das Objekt, *dann* zählt sie. Generationen wachsen nur, also ändert sich eine Summe
   genau dann, wenn sich ein Summand ändert. `pipe.rs` meldet jede Änderung des Puffers selbst (`Pipe::changed`).
4. **Netz darunter:** Ein Warten auf ein Ereignis wird nach 1 s auch ohne Ereignis einmal nachgesehen
   (`proc::RECHECK_MS`, Zähler `nachschau`). Eine Änderung, die keine Quelle meldet, kostet dann eine Sekunde, nicht
   das Programm.
5. **Wer weckt den Kern?** Der Weckdurchlauf läuft, wenn ein Kern durch den Planer kommt. Meldet ein Kern ein
   Ereignis und kehrt ohne eigenen Durchlauf in den Benutzercode zurück, weckt er **einen** schlafenden Kern
   (`nap::event`/`to_user`, IPI `VEC_WAKE`); blockiert er gleich danach selbst (Aufruf und Warten auf die Antwort),
   macht er den Durchlauf selbst und weckt niemanden. Nimmt ein Kern einen Faden und ein Faden eines anderen
   Adressraums könnte ebenfalls laufen, weckt er dafür einen schlafenden Kern (`nap::picked`).
6. **Sperren:** `waitkey` nimmt keine. `Key::changed` sind zwei atomare Additionen und ein Merker des Kerns; aufrufbar
   unter jeder Sperre und aus Unterbrechungs-Handlern. Reihenfolge wie bisher: `PROCS` zuerst, darin die Sperre des
   Objekts (Rohrpuffer, eventfd-Zähler, epoll-Liste); `UNIX_LISTEN` vor einem Socket.

## Bestandsaufnahme: wer wartet worauf, wer weckt

| Wartestelle | wartet auf | geweckt durch |
|---|---|---|
| `read`/`recvmsg` auf Rohr, Unix-Verbindung, Pty | Schlüssel des Lese-Rohrs | `Pipe::push*`, `shut_down`, Schließen eines Endes (`Fd::drop`), Lauscher weg |
| `write`/`sendmsg` an vollem Rohr | Schlüssel des Schreib-Rohrs | `Pipe::take*`, `set_capacity`, `shut_down`, Schließen |
| `accept` (Unix) | Schlüssel des Lauschers | `connect`, `shutdown`, `close` |
| `read` eventfd | Schlüssel des Zählers | `write` darauf, `close` |
| `read` timerfd | Schlüssel + Frist | `timerfd_settime` (neu), Zeit, `close` |
| `read` signalfd | `Key::SIGNAL` + Prüfung im Durchlauf | `signal::send_locked` |
| `read` `/dev/input/event*`, `hci` | `INPUT_NODES` / `BLUETOOTH` + 8 ms | `input.rs`, `eingabe.rs`, `gen_xhci/bt.rs` |
| `read` `pcm`, `kamera` | Zeit (5 / 4 ms, unverändert) | – |
| `read` Konsole (`Wait::Input`) | Terminal | Durchlauf fragt das Terminal |
| `poll`, `ppoll`, `select`, `epoll_wait` | Summe aller Schlüssel (+ epoll-Liste), Frist, Signale | die jeweilige Quelle; `epoll_ctl` (neu) |
| TCP/UDP `connect`, `accept`, `recv*`, `send*` | `Key::UNSORTED` | `socket.rs`: Datagramm, jedes TCP-Segment, Zeitablauf |
| Futex, `nanosleep`, `wait4`/vfork, `pause`, GPU/NPU (`Wait::Tick`) | unverändert | `futex_wake_locked`, Zeit, Kindende, Signal, `proc::device_wake` → `apic::wake_waiters` |

`irqwait.rs` betrifft keine Fäden: dort hält ein Treiber seinen Kern an, bis das Gerät antwortet.

Löcher, die der globale Zähler zufällig verdeckt hatte und die `weckziel` am alten Stand zeigte (Faden wachte in
ruhiger Maschine gar nicht auf): `epoll_ctl` während `epoll_wait`, `timerfd_settime` während `read`/`poll`. Dazu
mehrere Stellen, die den Zähler erst **nach** dem Blick aufs Objekt lasen (Rohr-`read`, `accept`, signalfd).

## Was global blieb

- **TCP/UDP-Sockets** (`Key::UNSORTED`): alle warten gemeinsam; jedes Segment weckt alle Socket-Wartenden.
- **Konsole:** Liegt ungelesene Terminal-Eingabe vor, weckt der Durchlauf jeden poll-Wartenden (wie bisher).
- **Rückfall `Key::ANY`:** ein Warten auf mehr als 512 Deskriptoren oder ohne Speicher für die Liste.
- **Nummer ohne offenen Deskriptor** in einer epoll-Liste: wartet auf `Key::FD_TABLE` (`Proc::add_fd`); `dup2` auf
  eine feste Nummer meldet nicht – das fängt die Nachschau.
- Schließen von signalfd und Geräteknoten meldet nicht (Nachschau).

## Messung (QEMU/KVM, 16 Kerne, Desktop entsperrt, je 40–60 s)

| | vorher, ruhig | nachher, ruhig | vorher, mit Ereignisquelle | nachher, mit Ereignisquelle |
|---|---|---|---|---|
| Ereignisse/s | 11 | 63¹ | 1581 | 1270 |
| idle | 99,65 % | 99,92 % | **37,2 %** | **99,75 %** |
| poll-Weckungen/s | 394 | 199 | **50.136** | **200** |
| Weckungen blockierender Aufrufe/s | 70 | 18 | **11.636** | **19** |
| Systemaufrufe/s | 819 | 817 | 3171 | 2627 |
| Kernzeit `ultar-busd` | 5,1 ms/s | 0,8 ms/s | **872 ms/s** | **1,0 ms/s** |
| Kernzeit `ultar-logd` | 4,3 ms/s | 0,5 ms/s | **762 ms/s** | **0,6 ms/s** |

¹ davon 52/s „deskriptor-neu“ (jedes `open` zählt jetzt als Ereignis für `Key::FD_TABLE`).

Die verbleibenden ~200 poll-Weckungen/s: ~120 die 8-ms-Frist der Eingabeknoten (Compositor), ~75 Nachschau, 3 echte
Ereignisse. `weckziel` (48 Fäden, 300 Nachrichten): 1,0–1,1 Weckungen je Nachricht (vorher 47–123, je nach Zahl der
Wartenden). Schreiber rechnet weiter, Faden hat die Nachricht nach 35–43 µs im Mittel (ohne Punkt 5: 750–800 µs).

Je Stufe: A zählt nur (kein Unterschied); B trennt die Geräteklassen – in QEMU ohne Wirkung, weil diese Geräte
fehlen; C bringt den Sprung (idle 99,98 % mit Ereignisquelle); D kostet davon 0,2 Punkte (ein Kern schaut je Ereignis
nach) und bringt die kurze Weckzeit.

## Offen

- Am Gerät gemessen am 05.12.2026 (Leerlauf ≈ 97 %, `docs/STAND.md`). Die geltende Liste des Rests steht in
  `docs/OFFEN-PLAN.md` 3.10, der Weck-IPI-Rundruf in 3.11. Zur Auswertung am Gerät: Zeile `ereignisse` zeigt, welche Quellen dort die Ereignisse
  liefern; `nachschau` zeigt, ob das Netz trägt.
- 8-ms-Frist der Eingabeknoten: `input.rs` meldet Ereignisse schon, die Frist könnte entfallen (−120 Weckungen/s).
- TCP/UDP je Socket; geschlossene Deskriptoren aus epoll-Listen nehmen (dann entfällt `Key::FD_TABLE`).
- `RECHECK_MS` anheben, wenn am Gerät über Tage keine Nachschau etwas findet (heute nicht unterscheidbar gezählt).
