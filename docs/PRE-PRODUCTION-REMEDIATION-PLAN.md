# Pre-Production-Behebungsplan Ultar OS

Stand: 07.12.2026 · Grundlage: `SECURITY-AUDIT.md` (Befund-IDs) und `PRE-PRODUCTION-READINESS.md` (Kriterien)

Reihenfolge nach Risiko und Abhängigkeit. Jede Aufgabe ist erst erledigt, wenn ihr Nachweis automatisiert in der CI
läuft (Spalte „Nachweis“) und das Kriterium in `PRE-PRODUCTION-READINESS.md` auf `PASS` steht. Offene Einzelpunkte
werden in `OFFEN-PLAN.md` geführt; dieser Plan legt nur Reihenfolge und Abnahme fest. Hardware-Abnahme ist ein
eigener Meilenstein danach.

## Phase 0 – Gates schließen (vor allem anderen)

| # | Aufgabe | Befund | Nachweis | Wer |
|---|---|---|---|---|
| 0.1 | `vmware-input` stabil und unter der Zeitgrenze: Ursache „browser did not open“ klären, Bauzeit des Jobs senken (Bau 45 min) | S-07 | 3 aufeinanderfolgende grüne Läufe auf `main` | Claude |
| 0.2 | Ruleset für `main`: Pflicht-Checks (alle Jobs aus `ci.yml`), ≥1 Review, kein Force-Push, CODEOWNERS | S-01 | API zeigt Ruleset | **Inhaber** (aus der Cloud gesperrt) |
| 0.3 | Sicherheitsdienste in `STRICT_PACKAGES`; Lader-Unit-Tests in die CI | S-08, B-10 | Jobs „Clippy“ und „kernel“ | Claude |
| 0.4 | Doku-Widersprüche beheben (OFFEN-PLAN P3.5, P7.6–7.7; Bedrohungsmodell §2/§3/§6; `enforce.rs:7`) | S-12 | `tools/doku-check.py` + Durchsicht | Claude |

## Phase 1 – Schlüssel und Vertrauenskette (P0)

| # | Aufgabe | Befund | Nachweis | Wer |
|---|---|---|---|---|
| 1.1 | Schlüsselhierarchie: Offline-Root, Unterschlüssel je Rolle (Startabbild, Verity, Manifest, Store), Ablaufdatum; Lader prüft Kette statt Einzelschlüssel (OFFEN-PLAN P3.4) | B-01, B-05 | `startbild-signatur.sh`: Kette, abgelaufener und widerrufener Unterschlüssel werden abgelehnt | Claude (Code), **Inhaber** (Offline-Root erzeugen) |
| 1.2 | Rollback-Floor im TPM-NV-Monotonzähler, UEFI-Variable nur Cache; Rescue mit eigener Untergrenze | B-02, B-03 | `secureboot.py` mit swtpm: Variable gelöscht → Floor bleibt; altes RESCUE.EFI abgelehnt | Claude |
| 1.3 | System-Floor an TPM-NV binden; fehlende Floor-Dateien bei bekannter Installation = Fehler | B-04 | `ab-test.sh`: Floor-Dateien gelöscht → Rückspielen abgelehnt | Claude |
| 1.4 | Widerrufsliste in `ultar-pkg` und Launcher auswerten | B-06 | Unit-Test + `launcher-e2e` mit widerrufenem Schlüssel | Claude |
| 1.5 | TPM: Startoptionen, Slot-Tabelle und Verity-Root mitmessen; Datenträgerschlüssel an PCR sealen | B-09 | `secureboot.py`: Eventlog-Abgleich, geänderte Option → anderer PCR, Unseal scheitert | Claude |

## Phase 2 – Secure Boot und Release-Kette (P0)

| # | Aufgabe | Befund | Nachweis | Wer |
|---|---|---|---|---|
| 2.1 | Authenticode (`sbsign`) für Release-Lader, Release-Kern, RESCUE.EFI und Installationsmedium in `publish-*`; SB-CI-Test mit **Release**-Lader | B-07 | `secureboot.sh` startet Release-Lader mit eigenen PK/KEK/db, unsigniert wird abgelehnt | Claude |
| 2.2 | Veröffentlichungssperre: `publish-release.sh`/`sign-verity.sh` lehnen `PRIVATE`, `LADER=LABOR`, `VERITY=LABOR` ab | B-08 | Skripttest in CI | Claude |
| 2.3 | `release.yml`: Provenance (`actions/attest-build-provenance`), Signatur, SBOM als Asset, ohne `continue-on-error`; Actions per SHA pinnen; Dependabot | S-02, S-11 | Release-Probelauf auf Tag in einem Fork-Zweig; Attestation prüfbar | Claude, **Inhaber** (Dependabot/Tags) |
| 2.4 | Signierkette als Staging-Lauf mit Testschlüssel in der CI | B-12 | Job ruft `test-signd.py`/`ci-release.sh` | Claude |
| 2.5 | SB-Schlüssel verschlüsselt bzw. auf Smartcard, Anleitung Einschreiben am Gerät | B-11 | Doku `secure-boot.md` | Claude (Doku), **Inhaber** (Schlüssel) |

## Phase 3 – Kern-Härtung (P0)

