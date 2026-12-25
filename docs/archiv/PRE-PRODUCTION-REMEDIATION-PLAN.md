# Pre-Production-Behebungsplan Ultar OS

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../README.md)

Stand: 11.12.2026 (Erledigt-Stand gegen `main` `a74941cb0`; 3.1 Nachtrag: Zweig `offen/produktionsreife` auf `871a2c57e`; 0.2 und Phase 4 gegen `cdedb26a`; Phasen 5 und 6: Zweig `claude/project-thread-xyrk2o` auf `main` `1160dabf`) · Grundlage: `SECURITY-AUDIT.md` (Befund-IDs) und `PRE-PRODUCTION-READINESS.md` (Kriterien)

Reihenfolge nach Risiko und Abhängigkeit. Jede Aufgabe ist erst erledigt, wenn ihr Nachweis automatisiert in der CI
läuft (Spalte „Nachweis“) und das Kriterium in `PRE-PRODUCTION-READINESS.md` auf `PASS` steht. Offene Einzelpunkte
werden in `OFFEN-PLAN.md` geführt; dieser Plan legt nur Reihenfolge und Abnahme fest. Hardware-Abnahme ist ein
eigener Meilenstein danach. Spalte „Stand 09.12.“ (Phasen 0–3): „erledigt“ = Nachweis läuft in der CI;
„umgesetzt“/„teilweise“ = Code da, Nachweis oder Kriterium noch nicht vollständig.

## Phase 0 – Gates schließen (vor allem anderen)

