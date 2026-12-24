# Sicherheitsaudit SA-1 – Anforderungen an die Sicherheits-Regressionstests der CI

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 13.12.2026 · geprüft gegen `main` aa9ca905 · Art: Plan · Gilt: ja – Umsetzung nach Freigabe (`docs/OFFEN-PLAN.md` 7.23)

Ziel: Eine einmal behobene Sicherheitslücke darf nach keiner Änderung unbemerkt zurückkehren. **Ein grüner Build ist kein
Sicherheitszertifikat**; er belegt nur die Tore, die tatsächlich gelaufen sind.

## 1. Ist-Zustand (geprüft 13.12.2026)

| Gruppe | Tor heute | Läuft in GitHub Actions? | Letzter grüner Beleg auf `main` |
|---|---|---|---|
| Kern-Speicher | `schutztest`, `w+x-seiten 0`, SMEP/SMAP, KPTI-Lauf, `stapeltest`, PANIK-TEST | ja, Job „Ultar kernel in QEMU“ (`tools/kern-test/ci.sh`) | `3fb596b6`, Lauf 48999375802 |
| Rechtetrennung | RECHTETEST, RECHTETEST-INIT, ZELLTEST, INIT, DIENSTE, `shipped_services.rs` | ja (Kern-Job, Test-Job) | `3fb596b6`; Test-Job im Nachtlauf an voller Platte gescheitert |
| Syscall-Filter | FILTERTEST, `ultar-sysfilter` (9), SYSFUZZ | ja | `3fb596b6` (SYSFUZZ), aa9ca905 lokal (FILTERTEST) |
| Brandmauer | `firewall` (20), ANGRIFF (12), NETZ, ZELL-NETZ | ja | `3fb596b6`; ANGRIFF lokal aa9ca905 |
| Secure Boot | SECUREBOOT (52), STARTBILD (21), Signierkette (Staging) | ja | `3fb596b6`; lokal aa9ca905 |
| Update-Signaturen | `ultar-update`-Tests (u. a. `verify_failures`, `r3_*`) | ja (Test-Job) | lokal aa9ca905 (656 Host-Tests) |
| Rollback | AB-TEST (53), Untergrenze in SECUREBOOT, `ultar-loader` (55) | ja | `3fb596b6` |
| TPM | SECUREBOOT `tpm`/`tpm_fault` (swtpm) | ja | `3fb596b6`; lokal aa9ca905 |
| DMA/IOMMU | IOMMU-FEHLER, `iommu` (69), `ringe` (9) + Ring-Fuzz | ja | `3fb596b6`; lokal aa9ca905 |
| IPC | Busd-Tests, BUS SELFCHECK, `busck` | ja | lokal aa9ca905 |
| Diensterechte | INIT, DIENSTE, SSH | ja | `3fb596b6` |
| Dateisystemrechte | RECHTETEST-EXT4, ZELLTEST-EXT4, ZELL-BIND | ja | `3fb596b6` |
| Parser-Fuzzing | cargo-fuzz 8 Ziele × 300 s | ja (Job „Fuzzing“) | `80f4e64c` |
| Abhängigkeiten | `cargo deny` advisories/bans/sources | ja; **ohne `licenses`** | `80f4e64c` |
| ASLR | – | **nein** | – (V-01) |
| Branch-Schutz | – | **nein** | – (V-03) |
| Wurzel offline | – | **nein** | – (V-02) |
| Workflow-Regeln | Actions-Pins nur per Dependabot gepflegt | **nicht geprüft** | – (V-10) |

**Strukturelle Mängel (V-09):** (1) – seit SA-7 (14.12.2026, Zweig `fix/sa7-rest`) behoben (Nachbesserung 15.12.: auch die direkt aufgerufenen Tor-Skripte und die Protokollsuche der FAIL-Zeilen, die im ersten Stand noch abbrachen): `ci.sh` läuft nach einem roten Tor weiter und endet rot; davor: `ci.sh` hält am ersten roten Tor an – im Nachtlauf 49056875280 liefen deshalb ~40 Tore nicht.
(2) Doku-Änderungen erzeugen ein grünes „CI result“ mit übersprungenen Sicherheitsjobs. (3) Merges vor Ende oder mit roter CI sind
möglich (V-03). (4) Der Test-Job scheitert an Plattenplatz. (5) Kein Hardware-Runner: nichts davon belegt das Gerät.

