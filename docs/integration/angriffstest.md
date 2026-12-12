# Angriffstest und Vergleich mit Ubuntu – `tools/angriffstest`

Stand: 12.12.2026 · geprüft gegen `main` d81daf1d (Zweig `claude/project-thread-gqbaia`) · Beleg: QEMU (Ubuntu-Seite lokal unter TCG am 12.12.2026 gemessen; Ultar-Seite und beide zusammen erst im Workflow `vergleich.yml` des Pull Requests)

## Zweck

Sicherheit belegen statt behaupten, auf zwei Wegen, die beide von außen nachprüfbar sind:

1. **Gleicher Angriff, gemessen.** Dieselbe Angriffsliste läuft gegen die installierte Ultar-Platte aus dem
   Quelltext und gegen das unveränderte Ubuntu-26.04-Server-Cloud-Abbild; das Ergebnis steht als Tabelle auf der
   Webseite (`/why/#vergleich`), mit Datum und Lauf-Nummer.
2. **Angriffe durch andere, erlaubt.** Ein fertiger Prompt erlaubt Menschen und KI-Agenten (Claude und andere),
   Ultar in einer eigenen Testinstanz anzugreifen, mit festen Grenzen, Berichtsform und Meldeweg
   (`/security/test/`, `/.well-known/security.txt`).

## Aufbau

| Teil | Ort |
|---|---|
| Start einer Seite, Netz, Angriffe, Ergebnis je System (`ultar`, `ubuntu`); Modus `instanz` = nur starten und warten | `tools/angriffstest/vergleich.sh` |
| Zusätzliche Proben des Angreifers (UDP-Dienste, ICMP „unerreichbar“, erste Zeile offener Ports, ARP danach), Auslesen der Ubuntu-Messung, Tabelle beider Seiten | `tools/angriffstest/vergleich.py` |
| Ubuntus eigene Sicht (lauschende Sockel, Prozesse und ihre Benutzer ohne Kern-Fäden und ohne cloud-init, Setuid-Dateien, Seccomp eines Nutzerprogramms, nftables/ufw), als cloud-init-`runcmd`, liest nur | `tools/angriffstest/ubuntu-innen.py` |
| Netzangriffe, die auch der Kern-Test nutzt (Scan aller 65535 TCP-Ports mit RST-Zählung und Ping, kaputte Rahmen, ARP-/SYN-Flut) | `tools/kern-test/angriff.py` |
| Workflow: Ubuntu, dann Ultar (Platte mit `make-vmware.sh`, `CHECK=0`), Tabelle in die Zusammenfassung, Artefakt `vergleich` (90 Tage) | `.github/workflows/vergleich.yml` |
| Prompt für Agenten (englisch, Version 1) | `tools/angriffstest/prompt.md` |
| Webseite: Seite `security/test` (Regeln, Ablauf, Prompt, Belege mit Quelltext-Verweisen), Abschnitt `vergleich` auf `/why/` aus `site-src/vergleich.json`, Hinweise auf Start, Sicherheit, Menü „Hilfe“, Fußzeile, Neuigkeiten, `llms.txt`; `prompt.txt` je Sprache und `/.well-known/security.txt` schreibt `sitegen.py` | `tools/release/site-src/pages.py`, `sitegen.py` |

Netz (beide Seiten gleich): Brücke `vgkbr`, tap `vgktap` (gehört dem Aufrufer, QEMU ohne root), Namensraum `vgk1`
mit `10.79.0.1/24` und `dnsmasq` nur für DHCP (eine Adresse `10.79.0.2`, Router `10.79.0.1`, kein DNS); der
Namensraum hat keine Route nach draußen. Maschine: q35, OVMF, e1000, 2 GiB, 2 Prozessoren, Überlagerung, die nach
dem Lauf verworfen wird. Ubuntu bekommt über cloud-init nichts außer der Messung (kein Paket, kein Schlüssel, kein
Kennwort); das Abbild wird über `SHA256SUMS` mit Canonicals Signatur (`ubuntu-cloudimage-keyring`) geprüft, die
Ausgabe ist fest (`release-20261129`, `UBUNTU_RELEASE=` ändert sie).

Ablauf je Seite: Adresse abwarten → Ubuntu: Messung abwarten (`VERGLEICH-INNEN-END` auf der seriellen Konsole),
Ultar: 120 s (KVM) bzw. 480 s (TCG) für Dienste und Sperrbildschirm → `scan` → `udp` → `banner` der offenen Ports →
15 000 kaputte Rahmen → 10 000 ARP → je 5000 SYN auf 22 und 47810 → ARP-Antwort und zweiter Scan → Kernstopp in der
seriellen Ausgabe? Ergebnis `out/vergleich/<system>.json`, Urteil `VERGLEICH <system>: GEMESSEN`.

## Verhalten und Grenzen

- Der Workflow **misst, er sperrt nichts**: er gehört nicht zu „CI result“. Rot wird er nur, wenn eine Seite nicht
  messbar war oder Ultars Kern unter den Angriffen anhielt. Die Brandmauer selbst sperrt der Kern-Job (`ANGRIFF`).
- Läuft montags 03:43 UTC, von Hand und in Pull Requests, die `tools/angriffstest/` oder den Workflow ändern; in
  `tools/ci/betroffen.py` ist `tools/angriffstest/` ein Bereich ohne Jobs der Haupt-CI.
- Ungleiche Ausgaben, offen benannt: Ultar = installierte **Desktop**-Platte, Ubuntu = **Server**-Cloud-Abbild (SSH
  ab Werk an). Ubuntu Desktop (mDNS, CUPS) ist nicht gemessen und wird nicht behauptet.
- Innen gemessen wird nur Ubuntu. Die Ultar-Zeilen „Prozesse als root“, „Setuid“, „Systemaufruf-Filter“ und
  „Brandmauer ab Werk“ auf `/why/` stammen aus den vorhandenen Belegen (`init-e2e.sh` mit `/proc/ultar/rechte`,
  `filtertest`, Brandmauer-Datei; Setuid: der Kern beachtet das Bit beim `execve` nicht, `kernel/ultar-kern/src/perm.rs`)
  und tragen deren Belegstufe.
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
- Ultar-Seite: nicht lokal gelaufen (Platte ~35 min Bau); belegt erst der Workflow des Pull Requests.
- Webseite: `sitegen.py` baut 31 Seiten × 3 Sprachen; Playwright bei 360 und 390 px (mobil, `ar-SA`) für
  `/security/test/`, `/why/` (mit Probe-`vergleich.json`), `/security/` und die Startseite in drei Sprachen: kein
  seitliches Rollen.
- `tools/ci/betroffen.py --selbsttest` grün; `bash -n vergleich.sh`.

## Offen

OFFEN-PLAN 7.22, B30.

## Verlauf

- 12.12.2026: angelegt (AT-1): Vergleichsskript, Workflow, Prompt, Seite `/security/test/`, `security.txt`,
  Hinweise auf der Webseite und in `llms.txt`.