| # | Aufgabe | Befund | Nachweis | Wer | Stand 09.12. |
|---|---|---|---|---|---|
| 0.1 | `vmware-input` stabil und unter der Zeitgrenze: Ursache „browser did not open“ klären, Bauzeit des Jobs senken (Bau 45 min) | S-07 | 3 aufeinanderfolgende grüne Läufe auf `main` | Claude | erledigt 08.12. (PR #41 apt-Zeitgrenzen, #42 Klick über den Neubau der Leiste): `vmware-input` auf jedem `main`-Lauf seit 08.12. grün; Rest S-07: andere Jobs vereinzelt rot |
| 0.2 | Ruleset für `main`: Pflicht-Checks (alle Jobs aus `ci.yml`), ≥1 Review, kein Force-Push, CODEOWNERS | S-01 | API zeigt Ruleset | **Inhaber** (aus der Cloud gesperrt) | teilweise (API 10.12.): Branch-Schutz mit Pflicht-Check `CI result`, kein Force-Push; offen: ≥1 Review, CODEOWNERS, Geltung für Admins |
| 0.3 | Sicherheitsdienste in `STRICT_PACKAGES`; Lader-Unit-Tests in die CI | S-08, B-10 | Jobs „Clippy“ und „kernel“ | Claude | erledigt 08.12., PR #41 (Lader-Tests in `ci.sh`, fünf Dienste in `STRICT_PACKAGES`) |
| 0.4 | Doku-Widersprüche beheben (OFFEN-PLAN P3.5, P7.6–7.7; Bedrohungsmodell §2/§3/§6; `enforce.rs:7`) | S-12 | `tools/doku-check.py` + Durchsicht | Claude | teilweise: OFFEN-PLAN P3.5, P7.6–7.7 (PR #40), Bedrohungsmodell §2 (09.12.); offen: §3 („keine offenen Ports“), §6, `enforce.rs:7` |

## Phase 1 – Schlüssel und Vertrauenskette (P0)

| # | Aufgabe | Befund | Nachweis | Wer | Stand 09.12. |
|---|---|---|---|---|---|
| 1.1 | Schlüsselhierarchie: Offline-Root, Unterschlüssel je Rolle (Startabbild, Verity, Manifest, Store), Ablaufdatum; Lader prüft Kette statt Einzelschlüssel (OFFEN-PLAN P3.4) | B-01, B-05 | `startbild-signatur.sh`: Kette, abgelaufener und widerrufener Unterschlüssel werden abgelehnt | Claude (Code), **Inhaber** (Offline-Root erzeugen) | Code erledigt 08.12., PR #43 (`UKS2`/`UKC1`, STARTBILD 21 in QEMU-CI); B-01 offen bis zur Schlüsselzeremonie des Inhabers; Unterschlüssel für Verity/Manifest/Store fehlen |
| 1.2 | Rollback-Floor im TPM-NV-Monotonzähler, UEFI-Variable nur Cache; Rescue mit eigener Untergrenze | B-02, B-03 | `secureboot.py` mit swtpm: Variable gelöscht → Floor bleibt; altes RESCUE.EFI abgelehnt | Claude | erledigt 08.12., PR #43 (TPM-NV-Zähler, `UltarRescueFloor`; `secureboot.sh` mit swtpm in QEMU-CI); Rettungs-Untergrenze nur in der Variable |
| 1.3 | System-Floor an TPM-NV binden; fehlende Floor-Dateien bei bekannter Installation = Fehler | B-04 | `ab-test.sh`: Floor-Dateien gelöscht → Rückspielen abgelehnt | Claude | erledigt 08.12., PR #44 (`ultar.floor=` vom Lader; Nachweis in `secureboot.sh` statt `ab-test.sh`) |
| 1.4 | Widerrufsliste in `ultar-pkg` und Launcher auswerten | B-06 | Unit-Test + `launcher-e2e` mit widerrufenem Schlüssel | Claude | umgesetzt 09.12., PR #45 – nur Linux-Tests (`ultar-pkg` `tests/revoke.rs`, Launcher-Angriffsfall); `launcher-e2e` nicht erweitert |
| 1.5 | TPM: Startoptionen, Slot-Tabelle und Verity-Root mitmessen; Datenträgerschlüssel an PCR sealen | B-09 | `secureboot.py`: Eventlog-Abgleich, geänderte Option → anderer PCR, Unseal scheitert | Claude | teilweise, PR #44: Slot-Eintrag, Verity-Wurzel, Startoptionen in PCR 9 (QEMU-CI); Messfehler mit TPM blockiert den Start (fail-closed, Zweig `offen/produktionsreife`, QEMU TCG 11.12.2026: `tpm_fault` 6/6); Sealing an PCR fehlt |

## Phase 2 – Secure Boot und Release-Kette (P0)

| # | Aufgabe | Befund | Nachweis | Wer | Stand 09.12. |
|---|---|---|---|---|---|
| 2.1 | Authenticode (`sbsign`) für Release-Lader, Release-Kern, RESCUE.EFI und Installationsmedium in `publish-*`; SB-CI-Test mit **Release**-Lader | B-07 | `secureboot.sh` startet Release-Lader mit eigenen PK/KEK/db, unsigniert wird abgelehnt | Claude | Code erledigt 09.12., PR #46 (Release-Lader unter Secure Boot, `secureboot.sh` 45 in QEMU-CI); echte SB-Schlüssel und Einschreiben: Inhaber |
| 2.2 | Veröffentlichungssperre: `publish-release.sh`/`sign-verity.sh` lehnen `PRIVATE`, `LADER=LABOR`, `VERITY=LABOR` ab | B-08 | Skripttest in CI | Claude | erledigt 09.12., PR #46 (`test-release-guard.sh` im Job gate) |
| 2.3 | `release.yml`: Provenance (`actions/attest-build-provenance`), Signatur, SBOM als Asset, ohne `continue-on-error`; Actions per SHA pinnen; Dependabot | S-02, S-11 | Release-Probelauf auf Tag in einem Fork-Zweig; Attestation prüfbar | Claude, **Inhaber** (Dependabot/Tags) | teilweise, PR #46 (Provenance, SBOM-Asset, SHA-Pins) und Dependabot aktiv (PR #47–#52); Tag-Probelauf fehlt |
| 2.4 | Signierkette als Staging-Lauf mit Testschlüssel in der CI | B-12 | Job ruft `test-signd.py`/`ci-release.sh` | Claude | erledigt 09.12., PR #46 (Job `sign-chain-staging` grün) |
| 2.5 | SB-Schlüssel verschlüsselt bzw. auf Smartcard, Anleitung Einschreiben am Gerät | B-11 | Doku `secure-boot.md` | Claude (Doku), **Inhaber** (Schlüssel) | Doku und verschlüsselte Schlüssel erledigt 09.12., PR #46; echte Schlüssel: Inhaber |

## Phase 3 – Kern-Härtung (P0)

| # | Aufgabe | Befund | Nachweis | Wer | Stand 09.12. |
|---|---|---|---|---|---|
| 3.1 | Panic-Stellen auf Syscall-, Netz- und Treiberpfaden durch Fehlerrückgabe ersetzen; Ratchet „unwrap“ senken | K-07 | `ultar-check` Baseline kleiner, `sysfuzz` grün | Claude | umgesetzt 09.12., PR #54 (`unwrap` 43 → 3, `sysfuzz` in QEMU-CI); Kriterium PARTIAL: genl/rtnl (Indizes `syscall.rs`/`ext4.rs` samt ext4-Schreibpfaden 11.12. durchgesehen, Zweig `offen/produktionsreife`) |
| 3.2 | unsafe begründen und klassifizieren, zuerst `proc.rs`, `paging.rs`, `arch.rs`, `gen_xhci.rs`; Ratchet auf 0 | K-05 | `ultar-check` Baseline „unsafe“ = 0 | Claude | teilweise: Kern erledigt 09.12., PR #56 (Baseline `kernel/` 230 → 0, Klassen im Audit); außerhalb des Kerns 228 → 26 (PR #57, HAL-Hüllen, Linux-Tests); offen `ultar-wm` 20 und `llama.rs` 6 (Inhaber-Entscheidung) |
| 3.3 | W^X ohne Ausnahmen (Trampolin, EFI-Runtime), Start ohne NX verweigern | K-04 | `sicherheit` meldet 0 W+X-Seiten; CI prüft das | Claude | erledigt 09.12., PR #53 (`w+x-seiten 0` in QEMU-CI, auch mit KPTI) |
| 3.4 | SMEP/SMAP erzwingen (`-cpu …,+smep,+smap`), zweiter Lauf mit `ultar.kpti=an`; Verletzungstests | K-06 | `schutztest` verlangt „an“ und provoziert Verstöße | Claude | erledigt 09.12., PR #53 (QEMU-CI) |
| 3.5 | Panic: andere Kerne anhalten, Absturzprotokoll dauerhaft (pstore/UEFI-Variable), Neustart-Richtlinie | K-08 | QEMU-Test mit erzwungener Panic, Protokoll nach Neustart lesbar | Claude | erledigt 09.12., PR #53 (`panik-test.sh` 25 in QEMU-CI); Protokoll nicht auf `/data` |
| 3.6 | Stack-Überlauf- und Watchdog-Test einhängen | K-09 | `ci.sh` | Claude | erledigt 09.12., PR #53 (`panik-test.sh`, `stapeltest` in `ci.sh`) |

## Phase 4 – DMA und Treiber (P0/P1)

Stand 09.12.2026: Phasen 4–6 offen. Am Code geprüft: seit `f099985d5` (07.12.) keine Änderung an IOMMU, Brandmauer,
`ultar-sshd`, `ultar-settingsd`, Bus-Regeln, Rechten des Kerns und `reproduzierbar.sh`; `ultar-agentd` nur ein Testfix
(#55). Zu 4.4: beim Begründen der `unsafe`-Stellen (#56) wurden vier vom Gerät gesteuerte Pufferüberläufe behoben
(virtio-net, e1000, ixgbe, NVMe; `TREIBER-STAND.md`), ein Fuzz-Job für Geräte-Eingaben fehlt weiter.

| # | Aufgabe | Befund | Nachweis | Wer |
|---|---|---|---|---|
| 4.1 | Ohne VT-d: Bus-Master-Treiber fail-closed sperren (Ausnahme nur bewusst einstellbar) – **gebaut 10.12.** (echte Hardware gesperrt, VM erlaubt, `\ultar\dma-schutz`; #70, gemergt 10.12.) | K-01 | QEMU ohne `intel-iommu` (`iommu-fehler.sh`, 4 Starts): belegt 10.12. lokal (TCG) und im CI-Artefakt (KVM) | Claude |
| 4.2 | Interrupt Remapping (OFFEN-PLAN 7.18) – **gebaut 10.12.** mit Queued Invalidation (auch Ursache des VT-d-Fehlers am Beelink, PR #68) und Toren für alle Vektoren (#72, gemergt 10.12.) | K-02 | `iommu-fehler.sh` mit `intremap=on`: eigener Eintrag kommt an, leerer blockiert (0x22) – QEMU lokal 10.12. und CI; Start `ir-alt` unter KVM grün seit #82 (QEMU-CI auf `main` 10.12., Lauf 48620962735; OFFEN-PLAN 7.21 erledigt); am Beelink an (7.19) | Claude |
| 4.3 | AMD-Vi (IVRS) oder AMD ausdrücklich als nicht unterstützt kennzeichnen – **gekennzeichnet 10.12.** (#75); **AMD-Vi gebaut 17.12.** (Domäne je Gerät, Befehlspuffer, Ereignisprotokoll, Interrupt-Tabelle je Gerät, fail-closed) | K-01 | QEMU `amd-iommu,intremap=on` (`amd-vi.sh`, `IOMMU=amd pci-griff.sh`, TCG 17.12.); Gerät offen | Claude |
| 4.4 | Fuzzing der Geräte-Eingaben (Deskriptoren, Ringe) für xHCI, NVMe, Netz; Plan für Treiber im Benutzermodus – **gebaut 10.12.** (Crate `ultar-ringe`: virtio used ring, NVMe-Abschluss, xHCI-Ereignis, e1000/ixgbe-Empfang geprüft und im Kern genutzt; ADR `architecture/adr-treiber-benutzermodus.md`; #75) | K-03 | Host-Tests + Zufalls-Fuzz (20 Mio. Eingaben je Prüfung) in `ci.sh`, im Kern-Job auf `main` 10.12. grün, nicht abdeckungsgeführt (6.1); QEMU `netz-e2e.sh`, `vmware-like.sh` lokal 10.12.; Umzug in den Benutzermodus nicht gebaut | Claude |
| 4.5 | Quarantäne begrenzen, Fehlersturm je Zeit – **gebaut 10.12.** (4096 Seiten, 32 Fehler/s je Gerät, 256 Ereignisse/s gesamt, 256 gezählte IDs) | K-12 | `iommu-fehler.sh` `iommu grenze` (QEMU, 10.12. lokal und im CI-Artefakt); Sturm und Flut nur Host-Test | Claude |

## Phase 5 – System-, Netz- und KI-Sicherheit (P1)

Stand 10.12.2026: alle Punkte **umgesetzt** im Zweig `claude/project-thread-xyrk2o` (Entscheidungen ohne Rückfrage nach
Anweisung des Inhabers, „beste Sicherheit, dann Leistung“; Begründung im jeweiligen Fachdokument). Belegt sind Host-Tests
(Linux, 10.12.); die QEMU-Nachweise laufen mit der CI des PR – bis dahin bleibt jede Zeile „umgesetzt“, nicht „erledigt“.

| # | Aufgabe | Befund | Nachweis | Wer | Stand 10.12. |
|---|---|---|---|---|---|
| 5.1 | Entwicklerzugang: Server standardmäßig aus, Sitzung ohne volle Rechte, Ordnerbesitz festschreiben, Timeout | S-03 | `ssh-e2e.sh` prüft uid/Rechte und Voreinstellung | Claude | umgesetzt: Sitzungen als uid 851 ohne Kern-Rechte, Dienst nur `Rights::DEVELOPER` (0x308), Port nur für uid 0 (`offen … nutzer 0`), ein Ordnerbesitzer (850, 0700), Fristen 30 s/15 min, `ultar.entwickler=1` gestrichen, kein Abbild schaltet ein (`integration/ssh.md`); `ssh-e2e.sh` erweitert, 10.12. lokal unter QEMU (TCG) `SSH: ALLES OK` nach `/tmp`-Fix im Kern (`/tmp` immer 1777, #97), in der CI `SSH: ALLES OK` (CI-Lauf 48799485919, `main` 8d7b36cb, 11.12.2026); Rest: Vor-Anmelde-Teil noch mit 0x308 |
| 5.2 | settingsd/busd verweigern `system.agentd` Schreiben auf `assistant.*` | S-04 | Busd-Policy-Test + agentd-Test | Claude | umgesetzt: `ultar-settingsd` `Caller::may_write` – der Helfer ändert nie Panel `assistant`, `assistant.*` und keine Einstellung je App/Gerät, auch nicht als Verwalter; Busd-Test „kein Settings-Verwalter“ (Linux 10.12.) |
| 5.3 | Verbund-Anfragen als „von außen“, Sperrzustand vom Gerät, Herkunft ins Audit | S-05 | `tests/injection.rs` Fall Verbund | Claude | umgesetzt: Herkunft `mesh` = von außen ab dem ersten Schritt; Sperrzustand nur vom Sperrbildschirm (`lock.state`), unbekannt zählt für Verbund/Sprache als gesperrt; Herkunft, `locked`, `outside` im Audit (`integration/ultar-agentd.md`; Linux 10.12.) |
| 5.4 | Audit: Bestätigung erst nach geschriebenem Kettenglied; QEMU-Test agentd + logd; Kettenkopf extern sichern | S-06 | QEMU-Test, `ulog verify` | Claude | umgesetzt: logd bestätigt erst nach Verkettung + fsync (`--confirm`, nur Helfer-Sockel); `ulog head`/`ulog verify --anchor`; Test mit echtem logd (Linux 10.12.), `dienstetest` Schritt `confirmed_log` grün lokal QEMU/TCG gegen `main` 9bf8be2a, 11.12.2026; im CI-Lauf hielt der Kern-Job vorher an `DIENSTE` (busd-Budget von 1024 Deskriptoren durch die Sockel aus #96, behoben in aefad741) – CI-Beleg mit dem nächsten main-Lauf; Rest: Transport des Ankers nach außen von Hand |
| 5.5 | Rücknahme für Aktionen der Stufe „Changes“; Abläufe als „von außen“ | S-13 | agentd-Tests | Claude | umgesetzt: `agent.undo` (nur Shell/Settings) für Änderungen mit bekanntem Gegenteil, 30 min im Speicher, nur wenn der Zustand unverändert ist; Abläufe laufen als „von außen“ (`tests/undo.rs`, Linux 10.12.); Rest: Knopf „Rückgängig“ in der Oberfläche |
| 5.6 | root-Dienste abbauen und Filterprofile (S1/S4) für Dienste mit Netzkontakt | S-09 | Test „nur begründete uid-0-Prozesse“ in CI | Claude | umgesetzt: `updated` als 841, `verbund` als 852; root nur `ident`, `firstboot` (begründet); Filter für jeden Netzdienst, neue Profile `time`, `mount` (`ROADMAP-SECURITY.md` „Stand 7.2“); Host-Test `shipped_services.rs`, `INIT: ALLES OK` (CI-Lauf 48799485919, `main` 8d7b36cb, 11.12.2026); `dienste-e2e` (root nur `dienstetest`/`ultar-init`) grün lokal QEMU/TCG gegen `main` 9bf8be2a, 11.12.2026; im CI-Lauf hielt der Kern-Job vorher an `DIENSTE` (busd-Budget von 1024 Deskriptoren durch die Sockel aus #96, behoben in aefad741) – CI-Beleg mit dem nächsten main-Lauf |
| 5.7 | Firewall: Unit-Tests, `angriff-test.sh` in CI, Port 47810 nur bei `mesh.enabled`, ausgehende Regeln | S-10 | CI | Claude | umgesetzt: Regeln als Kiste `drivers/kernel/firewall` (20 Host-Tests in `ci.sh`), `offen 47810 nutzer 833` (nur offen, solange der Verbund lauscht), ausgehende Sperren `sperre …`, Loopback-Rahmen von der Karte verworfen, `angriff-test.sh` in `ci.sh` (`integration/kernel-isolation.md`); `ANGRIFF: ALLES OK`, `NETZ: ALLES OK` mit ausgehenden Sperren (CI-Lauf 48799485919, `main` 8d7b36cb, 11.12.2026) |

## Phase 6 – Verifikation und Release-Reife (P1)

Stand 10.12.2026: alle Punkte **umgesetzt** im selben Zweig wie Phase 5, gemergt (#94). Belegt im CI-Lauf 48655252339 auf `main` e65fb01f, 10.12.2026: Job `fuzz` grün, `reproducible-image` a↔b 225 Einträge gleich (a↔c Kern/Lader gleich), `RECHTETEST-INIT: ALLES OK`.

| # | Aufgabe | Befund | Nachweis | Wer | Stand 10.12. |
|---|---|---|---|---|---|
| 6.1 | Abdeckungsgesteuertes Fuzzing: `cargo-fuzz` für Parser (ext4, FAT, Pakete, Netz), sysfuzz mit Rechten | K-10 | Fuzz-Job mit Korpus | Claude | umgesetzt: `tools/fuzz` (8 Ziele: Kern-ext4, exFAT, NTFS, LVM, Lader, Verity, Pakete, Netzprotokolle), Job `fuzz` mit Korpus-Cache und Artefakt; 7 Parser-Fehler behoben (ext4 ×3, NTFS ×2, LVM, Verity); `sysfuzz` zusätzlich als root mit Rechten (`integration/ci.md`); Job `fuzz` grün (CI-Lauf 48655252339 auf `main` e65fb01f, 10.12.2026); Rest: FAT32 des Kerns nicht host-baubar |
| 6.2 | Reproduzierbarkeit auf Systemabbild und zweiten Builder ausdehnen | S-14 | Job `reproducible` vergleicht Abbild | Claude | umgesetzt: Jobs `reproducible-image` (zwei getrennte Runner, dazu Kern/Lader auf 22.04) und `reproducible-image-compare`; `make-vmware.sh` ohne Abhängigkeit vom Baurechner (`integration/release.md`); lokal 223/223 gleich mit Platzhalter-Programmen; voller Lauf grün: a↔b 225 Einträge gleich, a↔c (22.04) Kern und Lader gleich (CI-Lauf 48655252339 auf `main` e65fb01f, 10.12.2026) |
| 6.3 | Init mit minimalem Rechtesatz | K-11 | Test | Claude | umgesetzt: PID 1 startet mit `Rights::INIT` (alle außer `load_driver`), Test `init_rights.rs` (Linux 10.12.), `RECHTETEST-INIT: ALLES OK` in QEMU (CI-Lauf 48655252339 auf `main` e65fb01f, 10.12.2026); mehr lässt sich nicht streichen, solange Init die Rechte aller Dienste weitergibt |

## Phase 7 – Freigabe

1. Alle Zeilen in `PRE-PRODUCTION-READINESS.md` außer „Hardware“ auf `PASS` oder als Restrisiko mit Datum in
   `SECURITY-THREAT-MODEL.md` akzeptiert.
2. Eine zweite, unabhängige read-only Prüfung bestätigt die Zeilen.
3. Freigabe durch den Inhaber; danach Meilenstein HARDWARE-VALIDATION.