## 2. Pflicht-Tore (vor jedem Merge nach `main`, Code-Änderung)

| Nr | Tor | Muss scheitern, wenn … | Quelle |
|---|---|---|---|
| CI-S01 | Kern-Speicherschutz (`schutztest`, W+X, SMEP/SMAP, KPTI-Lauf, Stapel, PANIK-TEST) | eine W+X-Seite existiert, ein Verstoß nicht gefangen wird | vorhanden |
| CI-S02 | **ASLR** (`aslrprobe`, 2 Starts × 3 Prozesse) | zwei Prozesse dieselbe Code-, Stapel- oder mmap-Adresse haben | neu (R-16) |
| CI-S03 | Rechte und uids (RECHTETEST, INIT, DIENSTE, `shipped_services.rs` mit **Höchstliste der Rechte je Dienst**) | ein Dienst mehr Rechte bekommt als in der Liste | erweitern (R-08) |
| CI-S04 | Syscall-Filter + SYSFUZZ | eine verbotene Nummer nicht EPERM ergibt; Kernstopp | vorhanden |
| CI-S05 | Brandmauer (ANGRIFF, NETZ, ZELL-NETZ) | ein Port ohne Regel antwortet | vorhanden |
| CI-S06 | Secure Boot + Startkette (SECUREBOOT, STARTBILD) | ein unsignierter/fremder Lader oder Kern startet | vorhanden |
| CI-S07 | Update-Signatur und Rollback (Host-Tests `ultar-update`, AB-TEST) | ein unsigniertes, abgelaufenes, älteres oder fremdes Bündel angenommen wird | vorhanden |
| CI-S08 | TPM (swtpm: Messung, fail-closed, NV-Untergrenze; später Sealing) | eine Messung fehlt oder ein Messfehler nicht blockiert | vorhanden; Sealing neu (R-12) |
| CI-S09 | IOMMU/DMA (IOMMU-FEHLER, Ring-Fuzz) | DMA außerhalb der Domäne gelingt | vorhanden |
| CI-S10 | IPC (Bus-Policy Default-Deny) | eine nicht gelistete Methode erreichbar ist | vorhanden |
| CI-S11 | SSH/Fernzugang (SSH) | Sitzung Rechte hat, Port ohne Schalter offen ist, Lauscher Rechte hat (nach R-09) | erweitern |
| CI-S12 | Dateisystemrechte (RECHTETEST-EXT4, ZELL-BIND) | Modus/Besitz falsch ankommt | vorhanden |
| CI-S13 | Abhängigkeiten **inkl. Lizenzen** + `cargo audit` | neue Meldung ohne begründeten Eintrag | erweitern (R-11) |
| CI-S14 | Workflow-Regeln (SHA-Pins, `permissions`, kein ungepinnter `git clone`) | eine Regel verletzt ist | neu (R-14) |
| CI-S15 | Schlüsselregel (Wurzel ≠ Online-Schlüssel) | gleich | neu (R-15) |
| CI-S16 | Branch-Schutz (wöchentlich, API) | Review/`enforce_admins` aus | neu (R-01) |

## 3. Ausführungsregeln

1. Jedes Tor läuft **unabhängig**; ein rotes Tor stoppt die anderen nicht; der Job ist rot, wenn eines rot ist.
2. Jede Code-Änderung an `kernel/`, `drivers/`, `system/`, `rootfs/etc/`, `tools/release/`, `.github/` startet alle Tore der Tabelle.
3. Der Nachtlauf startet alle Tore; ein roter Nachtlauf erzeugt ein Issue (Workflow mit `issues: write`) statt still zu bleiben.
4. Merge nur mit grünem Lauf **auf dem Merge-Stand** (Branch-Schutz `strict: true`, `enforce_admins` an).
5. Protokolle als Artefakt mit Commit-SHA im Namen, 90 Tage aufbewahren.
6. Zusätzlich vor einer Veröffentlichung: Hardware-Prüfaufträge P-01 bis P-08 (`SECURITY-REMEDIATION-PLAN.md` §4) mit Gerätebericht.
