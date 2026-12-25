# Sicherheitsaudit SA-1 – Testergebnisse

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 13.12.2026 · geprüft gegen `main` aa9ca905, Nachtrag SA-2 gegen Zweig `claude/project-thread-5tco68` · Art: Stand · Gilt: ja – Momentaufnahme des Audits SA-1 mit Nachtrag SA-2 (Abschnitt 6)

Teil des Audits SA-1 (Index: `security/SECURITY-EXECUTIVE-SUMMARY.md`). Hier steht **nur, was tatsächlich gelaufen ist**,
mit Commit, Umgebung, Kommando und Protokoll. Was nicht lief, steht unter „Nicht ausgeführt“ und zählt nirgends als bestanden.

## 1. Prüfgegenstand

| Angabe | Wert |
|---|---|
| Repository | `Anas-Karah-th-ab-de/ultar-os-v2`, Sichtbarkeit laut API `private` (13.12.2026) |
| Audit-Commit | `aa9ca9053607244fb261577a42588513e44ecee7` (`main`, 13.12.2026; Code identisch mit `46da2225`, dazu nur die Markierungszeile SA-1 in `docs/OFFEN-PLAN.md`) |
| Version | `tools/release/VERSION` = 0.9.5 |
| Releases / Tags | GitHub-API: **keine Releases**; Tags nur `archive/wip-integration`, `archive/wip-integration-2` – **kein Versions-Tag**, `release.yml` nie auf einem Tag gelaufen |
| Umfang Code | ~883 000 Zeilen Rust in 3 560 Dateien; Kern `kernel/ultar-kern` 67 857 Zeilen, Lader `kernel/ultar-loader` 5 237 Zeilen |
| Letzte 100 Commits | 11.–13.12.2026, davon 19 PR-Merges, 33 mit sicherheitsbezogenem Betreff |
| Lokale Umgebung | Cloud-Container, 4 vCPU, 15 GB RAM, Ubuntu 24.04-Basis, QEMU 8.x **nur TCG (kein KVM)**, OVMF, swtpm, Rust 1.97.0; kein Zugang zum Beelink oder zum A30 |
| Belegablage | Rohprotokolle im Projektordner `sicherheitsaudit/belege/` (Dateinamen unten); CI-Protokolle jederzeit über `gh api repos/Anas-Karah-th-ab-de/ultar-os-v2/actions/jobs/<job>/logs` abrufbar |

## 2. Lokal ausgeführte Tests (dieses Audit, Commit aa9ca905)

Kernabbild gebaut mit `IMG=1 bash scripts/build-kern.sh` (1 min 48 s, Exit 0). Alle QEMU-Läufe mit
`CPU=max,+smep,+smap SMP=2`, TCG.

