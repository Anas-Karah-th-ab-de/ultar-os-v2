# Sicherheitsaudit SA-1 – Behebungsplan

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 13.12.2026 · geprüft gegen `main` aa9ca905, Umsetzung SA-2 gegen Zweig `claude/project-thread-5tco68` · Art: Plan · Gilt: ja – Freigabe des Inhabers 13.12.2026 13:39 UTC; Stand je Schritt in Abschnitt 0 und `docs/OFFEN-PLAN.md` 7.23, B32

Regel des Auftrags: **Kein produktiver Code wird vor der Freigabe geändert.** Dieser Plan schlägt vor; jeder Schritt nennt Befund,
Änderung, Regressionstest und Abnahme. „Inhaber“ = nur der Inhaber kann es tun (Konto, Schlüssel, Gerät).

## 0. Umsetzung SA-2 (13.12.2026)

| Nr | Stand | Beleg |
|---|---|---|
| R-04 | **erledigt im Zweig**: ASLR (PIE, Lader, Stapel, mmap, Heap) und KASLR (`kaslr.rs`) | T2-03, T2-04; `docs/integration/kernel-aslr.md` |
| R-16 | **erledigt**: `aslrtest` und `kaslr an (` als Tor in `tools/kern-test/ci.sh` | T2-05 |
| R-08 | **teilweise**: Kennungsfenster (`set_id`, `kill_any`, `chown` nur App-/Job-Kennungen) statt Launcher-Teilung; `file_admin`-Lesen bleibt | T3-01, T3-02 |
| R-11 | **berichtigt**: Lizenzen prüft `lieferkette.py` (CI und lokal); crypto-bigint 0.5.5 nicht gebaut | G-03 |
| R-15 | **erledigt als Produktions-Tor**: `freigabe.sh tore` lehnt eine Wurzel ab, die ein Online-Schlüssel ist – heute rot, bis R-03 | – |
| R-18 | **entschieden, nicht umgesetzt**: Retpoline kostet auf eIBRS-Geräten Leistung ohne Schutzgewinn; Schutz über eIBRS + `BHI_DIS_S`/IBRS/IBPB besteht | V-13 |
| R-19 | **entfällt vorerst**: kein TUN im Ultar-Kern, VPN dort nicht verfügbar; Kill-Switch gehört zur Einführung von TUN | V-16 |
| R-22 | **Werkzeug erledigt**: `freigabe.sh` (Tore, Liste, Zwei-Personen-Freigabe, offline) und `freigabe-signer.sh`; mit echten Schlüsseln nicht gelaufen | `test-freigabe.sh` 9/9 |
| R-09 | **teilweise**: Lauscher läuft mit Kennungsfenster 850–851 (`set_id`/`kill_any`/`chown` nur dorthin); uid 0 und `file_admin` bleiben, weil die Fernsteuerung die root-Oberfläche braucht | `ssh-e2e.sh` 13.12.: `SSH: ALLES OK` mit `Kennungsfenster 850-851` |
| R-03, R-05, R-12, R-13, R-21 | **offen**: Inhaber (Offline-Wurzel, Secure Boot am Gerät, externe Prüfung) bzw. große Arbeiten (Sealing, Benutzermodus-Treiber) | – |

## 1. Reihenfolge

