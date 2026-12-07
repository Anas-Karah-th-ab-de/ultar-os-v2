# Pre-Production-Reife Ultar OS

Stand: 07.12.2026 · geprüfter Commit `f099985d5` (`main`) · Befunde mit IDs in `SECURITY-AUDIT.md`

Ziel „PRE-PRODUCTION-READY“: alle softwareseitigen Freigabekriterien erfüllt, Hardware-Abnahme getrennt ausstehend.
Bewertet wird, was **nachgewiesen** ist. Ein Kriterium ist nur `PASS`, wenn es vollständig umgesetzt **und** durch einen
automatisierten Test belegt ist. Hardwaretests sind nirgends gelaufen und gelten nie als bestanden.

## Getrennte Bewertung

| Achse | Wert | Begründung |
|---|---|---|
| Sicherheitsarchitektur | 7,5/10 | Rechte nur abnehmend, Zellen, Syscall-Filter, Verity, A/B, IOMMU-Domänen je Gerät, Agent standardmäßig aus. Abzug: alle Treiber in Ring 0 (K-03), kein DMA-Schutz ohne VT-d (K-01) |
| Nachgewiesene Sicherheitsreife | 5/10 | Viele Grenzen in QEMU-CI belegt; offen: Release-Kette, Schlüssel, Rollback-Floor, CPU-Schutz-Erzwingung, unsafe-Begründungen |
| Sicherheitsreife für Produktion | 3,5/10 | Online-Signierschlüssel für alles (B-01), kein Secure Boot im Release (B-07), kein Branch-Schutz (S-01), kein Hardware-Nachweis |
| Technische Reife | 7/10 | Eigener Kern mit Treibern, Installer, Desktop, Verbund; ~7 030 Tests; QEMU-Gates breit |
| Produktreife | 5/10 | `main` nicht vollständig grün (S-07), Release nicht signiert/attestiert, Gerätefreigabe fehlt |
| **Pre-Production-Reife (Software)** | **5/10** | Stufe 4–5 der Skala: Architektur und Hauptfunktionen da, systematische Härtung begonnen, nicht abgeschlossen |

Skala: 1–3 Grundentwicklung · 4–5 Architektur und Hauptfunktionen · 6–7 systematische Härtung und automatisierte
Verifikation · 8 technisch vollständiger Kandidat · 9 unabhängige Prüfungen und dokumentierte Nachweise · 10 alle
softwareseitigen Kriterien erfüllt, Hardware-Abnahme separat.

## Kriterien

