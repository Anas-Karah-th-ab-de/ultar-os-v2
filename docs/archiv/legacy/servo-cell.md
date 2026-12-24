# Zelle der Seite für die Servo-Engine (`external/servo-host`)

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

**Entfernt am 21.12.2026** (Entscheidung des Inhabers, OFFEN-PLAN 2.10: Servo wird aufgegeben, WPE WebKit ist die
einzige Browser-Engine, `integration/wpe-engine.md`). Der beschriebene Code (`external/servo-host`, die Bau- und
Bündelskripte, `tools/kern-test/servo-run.sh`, das Paket `servo-laufzeit`) ist nicht mehr im Repository; letzter Stand
im Git-Verlauf vor dem Zweig `offen/ent1-entscheidungen`. Nur noch als Verlauf lesen.

Stand: 21.12.2026 (2.8 am Code des Kerns geklärt, Zweig `offen/fn2-store`, kein Bau) · 05.12.2026 · geprüft gegen `main` 4eee87dd · Beleg: Linux (28.11.2026, Builder 192.168.100.12, root, cgroup v2: Selbsttest 13 von 13); auf dem Ultar-Kern nicht gelaufen

## Zweck

Der Engine-Host `ultar-web-engine` läuft in seiner **Zelle ohne eigenes Netz**: neuer Mount-, Prozess-,
IPC- und **Netz-Namensraum** (darin nur ein privates Loopback). Servo erreicht das Internet nur noch
über einen Loopback-Port **in der Zelle**; ein Relais im Host kopiert jede Verbindung auf den
**Unix-Socket des Tor-Clients** des Browsers (`ultar-tor`, dritte Front, Modus 0600). Das ist der einzige
Weg hinaus. WebSockets, die Servo 0.8 ohne Proxy direkt aufbaut, finden keine Route und scheitern –
sie gehen nie am Tor vorbei.

Jeder Fehler beim Bau der Zelle beendet den Host **vor** dem Start von Servo (fail closed); der Browser zeigt
dann den Lese-Modus. Gehört zu `docs/integration/servo-engine.md` und `docs/integration/ultar-web.md`.

## Aufbau

```
Seite (Servo, in der Zelle)  ──TCP──▶  127.0.0.1:PORT (privates Loopback der Zelle)
        Relais-Thread des Hosts (src/relay.rs)  ──Unix-Socket──▶  <engine>/tor.sock
        ultar-tor (Browser-Prozess, dritte Front)  ──▶  Tor  ──▶  Seite
```

| Teil | Datei | Aufgabe |
|---|---|---|
| Tor, dritte Front | `platform/ultar-tor/src/unix.rs` | HTTP-`CONNECT` auf einem Unix-Socket (`Tor::unix_proxy(pfad)`); Pfad geprüft (absolut, sauber, ≤ 100 Byte, Ordner da); Socket wird in einem privaten Ordner (0700) gebunden, auf 0600 gesetzt und dann an den Pfad verschoben (nie ein Moment mit weiterem Modus, keine prozessweite `umask`); alter Socket wird ersetzt, alles andere am Pfad abgelehnt; kein Geheimnis nötig (der Dateimodus schützt), dieselben Abweisungen (dieses Gerät, lokales Netz) und Kreise je Website wie bei den anderen Fronten |
| Browser | `apps/ultar-web/src/cell.rs`, `src/bin/ultar-web.rs`, `src/engine/remote.rs` | `CellSpec::page`: **`network: false`**, rw nur der Engine-Ordner `<Profil>/engine` (mit `tor.sock`) und Downloads – nicht mehr das ganze Profil mit dem Tor-Zustand; `HostConfig::proxy_socket` → `--proxy-socket`; ohne Zelle (`--no-cell`, Entwicklung) bleibt `--proxy` (TCP mit Geheimnis) |
| Host: Plan | `external/servo-host/src/cell/mod.rs` | prüft die Befehlszeile (rein, getestet): `--cell-net` wird abgelehnt, `--proxy` neben einer Zelle auch, `--proxy-socket` Pflicht und innerhalb eines rw-Ordners, Pfade und Speichergrenze nach den Regeln des Browsers (`ultar_web::cell`) |
| Host: Stufen | `src/cell/stage.rs`, `src/cell/view.rs` | siehe unten |
| Host: Relais | `src/relay.rs` | lauscht auf `127.0.0.1:<freier Port>` der Zelle, kopiert jede Verbindung (höchstens 128 gleichzeitig) auf den Unix-Socket, beide Richtungen |
| Host: Selbsttest | `src/cell/selftest.rs`, `--cell-selftest` | prüft **in der fertigen Zelle** (derselbe Code wie beim echten Start bis zum Servo-Start) und meldet je Prüfung eine Zeile |
| Hilfen | `system/hal/ultar-sys/src/cellnet.rs` (+ `raw::unshare_user`) | `loopback_up` (Netlink `RTM_NEWLINK`), `enter_user_namespace`, `drop_capabilities` – additiv, sicher; `unsafe` bleibt in `raw.rs` mit `SAFETY`-Kommentar |