| Nr | Befund | Schritt | Wer | Aufwand (grob) | Abnahme |
|---|---|---|---|---|---|
| R-01 | V-03 (nur Entwicklung) | Pflicht-Review (≥1, nicht Autor), `enforce_admins` an, signierte Commits, CODEOWNERS für `.github/`, `tools/release/`, `kernel/`, `system/core/ultar-secure/`, `rootfs/etc/ultar/` | Inhaber | 30 min | API `branches/main/protection` zeigt alles an |
| R-02 | V-17 (nur Entwicklung) | Umgebung `ultar-release`: Pflicht-Prüfer, nur `main`, Wartezeit; Bildschirmfoto als Beleg | Inhaber | 15 min | Foto + ein Lieferlauf wartet auf Freigabe |
| R-03 | V-02 | Offline-Wurzel (Schlüsselzeremonie B-01), Unterschlüssel online; `boot-root.ed25519` ≠ jeder Online-Schlüssel; Rotationsdokument | Inhaber + Sitzung | 1 Tag | CI-Prüfung R-15 grün; STARTBILD mit neuer Wurzel |
| R-04 | V-01 | ASLR im Kern: zufällige PIE-Basis, mmap-Basis, Stapelende, `brk`-Beginn je `execve` (≥28 Bit); Wine/ET_EXEC-Ausnahmen; dann KASLR im Lader | Sitzung | 2–4 Tage | Tor `ASLR: ALLES OK` (R-16) + alle bestehenden Kern-Tore grün |
| R-05 | V-04 | `sb.sh keys` + `sb.sh enrol` am Beelink, BIOS-Passwort, Secure Boot an | Inhaber | 1 h | Prüfauftrag P-01 bestanden |
| R-06 | V-09 (nur Entwicklung) | Sicherheitstore unabhängig: `ci.sh` sammelt Fehler statt abzubrechen (rot am Ende) oder eigener Job je Gruppe; Plattenplatz im Test-Job; Merge nur mit grünem Vollauf | Sitzung | 1 Tag | Nachtlauf zeigt jedes Tor einzeln |
| R-07 | Auftrag §4B | (Liste gebaut 24.12.2026: `tools/ci/unsafe_liste.py`, 980 Stellen; es fehlt die Durchsicht) Liste aller 548 `unsafe` in Kern/Lader mit Risikoklasse (MMIO, DMA, Seitentabellen, Benutzerspeicher, Asm, FFI) und Durchsicht durch eine zweite Person | Sitzung + Prüfer | 3–5 Tage | Tabelle im Fachdokument `kernel-isolation.md`, jede Zeile mit Prüfer |
| R-08 | V-06 | Launcher teilen: Start-Helfer mit `set_id` nur auf App-uid-Bereich; `file_admin` ersetzen; uid-0-Prüfungen im Kern (Roh-ICMP, `/proc/ultar/ident`) in Rechte umwandeln | Sitzung | 3 Tage | `shipped_services.rs` Höchstliste; RECHTETEST erweitert |
| R-09 | V-15 | SSH-Lauscher ohne Rechte, Rechte nur im Sitzungsstarter | Sitzung | 1–2 Tage | SSH-Tor: „listener 00000“ |
| R-10 | V-10 | llama.cpp per Commit + SHA-256; `wpa_supplicant` aus Quelle bauen; `permissions: contents: read` in `llama-arm64.yml`; Dependabot-Warnungen + Code-Scanning (Inhaber) | Sitzung + Inhaber | 1 Tag | Workflow-Prüfung R-14 |
| R-11 | V-11 | `licenses` in CI (`cargo deny check … licenses`), `deny.toml` Lizenzliste ergänzen; RUSTSEC-2026-0387 begründen oder `p256`-Pfad aktualisieren; `cargo audit` als zweiter Prüfer | Sitzung | ½ Tag | CI-Job grün mit `licenses` |
| R-12 | V-05 | Sealing des LUKS-Schlüssels an PCR 7+9 (+ PIN); Attestierung über `ultar-ident` | Sitzung | 1–2 Wochen | swtpm-Tor: geänderter Kern → kein Entsiegeln |
| R-13 | V-07 | ADR Treiber im Benutzermodus umsetzen, zuerst USB und Netz | Sitzung | Wochen | Treiberfehler im Benutzermodus beendet nur den Treiberprozess (Fehlerinjektion) |
| R-14 | V-10 | Workflow-Prüfung in CI: jede Action per SHA, jeder Workflow mit `permissions`, kein `git clone` ohne Pin | Sitzung | ½ Tag | eigener Schritt in „Format and repository rules“ |
| R-15 | V-02 | CI-Prüfung: Wurzel ≠ Online-Schlüssel | Sitzung | 1 h | Schritt rot bei Gleichheit |
| R-16 | V-01 | `aslrprobe` ins Testabbild + Tor | Sitzung | 1 h | rot heute (erwartet), grün nach R-04 |
| R-17 | V-12 | Entschieden 13.12.2026: A30 ist Altbestand und wird komplett überholt; die Neufassung braucht aktuellen Kern und Verified Boot mit eigenem Schlüssel (G-H8) | Inhaber | – | Neufassung erfüllt G-H8 |
| R-18 | V-13 | Retpoline-Option und BHI-Schleife (OFFEN-PLAN 7.16) | Sitzung | 2 Tage | Kern meldet am Gerät `spectre-v2-kern geschuetzt` |
| R-19 | V-16 | VPN-Kill-Switch (Brandmauer sperrt ausgehend außer Tunnel, solange VPN gewünscht) + DNS-Lecktest | Sitzung | 1–2 Tage | Kern-Tor: Tunnel weg → keine Pakete außer zum VPN-Server |
| R-20 | V-14 | Doku berichtigen (OFFEN-PLAN 7.2, Köpfe der Schlüsseldateien, READINESS neu bewerten) | Sitzung | ½ Tag | `doku-check.py` + Durchsicht |
| R-22 | ohne GitHub | Produktions-Weg für Bau und Signatur: abgeschotteter Bau-Rechner, `build-release.sh` reproduzierbar, alle Tore CI-S01–CI-S15 vor der Signatur, Unterschlüssel in HSM/Token, Zwei-Personen-Freigabe; GitHub nur Entwicklung | Inhaber + Sitzung | 2–3 Tage | Probelauf mit Protokoll und SHA, Signatur ohne Netz |
| R-21 | alle | Unabhängige externe Prüfung (Pentest + Code-Review Kern/Lader/Update) | Inhaber | extern | Bericht eines Dritten (E6) |