| Bereich | Kriterium | Status | Nachweis | Befunde |
|---|---|---|---|---|
| Kernel | Keine bekannten ungeklärten kritischen Lücken | FAIL | Ein kritischer und mehrere hohe Befunde offen | B-01, K-01–K-03 |
| Kernel | Panic führt in definierten Zustand | PARTIAL | `stop()` + Rückfall beim Probestart; Log-Prüfung auf „PANIK“ in CI | K-08 |
| Kernel | unwrap/expect auf Pfaden mit Fremddaten entfernt | PARTIAL | 9 echte Panic-Stellen, Ratchet 43 | K-07 |
| Kernel | Jede unsafe-Stelle begründet und klassifiziert | FAIL | 56,5 % begründet, keine Klassifikation | K-05 |
| Memory Safety | W^X Kern vollständig | PARTIAL | `wx.rs` + Selbstprüfung in CI; W+X-Ausnahmen, fail-open ohne NX | K-04 |
| Memory Safety | W^X/NX Benutzer | PASS | `schutztest` (RW nicht ausführbar, RX nicht schreibbar, noexec) – QEMU-CI | – |
| Memory Safety | SMEP/SMAP/KPTI erzwungen und geprüft | PARTIAL | gebaut (`arch.rs`, `kpti.rs`); CI akzeptiert „aus“ | K-06 |
| Memory Safety | Kernel-Stack-Schutz | PARTIAL | Guard-Seite, IST für Double-Fault; Überlauf-Test nicht eingehängt | K-09 |
| Memory Safety | Benutzerzeiger geprüft | PASS | `read_user`/`write_user` über Seitentabelle; `sysfuzz` – QEMU-CI | – |
| Isolation | Prozessisolation, Rechte, Namensräume | PASS | `rechtetest`, `zelltest`, `zell-netz-e2e`, `launcher-e2e` – QEMU-CI | K-11 |
| Isolation | Treiberisolation | FAIL | Treiber in Ring 0, nur DMA isoliert | K-03 |
| Isolation | Dienste mit minimalen Rechten | PARTIAL | Busd default-deny (77 Tests); root-Dienste ohne Filter | S-09 |
| IOMMU | Domänen je Gerät, Quarantäne, IOTLB fail-closed | PASS | `iommu-fehler.sh` – QEMU-CI (emulierte VT-d) | K-12 |
| IOMMU | Interrupt Remapping | FAIL | aus | K-02 |
| IOMMU | Schutz auch ohne VT-d / auf AMD | FAIL | keine Sperre, kein AMD-Vi | K-01 |
| Boot | Kern-Signatur geprüft | PASS | UKS1/Ed25519, `startbild-signatur.sh` – QEMU-CI | – |
| Boot | Secure Boot im Release | FAIL | nur Laborlader in QEMU signiert | B-07 |
| Boot | TPM-Messung vollständig | PARTIAL | PCR 9 für Kern/Rescue (swtpm); Optionen/Verity-Root fehlen | B-09 |
| Update | Anti-Rollback hardwaregestützt | FAIL | UEFI-Variable bzw. Datei auf `/data` | B-02–B-04 |
| Update | A/B mit Recovery | PASS | `ab-test.sh` 58 Prüfungen – QEMU-CI | – |
| Kryptografie | Schlüssel offline, je Rolle, rotierbar, widerrufbar | FAIL | ein Online-Schlüssel, Lader nicht rotierbar | B-01, B-05, B-06, B-11 |
| Kryptografie | Signaturprüfung vollständig | PARTIAL | Kern, Verity, Manifest geprüft; Widerrufsliste nicht ausgewertet | B-06 |
| Netzwerk | Firewall verifiziert | PARTIAL | eingehend default-deny; keine Tests in CI | S-10 |
| Netzwerk | Zugriffskontrolle je App | PARTIAL | `network`-Recht in Zellen; außerhalb ungeprüft | – |
| Netzwerk | Fernzugang abgesichert | FAIL | root-Sitzung, standardmäßig an im Server | S-03 |
| KI | Nur freigegebene Aktionen, Bestätigung, standardmäßig aus | PASS | `tools.rs`, `grant.rs`, Tests – Unit-CI | – |
| KI | Selbsterweiterung ausgeschlossen | FAIL | settingsd erlaubt Agent `assistant.*` | S-04 |
| KI | Injection-Schutz inkl. Verbund | PARTIAL | `untrusted.rs` + Tests; Verbund-Anfragen nicht markiert | S-05 |
| KI | Audit fail-closed und manipulationsgeschützt | PARTIAL | intent vor Änderung; nur gegen Ersatz-logd getestet | S-06 |
| KI | Notabschaltung und Rücknahme | PARTIAL | `agent.cancel`; keine Rücknahme | S-13 |
| Tests | Unit, Integration, Regression, Security | PARTIAL | ~7 030 Tests, breite QEMU-Gates; Lader-Tests nicht in CI, kein cargo-fuzz | B-10, K-10 |
| CI/CD | Sicherheitsgates verpflichtend | FAIL | kein Branch-Schutz, keine Pflicht-Checks/Reviews | S-01 |
| CI/CD | `main` grün | FAIL | `vmware-input` fehlgeschlagen bzw. Zeitgrenze | S-07 |
| CI/CD | Strenges Clippy für Sicherheitsdienste | PARTIAL | agentd, sshd, netd, mesh, verbund fehlen | S-08 |
| Supply Chain | SBOM | PARTIAL | CycloneDX je Commit; nicht im Release | S-02 |
| Supply Chain | Abhängigkeits- und Lizenzprüfung | PASS | cargo-deny im Job `supply-chain` | S-11 |
| Supply Chain | Provenance und signierte Artefakte | FAIL | keine Attestation, keine Signatur in `release.yml` | S-02, B-08 |
| Supply Chain | Reproduzierbare Builds | PARTIAL | Kern, Lader, 6 Programme doppelt gebaut, gleicher Runner | S-14 |
| Recovery | Wiederherstellung und Rollback getestet | PASS | `ab-test.sh`, startbild.py (Rückfall → Rettung → Firmware) – QEMU-CI | B-03 |
| Dokumentation | Bedrohungsmodell, Restrisiken, Nachweise | PARTIAL | `SECURITY-THREAT-MODEL.md`, dieses Dokument; Widersprüche | S-12 |
| Hardware | Abnahme auf Zielgeräten | NOT VERIFIED | getrennter Meilenstein HARDWARE-VALIDATION | – |

Zählung: 9 PASS · 18 PARTIAL · 13 FAIL · 1 NOT VERIFIED (Hardware, absichtlich getrennt).

## Freigabebedingung

PRE-PRODUCTION-READY (10/10) erst, wenn jede Zeile außer „Hardware“ `PASS` ist oder als Restrisiko mit Begründung
und Datum in `SECURITY-THREAT-MODEL.md` akzeptiert wurde, `main` vollständig grün ist und die Pflicht-Gates aus S-01
aktiv sind. Der Weg dorthin steht in `PRE-PRODUCTION-REMEDIATION-PLAN.md`.
