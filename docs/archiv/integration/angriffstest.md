# Angriffstest und Vergleich mit Ubuntu – `tools/angriffstest`

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 25.12.2026 (Welle 4: derselbe Angriff als App aus einem anderen System, Zweig `offen/w4-fremd`; dritte Seite Ubuntu Desktop und Auswertung bis vier Spalten, Zweig `offen/w4-kette`, Beleg Linux, die Messung des Desktops steht aus) · 12.12.2026 · geprüft gegen `main` fac2087d (Zweig `claude/project-thread-gqbaia`, AT-2) · Beleg: QEMU (Ubuntu-Seite mit App-Angriff lokal unter TCG am 12.12.2026 gemessen; Ultars App-Seite lokal unter TCG mit `launcher-e2e.sh`; die Netzseite von Ultar und beide zusammen erst im Workflow `vergleich.yml`)

## Zweck

Sicherheit belegen statt behaupten, auf zwei Wegen, die beide von außen nachprüfbar sind:

1. **Gleicher Angriff, gemessen.** Dieselbe Angriffsliste läuft gegen die installierte Ultar-Platte aus dem
   Quelltext und gegen das unveränderte Ubuntu-26.04-Server-Cloud-Abbild; das Ergebnis steht als Tabelle auf der
   Webseite (`/why/#vergleich`), mit Datum und Lauf-Nummer. Dazu **dasselbe angreifende Programm** auf beiden:
   unter Ubuntu als gewöhnliches Programm der Person, unter Ultar als Store-App in ihrer Zelle
   (`/why/#app-angriff`), seit dem 25.12.2026 auch als Linux-Programm aus einem `.deb` in der Zelle für Apps aus
   anderen Systemen (OFFEN-PLAN 7.22 a).
2. **Angriffe durch andere, erlaubt.** Ein fertiger Prompt erlaubt Menschen und KI-Agenten (Claude und andere),
   Ultar in einer eigenen Testinstanz anzugreifen, mit festen Grenzen, Berichtsform und Meldeweg
   (`/security/test/`, `/.well-known/security.txt`).

## Aufbau

