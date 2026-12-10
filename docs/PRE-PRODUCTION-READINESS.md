# Pre-Production-Reife Ultar OS

Stand: 10.12.2026 · geprüfter Commit `a74941cb0` (`main`; Erstbewertung 07.12.2026 gegen `f099985d5`; Nachträge IOMMU, CI/CD, Hardware gegen `cdedb26a`) · Befunde mit IDs in `SECURITY-AUDIT.md`

Ziel „PRE-PRODUCTION-READY“: alle softwareseitigen Freigabekriterien erfüllt, Hardware-Abnahme getrennt ausstehend.
Bewertet wird, was **nachgewiesen** ist. Ein Kriterium ist nur `PASS`, wenn es vollständig umgesetzt **und** durch einen
automatisierten Test belegt ist. Hardwaretests gelten hier nie als bestanden; erste Gerätebelege seit 10.12.2026 stehen in der Zeile „Hardware“.

**Neubewertung 09.12.2026** nach PR #41–#46 und #53–#56 (Behebungsplan Phasen 0–3). Beleg „QEMU-CI 09.12.“ = CI-Lauf
48379537197 auf `main` `a74941cb0`, alle zehn Jobs grün (u. a. `w+x-seiten 0` und SMEP/SMAP-Verstöße gefangen, auch mit
KPTI; PANIK-TEST 25; SECUREBOOT 45; STARTBILD 21; SYSFUZZ; SIGN-CHAIN-STAGING; RELEASE-GUARD-TEST). Was nur lokal
oder nur unter Linux lief, hebt keine Zeile auf `PASS`.

## Getrennte Bewertung