### Die zwei Stufen (wie der Starter, `system/core/ultar-launcher/src/cell`)

1. **Außen** (der Prozess, den der Browser startet, einfädig): Plan prüfen → Speichergruppe
   (`/sys/fs/cgroup/ultar-web-<pid>`, `memory.max`, `memory.swap.max=0`, `memory.oom.group=1`, Prozess tritt
   bei; wird am Ende verlassen und gelöscht) → Wurzelordner `$TMPDIR/ultar-web-cell-<pid>` (0700) → wenn
   nicht root: Benutzer-Namensraum (Ids auf sich selbst abgebildet) → `unshare(pid, net, ipc)` (die Einh~angungen kommen erst innen: Stufe 1 beh~alt den Dateibaum des Hosts, um am Ende aufzur~aumen) →
   Einhängungen privat → startet **sich selbst** mit `--cell-init <Wurzel>` (kein `unsafe`, kein
   `pre_exec`) und wartet; Rückgabe: dessen Exit-Code.
2. **Innen** (pid 1 der Zelle; verweigert, wenn es nicht pid 1 ist): eigener Mount-Namensraum, Einh~angungen privat, Ansicht bauen (tmpfs-Wurzel; Bündel und
   Systemordner **nur lesbar**; Profil/Downloads lesbar+schreibbar, **nie ausführbar**; privates `/tmp` 256 MiB;
   eigenes `/proc`; `/dev` mit `null zero full random urandom` und `shm`) → `pivot_root`, alte Wurzel
   abhängen, Wurzel nur lesbar → Loopback hochfahren (Netlink), einen Port binden und die Verbindung zu sich selbst beweisen → keine neuen
   Privilegien (`no_new_privs`), **alle Capabilities abgelegt** (und geprüft), Kern-Limit 0; auf dem
   Ultar-Kern zusätzlich **alle Ultar-Rechte** abgelegt und geprüft (nicht beobachtet) →
   Relais starten → Servo mit `--proxy http://127.0.0.1:<Port>`.

Der Host stirbt mit seinem Elternprozess (`PR_SET_PDEATHSIG`); Fehler in einer Stufe beenden den Prozess
mit Meldung `cell failed at <Schritt>: …` und Exit 1.

## Verhalten und Grenzen

### Ultar-Kern

Am Code geprüft an 4eee87dd, kein Lauf: `sys_unshare` (`kernel/ultar-kern/src/isolation/calls.rs`) nimmt
`CLONE_NEWNS`, `CLONE_NEWPID` und `CLONE_NEWNET` an (Netz-Namensraum mit eigenem Loopback:
`docs/integration/zell-netz.md`; `NETLINK_ROUTE` in `kernel/ultar-kern/src/rtnl.rs`). `CLONE_NEW_UNSUPPORTED`
nennt weiter cgroup, uts, **ipc** und user – jedes davon gibt `EINVAL`, und weil die Flags zusammen geprüft
werden, bewirkt der ganze Aufruf nichts. Der Host fragt pid, net und ipc in **einem** Aufruf an. Nach dem Code
scheitert der Bau der Zelle auf dem Ultar-Kern deshalb weiter (an `CLONE_NEWIPC`), und der Host beendet sich,
statt mit Netz zu laufen. Seine Meldung (`src/cell/stage.rs`: „this is the Ultar kernel: it has no network
namespace …“) nennt noch den früheren Grund.

Was für die Zelle dort noch zu klären ist:

1. **IPC-Namensraum:** der Kern hat keine SysV-IPC-Aufrufe (`shmget`, `msgget`, `semget` sind nicht
   verteilt). Solange `CLONE_NEWIPC` mit `EINVAL` endet, scheitert auch ein sonst gültiger Aufruf; der Kern
   muss das Flag annehmen (nichts zu isolieren), oder der Host lässt `ipc` dort weg.
2. **Loopback hochfahren:** der Host schickt zuerst Netlink `RTM_NEWLINK` (`lo` hoch), bindet dann `127.0.0.1` und
   verbindet sich selbst mit diesem Port; erst dieser Beweis lässt die Zelle weiterlaufen. Ob der Weg des Kerns
   (`rtnl.rs`) dazu passt: ungeprüft.
3. **`AF_UNIX`** ist da (`sys_socket` Domäne 1, `socketpair`), auch Socket-Dateien in einer gebundenen
   Ordner-Ansicht und `SCM_RIGHTS` für die Bildpuffer – das Relais und der Link zum Browser brauchen nichts weiter.
4. **Speichergruppe:** der Host schreibt `memory.max`, `memory.swap.max`, `memory.oom.group` und `cgroup.procs`
   wie unter Linux (cgroup v2); ob die Gruppen des Ultar-Kerns diese Dateien so annehmen, ist **nicht
   geprüft**.