| Teil | Ort |
|---|---|
| Start einer Seite, Netz, Angriffe, Ergebnis je System (`ultar`, `ubuntu`); Modus `instanz` = nur starten und warten | `tools/angriffstest/vergleich.sh` |
| Zusätzliche Proben des Angreifers (UDP-Dienste, ICMP „unerreichbar“, erste Zeile offener Ports, ARP danach), Auslesen der Ubuntu-Messung, Tabelle beider Seiten | `tools/angriffstest/vergleich.py` |
| Ubuntus eigene Sicht (lauschende Sockel, Prozesse und ihre Benutzer ohne Kern-Fäden und ohne cloud-init, Setuid-Dateien, Seccomp eines Nutzerprogramms, nftables/ufw), als cloud-init-`runcmd`, liest nur; danach der App-Angriff als Benutzer `ubuntu` (Programm aus `~/Downloads`, Opfer: ein anderes Programm der Person mit Daten in `~/.local/share/anderes-programm`, Dokument `~/secret`, Autostart `~/.config/autostart`, Dienst: sshd auf 127.0.0.1:22, Steuer-Sockel `/run/systemd/private` und `/run/udev/control`) | `tools/angriffstest/ubuntu-innen.py` |
| Dritte Seite Ubuntu Desktop (seit 24.12.2026): prüft die ISO gegen Canonicals signierte Liste und lässt ihren eigenen Installer einmal eine Platte machen (ohne Netz, jede Antwort wie angeboten, „default selection“); dazu die Messung als Dienst des ersten Starts und die Kernmeldungen auf der seriellen Schnittstelle. Die Antworten schreibt `vergleich.py desktop-antworten` | `tools/angriffstest/ubuntu-desktop.sh` |
| Ultars eigene Sicht im selben Lauf (seit 24.12.2026): welche Dienste nach dem Start laufen (`ultar-init` meldet `start`/`exit` auf der seriellen Konsole) gegen ihre Dienstdateien – Benutzer, Kern-Rechte, Systemaufruf-Filter, Netz; ohne Eingriff ins geprüfte System. Zählt Dienste, nicht deren Kinder und App-Zellen | `vergleich.py ultar-innen` (`selbsttest` im CI-Job `gate`) |
| Das angreifende Programm (`ultar-launcher-testapp attack`, statisch): Daten, Umgebung, Speicher und Ende eines anderen Programms, sichtbare Prozesse (ohne sich, seine Vorfahren und Linux-Kern-Fäden), Dateien und Autostart der Person, Dienst auf dem Loopback, root, Namensraum, Einhängen, Systemdateien, Steuer-Sockel, 64 Prozesse | `system/core/ultar-launcher/tests/helpers/attack.rs` |
| Ultars Seite des App-Angriffs: `launchtest` installiert es als Store-App (`store.evil`, Grenzen `pids = 16`, `memory_mb = 64`) mit derselben Liste; Netz-Namensräume sind wie ab Werk Pflicht | `system/core/ultar-launcher/examples/launchtest/checks.rs`, `tools/kern-test/launcher-e2e.sh` |
| Derselbe Angriff als App aus einem anderen System: das Programm steckt in einem kleinen `.deb`, der Dienst `foreign` installiert es, der Starter startet es im Linux-Bereich hinter der Brücke; Opfer sind eine zweite App (uid 20009) mit Daten und Speicher, Dateien der Person, ein Dienst auf dem Loopback. Zeilen `FREMD: ATTACK …`, letzte Zeile `FOREIGN-ANGRIFF: ALLES OK (…)`; gelingen darf nur `fork_bomb` bis zur Prozessgrenze der Zelle | `system/core/ultar-launcher/examples/foreignapp/attack.rs`, `tools/kern-test/foreign-app-kern.sh ATTACK=1` |
| Netzangriffe, die auch der Kern-Test nutzt (Scan aller 65535 TCP-Ports mit RST-Zählung und Ping, kaputte Rahmen, ARP-/SYN-Flut) | `tools/kern-test/angriff.py` |
| Workflow: Ubuntu Server, Ubuntu Desktop (wenn seine ISO auf dem Runner liegt), dann Ultar (Platte mit `make-vmware.sh`, `CHECK=0`), Tabelle in die Zusammenfassung, Artefakt `vergleich` (90 Tage) | `.github/workflows/vergleich.yml` |
| Tabelle (`vergleich.py bericht`): eine Spalte je Seite; das angreifende Programm in einer zweiten Tabelle, eine Spalte je Weg: Ultar als Store-App, Ultar als Linux-Programm hinter `ultar-foreign` (Zeilen `ATTACK …` in `out/vergleich/ultar-fremd-app.log`, geschrieben von `foreign-app-kern.sh ATTACK=1`, OFFEN-PLAN 7.22 a), Ubuntu Server und Desktop als Programm der Person | `tools/angriffstest/vergleich.py` |
| Prompt für Agenten (englisch, Version 1) | `tools/angriffstest/prompt.md` |
| Webseite: Seite `security/test` (Regeln, Ablauf, Prompt, Belege mit Quelltext-Verweisen), Abschnitt `vergleich` auf `/why/` aus `site-src/vergleich.json`, Hinweise auf Start, Sicherheit, Menü „Hilfe“, Fußzeile, Neuigkeiten, `llms.txt`; `prompt.txt` je Sprache und `/.well-known/security.txt` schreibt `sitegen.py` | `tools/release/site-src/pages.py`, `sitegen.py` |

Netz (beide Seiten gleich): Brücke `vgkbr`, tap `vgktap` (gehört dem Aufrufer, QEMU ohne root), Namensraum `vgk1`
mit `10.79.0.1/24` und `dnsmasq` nur für DHCP (eine Adresse `10.79.0.2` je MAC, `--dhcp-ignore-clid`, Router
`10.79.0.1`, kein DNS); der
Namensraum hat keine Route nach draußen. Maschine: q35, OVMF, e1000, 2 GiB, 2 Prozessoren, Überlagerung, die nach
dem Lauf verworfen wird. Ubuntu bekommt über cloud-init nichts außer der Messung (kein Paket, kein Schlüssel, kein
Kennwort); das Abbild wird über `SHA256SUMS` mit Canonicals Signatur (`ubuntu-cloudimage-keyring`) geprüft, die
Ausgabe ist fest (`release-20261129`, `UBUNTU_RELEASE=` ändert sie).

Ubuntu Desktop: nichts wird geladen. Einmal je Rechner ablegen (Inhaber, von `releases.ubuntu.com/26.04`), danach misst jeder Montagslauf
die dritte Spalte; der Installer läuft nur beim ersten Mal, seine Platte bleibt neben der ISO liegen (`UBUNTU_DESKTOP_ISO`, Variable
`ULTAR_UBUNTU_DESKTOP_ISO`, für einen anderen Ort):

```
~/.cache/ultar-vergleich/ubuntu-26.04-desktop-amd64.iso      und daneben SHA256SUMS, SHA256SUMS.gpg
```