| Achse | Wert | Begründung |
|---|---|---|
| Sicherheitsarchitektur | 8/10 (07.12.: 7,5) | Rechte nur abnehmend, Zellen, Syscall-Filter, Verity, A/B, IOMMU-Domänen je Gerät, Agent standardmäßig aus; neu: Startkette Wurzel → Unterschlüssel, Floor mit TPM-Anker, Authenticode in der Release-Kette, W^X ohne Dauer-Ausnahme, definierter Kernstopp. Abzug: alle Treiber in Ring 0 (K-03), kein DMA-Schutz ohne VT-d (K-01) |
| Nachgewiesene Sicherheitsreife | 6,5/10 (07.12.: 5) | Kern-Härtung (W^X, SMEP/SMAP Pflicht, KPTI-Zweitlauf, Kernstopp, Stapel), Startkette, TPM-Floor, Release-Lader unter Secure Boot und Signier-Staging in QEMU-CI 09.12.; `unsafe` im Kern begründet. Offen: Widerruf nur Linux-Tests, kein abdeckungsgesteuertes Fuzzing, DMA ohne VT-d |
| Sicherheitsreife für Produktion | 4,5/10 (07.12.: 3,5) | Release-Kette mit Authenticode, Veröffentlichungssperre und Provenance gebaut; aber Wurzel ist weiter der Online-Update-Schlüssel (B-01, Zeremonie des Inhabers), keine echten SB-Schlüssel, kein Tag-Lauf von `release.yml`, Branch-Schutz ohne Reviews und ohne Geltung für Admins (S-01), kein Hardware-Nachweis |
| Technische Reife | 7/10 | Eigener Kern mit Treibern, Installer, Desktop, Verbund; ~7 200 Tests; QEMU-Gates breit; 7 Treiber-/Kernfehler beim Begründen von `unsafe` gefunden und behoben (#56) – unverändert, weil Geräte-Belege erst für einen Teil vorliegen (`STAND.md` 1.0, 1.0b) |
| Produktreife | 5,5/10 (07.12.: 5) | `main` `a74941cb0` vollständig grün, `vmware-input` seit 08.12. stabil; aber einzelne rote Läufe auf `main` am 08./09.12. (S-07), Release-Attestierung ohne Tag-Lauf, Gerätefreigabe fehlt |
| **Pre-Production-Reife (Software)** | **6/10** (07.12.: 5) | Stufe 6 der Skala: systematische Härtung mit automatisierter Verifikation – Phasen 0–3 bis auf Inhaber-Teile (0.2, Schlüsselzeremonie, SB-Schlüssel, Tag-Lauf) und `unsafe` außerhalb des Kerns in der CI belegt; Phasen 4–6 offen |

Skala: 1–3 Grundentwicklung · 4–5 Architektur und Hauptfunktionen · 6–7 systematische Härtung und automatisierte
Verifikation · 8 technisch vollständiger Kandidat · 9 unabhängige Prüfungen und dokumentierte Nachweise · 10 alle
softwareseitigen Kriterien erfüllt, Hardware-Abnahme separat.

## Kriterien

| Bereich | Kriterium | Status | Nachweis | Befunde |
|---|---|---|---|---|
| Kernel | Keine bekannten ungeklärten kritischen Lücken | FAIL | Ein kritischer und mehrere hohe Befunde offen | B-01, K-01–K-03 |
| Kernel | Panic führt in definierten Zustand | PASS | `panik.rs`: andere Kerne per NMI angehalten, Absturzprotokoll in UEFI-Variable `UltarAbsturz`, Neustart-Richtlinie; `panik-test.sh` (25) – QEMU-CI 09.12. Rest: Protokoll nicht auf `/data`, Gerät offen | K-08 |
| Kernel | unwrap/expect auf Pfaden mit Fremddaten entfernt | PARTIAL | `unwrap` im Kern 43 → 3 (begründet), ELF-Lader, Netz, ext4/GPT, xHCI ohne Kernstopp; `sysfuzz` – QEMU-CI 09.12. Fehlt: direkte Indizes in `syscall.rs`/`ext4.rs`, ext4-Schreibpfade, genl/rtnl ungeprüft | K-07 |
| Kernel | Jede unsafe-Stelle begründet und klassifiziert | PARTIAL | Kern: alle begründet, Baseline `kernel/` 230 → 0, Klassen im Audit (`ultar-check all` in CI). Außerhalb des Kerns seit 10.12.2026 keine geduldete Stelle mehr (`ultar-wm` entfernt, `llama.rs` über `self_cell`), Rest in HAL-Hüllen mit Linux-Tests | K-05 |
| Memory Safety | W^X Kern vollständig | PASS | keine Dauer-Ausnahme, ohne NX kein Start, CI verlangt `w+x-seiten 0` (auch mit KPTI) – QEMU-CI 09.12. Rest: Seiten ohne MAT-Angabe nur während eines Firmware-Aufrufs W+X | K-04 |
| Memory Safety | W^X/NX Benutzer | PASS | `schutztest` (RW nicht ausführbar, RX nicht schreibbar, noexec) – QEMU-CI | – |
| Memory Safety | SMEP/SMAP/KPTI erzwungen und geprüft | PASS | `-cpu max,+smep,+smap`, `schutztest` verlangt „an“, beide Verstöße provoziert und gefangen, zweiter Lauf mit `ultar.kpti=an` – QEMU-CI 09.12. | K-06 |
| Memory Safety | Kernel-Stack-Schutz | PASS | Guard-Seite, IST für Double-Fault, dazu 1 MiB Lücke unter dem Hauptstapel der Programme; Kernstapel-Überlauf und Wachhund in `panik-test.sh`, `stapeltest` – QEMU-CI 09.12. | K-09 |
| Memory Safety | Benutzerzeiger geprüft | PASS | `read_user`/`write_user` über Seitentabelle; `sysfuzz` – QEMU-CI | – |
| Isolation | Prozessisolation, Rechte, Namensräume | PASS | `rechtetest`, `zelltest`, `zell-netz-e2e`, `launcher-e2e` – QEMU-CI | K-11 |
| Isolation | Treiberisolation | FAIL | Treiber in Ring 0, nur DMA isoliert; seit 10.12. (Zweig) prüft der Kern Ring-Meldungen von virtio, NVMe, xHCI, e1000/ixgbe (`ultar-ringe`, Host-Fuzz), Umzug in den Benutzermodus als ADR geplant, nicht gebaut | K-03 |
| Isolation | Dienste mit minimalen Rechten | PARTIAL | Busd default-deny (77 Tests); root-Dienste ohne Filter | S-09 |
| IOMMU | Domänen je Gerät, Quarantäne, IOTLB fail-closed | PASS | `iommu-fehler.sh` – QEMU-CI (emulierte VT-d); seit 10.12. Quarantäne begrenzt, Sturm je Zeit (#70); CI 10.12.: die Prüfungen dieser Zeile stimmen im Artefakt, der Job ist rot nur wegen des Starts `ir-alt` (OFFEN-PLAN 7.21) | K-12 |
| IOMMU | Interrupt Remapping | FAIL | 10.12.: gemergt (#72); am Beelink an, fremde Vektoren und altes Format gesperrt (Gerät 10.12., `STAND.md` 1.0); CI: fremder Vektor blockiert, aber nach einer Nachricht im alten Format antwortet der Kern unter KVM nicht mehr (`IOMMU-FEHLER` rot, OFFEN-PLAN 7.21) | K-02 |
| IOMMU | Schutz auch ohne VT-d / auf AMD | FAIL | 10.12.: Sperre ohne VT-d auf echter Hardware gemergt (#70; im CI-Artefakt stimmen alle vier Starts ohne VT-d); AMD-Vi fehlt, AMD seit 10.12. ausdrücklich als nicht unterstützt gekennzeichnet und gesperrt (#75, Plan 4.3) | K-01 |
| Boot | Kern-Signatur geprüft | PASS | UKS1/Ed25519, `startbild-signatur.sh` – QEMU-CI | – |
| Boot | Secure Boot im Release | PARTIAL | `sign-verity.sh` setzt Authenticode vor den Anhang; Release-Lader und Medium unter Secure Boot, unsigniert/fremder db abgelehnt (`secureboot.sh` 45) – QEMU-CI 09.12. Fehlt: echte SB-Schlüssel, db auf dem Release-Server, Einschreiben am Gerät (Inhaber), dbx/Rotation | B-07 |
| Boot | TPM-Messung vollständig | PARTIAL | PCR 9: Slot-Eintrag, Verity-Wurzel, Kern, Startoptionen (swtpm, QEMU-CI 09.12.). Fehlt: Sealing, Attestierung; Messfehler blockiert den Start nicht | B-09 |
| Update | Anti-Rollback hardwaregestützt | PARTIAL | Kern-Floor im TPM-NV-Zähler verankert, `RESCUE.EFI` mit eigener Untergrenze, System-Floor vom Lader (`ultar.floor=`) – swtpm, QEMU-CI 09.12. Fehlt: Rettungs-Untergrenze nur in der Variable, Hardware-TPM | B-02–B-04 |
| Update | A/B mit Recovery | PASS | `ab-test.sh` 58 Prüfungen – QEMU-CI | – |
| Kryptografie | Schlüssel offline, je Rolle, rotierbar, widerrufbar | FAIL | Kette Wurzel → Unterschlüssel (`UKS2`) gebaut, QEMU-CI; aber Wurzel ist der Online-Update-Schlüssel bis zur Zeremonie des Inhabers; Lader-Wurzeln nur mit neuem Lader änderbar; SB-Schlüssel verschlüsselt (B-11 gebaut) | B-01, B-05 |
| Kryptografie | Signaturprüfung vollständig | PARTIAL | Kern, Verity, Manifest geprüft; Widerrufsliste in `ultar-pkg` und Launcher ausgewertet – nur Linux-Tests, kein QEMU-Lauf | B-06 |
| Netzwerk | Firewall verifiziert | PARTIAL | eingehend default-deny; keine Tests in CI | S-10 |
| Netzwerk | Zugriffskontrolle je App | PARTIAL | `network`-Recht in Zellen; außerhalb ungeprüft | – |
| Netzwerk | Fernzugang abgesichert | FAIL | root-Sitzung, standardmäßig an im Server | S-03 |
| KI | Nur freigegebene Aktionen, Bestätigung, standardmäßig aus | PASS | `tools.rs`, `grant.rs`, Tests – Unit-CI | – |
| KI | Selbsterweiterung ausgeschlossen | FAIL | settingsd erlaubt Agent `assistant.*` | S-04 |
| KI | Injection-Schutz inkl. Verbund | PARTIAL | `untrusted.rs` + Tests; Verbund-Anfragen nicht markiert | S-05 |
| KI | Audit fail-closed und manipulationsgeschützt | PARTIAL | intent vor Änderung; nur gegen Ersatz-logd getestet | S-06 |
| KI | Notabschaltung und Rücknahme | PARTIAL | `agent.cancel`; keine Rücknahme | S-13 |
| Tests | Unit, Integration, Regression, Security | PARTIAL | ~7 200 Tests, breite QEMU-Gates; Lader-Tests seit 08.12. in `ci.sh` (B-10 erledigt); kein cargo-fuzz | K-10 |
| CI/CD | Sicherheitsgates verpflichtend | FAIL | seit 10.12. Pflicht-Check `CI result`, kein Force-Push (API); aber keine Pflicht-Reviews, kein `CODEOWNERS`, Admins ausgenommen (Merge vor Ende der CI möglich, so bei #79) | S-01 |
| CI/CD | `main` grün | PARTIAL | `a74941cb0` alle zehn Jobs grün, `vmware-input` seit 08.12. auf jedem `main`-Lauf grün; rot am 08./09.12.: `3ddb3b43c` (cargo-deny, zurückgezogene serde-Fassung), `ba0b7ac65` (FOREIGN-APP-KERN), `9a18f65a3` (ultar-init-Test `supervisor`) | S-07 |
| CI/CD | Strenges Clippy für Sicherheitsdienste | PASS | agentd, sshd, netd, mesh, verbund seit 08.12. in `STRICT_PACKAGES`; Job „Clippy“ grün auf `a74941cb0` | S-08 |
| Supply Chain | SBOM | PARTIAL | CycloneDX je Commit; in `release.yml` als Asset – ohne Tag-Lauf unbelegt | S-02 |
| Supply Chain | Abhängigkeits- und Lizenzprüfung | PASS | cargo-deny im Job `supply-chain` | S-11 |
| Supply Chain | Provenance und signierte Artefakte | PARTIAL | `release.yml`: SLSA-Provenance, ohne `continue-on-error`, Actions per SHA; Veröffentlichungssperre `release-guard.sh` (CI); Signierkette als Staging-Job – CI 09.12. Fehlt: Tag-Lauf, Signierkette auf dem Release-Server selbst | S-02, B-08, B-12 |
| Supply Chain | Reproduzierbare Builds | PARTIAL | CI: Kern, Lader, 6 Programme doppelt gebaut, gleicher Runner; ganzes Abbild (75 Programme, `system.ext4`) nur im Handlauf 07.12. | S-14 |
| Recovery | Wiederherstellung und Rollback getestet | PASS | `ab-test.sh`, startbild.py (Rückfall → Rettung → Firmware) – QEMU-CI | B-03 |
| Dokumentation | Bedrohungsmodell, Restrisiken, Nachweise | PARTIAL | `SECURITY-THREAT-MODEL.md`, dieses Dokument; Widersprüche | S-12 |
| Hardware | Abnahme auf Zielgeräten | FAIL | Gerät 10.12.2026 (Beelink GTi15 Ultra, Abbild 0.9.5 aus `main` 151e87c2): Normalbetrieb mit VT-d und Unterbrechungs-Umleitung belegt (7.19 erledigt, `STAND.md` 1.0); offen: Dateien über 256 MiB (3.23), Firmware für GPU/NPU/WLAN fehlt im Abbild (4.21), Browser abgelehnt (7.20) – für alle drei seit PR #80 eine Behebung auf `main`, am Gerät zu bestätigen –, 100 Mbit/s (4.8a), Secure Boot an, Installation vom Stick, Update/Recovery, Eingabe und Ton am Gerät nicht gelaufen. **Nachtrag 10.12. abends** (Abbild aus PR #82, `STAND.md` 1.0b): 3.23 am Gerät bestätigt (2000 MiB), 4.21 für GuC und WLAN-Firmware bestätigt, WLAN-Anmeldung mit WPA2 und DHCP belegt, Datenverkehr über WLAN scheitert; Kabelnetz E610 mit 10 Gbit/s laut Inhaber belegt (4.8a); Browser-Tor (7.20) und 3.24 weiter offen | 4.21 (NPU), 7.20, 3.24, 4.3a |

Zählung 10.12.2026: 14 PASS · 18 PARTIAL · 9 FAIL (Hardware am Gerät, 7.19); 09.12.: 14 · 18 · 8 · 1 NOT VERIFIED; 07.12.: 9 · 18 · 13 · 1.

## Freigabebedingung

PRE-PRODUCTION-READY (10/10) erst, wenn jede Zeile außer „Hardware“ `PASS` ist oder als Restrisiko mit Begründung
und Datum in `SECURITY-THREAT-MODEL.md` akzeptiert wurde, `main` vollständig grün ist und die Pflicht-Gates aus S-01
aktiv sind. Der Weg dorthin steht in `PRE-PRODUCTION-REMEDIATION-PLAN.md`.