| # | Aufgabe | Befund | Nachweis | Wer |
|---|---|---|---|---|
| 3.1 | Panic-Stellen auf Syscall-, Netz- und Treiberpfaden durch Fehlerrückgabe ersetzen; Ratchet „unwrap“ senken | K-07 | `ultar-check` Baseline kleiner, `sysfuzz` grün | Claude |
| 3.2 | unsafe begründen und klassifizieren, zuerst `proc.rs`, `paging.rs`, `arch.rs`, `gen_xhci.rs`; Ratchet auf 0 | K-05 | `ultar-check` Baseline „unsafe“ = 0 | Claude |
| 3.3 | W^X ohne Ausnahmen (Trampolin, EFI-Runtime), Start ohne NX verweigern | K-04 | `sicherheit` meldet 0 W+X-Seiten; CI prüft das | Claude |
| 3.4 | SMEP/SMAP erzwingen (`-cpu …,+smep,+smap`), zweiter Lauf mit `ultar.kpti=an`; Verletzungstests | K-06 | `schutztest` verlangt „an“ und provoziert Verstöße | Claude |
| 3.5 | Panic: andere Kerne anhalten, Absturzprotokoll dauerhaft (pstore/UEFI-Variable), Neustart-Richtlinie | K-08 | QEMU-Test mit erzwungener Panic, Protokoll nach Neustart lesbar | Claude |
| 3.6 | Stack-Überlauf- und Watchdog-Test einhängen | K-09 | `ci.sh` | Claude |

## Phase 4 – DMA und Treiber (P0/P1)

| # | Aufgabe | Befund | Nachweis | Wer |
|---|---|---|---|---|
| 4.1 | Ohne VT-d: Bus-Master-Treiber fail-closed sperren (Ausnahme nur bewusst einstellbar) | K-01 | QEMU ohne `intel-iommu`: Treiber bindet nicht | Claude |
| 4.2 | Interrupt Remapping (OFFEN-PLAN 7.18) | K-02 | `iommu-fehler.sh` mit `intremap=on`, fremder Vektor blockiert | Claude |
| 4.3 | AMD-Vi (IVRS) oder AMD ausdrücklich als nicht unterstützt kennzeichnen | K-01 | QEMU `amd-iommu` | Claude |
| 4.4 | Fuzzing der Geräte-Eingaben (Deskriptoren, Ringe) für xHCI, NVMe, Netz; Plan für Treiber im Benutzermodus | K-03 | Fuzz-Job in CI; ADR | Claude |
| 4.5 | Quarantäne begrenzen, Fehlersturm je Zeit | K-12 | `iommu-fehler.sh` Sturmfall | Claude |

## Phase 5 – System-, Netz- und KI-Sicherheit (P1)

| # | Aufgabe | Befund | Nachweis | Wer |
|---|---|---|---|---|
| 5.1 | Entwicklerzugang: Server standardmäßig aus, Sitzung ohne volle Rechte, Ordnerbesitz festschreiben, Timeout | S-03 | `ssh-e2e.sh` prüft uid/Rechte und Voreinstellung | Claude |
| 5.2 | settingsd/busd verweigern `system.agentd` Schreiben auf `assistant.*` | S-04 | Busd-Policy-Test + agentd-Test | Claude |
| 5.3 | Verbund-Anfragen als „von außen“, Sperrzustand vom Gerät, Herkunft ins Audit | S-05 | `tests/injection.rs` Fall Verbund | Claude |
| 5.4 | Audit: Bestätigung erst nach geschriebenem Kettenglied; QEMU-Test agentd + logd; Kettenkopf extern sichern | S-06 | QEMU-Test, `ulog verify` | Claude |
| 5.5 | Rücknahme für Aktionen der Stufe „Changes“; Abläufe als „von außen“ | S-13 | agentd-Tests | Claude |
| 5.6 | root-Dienste abbauen und Filterprofile (S1/S4) für Dienste mit Netzkontakt | S-09 | Test „nur begründete uid-0-Prozesse“ in CI | Claude |
| 5.7 | Firewall: Unit-Tests, `angriff-test.sh` in CI, Port 47810 nur bei `mesh.enabled`, ausgehende Regeln | S-10 | CI | Claude |

## Phase 6 – Verifikation und Release-Reife (P1)

| # | Aufgabe | Befund | Nachweis | Wer |
|---|---|---|---|---|
| 6.1 | Abdeckungsgesteuertes Fuzzing: `cargo-fuzz` für Parser (ext4, FAT, Pakete, Netz), sysfuzz mit Rechten | K-10 | Fuzz-Job mit Korpus | Claude |
| 6.2 | Reproduzierbarkeit auf Systemabbild und zweiten Builder ausdehnen | S-14 | Job `reproducible` vergleicht Abbild | Claude |
| 6.3 | Init mit minimalem Rechtesatz | K-11 | Test | Claude |

## Phase 7 – Freigabe

1. Alle Zeilen in `PRE-PRODUCTION-READINESS.md` außer „Hardware“ auf `PASS` oder als Restrisiko mit Datum in
   `SECURITY-THREAT-MODEL.md` akzeptiert.
2. Eine zweite, unabhängige read-only Prüfung bestätigt die Zeilen.
3. Freigabe durch den Inhaber; danach Meilenstein HARDWARE-VALIDATION.