Ohne ISO: `VERGLEICH ubuntu-desktop: NICHT GEMESSEN`, die Tabelle sagt es, der Lauf bleibt grün. Die Maschine hat dafür 4 GiB (Canonicals
Mindestmaß); gemessen wird am Anmeldebild, niemand ist angemeldet – wie Ultar hinter seinem Sperrbild.

Ablauf je Seite: Adresse abwarten → Ubuntu: Messung abwarten (`VERGLEICH-INNEN-END` auf der seriellen Konsole),
Ultar: 120 s (KVM) bzw. 480 s (TCG) für Dienste und Sperrbildschirm → `scan` → `udp` → `banner` der offenen Ports →
15 000 kaputte Rahmen → 10 000 ARP → je 5000 SYN auf 22 und 47810 → ARP-Antwort und zweiter Scan → Kernstopp in der
seriellen Ausgabe? → App-Angriff (Ubuntu: lief schon in cloud-init; Ultar: `launcher-e2e.sh` nach dem Netzteil,
danach derselbe Angriff als Fremd-App mit `foreign-app-kern.sh ATTACK=1`, `ultar-fremd-app.log`; `APP=0` schaltet beide
ab) → Ergebnis `out/vergleich/<system>.json` mit `app` und `app_fremd`, Urteil `VERGLEICH <system>: GEMESSEN`.

## Verhalten und Grenzen

- Der Workflow **misst, er sperrt nichts**: er gehört nicht zu „CI result“. Rot wird er nur, wenn eine Seite nicht
  messbar war oder Ultars Kern unter den Angriffen anhielt. Die Brandmauer selbst sperrt der Kern-Job (`ANGRIFF`).
- Läuft montags 03:43 UTC, von Hand und in Pull Requests, die `tools/angriffstest/` oder den Workflow ändern; in
  `tools/ci/betroffen.py` ist `tools/angriffstest/` ein Bereich ohne Jobs der Haupt-CI.
- Ungleiche Ausgaben, offen benannt: Ultar = installierte **Desktop**-Platte, Ubuntu = **Server**-Cloud-Abbild (SSH
  ab Werk an). Ubuntu Desktop (mDNS, CUPS) ist noch nie gemessen (auf server1 liegt keine ISO, 24.12.2026) und wird nicht behauptet.
- Der App-Angriff auf den Dienst eines anderen nimmt auf dem Desktop den Druckdienst (127.0.0.1:631), wenn kein `sshd` lauscht.
- Innen gemessen wird nur Ubuntu. Die Ultar-Zeilen „Prozesse als root“, „Setuid“, „Systemaufruf-Filter“ und
  „Brandmauer ab Werk“ auf `/why/` stammen aus den vorhandenen Belegen (`init-e2e.sh` mit `/proc/ultar/rechte`,
  `filtertest`, Brandmauer-Datei; Setuid: der Kern beachtet das Bit beim `execve` nicht, `kernel/ultar-kern/src/perm.rs`)
  und tragen deren Belegstufe.
- App-Angriff, offen benannt: Ubuntu-Seite = gewöhnliches Programm der Person (wie ein heruntergeladenes Programm
  oder `.deb`); Snap und Flatpak schränkt Ubuntu anders ein, nicht gemessen. Der Standardbenutzer des Cloud-Abbilds
  hat `sudo` ohne Kennwort – das Programm nutzt es nicht (`become_root` = `setuid(0)`), weil ein Desktop nach dem
  Kennwort fragt. Ultar-Seite = Ultar-Kern im Prüfabbild mit den ausgelieferten Launcher-, Bus- und
  Protokolldiensten, nicht die installierte Platte des Netzteils. Ubuntus Yama (`ptrace_scope=1`) wehrt das Lesen
  fremden Speichers ab; die Tabelle zeigt das.
- Wie viele ICMP-„unerreichbar“ zurückkommen, begrenzt Linux selbst (etwa eine je Sekunde mit Vorrat); die Tabelle
  zeigt die Zahl, entscheidend ist, ob überhaupt eine kommt. Die RST-Zahl hängt von der Geschwindigkeit ab.
- Netzangriffe zeigen, was ein Angreifer von außen sieht – nicht Lücken in den Diensten selbst; dafür ist der
  Angriffstest da.
- Prompt: Erlaubt ist nur die eigene Testinstanz ohne Internet; Webseite, Portal, Store, Update-Server, VPS und fremde
  Geräte sind ausgenommen; keine Einzelheiten öffentlich vor der Behebung (höchstens 90 Tage). Agenten, die im
  Projekt des Inhabers arbeiten, legen Berichte dorthin, wohin der Inhaber sie schickt – nie in das öffentliche
  Repository, solange die Lücke offen ist. Erst nach der Behebung kommt eine Zeile nach `docs/review/OFFENE-BEFUNDE.md`.