5. **Benutzer-Namensraum** braucht der Ultar-Kern nicht (Rechte statt root); der Host nimmt ihn nur, wenn
   er unter Linux nicht root ist.
6. Das Ablegen der Ultar-Rechte im Host (`confine`) ist auf dem Kern ungeprüft.

### Grenzen

- **Nicht root unter Linux:** der Pfad über einen Benutzer-Namensraum ist gebaut, aber **nicht bewiesen**:
  der Builder (Ubuntu 24.04) hat `kernel.apparmor_restrict_unprivileged_userns=1`; außerdem kann ein
  Nicht-root-Prozess meist keine Speichergruppe anlegen (es sei denn, die Sitzung hat eine delegierte
  Gruppe; der Host sucht sie nicht), und dann **verweigert** er den Start. Der Starter (Launcher) des
  Systems tut dasselbe nur als root. Produktiv gilt: der Browser läuft mit dem Recht, die Zelle zu bauen
  (root, oder auf dem Ultar-Kern das Recht `MOUNT`).
- **Bündel:** Servo braucht in der Zelle die CA-Zertifikate des Systems (`rustls-platform-verifier`:
  ohne `/etc/ssl/certs` bricht der Ressourcen-Thread ab: „No CA certificates were loaded from the system“)
  und die Schriftdateien/`/etc/fonts`. Das Ultar-Bündel `/usr/lib/ultar/web` muss beides tragen (und
  `SSL_CERT_FILE` bzw. den Standardpfad bedienen); im Test werden `/etc/ssl` und `/etc/fonts` zusätzlich
  eingeblendet (`ULTAR_SHOT_CELL_RO`).
- **Verwaiste Reste:** wird der Außenprozess hart beendet (`SIGKILL`), bleiben sein Wurzelordner
  `ultar-web-cell-<pid>` (leer) und die Speichergruppe stehen; der Innenprozess stirbt (pdeathsig). Beim
  nächsten Start mit gleicher pid wird der leere Ordner ersetzt; die Gruppe nicht. Kein Aufräumen beim
  Systemstart.

## Prüfung

Linux (28.11.2026, Builder 192.168.100.12, Linux 6.8, root, cgroup v2):

- Selbsttest in der Zelle (`--cell-selftest`): **13 von 13** Prüfungen ok (kein `/home`, Wurzel nur Ansicht, nur eigene Prozesse, keine Capabilities und `no_new_privs`, nur `lo`, keine Route zu 1.1.1.1 / LAN / 10.x / IPv6, Ordner wie deklariert, privates `/tmp`, nur harmlose Geräte, Relais erreicht den Browser-Socket).
- Integrationstest `tests/cell.rs` (3 Tests, auch die Verweigerung ohne Zelle/ohne Proxy): 3 von 3 Mal grün.
- Seite durch Zelle und Tor: `shot` (Servo in der Zelle, Tor-Proxy über den Unix-Socket) holte die Tor-Prüfseite; Bild `shot-cell-check-torproject.png` (Ladezeit 11,1 s, Tor-Sonde 7,6 s).
- Aufräumen: nach dem Ende bleibt weder `/sys/fs/cgroup/ultar-web-<pid>` noch `/tmp/ultar-web-cell-<pid>` stehen (Stufe 2 macht ihren Mount-Namensraum selbst).
- Tests: `ultar-sys`, `ultar-tor`, `ultar-web` grün (108 Tests). Im Host-Crate scheiterten am 28.11. `frames::tests::only_changed_rows_are_written_and_reported` sowie clippy `input.rs:150` und `persona.rs:22` (an 4eee87dd ungeprüft).

Nicht gelaufen: die Zelle auf dem Ultar-Kern (weder das Verweigern noch der Bau).

Am Code geklärt (21.12.2026, OFFEN-PLAN 2.8): der Ultar-Kern nimmt `CLONE_NEWNET` an, lehnt `CLONE_NEWIPC` ab – und hat
weder System-V-IPC noch POSIX-Nachrichtenschlangen (`kernel/ultar-kern/src/syscall.rs` verteilt die Aufrufe 29–31,
64–71 und 240–245 nicht, Antwort `ENOSYS`). Ein IPC-Namensraum hätte dort nichts zu trennen; `stage.rs` kann `ipc`
auf dem Ultar-Kern (erkannt an `ultar_rights`) weglassen, und `unshare_words` nennt den Netz-Namensraum zu Unrecht.
Geändert ist nichts: der Host ist ein eigener Arbeitsbereich mit Servo und nur auf dem Bau-Rechner baubar.

## Offen

- siehe OFFEN-PLAN 2.5b – Engine durch den Browser auf dem Kern (die Zelle der Seite gehört dazu).
- siehe OFFEN-PLAN 2.8 – Zelle der Browser-Engine auf dem Ultar-Kern.