| ID | Testgruppe | Kommando (Wurzel des Repos) | Erwartet | Ergebnis | Protokoll |
|---|---|---|---|---|---|
| T2-01 | T2/T3 Kern, Rechte | `QARGS="-netdev user,id=n2 -device e1000,netdev=n2" CPU=max,+smep,+smap SMP=2 python3 tools/kern-test/qtest.py out/ultar-kern-esp.img geraete sicherheit "init /bin/rechtetest" /bin/kerntest /bin/busck /bin/zelltest /bin/rechtetest /bin/geraetetest /bin/schutztest /bin/fdtest /bin/filtertest "/bin/weckziel 48 300" "/bin/weckziel netz 48 300"` | alle `ALLES OK`, `w+x-seiten 0`, SMEP/SMAP-Verstoß gefangen | **bestanden**: RECHTETEST-INIT, ZELLTEST, RECHTETEST, GERAETETEST, SCHUTZTEST, WECKZIEL, WECKZIEL-NETZ `ALLES OK`; `w+x-seiten 0`; `smap-verstoss gefangen`, `smep-verstoss gefangen`. Kern meldet zugleich `spectre-v2-kern UNGESCHUETZT`, `ibpb UNGESCHUETZT`, `amd-retbleed-srso UNGEKLAERT` (emulierte CPU ohne Mikrocode, siehe V-13) | `t2-kern.log` |
| T2-02 | T2 Exploit-Mitigation: ASLR | eigenes Prüfprogramm `aslrprobe.c` (Projektordner `sicherheitsaudit/belege/`), `gcc -O2 -static-pie -fPIE`, per `mcopy` in eine **Kopie** des ESP-Abbilds, dann `qtest.py <kopie> /bin/aslrprobe /bin/aslrprobe /bin/aslrprobe` und ein zweiter Start mit `/bin/aslrprobe` | Adressen von Code, Daten, Stapel, Heap, mmap je Prozess verschieden (wie unter Linux) | **nicht bestanden**: in 4 Prozessen über 2 Starts identisch: `code=0x55555555b900 data=0x555555608a04 stack=0x7fffffffecd4 heap=0x5555556104d0 mmap=0x7f0000000000`. Gegenprobe unter Linux (Container): Adressen in jedem Lauf verschieden → **V-01** | `t2-aslr-boot1.log`, `t2-aslr-boot2.log` |
| T5-01 | T5 DMA/IOMMU | `IMG=out/ultar-kern-esp.img bash tools/kern-test/iommu-fehler.sh` | `IOMMU-FEHLER: ALLES OK` | **bestanden** (emulierte VT-d, TCG) | `t5-iommu.log` |
| T4-01 | T4 Netz | `IMG=out/ultar-kern-esp.img bash tools/kern-test/angriff-test.sh` (Brücke + tap im Container, Angreifer = Host) | 12 Prüfungen bestanden | **bestanden 12/0**: Portscan 65 535 TCP nichts offen/gefiltert; kein Ping; Dienst als root mit Port nur für anderen Benutzer unsichtbar; 15 000 kaputte Rahmen, 10 000 ARP, 10 000 SYN überstanden; 3 000 blinde RST trennen nicht; Speicher stabil (763 864 → 761 988 kB) | `t4-angriff.log` |
| T1-01 | T1 Startkette | `KERN=…/ultar-kern.efi bash tools/kern-test/startbild-signatur.sh` | `STARTBILD: ALLES OK (21 checks)` | **bestanden 21/21**: veränderter Kern abgelehnt, fremder Schlüssel abgelehnt, unsigniert abgelehnt, Rettungsabbild verändert abgelehnt, Versuchskern dreimal abgelehnt → alter Slot, Release-Lader lehnt Entwicklungsschlüssel ab, Unterschlüssel außerhalb Versionsbereich abgelehnt, fremde Wurzel abgelehnt | `t1-startbild.log` |
| T1-02 | T1 Secure Boot + TPM | `KERN=…/ultar-kern.efi bash tools/kern-test/secureboot.sh` (OVMF mit eigenen Schlüsseln, swtpm; braucht `sbsigntool`, `virt-fw-vars`) | `SECUREBOOT: ALLES OK` | **bestanden 52/52** (80 `ok`-Zeilen, 0 `FAIL`): Release-Lader unsigniert und mit fremdem db von der Firmware abgelehnt; PCR 9 = Slot-Eintrag, Verity-Wurzel, Kern, Optionen in dieser Reihenfolge, nachgerechnet; Messfehler → Kern nicht gestartet (fail-closed); Untergrenze im TPM | `t1-secureboot.log` |
| T6-01 | T6 Update, Startkette, Pakete (Host) | `cargo test --locked --no-fail-fast -p ultar-update -p ultar-verity -p ultar-slots -p ultar-sysfilter -p ultar-busd -p ultar-init -p ultar-secure -p ultar-pkg -p ultar-sshd -p ultar-luks -p ultar-zufall` | 0 Fehler | **656 bestanden, 0 fehlgeschlagen** (enthält u. a. `r3_https_downgrade`, `r3_time_floor_poison`, `r3_trust_chain_limit`, `verify_failures`, `power_loss`) | `t-host.log` |
| T5-02 | T5/T4 Host-Tests Treiberlogik | `cargo test --locked` in `drivers/kernel/{firewall,iommu,ringe,cpu-schutz}` | 0 Fehler | **firewall 20, iommu 69, ringe 9, cpu-schutz 19 bestanden** | `t-drvhost.log` |
| G-01 | Abhängigkeiten | `cargo deny --locked check advisories bans sources licenses` | ohne Befund | advisories ok, bans ok, sources ok, **licenses FAILED** (u. a. `ab-agent` ohne Lizenz, Apache-2.0/0BSD nicht erlaubt) – die CI ruft `licenses` nicht auf → V-11 | `t-deny.log` |
| G-02 | Abhängigkeiten | `cargo audit --deny warnings` (cargo-audit, Datenbank vom 13.12.2026) | ohne Befund | **3 Schwachstellen**: RUSTSEC-2023-0071 (rsa 0.9.10), RUSTSEC-2026-0620 (curve25519-dalek 4.1.3), RUSTSEC-2026-0387 (crypto-bigint 0.5.5 über p256/ssh-key-fork-arti/tor-key-forge); **6 Warnungen „unmaintained“** (bincode, chrono, humantime, paste, rustybuzz, ttf-parser) → V-11 | `t-audit.log` |

Zum ersten, an Werkzeugen gescheiterten Versuch von T1-02 siehe Abschnitt 5.

## 3. Ausgewertete CI-Läufe (GitHub Actions, nicht von diesem Audit ausgelöst)