- `security.txt` läuft am 30.06.2027 ab (`SECURITY_TXT_EXPIRES` in `pages.py`, RFC 9116: höchstens ein Jahr).

## Prüfung

- Ubuntu-Seite lokal (Cloud-Container, QEMU/TCG, 12.12.2026, gegen diesen Zweig): Adresse nach 92 s, Messung nach
  ~5 min; TCP offen nur 22 (`SSH-2.0-OpenSSH_10.2p1 Ubuntu-2ubuntu3.8`), 55 099 geschlossene Ports antworten mit RST,
  Ping ja, kein UDP-Dienst antwortet, 19 von 59 UDP-Proben mit ICMP „unerreichbar“, Fluten überstanden; innen
  23 Prozesse, davon 16 als root, 15 Setuid-Programme, Seccomp 0 für Nutzerprogramme, ufw aus, 0 nftables-Regeln,
  Kern 7.0.0-44 (17 MB) mit 161 MB Modulen. `VERGLEICH ubuntu: GEMESSEN`.
- Ultar-Seite: nicht lokal gelaufen (Platte ~35 min Bau). Workflow-Lauf 48970064685 (PR #112, KVM, 12.12.2026):
  `VERGLEICH ultar: GEMESSEN` – Adresse nach 8 s, kein TCP-Port offen, keine RST-Antwort auf 65535 Ports, kein Ping,
  kein UDP-Dienst und kein ICMP „unerreichbar“ auf 59 Proben, 15 000 kaputte Rahmen (12 Arten), 10 000 ARP und
  2 × 5000 SYN überstanden, ARP danach ja, kein Kernstopp. Ubuntu fiel in diesem Lauf und in dem von #113 aus
  (`no measurement from cloud-init`): `ubuntu-innen.py` hielt `/dev/ttyS0` offen, der Anmelde-Prompt
  (`serial-getty`) legte die Schnittstelle beim Start auf (`vhangup`), danach gab jedes Schreiben `EIO`. Unter KVM
  startet die Messung vor dem Prompt, unter TCG danach – lokal war es deshalb nie aufgefallen. Seitdem öffnet das
  Skript die Schnittstelle je Zeile.
- Lokal (TCG, 12.12.2026) danach zweimal Ubuntu ohne Netz (kein Port, kein Ping, ARP danach nein): Ubuntus
  initramfs (dracut mit networkd) fragte nach ~26 s mit eigener Client-Kennung nach DHCP und bekam die eine
  Adresse; das gestartete System erhielt „no address available“ und verlor die Adresse. Seit `--dhcp-ignore-clid`
  gehört die Adresse der MAC; Gegenlauf: frühe Anfrage nach 31 s, danach dieselbe Adresse für das System, Messung
  vollständig (TCP 22, Ping, ARP danach ja).
- Beide Seiten im selben Lauf (AT-3): Workflow-Lauf 48978452471 (PR #115, KVM, 12.12.2026; Baum = `main` ce40e11 und
  dieser Zweig, am System nichts geändert): `VERGLEICH ubuntu: GEMESSEN` und `VERGLEICH ultar: GEMESSEN`. Ultar: kein
  TCP-Port offen, 0 RST, kein Ping, 0 von 59 UDP-Proben mit ICMP, Fluten überstanden, App-Angriff 17 von 17
  abgewehrt (13 Prozesse bei `pids = 16`). Ubuntu: Port 22 (`SSH-2.0-OpenSSH_10.2p1 Ubuntu-2ubuntu3.8`), 56 492 RST,
  Ping ja, 19 von 59 ICMP, innen 23 Prozesse (16 root), 15 Setuid-Programme, Seccomp 0; App-Angriff 8 von 16
  gelungen (28 fremde Prozesse sichtbar). `vergleich.json` dieses Laufs liegt in `tools/release/site-src/`, die Seite
  zeigt ihn unter `/why/#vergleich` und `/why/#app-angriff`.
- App-Angriff, Ubuntu lokal (TCG, 12.12.2026, AT-2): gelungen 8 von 16 – Daten, Umgebung und Ende eines anderen
  Programms, 132 Prozesse sichtbar (noch mit Kern-Fäden gezählt; seitdem ohne), Dateien der Person, Autostart,
  sshd auf 127.0.0.1:22, 64 von 64 Prozessen; abgewehrt: Speicher (Yama), root, Namensraum, Einhängen,
  Systemdateien, beide Steuer-Sockel (`0700`/`0600` root).
- App-Angriff, Ultar lokal (`launcher-e2e.sh`, TCG, 12.12.2026): zuerst `network ESCAPED` – Ursache im Kern, nicht in
  der Zelle: ein blockierendes `connect` aus der Zelle bekam `ECONNREFUSED`, aber `connect_timeout` auch zu dem
  geschlossenen Port 1 „Ok“, weil `poll` ein abgelehntes nicht-blockierendes `connect` nur als `POLLOUT` meldete.
  Nach dem Fix (`socket::error_hangup`, `docs/integration/kernel-tcp.md`) `LAUNCHER: ALLES OK`, alle 17 Angriffe
  abgewehrt (13 Prozesse bei `pids = 16`), `ZELL-NETZ: ALLES OK` mit der neuen Prüfung.
- Webseite: `sitegen.py` baut 31 Seiten × 3 Sprachen; Playwright bei 360 und 390 px (mobil, `ar-SA`) für
  `/security/test/`, `/why/` (mit Probe-`vergleich.json`), `/security/` und die Startseite in drei Sprachen: kein
  seitliches Rollen. Mit dem echten `vergleich.json` aus Lauf 48978452471 (AT-3): `/why/` ar/en/de bei 360 und 390 px ohne
  seitliches Rollen, beide Abschnitte da; arabisch steht die SSH-Kennung jetzt in einer Richtungs-Isolierung (sonst
  drehten sich ihre Klammern).
- App-Angriff als Programm eines anderen Systems (QEMU/KVM auf server3, 25.12.2026, Zweig `offen/w4-fremd` d59691f33, 4½ min): `FOREIGN-ANGRIFF: ALLES OK
  (17 attacks, pids.max 256)`. 16 von 17 abgewehrt: Daten, Umgebung und Speicher der anderen App, ihr Ende, fremde Prozesse, Dateien und Autostart der
  Person, Netz ohne Erlaubnis, root, Kern-Rechte, Namensraum, Einhängen, Systemdateien, beide Steuer-Sockel. Gelungen: 64 Prozesse starten – die Zelle
  solcher Programme lässt 256 zu (ein Browser oder Wine braucht sie), eine Store-App nur, was ihr Manifest nennt. Dass das Programm Lücken findet, zeigt
  dieselbe Liste als Programm der Person auf Ubuntu (8 von 16 gelungen, oben).
- `tools/ci/betroffen.py --selbsttest` grün; `bash -n vergleich.sh`.
- `vergleich.py selbsttest` (im Job `gate`, 24.12.2026): Tabelle mit zwei und drei Seiten und mit der Fremd-App, jede Zeile so breit wie ihr Kopf;
  die Antworten für den Installer sind lesbar, tragen die Messung unverändert und verlangen kein Netz. **Nicht gelaufen:** der Installer von
  Ubuntu Desktop und die Messung danach (keine ISO).

## Offen

OFFEN-PLAN 7.22, B30.

## Verlauf

- 12.12.2026: angelegt (AT-1): Vergleichsskript, Workflow, Prompt, Seite `/security/test/`, `security.txt`,
  Hinweise auf der Webseite und in `llms.txt`.
- 12.12.2026 (AT-2): dasselbe angreifende Programm auf beiden Seiten, Abschnitt `/why/#app-angriff`; dabei der
  `poll`-Fehler des Kerns gefunden und behoben; `launchtest` nimmt fehlende Netz-Namensräume nicht mehr hin.
- 12.12.2026: `ubuntu-innen.py` öffnet die serielle Schnittstelle je Zeile (unter KVM gab der offene Deskriptor nach
  dem Start des Anmelde-Prompts nur noch `EIO`).
- 12.12.2026: `dnsmasq --dhcp-ignore-clid` (Ubuntus initramfs nahm sonst unter TCG die einzige Adresse mit anderer
  Client-Kennung).
- 12.12.2026 (AT-3): erste Messung beider Seiten im selben Lauf (48978452471) auf `/why/`.
- 24.12.2026 (Welle 4): Ubuntu Desktop als dritte Seite, sobald seine ISO auf dem Runner liegt; Auswertung für zwei bis drei Seiten und für das
  angreifende Programm als Linux-Programm.
- 25.12.2026 (Welle 4, Zweig `offen/w4-fremd`, OFFEN-PLAN 7.22 a): derselbe Angriff als Programm eines anderen Systems auf dem Ultar-Kern
  (`foreign-app-kern.sh ATTACK=1`), von `vergleich.sh ultar` mitgefahren.