## 2. Minimale reproduzierbare Tests der bestätigten Befunde

| Befund | Test (heute ausführbar) | Heutiges Ergebnis |
|---|---|---|
| V-01 | `aslrprobe.c` (Projektordner `sicherheitsaudit/belege/`), Ablauf in `SECURITY-TEST-RESULTS.md` T2-02 | Adressen identisch |
| V-02 | `diff <(grep -v '^#' system/core/ultar-secure/keys/boot-root.ed25519) tools/release/keys/update.ed25519` | gleich |
| V-03 | `gh api repos/Anas-Karah-th-ab-de/ultar-os-v2/branches/main/protection --jq '.enforce_admins.enabled, .required_pull_request_reviews'` | `false`, `null` |
| V-09 | `gh api …/actions/runs/49056875280/jobs` | Kern-Job `failure` nach FILTERTEST |
| V-10 | `grep -n 'git clone' .github/workflows/llama-arm64.yml` | ohne Pin |
| V-11 | `cargo deny --locked check licenses`; `cargo audit` | FAILED; 3 Meldungen |

## 3. Was nicht geändert wurde

SA-1 hat **keinen** produktiven Code, keine Schlüssel, keine Brandmauer-Regeln, keine Workflows und keine Release-Artefakte geändert.
Geändert wurden nur Dokumente (dieser Ordner, Index in `docs/README.md`, `docs/OFFEN-PLAN.md`, `docs/STAND.md`).

## 4. Prüfaufträge für Geräte (für den Prüf-Agenten des Inhabers, Form wie `HARDWARE-TESTANLEITUNG.md`)

Jeder Auftrag: Commit-SHA des Abbilds notieren, Befehl, erwartete Ausgabe, tatsächliche Ausgabe wörtlich, Foto bei Firmware-Menüs.
Ohne Ausgabe gilt ein Punkt als **nicht geprüft**, nie als bestanden.

| Nr | Prüfung (Beelink GTi15, Plattform A) | Befehl / Weg | Erwartet |
|---|---|---|---|
| P-01 | Secure Boot erzwingt eigene Schlüssel | nach R-05: unsigniertes `\EFI\BOOT\BOOTX64.EFI` (z. B. UEFI-Shell) vom Stick starten | Firmware verweigert; Ultar-Medium der Lieferung startet |
| P-02 | Secure Boot-Zustand | Firmware-Menü (Foto): Secure Boot „Enabled“, Modus „User“, Schlüssel nicht „Default/Microsoft“; Ultar zeigt den Zustand heute nicht in `/proc/ultar/` (R-12 sollte ihn ergänzen) | eigener PK eingeschrieben, an |
| P-03 | TPM 2.0 in Hardware, PCR 9 | Meldungen des Laders beim Start (serielle/Bildschirm-Ausgabe, Foto) | Messung ohne Fehler, Untergrenze im TPM-NV (nicht „nur in der UEFI-Variable“) |
| P-04 | VT-d und Interrupt Remapping aktiv | `cat /proc/ultar/iommu`, `cat /proc/ultar/sicherheit` | `dma-schutz (vt-d)` an, `unterbrechungs-umleitung` an, `verirrte unterbrechungen 0` |
| P-05 | Spekulationsschutz der echten CPU | `cat /proc/ultar/sicherheit` (Zeile `prozessor`) | `spectre-v2-kern` nicht UNGESCHUETZT |
| P-06 | Keine offenen Ports | von einem zweiten Rechner: `nmap -p- -Pn <ip>` und `ping <ip>` | 0 offen, keine Antwort |
| P-07 | Downgrade am Gerät | älteres signiertes Bündel per Stick anbieten | `DowngradeRefused` bzw. `RollbackRefused` |
| P-08 | ASLR (nach R-04) | `aslrprobe` dreimal | Adressen verschieden |