| Lauf | Commit | Datum (UTC) | Ergebnis | Bedeutung für SA-1 |
|---|---|---|---|---|
| 48999375802 | `3fb596b6` | 12.12. 16:44 | Kern-Job **grün** (Job 150712265857) | **letzter vollständig grüner Kern-Job auf `main`** vor dem Audit. Belegt u. a.: STARTBILD 21, SECUREBOOT 52, `w+x-seiten 0` mit und ohne KPTI, SMEP/SMAP-Verstöße gefangen, IOMMU-FEHLER, KONSOLE-ZU 17, NETZ (e1000, e1000e, virtio, vmxnet3), SSH (Sitzung uid 851 ohne Rechte, fremder Schlüssel/Passwort abgelehnt, Port nur für den Lauscher), ZELL-NETZ 53, ANGRIFF, ZELL-BIND 66, SYSFUZZ (4 Läufe à 200–500 Durchgänge, 0 nicht beendbar), ZUTEILFEHLER, CRYPTTEST (LUKS2), INIT, DIENSTE, AB-TEST 53, PANIK-TEST 25. Protokoll `ci-48999375802-kernel.log` |
| 49056875280 | `80f4e64c` | 13.12. 02:32 (Nachtlauf, alle Jobs) | **rot** | Kern-Job (Job 150899039025) bricht nach FILTERTEST an `WECKZIEL` ab → alle späteren Tore (IOMMU-FEHLER, KPTI, NETZ, SSH, ANGRIFF, SYSFUZZ, INIT, DIENSTE, AB-TEST, PANIK-TEST) **liefen nicht**. Job „Clippy, tests, i18n“ endet an `No space left on device` → Workspace-Tests nicht vollständig gelaufen. VMware-Job nach 90 min abgebrochen. Grün: Fuzzing (8 Ziele à 300 s, „no findings“), Reproduzierbares Abbild (3 Builder gleich), Signierkette (Staging), Supply chain (cargo deny ohne `licenses`), Apps auf dem Kern, Installation → V-09 |
| 49105823590 | `42dd384d` | 13.12. 11:48 | „success“ | Doku-Lauf: **alle Sicherheitsjobs `skipped`**, nur Format/Auswahl/„CI result“ – ein grünes „CI result“ sagt bei Doku-Änderungen nichts über die Sicherheit aus |
| 49108992198 | `46da2225` | 13.12. 12:22 | lief beim Schreiben noch | Ergebnis nicht abgewartet (Anweisung des Inhabers: CI erst am Ende ansehen) |

Lokal unter TCG lief `WECKZIEL` auf aa9ca905 grün (T2-01); im Nachtlauf auf `80f4e64c` unter GitHub-Runner rot. Ursache nicht
untersucht – Zeit-/Lastabhängigkeit wahrscheinlich, **nicht belegt**.

## 4. Nicht ausgeführt (mit Grund)

| Test | Grund | Ersatz |
|---|---|---|
| Alles am Beelink GTi15 (x86-64), am Galaxy A30 und an der TV-Box | kein Gerätezugang aus der Cloud | Prüfauftrag in `SECURITY-REMEDIATION-PLAN.md` Abschnitt 4 |
| Secure Boot mit Firmware des Geräts, echte PK/KEK/db, TPM 2.0 in Hardware, VT-d echt | kein Gerät | QEMU/OVMF/swtpm (T1-02, CI 48999375802) – **beweist das Verhalten auf Hardware nicht** |
| Kani, Miri, ASan/UBSan/TSan, Semgrep, CodeQL, Syzkaller | nicht installiert/nicht passend in der Zeit; Syzkaller verlangt Linux-Kern-Schnittstellen, der Ultar-Kern hat eigenen `sysfuzz` | `sysfuzz` (CI), cargo-fuzz (CI, 8 Ziele) |
| Eigener cargo-fuzz-Lauf | Nightly-Werkzeugkette nicht installiert; CI-Fuzz-Job desselben Tages ausgewertet | CI 49056875280, Job 150899039031 |
| SSH-, NETZ-, SYSFUZZ-, AB-TEST-, PANIK-, INIT-, DIENSTE-Tore auf aa9ca905 | lange Läufe; Projektregel „lange QEMU-Läufe in der CI“; Kern-Diff seit dem letzten grünen Lauf 3fb596b6: 9 Dateien, +144/−19 in `kernel/`, `drivers/kernel/`, `ultar-sysfilter` | CI-Beleg auf `3fb596b6`, **für aa9ca905 nicht belegt** |
| Ubuntu/Fedora/Qubes/GrapheneOS selbst testen | außerhalb des Auftrags „keine Vergleichswerte erfinden“; nur offizielle Dokumentation ausgewertet | `SECURITY-COMPARISON.md` |
| Umgebungsschutz `ultar-release` (Pflicht-Prüfer) | GitHub-API über den Proxy gesperrt (403) | **NICHT VERIFIZIERT** |

