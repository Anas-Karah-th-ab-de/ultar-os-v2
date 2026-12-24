# Sicherheitsaudit SA-1 – Evidenzmatrix

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 13.12.2026 · geprüft gegen `main` aa9ca905 · Art: Stand · Gilt: ja – Momentaufnahme des Audits SA-1

Evidenzklassen: **E0** nicht untersucht · **E1** dokumentiert · **E2** im Quellcode nachgewiesen · **E3** automatisierter Test
bestanden · **E4** Integrationstest bestanden (hier: QEMU mit dem echten Ultar-Kern) · **E5** reproduzierbarer Hardwaretest
bestanden · **E6** unabhängige Prüfung bestätigt.

Regeln dieser Matrix: Ein CI-Beleg gilt nur für seinen Commit. „Lokal“ = dieses Audit auf `aa9ca905` im Cloud-Container (QEMU
TCG). Keine Zeile erreicht **E5** oder **E6**: Es gibt in diesem Audit keinen Gerätelauf, und frühere Geräteberichte (HW-3 bis HW-8)
wurden auf anderen Commits und nicht unabhängig erhoben – sie stehen in `docs/STAND.md` und werden hier nicht als aktueller
Nachweis verwendet. Wiederholbarkeit: Alle lokalen Kommandos stehen in `SECURITY-TEST-RESULTS.md`; CI-Protokolle über
`gh api repos/Anas-Karah-th-ab-de/ultar-os-v2/actions/jobs/<job>/logs`.

## Matrix

