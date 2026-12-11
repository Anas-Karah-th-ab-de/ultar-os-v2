# Pre-Production-Reife Ultar OS

Stand: 11.12.2026 · geprüfter Commit `eaf94e2a` (`main`; Neubewertung 11.12.2026; davor 10.12. gegen `49bf26a05`, 09.12. gegen `a74941cb0`, Erstbewertung 07.12.2026 gegen `f099985d5`) · Befunde mit IDs in `SECURITY-AUDIT.md`

Ziel „PRE-PRODUCTION-READY“: alle softwareseitigen Freigabekriterien erfüllt, Hardware-Abnahme getrennt ausstehend.
Bewertet wird, was **nachgewiesen** ist. Ein Kriterium ist nur `PASS`, wenn es vollständig umgesetzt **und** durch einen
automatisierten Test belegt ist. Hardwaretests gelten hier nie als bestanden; erste Gerätebelege seit 10.12.2026 stehen in der Zeile „Hardware“.

**Neubewertung 11.12.2026** nach PR #88–#104 (Phasen 5–6 umgesetzt, Geräte-Prüfliste A–Z, zweiter Gerätedurchgang). Beleg
„QEMU-CI 11.12.“ = CI-Lauf 48799485919 auf `main` `8d7b36cb` (SSH, ANGRIFF, RECHTETEST-INIT, NETZ mit Sperren nach außen
grün; Kern-Job rot an DIENSTE, behoben mit #103) und CI-Lauf 48655252339 (Fuzz-Job, Abbild a↔b gleich). Im Lauf
48810135988 auf `9bf8be2a` (#103) ist der Abbild-Vergleich rot: VMware-Medium (`.vmdk`, `.zip`) verschieden, das
Installationsabbild selbst gleich. Gerätebelege: Bericht HW-8d7b36cb vom 11.12.2026 (Prüfliste mit 204 Punkten:
71 PASS · 14 FAIL · 119 nicht geprüft; Auswertung in `STAND.md`). Sie zählen in der Zeile „Hardware“ und in den Achsen,
nie in den übrigen Kriterien.

**Neubewertung 10.12.2026** nach PR #57–#87 (Phase 3.2 abgeschlossen, Phase 4 IOMMU/DMA, erste Hardware-Prüfung). Beleg
„QEMU-CI 10.12.“ = CI-Lauf 48620962735 auf `main` `6d08ca95c` (enthält #82, #83, #75): Kern-Job grün unter KVM mit
`IOMMU-FEHLER: ALLES OK` (Interrupt Remapping, fremder Vektor, altes Format, ohne VT-d gesperrt) und `ringe fuzz`
(4 × 20 Mio. Eingaben); im selben Lauf rot: App-Job und `vmware-input` am Browser (Tor, `signal 6`), behoben mit #84.
Gerätebelege stehen in `STAND.md` 1.0/1.0b und zählen nur in der Zeile „Hardware“ und in „Technische Reife“.

**Neubewertung 09.12.2026** nach PR #41–#46 und #53–#56 (Behebungsplan Phasen 0–3). Beleg „QEMU-CI 09.12.“ = CI-Lauf
48379537197 auf `main` `a74941cb0`, alle zehn Jobs grün (u. a. `w+x-seiten 0` und SMEP/SMAP-Verstöße gefangen, auch mit
KPTI; PANIK-TEST 25; SECUREBOOT 45; STARTBILD 21; SYSFUZZ; SIGN-CHAIN-STAGING; RELEASE-GUARD-TEST). Was nur lokal
oder nur unter Linux lief, hebt keine Zeile auf `PASS`.

## Getrennte Bewertung

| Achse | Wert | Begründung |
|---|---|---|
| Sicherheitsarchitektur | 9/10 (10.12.: 8,5) | Rechte nur abnehmend, Zellen, Syscall-Filter, Verity, A/B, IOMMU-Domänen je Gerät mit Interrupt Remapping, ohne VT-d gesperrt statt ungeschützt, Agent standardmäßig aus, Startkette Wurzel → Unterschlüssel, Floor mit TPM-Anker, Authenticode, W^X, definierter Kernstopp; neu 11.12. (Phasen 5–6, #94/#97/#104): Dienste ohne root mit eigener uid (root nur init, ident/firstboot, sshd mit `Rights::DEVELOPER`), SSH-Sitzungen als 851 ohne Kern-Rechte und überall standardmäßig aus, PID 1 mit `Rights::INIT`, Brandmauer mit Sperren nach außen je Dienst, Helfer kann sich keine Rechte geben, Audit erst nach Kette+fsync. Abzug: alle Treiber in Ring 0 (K-03, Umzug nur als ADR), kein AMD-Vi (K-01) |
| Nachgewiesene Sicherheitsreife | 7,5/10 (10.12.: 7) | Kern-Härtung, Startkette, TPM-Floor, Release-Lader unter Secure Boot, IOMMU-Fehler-Injektion mit Interrupt Remapping in QEMU-CI; neu in QEMU-CI 11.12.: SSH ohne Rechte, ANGRIFF (12 Fälle, Sperren nach außen), RECHTETEST-INIT, abdeckungsgesteuertes Fuzzing (8 Ziele, 7 Parser-Fehler behoben); am Gerät 11.12.: Entwicklerzugang uid 851 ohne Rechte, PID 1 `1fffb`, uid 0 nur init/sshd/Laborschleife, nur Port 2222 offen, DMA unter Last 0 Fehler. Abzug: am Gerät Egress-Regeln (G5) und Protokollkette (G8) durchgefallen – Behebung mit #103, am Gerät offen; Widerruf nur Linux-Tests; AMD-Vi |
| Sicherheitsreife für Produktion | 5,5/10 (10.12.: 5) | Release-Kette mit Authenticode, Veröffentlichungssperre und Provenance gebaut, Pflicht-Check `CI result` auf `main`; neu 11.12.: Entwicklerzugang in jeder Ausgabe standardmäßig aus und ohne Rechte, Dienste ohne root, Brandmauer nach außen. Weiter: Wurzel ist der Online-Update-Schlüssel (B-01, Zeremonie des Inhabers), keine echten SB-Schlüssel, kein Tag-Lauf von `release.yml`, keine Pflicht-Reviews und Admins ausgenommen (S-01), Secure Boot am Gerät nicht gelaufen |
| Technische Reife | 7,5/10 (unverändert seit 10.12.) | Eigener Kern mit Treibern, Installer, Desktop, Verbund; ~7 200 Tests; QEMU-Gates breit; am Gerät (10./11.12.): Start 2,4–2,8 s mit DMA-Schutz, Kern-Schutz, alle Treiber gebunden, Anzeige mit Grafikkern, Kabelnetz (10 Gbit/s laut Inhaber 10.12.; 11.12. 100-Mbit/s-Anschluss voll ausgelastet), WLAN mit Daten 13,0/8,8 MB/s, Dateien 2000 MiB, alle 15 Apps; App-Wellen 3/4 und Konto/Portal unter Linux. Nicht höher: ext4 nach voller Platte mit fsck-Fehlern (I2, Behebung #103), Selbsttests WECKER/GRENZTEST am Gerät mit Fehlern, Eingabe, Ton, Installation, Update am Gerät offen |
| Produktreife | 5,5/10 (unverändert) | Viele Funktionen, wachsende Gerätebelege (Prüfliste A–Z); aber `main` nach Code-Merges am 10. und 11.12. meist rot (u. a. logd/ANGRIFF/ultar-init nach #96/#100, DIENSTE nach #102, Abbild-Vergleich nach #103) und mehrere Merges vor Ende der CI; Release-Attestierung ohne Tag-Lauf, Gerätefreigabe fehlt, Konto/Portal nicht ausgerollt |
| **Pre-Production-Reife (Software)** | **6/10** (unverändert seit 09.12.) | Stufe 6 der Skala: systematische Härtung mit automatisierter Verifikation – Phasen 0–6 in der CI belegt bis auf Inhaber-Teile (Schlüsselzeremonie, SB-Schlüssel, Tag-Lauf), AMD-Vi und Treiber im Benutzermodus (nur ADR). Nicht höher, weil `main` nach Code-Merges am 10. und 11.12. meist rot war; Stufe 7 setzt eine stabil grüne CI voraus |

Skala: 1–3 Grundentwicklung · 4–5 Architektur und Hauptfunktionen · 6–7 systematische Härtung und automatisierte
Verifikation · 8 technisch vollständiger Kandidat · 9 unabhängige Prüfungen und dokumentierte Nachweise · 10 alle
softwareseitigen Kriterien erfüllt, Hardware-Abnahme separat.

## Kriterien

| Bereich | Kriterium | Status | Nachweis | Befunde |
|---|---|---|---|---|
| Kernel | Keine bekannten ungeklärten kritischen Lücken | FAIL | Ein kritischer und mehrere hohe Befunde offen (K-02 seit 10.12. behoben) | B-01, K-01, K-03 |
| Kernel | Panic führt in definierten Zustand | PASS | `panik.rs`: andere Kerne per NMI angehalten, Absturzprotokoll in UEFI-Variable `UltarAbsturz`, Neustart-Richtlinie; `panik-test.sh` (25) – QEMU-CI 09.12. Rest: Protokoll nicht auf `/data`, Gerät offen | K-08 |
| Kernel | unwrap/expect auf Pfaden mit Fremddaten entfernt | PARTIAL | `unwrap` im Kern 43 → 3 (begründet), ELF-Lader, Netz, ext4/GPT, xHCI ohne Kernstopp; `sysfuzz` – QEMU-CI 09.12. Fehlt: direkte Indizes in `syscall.rs`/`ext4.rs`, ext4-Schreibpfade, genl/rtnl ungeprüft | K-07 |
| Kernel | Jede unsafe-Stelle begründet und klassifiziert | PARTIAL | Kern: alle begründet, Baseline `kernel/` 230 → 0, Klassen im Audit (`ultar-check all` in CI). Außerhalb des Kerns seit 10.12.2026 keine geduldete Stelle mehr (`ultar-wm` entfernt, `llama.rs` über `self_cell`), Rest in HAL-Hüllen mit Linux-Tests | K-05 |
| Memory Safety | W^X Kern vollständig | PASS | keine Dauer-Ausnahme, ohne NX kein Start, CI verlangt `w+x-seiten 0` (auch mit KPTI) – QEMU-CI 09.12. Rest: Seiten ohne MAT-Angabe nur während eines Firmware-Aufrufs W+X | K-04 |
| Memory Safety | W^X/NX Benutzer | PASS | `schutztest` (RW nicht ausführbar, RX nicht schreibbar, noexec) – QEMU-CI | – |
| Memory Safety | SMEP/SMAP/KPTI erzwungen und geprüft | PASS | `-cpu max,+smep,+smap`, `schutztest` verlangt „an“, beide Verstöße provoziert und gefangen, zweiter Lauf mit `ultar.kpti=an` – QEMU-CI 09.12. | K-06 |
| Memory Safety | Kernel-Stack-Schutz | PASS | Guard-Seite, IST für Double-Fault, dazu 1 MiB Lücke unter dem Hauptstapel der Programme; Kernstapel-Überlauf und Wachhund in `panik-test.sh`, `stapeltest` – QEMU-CI 09.12. | K-09 |
| Memory Safety | Benutzerzeiger geprüft | PASS | `read_user`/`write_user` über Seitentabelle; `sysfuzz` – QEMU-CI | – |
| Isolation | Prozessisolation, Rechte, Namensräume | PASS | `rechtetest`, `zelltest`, `zell-netz-e2e`, `launcher-e2e` – QEMU-CI. 10.12. umgesetzt (Zweig `claude/project-thread-xyrk2o`, Plan 6.3): PID 1 mit `Rights::INIT` statt allen Rechten, Test `init_rights.rs` (Linux), `RECHTETEST-INIT: ALLES OK` (CI-Lauf 48655252339 auf `main` e65fb01f, 10.12.2026) | K-11 |
| Isolation | Treiberisolation | FAIL | Treiber in Ring 0, nur DMA isoliert; seit 10.12. (Zweig) prüft der Kern Ring-Meldungen von virtio, NVMe, xHCI, e1000/ixgbe (`ultar-ringe`, Host-Fuzz), Umzug in den Benutzermodus als ADR geplant, nicht gebaut | K-03 |
| Isolation | Dienste mit minimalen Rechten | PARTIAL | Busd default-deny (77 Tests); root-Dienste ohne Filter. 10.12. umgesetzt (Zweig `claude/project-thread-xyrk2o`, Plan 5.6): `updated` 841, `verbund` 852, root nur `ident`/`firstboot`, Filter für jeden Netzdienst; `shipped_services.rs` (Linux), `INIT: ALLES OK` (CI-Lauf 48799485919, `main` 8d7b36cb, 11.12.2026); `dienste-e2e` (root nur `dienstetest`/`ultar-init`, 11 Dienste wie ihre Dateien) grün lokal QEMU/TCG gegen `main` 9bf8be2a, 11.12.2026, im CI-Lauf hielt der Kern-Job vorher an `DIENSTE` (busd-Budget von 1024 Deskriptoren durch die Sockel aus #96, behoben in aefad741) – CI-Beleg mit dem nächsten main-Lauf | S-09 |
| IOMMU | Domänen je Gerät, Quarantäne, IOTLB fail-closed | PASS | `iommu-fehler.sh` – QEMU-CI (emulierte VT-d); seit 10.12. Quarantäne begrenzt, Sturm je Zeit (#70); QEMU-CI 10.12. unter KVM grün (7.21 behoben mit #82) | K-12 |
| IOMMU | Interrupt Remapping | PASS | gemergt 10.12. (#72) mit Queued Invalidation; QEMU-CI 10.12. unter KVM: fremder Vektor blockiert, Nachricht im alten Format gesperrt (`IOMMU-FEHLER: ALLES OK`, 7.21 behoben mit #82); am Beelink an (`STAND.md` 1.0, 1.0b: `verirrte unterbrechungen 0`). Rest: AMD-Vi (eigene Zeile) | K-02 |
| IOMMU | Schutz auch ohne VT-d / auf AMD | FAIL | 10.12.: Sperre ohne VT-d auf echter Hardware gemergt (#70; im CI-Artefakt stimmen alle vier Starts ohne VT-d); AMD-Vi fehlt, AMD seit 10.12. ausdrücklich als nicht unterstützt gekennzeichnet und gesperrt (#75, Plan 4.3) | K-01 |
| Boot | Kern-Signatur geprüft | PASS | UKS1/Ed25519, `startbild-signatur.sh` – QEMU-CI | – |
| Boot | Secure Boot im Release | PARTIAL | `sign-verity.sh` setzt Authenticode vor den Anhang; Release-Lader und Medium unter Secure Boot, unsigniert/fremder db abgelehnt (`secureboot.sh` 45) – QEMU-CI 09.12. Fehlt: echte SB-Schlüssel, db auf dem Release-Server, Einschreiben am Gerät (Inhaber), dbx/Rotation | B-07 |
| Boot | TPM-Messung vollständig | PARTIAL | PCR 9: Slot-Eintrag, Verity-Wurzel, Kern, Startoptionen (swtpm, QEMU-CI 09.12.). Fehlt: Sealing, Attestierung; Messfehler blockiert den Start nicht | B-09 |
| Update | Anti-Rollback hardwaregestützt | PARTIAL | Kern-Floor im TPM-NV-Zähler verankert, `RESCUE.EFI` mit eigener Untergrenze, System-Floor vom Lader (`ultar.floor=`) – swtpm, QEMU-CI 09.12. Fehlt: Rettungs-Untergrenze nur in der Variable, Hardware-TPM | B-02–B-04 |
| Update | A/B mit Recovery | PASS | `ab-test.sh` 58 Prüfungen – QEMU-CI | – |
| Kryptografie | Schlüssel offline, je Rolle, rotierbar, widerrufbar | FAIL | Kette Wurzel → Unterschlüssel (`UKS2`) gebaut, QEMU-CI; aber Wurzel ist der Online-Update-Schlüssel bis zur Zeremonie des Inhabers; Lader-Wurzeln nur mit neuem Lader änderbar; SB-Schlüssel verschlüsselt (B-11 gebaut) | B-01, B-05 |
| Kryptografie | Signaturprüfung vollständig | PARTIAL | Kern, Verity, Manifest geprüft; Widerrufsliste in `ultar-pkg` und Launcher ausgewertet – nur Linux-Tests, kein QEMU-Lauf | B-06 |
| Netzwerk | Firewall verifiziert | PASS | eingehend default-deny; keine Tests in CI. 10.12. umgesetzt (Zweig `claude/project-thread-xyrk2o`, Plan 5.7): Kiste `drivers/kernel/firewall` mit 20 Host-Tests, ausgehende Sperren, 47810 nur für den lauschenden Verbund, `angriff-test.sh` in `ci.sh`: `ANGRIFF: ALLES OK` (12 Prüfungen) und `NETZ: ALLES OK` mit ausgehenden Sperren auf 4 Karten (CI-Lauf 48799485919, `main` 8d7b36cb, 11.12.2026) | S-10 |
| Netzwerk | Zugriffskontrolle je App | PARTIAL | `network`-Recht in Zellen; außerhalb ungeprüft | – |
| Netzwerk | Fernzugang abgesichert | PARTIAL | root-Sitzung, standardmäßig an im Server. 10.12. umgesetzt (Zweig `claude/project-thread-xyrk2o`, Plan 5.1): Sitzung uid 851 ohne Rechte, Dienst 0x308, überall standardmäßig aus, Fristen; `SSH: ALLES OK` nach `/tmp`-Fix im Kern (#97) (CI-Lauf 48799485919, `main` 8d7b36cb, 11.12.2026); Rest: Vor-Anmelde-Teil mit Rechten | S-03 |
| KI | Nur freigegebene Aktionen, Bestätigung, standardmäßig aus | PASS | `tools.rs`, `grant.rs`, Tests – Unit-CI | – |
| KI | Selbsterweiterung ausgeschlossen | PASS | settingsd erlaubt Agent `assistant.*`. 10.12. umgesetzt (Zweig `claude/project-thread-xyrk2o`, Plan 5.2): settingsd verweigert dem Helfer `assistant.*` und Rechte je App/Gerät; Unit- und Busd-Test (Linux; Test-Job grün im CI-Lauf 48799485919, `main` 8d7b36cb, 11.12.2026) | S-04 |
| KI | Injection-Schutz inkl. Verbund | PARTIAL | `untrusted.rs` + Tests; Verbund-Anfragen nicht markiert. 10.12. umgesetzt (Zweig `claude/project-thread-xyrk2o`, Plan 5.3): Verbund und Abläufe „von außen“, Sperrzustand `lock.state`; `tests/injection.rs` (Linux; Test-Job grün im CI-Lauf 48799485919, `main` 8d7b36cb, 11.12.2026) | S-05 |
| KI | Audit fail-closed und manipulationsgeschützt | PARTIAL | intent vor Änderung; nur gegen Ersatz-logd getestet. 10.12. umgesetzt (Zweig `claude/project-thread-xyrk2o`, Plan 5.4): Änderung erst nach „gespeichert und verkettet“, Anker `ulog head`/`verify --anchor`, Test mit echtem logd (Linux; Test-Job grün im CI-Lauf 48799485919, `main` 8d7b36cb, 11.12.2026), QEMU `confirmed_log` grün lokal QEMU/TCG gegen `main` 9bf8be2a, 11.12.2026; im CI-Lauf hielt der Kern-Job vorher an `DIENSTE` (busd-Budget von 1024 Deskriptoren durch die Sockel aus #96, behoben in aefad741) – CI-Beleg mit dem nächsten main-Lauf | S-06 |
| KI | Notabschaltung und Rücknahme | PARTIAL | `agent.cancel`; keine Rücknahme. 10.12. umgesetzt (Zweig `claude/project-thread-xyrk2o`, Plan 5.5): `agent.undo` für Änderungen mit bekanntem Gegenteil (Linux; Test-Job grün im CI-Lauf 48799485919, `main` 8d7b36cb, 11.12.2026); Knopf in der Oberfläche fehlt | S-13 |
| Tests | Unit, Integration, Regression, Security | PARTIAL | ~7 200 Tests, breite QEMU-Gates; Lader-Tests seit 08.12. in `ci.sh` (B-10 erledigt); kein cargo-fuzz. 10.12. umgesetzt (Zweig `claude/project-thread-xyrk2o`, Plan 6.1): `tools/fuzz` mit 8 Zielen, Job `fuzz`, 7 Parser-Fehler behoben, `sysfuzz` mit Rechten; Job `fuzz` grün (CI-Lauf 48655252339 auf `main` e65fb01f, 10.12.2026) | K-10 |
| CI/CD | Sicherheitsgates verpflichtend | FAIL | seit 10.12. Pflicht-Check `CI result`, kein Force-Push (API); aber keine Pflicht-Reviews, kein `CODEOWNERS`, Admins ausgenommen (Merge vor Ende der CI möglich, so bei #79) | S-01 |
| CI/CD | `main` grün | PARTIAL | grün u. a. `7b0effc5f` (#86, nur Doku-Jobs); rot am 10.12.: `b3a318e42`/`cdedb26a5` (Tests/Clippy nach #80/#79, Kern-Job), `245d07642` (Launcher-Test), `0304e311a`/`c12075030`/`6d08ca95c` (App-Job und `vmware-input`: Browser-Tor `signal 6`, behoben mit #84); am 08./09.12.: `3ddb3b43c`, `ba0b7ac65`, `9a18f65a3` | S-07 |
| CI/CD | Strenges Clippy für Sicherheitsdienste | PASS | agentd, sshd, netd, mesh, verbund seit 08.12. in `STRICT_PACKAGES`; Job „Clippy“ grün auf `a74941cb0` | S-08 |
| Supply Chain | SBOM | PARTIAL | CycloneDX je Commit; in `release.yml` als Asset – ohne Tag-Lauf unbelegt | S-02 |
| Supply Chain | Abhängigkeits- und Lizenzprüfung | PASS | cargo-deny im Job `supply-chain` | S-11 |
| Supply Chain | Provenance und signierte Artefakte | PARTIAL | `release.yml`: SLSA-Provenance, ohne `continue-on-error`, Actions per SHA; Veröffentlichungssperre `release-guard.sh` (CI); Signierkette als Staging-Job – CI 09.12. Fehlt: Tag-Lauf, Signierkette auf dem Release-Server selbst | S-02, B-08, B-12 |
| Supply Chain | Reproduzierbare Builds | PASS | CI: Kern, Lader, 6 Programme doppelt gebaut, gleicher Runner; ganzes Abbild (75 Programme, `system.ext4`) nur im Handlauf 07.12. 10.12. umgesetzt (Zweig `claude/project-thread-xyrk2o`, Plan 6.2): Abbild auf zwei getrennten Runnern gebaut und verglichen (`reproducible-image`): 225 Einträge gleich (CI-Lauf 48655252339 auf `main` e65fb01f, 10.12.2026) | S-14 |
| Recovery | Wiederherstellung und Rollback getestet | PASS | `ab-test.sh`, startbild.py (Rückfall → Rettung → Firmware) – QEMU-CI | B-03 |
| Dokumentation | Bedrohungsmodell, Restrisiken, Nachweise | PARTIAL | `SECURITY-THREAT-MODEL.md`, dieses Dokument; Widersprüche | S-12 |
| Hardware | Abnahme auf Zielgeräten | FAIL | Gerät 10.12.2026 (Beelink GTi15 Ultra, Abbild 0.9.5 aus `main` 151e87c2): Normalbetrieb mit VT-d und Unterbrechungs-Umleitung belegt (7.19 erledigt, `STAND.md` 1.0); offen: Dateien über 256 MiB (3.23), Firmware für GPU/NPU/WLAN fehlt im Abbild (4.21), Browser abgelehnt (7.20) – für alle drei seit PR #80 eine Behebung auf `main`, am Gerät zu bestätigen –, 100 Mbit/s (4.8a), Secure Boot an, Installation vom Stick, Update/Recovery, Eingabe und Ton am Gerät nicht gelaufen. **Nachtrag 10.12. abends** (Abbild aus PR #82, `STAND.md` 1.0b): 3.23 am Gerät bestätigt (2000 MiB), 4.21 für GuC und WLAN-Firmware bestätigt, WLAN-Anmeldung mit WPA2 und DHCP belegt, Datenverkehr über WLAN scheitert; Kabelnetz E610 mit 10 Gbit/s laut Inhaber belegt (4.8a); Browser-Tor (7.20) und 3.24 weiter offen. **Nachtrag 11.12.** (Prüfliste A–Z, Bericht HW-8d7b36cb gegen `main` 8d7b36cb): 71 PASS · 14 FAIL · 119 nicht geprüft; neu belegt WLAN-Daten (13,0/8,8 MB/s, SSH über WLAN), alle 15 Apps ohne Absturz, Rechte von Diensten und Entwicklerzugang, DMA unter Last; FAIL u. a. Egress-Regeln (G5), Protokollkette (G8), ext4 nach voller Platte (I2) – Behebungen mit #103 am Gerät offen –, Selbsttests WECKER/GRENZTEST am Gerät; Kabel am 11.12. an einem 100-Mbit/s-Anschluss | 4.21 (NPU), 7.20, 3.24, 4.3a |

Zählung 11.12.2026: 18 PASS · 17 PARTIAL · 6 FAIL (Firewall verifiziert und Selbsterweiterung ausgeschlossen jetzt PASS, Fernzugang PARTIAL – CI-Lauf 48799485919, `main` 8d7b36cb, 11.12.2026); 10.12. spät: 16 · 17 · 8 (Reproduzierbare Builds jetzt PASS: ganzes Abbild auf zwei Runnern gleich, CI-Lauf 48655252339); 10.12. (Neubewertung): 15 · 18 · 8 (Interrupt Remapping jetzt PASS); 10.12. mittags: 14 · 18 · 9; 09.12.: 14 · 18 · 8 · 1 NOT VERIFIED; 07.12.: 9 · 18 · 13 · 1.

## Freigabebedingung

PRE-PRODUCTION-READY (10/10) erst, wenn jede Zeile außer „Hardware“ `PASS` ist oder als Restrisiko mit Begründung
und Datum in `SECURITY-THREAT-MODEL.md` akzeptiert wurde, `main` vollständig grün ist und die Pflicht-Gates aus S-01
aktiv sind. Der Weg dorthin steht in `PRE-PRODUCTION-REMEDIATION-PLAN.md`.