## 5. Nachtrag T1-02

Erster Versuch scheiterte an fehlenden Werkzeugen im Container (`sbsign`, dann `virt-fw-vars`); nach `apt-get install sbsigntool
efitools python3-virt-firmware` lief derselbe Befehl am 13.12.2026 12:41–12:47 UTC mit `SECUREBOOT: ALLES OK (52 checks)`. Belegt
ist das Verhalten von OVMF und swtpm, **nicht** das der Beelink-Firmware oder eines Hardware-TPM (V-04).

## 6. Nachtrag SA-2: Behebung (13.12.2026, Zweig `claude/project-thread-5tco68`)

Lokal, QEMU/TCG, `CPU=max,+smep,+smap`, Kern aus `IMG=1 bash scripts/build-kern.sh` des jeweiligen Stands. Protokolle im
Projektordner `sicherheitsaudit/belege/sa2/`.

| ID | Test | Kommando | Ergebnis | Protokoll |
|---|---|---|---|---|
| T2-03 | ASLR im Benutzerraum | `qtest.py out/ultar-kern-esp.img sicherheit /bin/aslrtest /bin/hallo-glibc /bin/stapeltest …` (`aslrtest`: 8 Starts per fork + execve, static PIE) | **bestanden**: Programm, Stapel, mmap und Heap in allen 8 Starts verschieden (z. B. Programm `0x5559f8087010` / `0x562a25335010`, Stapel `0x7ffff516f9e4` / `0x7ffcc1cb89e4`); fork behält die Lage; dynamisches glibc-Programm läuft; `STAPELTEST: ALLES OK` | `aslrtest-qemu.log` |
| T2-04 | KASLR | 6 Starts desselben Kerns, QEMU-Monitor `info registers` im Leerlauf | **bestanden**: RIP 1 GiB `0x149ccb82`, `0x28d22ee7`, `0x15d22ee7`, `0x10d22ee7`; 6 GiB `0x77922ee7`, `0x6df22ee7` (das große Fenster bleibt dort frei); `/proc/ultar/sicherheit`: `kaslr an (…)` | `kaslr-rip.txt` |
| T3-01 | Kennungsfenster (V-06) | `qtest.py … "init /bin/rechtetest" /bin/kerntest /bin/rechtetest` | **bestanden**: 15 Fälle, u. a. `setuid(0)`, `setresgid(0)`, Gruppe 0, Signal an root, `chown` an root trotz Recht abgelehnt; Fenster wird nie weiter | `rechtetest.log` |
| T3-02 | Launcher mit Fenster | `IMG=out/ultar-kern-esp.img bash tools/kern-test/launcher-e2e.sh` (ausgelieferte `launcher.toml` mit `id_window`) | **bestanden**: `LAUNCHER: ALLES OK` (Apps in Zellen, Angriffs-App abgewehrt) | `launcher-e2e.log` |
| T3-03 | SSH-Lauscher mit Fenster (V-15) | `IMG=out/ultar-kern-esp.img bash tools/kern-test/ssh-e2e.sh` | **bestanden** 13.12.2026 (QEMU/TCG): `SSH: ALLES OK`, Kern meldet `Kennungsfenster 850-851`; Sitzung weiter 851 ohne Rechte |
| T2-05 | Kern-Tore wie `ci.sh` | Liste aus `tools/kern-test/ci.sh` mit `/bin/aslrtest` | **bestanden** bis auf `BUS SELFCHECK` (`/bin/busck` legt `ci.sh` selbst ins Abbild, im Einzelaufruf fehlt es) | `kern-tore.log` |
| T2-06 | Regression | `panik-test.sh`, `iommu-fehler.sh`, `sysfuzz.sh`, `wine-kern.sh`, `startbild-signatur.sh`, `secureboot.sh` | **bestanden**: 25, IOMMU, SYSFUZZ, WINE-KERN, 21, 52 | `t-*.log` |
| T6-02 | Host | `cargo test -p ultar-init` (mit neuer Prüfung `the_id_window_bounds_set_id_and_is_checked`) | **bestanden** (57 + Integrationstests) | – |
| G-03 | Lizenzen | `python3 tools/ci/lieferkette.py` | **bestanden**: 826 fremde Crates, 0 nicht erlaubt → V-11 berichtigt | – |

Nicht gelaufen: Gerät (Beelink) mit ASLR/KASLR und Kennungsfenster; Desktop-Gesamtabbild (`make-vmware.sh`); GitHub-CI auf
dem Zweig (nur Entwicklung).