| ID | Behauptung | Quelle (Datei: Zeilen) | Commit | Verfahren / Umgebung | Erwartet | Tatsächlich | Protokoll | Klasse | Einschränkungen |
|---|---|---|---|---|---|---|---|---|---|
| EV-01 | Kern hat keine W+X-Seiten | `kernel/ultar-kern/src/paging.rs`, Selbstprüfung `sicherheit` | aa9ca905 | T2-01, QEMU TCG | `w+x-seiten 0` | `w+x-seiten 0` | `t2-kern.log` | E4 | nur emulierte CPU |
| EV-02 | SMEP/SMAP erzwungen, Verstoß wird gefangen | `kernel/ultar-kern/src/schutzprobe.rs`, `trap.rs` 535 | aa9ca905 | T2-01 `schutztest` | beide Verstöße gefangen | gefangen | `t2-kern.log` | E4 | KPTI-Lauf nur in CI (3fb596b6) |
| EV-03 | KPTI-Variante ohne W+X und mit SMEP/SMAP | `kernel/ultar-kern/src/kpti.rs` | 3fb596b6 | CI 48999375802, Job 150712265857 | `kpti an: … ALLES OK` | bestanden | `ci-48999375802-kernel.log` | E4 | nicht auf aa9ca905 |
| EV-04 | Rechte nur abnehmend; PID 1 mit `Rights::INIT` | `kernel/ultar-kern/src/isolation/rights.rs` 1–110 | aa9ca905 | T2-01 `rechtetest`, `init /bin/rechtetest` | `ALLES OK` | bestanden | `t2-kern.log` | E4 | – |
| EV-05 | Zellen trennen Dateibaum und Prozesse | `kernel/ultar-kern/src/isolation/` | aa9ca905 | T2-01 `zelltest` | `ALLES OK` | bestanden | `t2-kern.log` | E4 | – |
| EV-06 | Syscall-Filter: verbotene Nummern immer EPERM | `system/core/ultar-sysfilter`, Kern `filtertest` | aa9ca905 | T2-01 `filtertest`; T6-01 Host | `ALLES OK` | bestanden | `t2-kern.log`, `t-host.log` | E4 | – |
| EV-07 | Benutzerzeiger werden über die Seitentabelle des Prozesses geprüft | `kernel/ultar-kern/src/proc.rs` 487–515, `paging.rs` 443–456 | aa9ca905 | Code-Durchsicht (Stichprobe) + `sysfuzz` in CI | P- und U-Bit vor Kopie | P/U geprüft; Nebenläufigkeit über `mark.rs` begründet, nicht unabhängig bewiesen | – / `ci-48999375802-kernel.log` | E2 (Code), E4 (Fuzz auf 3fb596b6) | Gleichzeitiges `munmap` nicht gezielt getestet |
| EV-08 | Keine ASLR | `kernel/ultar-kern/src/proc.rs` 28–31, 711, 932 | aa9ca905 | T2-02 `aslrprobe` | Adressen verschieden | **identisch** | `t2-aslr-boot1.log`, `t2-aslr-boot2.log` | E4 (Gegenbeweis) | → V-01 |
| EV-09 | DMA nur über IOMMU, Fehlerpfade fail-closed, Interrupt Remapping | `kernel/ultar-kern/src/iommu.rs`, `iommu/` | aa9ca905 | T5-01 `iommu-fehler.sh`; T5-02 Host (69) | `IOMMU-FEHLER: ALLES OK` | bestanden | `t5-iommu.log`, `t-drvhost.log` | E4 | emulierte VT-d; echtes VT-d am Gerät nicht in diesem Audit |
| EV-10 | Eingehend standardmäßig zu; Port je Benutzer | `drivers/kernel/firewall/src/lib.rs` 250; `rootfs/etc/ultar/firewall` | aa9ca905 | T4-01 `angriff-test.sh`; T5-02 Host (20) | 12/12 | 12/12 bestanden | `t4-angriff.log` | E4 | nur IPv4 (IPv6 gibt es nicht); kein externer Test |
| EV-11 | Kern übersteht Rahmen-, ARP-, SYN-, RST-Flut | Netzstapel `kernel/ultar-kern/src/net.rs`, `socket.rs` | aa9ca905 | T4-01 | Kern lebt, Port erreichbar | bestanden | `t4-angriff.log` | E4 | Mengen klein (10–15 Tsd.), TCG |
| EV-12 | Startabbild nur mit gültiger Signatur, Unterschlüssel versionsbegrenzt, Release-Lader ohne Entwicklungsschlüssel | `system/core/ultar-verity/src/kernsig.rs` 278–341; `kernel/ultar-loader/src/image.rs` | aa9ca905 | T1-01 `startbild-signatur.sh` | 21/21 | 21/21 | `t1-startbild.log` | E4 | OVMF ohne Secure Boot in diesem Teil |
| EV-13 | Firmware lehnt unsignierten/fremd signierten Lader ab; PCR 9 misst Slot, Verity-Wurzel, Kern, Optionen; Messfehler fail-closed | `tools/kern-test/secureboot.sh`, `secureboot.py`; `kernel/ultar-loader/src/measure.rs` | aa9ca905 und 3fb596b6 | T1-02 lokal; CI 48999375802 | 52/52 | 52/52 (beide) | `t1-secureboot.log`, `ci-48999375802-kernel.log` | E4 | OVMF + swtpm, **keine Hardware** |
| EV-14 | Rollback-Untergrenze im TPM-NV-Zähler | `kernel/ultar-loader/src/nvfloor.rs`, `floor.rs` | aa9ca905 / 3fb596b6 | Host `ultar-loader` (55) in CI; SECUREBOOT | bestanden | bestanden | `ci-48999375802-kernel.log` | E4 | swtpm |
| EV-15 | Update: Signatur, Ablauf, Gerät, Kanal, Rollback-Index, Downgrade nur ausdrücklich und nie unter die Untergrenze | `system/core/ultar-update/src/verify.rs` 108–147 | aa9ca905 | T6-01 Host (Teil der 656) | 0 Fehler | 0 Fehler | `t-host.log` | E3 | Host; QEMU-A/B nur in CI |
| EV-16 | A/B mit Probestart, Rückfall, Rettung | `tools/kern-test/ab-test.sh` | 3fb596b6 | CI AB-TEST 53 | `ALLES OK` | bestanden | `ci-48999375802-kernel.log` | E4 | – |
| EV-17 | SSH-Sitzung uid 851 ohne Rechte, standardmäßig aus | `system/services/ultar-sshd`, `rights.rs` 72–78 | 3fb596b6 | CI SSH (24 Prüfungen) | `SSH: ALLES OK` | bestanden | `ci-48999375802-kernel.log` | E4 | Lauscher selbst uid 0 mit 0x308 (V-15) |
| EV-18 | Dienste mit eigener uid, root nur init/ident/firstboot | `rootfs/etc/ultar/services/*.toml`; `system/core/ultar-init/tests/shipped_services.rs` | aa9ca905 | Dateiauswertung; T6-01 (`ultar-init`); CI INIT/DIENSTE | – | 48 Dienstdateien: alle mit `user=` außer `ident`, `firstboot` (root) | `t-host.log` | E3 / E4 (3fb596b6) | Launcher mit 5 starken Rechten (V-06) |
| EV-19 | Kernstopp definiert, Wachhund, Stapelschutz | `kernel/ultar-kern/src/panik.rs` | 3fb596b6 | CI PANIK-TEST 25 | `ALLES OK` | bestanden | `ci-48999375802-kernel.log` | E4 | – |
| EV-20 | Syscall-Fuzzing ohne Kernstopp | `kernel/ultar-kern/user/sysfuzz.c` | 3fb596b6 | CI SYSFUZZ (≈700 000 Aufrufe) | 0 nicht beendbar | 0 | `ci-48999375802-kernel.log` | E4 | zufällig, nicht abdeckungsgesteuert |
| EV-21 | Parser-Fuzzing (ext4, exfat, ntfs, lvm, loader, netproto, pkg, verity) | `tools/fuzz/fuzz_targets/` | 80f4e64c | CI 49056875280, Job 150899039031, 8 × 300 s | keine Funde | „no findings“ | Job-Protokoll | E3 | 300 s je Ziel ist kurz |
| EV-22 | Alle 548 `unsafe` in Kern und Lader begründet | `kernel/ultar-kern/src`, `kernel/ultar-loader/src` | aa9ca905 | Skript: Kommentar `SAFETY` im Umfeld von 6 Zeilen | 548/548 | 548/548 | – | E2 | **Begründung vorhanden ≠ Begründung richtig**; nicht jede Stelle einzeln bewertet (siehe Architektur-Review §B) |
| EV-23 | Keine `unsafe` außerhalb Kern/Lader/HAL | `git grep` | aa9ca905 | Zählung | – | Kern 498, Lader 50, `system/hal` 214, `tools` 3, sonst 0 | – | E2 | HAL-Hüllen nur Linux-Tests |
| EV-24 | Workflows: Actions per SHA gepinnt, minimale `permissions` | `.github/workflows/*.yml` | aa9ca905 | Dateiauswertung | 100 % | 56/56 gepinnt; `llama-arm64.yml` ohne `permissions` | – | E2 | → V-10 |
| EV-25 | Branch-Schutz mit Pflicht-Review | GitHub-API | 13.12. | `branches/main/protection` | Review Pflicht | **nein**, `enforce_admins` aus | – | E1 (Gegenbeweis) | → V-03 |
| EV-26 | Wurzel der Startkette offline | `system/core/ultar-secure/keys/boot-root.ed25519` | aa9ca905 | Dateivergleich | Wurzel ≠ Online-Schlüssel | **gleich** dem Update-Schlüssel | – | E2 (Gegenbeweis) | → V-02 |
| EV-27 | Abbild reproduzierbar | `ci.yml` Jobs `reproducible-image` | 80f4e64c | CI 49056875280 (3 Builder) | gleich | gleich | Job-Protokolle | E3 | gleicher Code, verschiedene Runner |
| EV-28 | Abhängigkeiten frei von bekannten Schwachstellen | `Cargo.lock`, `deny.toml` | aa9ca905 | G-01, G-02 | 0 | deny ok; audit 3 + 6 Warnungen | `t-deny.log`, `t-audit.log` | E3 (teilweise) | → V-11 |
| EV-29 | Geräteeigenschaften (Secure Boot an, VT-d, TPM-Hardware) | – | – | – | – | – | – | **E0** in diesem Audit | Prüfauftrag P-01 bis P-08 |
| EV-30 | Galaxy A30 mit geprüftem Start | `kernel/linux/samsung-a30/LIESMICH.md` | aa9ca905 | Doku | – | vbmeta leer, Flags 2 | – | E1 (Gegenbeweis) | → V-12; Quelle seit 14.12.2026 entfernt (A30-X) |
| EV-31 | VPN-Kill-Switch | `system/services/ultar-vpnd/src` | aa9ca905 | Code-Suche | vorhanden | nicht gefunden | – | E0 | → V-16 |
| EV-32 | Helfer (KI) kann sich keine Rechte geben, Audit vor Änderung | `system/services/ultar-agentd`, `ultar-settingsd` | – | nicht selbst geprüft; laut READINESS Linux-Tests | – | – | – | E1 (aus Doku) | in SA-1 nicht nachgeprüft |
| EV-33 | ASLR im Benutzerraum (SA-2) | `proc.rs` `Layout`, `user/aslrtest.c` | Zweig SA-2 | QEMU T2-03 | 8 Starts verschieden | 8/8 verschieden, fork gleich | `aslrtest-qemu.log` | E4 | ersetzt EV zu V-01; Gerät offen |
| EV-34 | KASLR (SA-2) | `kaslr.rs` | Zweig SA-2 | QEMU T2-04, Monitor | Kernadresse je Start anders | 6 Starts, 6 Adressen | `kaslr-rip.txt` | E4 | Gerät offen |
| EV-35 | Kennungsfenster: Launcher erreicht root nicht (SA-2) | `cred.rs` `IdWindow`, `launcher.toml` | Zweig SA-2 | QEMU T3-01, T3-02 | `setuid(0)` u. a. abgelehnt; Launcher läuft | 15/15, `LAUNCHER: ALLES OK` | `rechtetest.log`, `launcher-e2e.log` | E4 | V-06 → LOW |
| EV-36 | Produktions-Weg: zwei Personen, offline (SA-2) | `tools/release/freigabe.sh`, `freigabe-signer.sh` | Zweig SA-2 | Linux `test-freigabe.sh` | Ablehnung ohne zwei Freigaben, bei Änderung, mit Netz | 9/9 | – | E3 | mit echten Schlüsseln nicht gelaufen |
