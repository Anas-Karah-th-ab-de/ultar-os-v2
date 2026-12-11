# Sicherheitsprüfung Ultar OS (read-only)

Stand: 10.12.2026 · geprüfter Commit `f099985d5` (`main`), Nachträge gegen `a74941cb0`, (K-01, K-12, S-01) `cdedb26a` und (K-02) `6d08ca95c`, Phasen 5/6 gegen Zweig `claude/project-thread-xyrk2o` · ersetzt `SECURITY-REVIEW.md` vom 03.12.2026

Diese Prüfung bewertet, was **nachgewiesen** ist, nicht was nur gebaut ist. Die Reifegrade stehen in
`PRE-PRODUCTION-READINESS.md`, die Aufgaben in `PRE-PRODUCTION-REMEDIATION-PLAN.md`. **Nachträge vom 09.12.2026** stehen
in der Zeile des Befunds; Beleg „QEMU-CI“ dort = CI-Lauf 48379537197 auf `main` `a74941cb0` (alle zehn Jobs grün).
Die Schweregrade bleiben stehen; ein Befund gilt erst als geschlossen, wenn der Nachtrag es sagt.

## Rahmen

- Prüfart: Code und Skripte gelesen, gezählt, CI-Läufe über die GitHub-API gelesen; kein Code geändert.
- Lokal ausgeführt (Linux, kein Gerät): Lader-Unit-Tests 23/23 (mit und ohne `labor`), `cargo test -p ultar-agentd`
  104 bestanden, `cargo test -p ultar-logd` 100 bestanden, Clippy `-D warnings` für `ultar-agentd` und `ultar-sshd` ohne Befund.
- Belegstufen: **QEMU-CI** = in `.github/workflows/ci.yml` bzw. `tools/kern-test/ci.sh` eingehängt und auf GitHub
  (QEMU mit KVM, OVMF, swtpm) grün. **Unit** = Host-Test. **Code** = nur gelesen. **Hardware** = an keinem Punkt
  nachgewiesen; Hardwaretests gelten in diesem Dokument nie als bestanden.
- CI auf `main` nach den Merges vom 07.12.: `797b04cfc` – `vmware-input` **fehlgeschlagen** („browser did not open“);
  `f099985d5` – `vmware-input` nach 90 min **abgebrochen** (Zeitgrenze, Variante ps2 nicht fertig). Alle anderen
  acht Jobs grün. `main` ist damit **nicht vollständig grün** (Befund S-07).

## Schweregrade

| Grad | Bedeutung |
|---|---|
| kritisch | Ein einzelner Angriff kompromittiert alle Geräte oder die ganze Vertrauenskette |
| hoch | Umgeht eine zentrale Schutzgrenze auf einem Gerät oder hebelt ein Freigabe-Gate aus |
| mittel | Schwächt eine Schutzgrenze oder ist nur unter Zusatzbedingungen ausnutzbar |
| niedrig | Lücke im Nachweis, in der Hygiene oder in der Doku |

## Befunde

### Kritisch

| ID | Bereich | Befund | Beleg |
|---|---|---|---|
| B-01 | Schlüssel | Update-Schlüssel liegt **online** auf dem VPS (`/var/lib/ultar-sign/update/update.secret`) und signiert Manifeste, `verity.conf`, Slot-Kerne und RESCUE.EFI. Übernahme des VPS = gültige Start- und Systemabbilder für alle Geräte. Widerspricht ADR „Hauptschlüssel offline“. **Nachtrag 09.12.2026 (PR #43, Plan 1.1):** Startabbilder über Wurzel → Unterschlüssel (`UKS2`/`UKC1`, Rollen, Versionsbereich, eingebaute Widerrufsliste; STARTBILD 21 in QEMU-CI). **Offen**, weil die Wurzel `boot-root.ed25519` noch der Online-Update-Schlüssel ist – geschlossen erst mit der Schlüsselzeremonie des Inhabers (`integration/release.md`). | `docs/integration/release.md:33–48`, `tools/release/sign-verity.sh:30`, `publish-update.sh:20`, OFFEN-PLAN P3.4 |

### Hoch

| ID | Bereich | Befund | Beleg |
|---|---|---|---|
| B-02 | Anti-Rollback | Kern-Floor `UltarKernelFloor` ist eine normale NV\|BS-Variable; fehlt sie, gilt 0. Löschen des Variablenspeichers oder ein anderes Boot-Programm setzt den Floor zurück. Kein TPM-NV-Zähler. **Nachtrag 09.12.2026 (PR #43, Plan 1.2):** geschlossen in QEMU – TPM-2.0-NV-Zähler als Anker, es gilt das Höhere aus Variable und TPM, eine gelöschte Hälfte wird wiederhergestellt (`secureboot.sh` mit swtpm, QEMU-CI 09.12.). Grenze: beide Hälften gelöscht senkt den Floor; Hardware-TPM nicht geprüft. | `kernel/ultar-loader/src/floor.rs` (`interpret`), `docs/integration/boot-ab.md:201–211` |
| B-03 | Anti-Rollback | RESCUE.EFI wird signatur-, aber nicht versionsgeprüft: ein älteres, echt signiertes RESCUE.EFI auf `ULTAR-EFI` plus unstartbare Slots startet einen alten Kern. **Nachtrag 09.12.2026 (PR #43, Plan 1.2):** geschlossen in QEMU – `UltarRescueFloor`, älteres signiertes `RESCUE.EFI` abgelehnt (`secureboot.sh`, QEMU-CI). Rest: Untergrenze nur in der Variable, nicht im TPM. | Lader `main.rs` (`rescue`), `boot-ab.md:207` |
| B-05 | Schlüssel | Lader-Schlüssel fest eingebaut, Lader wird vom Updater nicht ersetzt, kein dbx-Update: ein kompromittierter Schlüssel lässt sich auf Geräten nicht widerrufen. **Nachtrag 09.12.2026 (PR #43):** teilweise – Unterschlüssel und eingebaute Widerrufsliste `boot-revoked.keyids`; Wurzeln und Liste ändern sich weiter nur mit neuem Lader, kein dbx-Update. | `ultar-verity/src/kernsig.rs` (`builtin`), `boot-ab.md:192–195` |
| B-07 | Secure Boot | Release-Kette ohne Authenticode: Lader, Release-Kern, RESCUE.EFI und Installationsmedium sind nicht `sbsign`-signiert; das Medium startet den Kern direkt als `BOOTX64.EFI`. Der SB-CI-Test fährt nur den **Laborlader**. Ohne SB kann root den Lader ersetzen. **Nachtrag 09.12.2026 (PR #46, Plan 2.1):** Release-Kette setzt Authenticode vor den Startabbild-Anhang (Kern, Release-Lader, `RESCUE.EFI`, Medium); `secureboot.sh` startet den Release-Lader unter Secure Boot, unsigniert/fremder db abgelehnt (45 Prüfungen, QEMU-CI). Offen: echte SB-Schlüssel, db auf dem Release-Server, Einschreiben am Gerät (Inhaber). | `docs/integration/secure-boot.md` („Not built“), `tools/vm/make-vmware.sh:447`, `tools/kern-test/secureboot.py:106` |
| K-01 | DMA | Ohne Intel VT-d (AMD-Rechner, VT-d aus) gibt es keinen DMA-Schutz: bei `NoVtd` binden Treiber trotzdem; AMD-Vi/IVRS fehlt. **Nachtrag 10.12.2026:** auf echter Hardware ohne VT-d gesperrt (`ultar_iommu::policy`, Ausnahme `\ultar\dma-schutz`), in VMs erlaubt (#70, gemergt 10.12.); AMD-Vi offen, AMD seit #75 ausdrücklich gesperrt. | `kernel/ultar-kern/src/iommu.rs:426–430` |
| K-02 | DMA | Interrupt Remapping aus: ein bösartiges Gerät kann beliebige MSI-Vektoren auslösen. **Nachtrag 10.12.2026:** Umleitung mit Quellprüfung und gesperrtem alten Format gebaut, Vektoren ohne Aufgabe halten den Kern nicht mehr an (#72, gemergt 10.12.; am Beelink an). CI auf `main` 10.12. (Lauf 48620962735, `6d08ca95c`): `IOMMU-FEHLER: ALLES OK` unter KVM, auch der Start im alten Format (7.21 behoben mit #82) – **behoben**. | `iommu.rs:22`, `docs/integration/iommu.md:151`, OFFEN-PLAN 7.18 |
| K-03 | Treiber | Alle PCI-Treiber laufen in Ring 0 (~21 700 Zeilen unter `src/drivers`); isoliert ist nur DMA. Ein Treiberfehler hält den Kern an; kein Treiber-Neustart. **Nachtrag 10.12.2026 (Plan 4.4, #75):** Ring-Meldungen von virtio, NVMe, xHCI und e1000/ixgbe werden vor Gebrauch geprüft (`ultar-ringe`, Host-Tests mit Zufalls-Fuzz in `ci.sh`; QEMU lokal); Umzug in den Benutzermodus als ADR geplant (`architecture/adr-treiber-benutzermodus.md`). **Offen** bis zum Umzug. | `kernel/ultar-kern/src/driver.rs`, `src/drivers/`, `drivers/kernel/ringe` |
| S-01 | CI/CD | `main` ohne Branch-Schutz und ohne Rulesets (API: 404 bzw. `[]`); keine Pflicht-Checks, keine Pflicht-Reviews, PRs werden vom Autor gemergt. **Nachtrag 10.12.2026 (API):** Branch-Schutz mit Pflicht-Check `CI result`, Force-Push und Löschen aus; offen: Pflicht-Reviews, `CODEOWNERS`, Geltung für Admins (`enforce_admins` aus). | `gh api …/branches/main/protection`, `…/rulesets`; OFFEN-PLAN 7.3–7.4 |
| S-02 | Release | `release.yml` ohne Signatur, ohne Provenance/Attestation, ohne SBOM im Release, `continue-on-error: true`; Actions per Tag statt SHA; OS-Release wird außerhalb der CI gebaut. **Nachtrag 09.12.2026 (PR #46, Plan 2.3):** kein `continue-on-error`, SBOM als Asset, SLSA-Provenance, Actions per SHA gepinnt, Dependabot. Offen: Tag-Lauf als Beleg; OS-Release außerhalb der CI. | `.github/workflows/release.yml` |
| S-03 | Fernzugang | Entwicklerzugang (`ultar-sshd`) ist eine root-Sitzung mit allen Rechten; Server-Ausgabe standardmäßig an; Besitzer von `/data/ultar/entwickler` widersprüchlich dokumentiert (uid 850 vs. root 0700); `inactivity_timeout: None`. **Nachtrag 10.12.2026 (Zweig `claude/project-thread-xyrk2o`, Plan 5.1): Sitzungen als uid 851 ohne Kern-Rechte, Dienst nur kill_any/set_id/file_admin, Port nur für den Dienst, ein Ordnerbesitzer 850/0700, standardmäßig aus in jeder Ausgabe, Anmeldung 30 s, Leerlauf 15 min. `SSH: ALLES OK` (CI-Lauf 48799485919, `main` 8d7b36cb, 11.12.2026); Rest: der Vor-Anmelde-Teil läuft noch mit diesen drei Rechten.** | `docs/integration/ssh.md`, `ultar-sshd/src/main.rs:1059`, `sshd.toml`, `SECURITY-THREAT-MODEL.md` §6 |

### Mittel

| ID | Bereich | Befund | Beleg |
|---|---|---|---|
| B-04 | Anti-Rollback | System-Floor liegt in `/data/ultar/update/state/rollback.a\|b` ohne Integritätsschutz; fehlen beide Dateien, gilt 0. **Nachtrag 09.12.2026 (PR #44, Plan 1.3):** Kern nimmt max(Floor-Dateien, TPM-verankerte Untergrenze des Laders `ultar.floor=`); fehlen beide Dateien, gilt nicht mehr 0 (`secureboot.sh`, QEMU-CI). Rest: Kernstart ohne Lader (Medium) kennt nur die Dateien. | `ultar-verity/src/floor.rs:32–38` |
| B-06 | Schlüssel | ~~`ultar-pkg` und Launcher werten `revoked.list` nicht aus~~ – geschlossen 08.12.2026 (PR #45, gemergt 09.12., Belegstufe Linux: Abbild-Liste und signierte Liste mit steigender Nummer, Ablehnung bei Installation und Start, `server/ultar-signd/SIGNING.md` §5); offen: keine Ablaufdaten für Store-, OS-, System-Schlüssel. | `docs/integration/SIGNING.md:80,88` |
| B-08 | Release | `publish-release.sh` veröffentlicht jede übergebene Datei, auch `*-vmware-PRIVATE.zip` mit Laborlader, `verity-labor`-Kern und voreingestelltem Konto. **Nachtrag 09.12.2026:** geschlossen (PR #46, Plan 2.2) – `release-guard.sh` in `publish-release.sh`/`sign-verity.sh`, ohne Abschalter; `test-release-guard.sh` im Job gate. | `build-release.sh:68–71`, `publish-release.sh:17–26` |
| B-09 | TPM | PCR 9 misst nur Kern und RESCUE.EFI, nicht Startoptionen, Slot-Tabelle, Verity-Root; kein Sealing, keine Attestation; Messfehler blockiert den Start nicht. **Nachtrag 09.12.2026 (PR #44, Plan 1.5):** PCR 9 misst Slot-Eintrag, Verity-Wurzel, Kern und Startoptionen (swtpm, QEMU-CI). Offen: Sealing, Attestierung; Messfehler blockiert den Start weiter nicht. | Lader `firmware.rs` (`measure`), `secure-boot.md` |
| K-04 | W^X | Erste 2 MiB und EFI-Runtime-Bereiche bleiben W+X; ohne NX läuft der Kern ohne W^X weiter (nur Meldung); 1-GiB-Seiten übersprungen. **Nachtrag 09.12.2026:** geschlossen (PR #53, Plan 3.3) – keine Dauer-Ausnahme, AP-Startcode nur beim Start R+X, EFI-Laufzeitcode nach MAT nur während eines Aufrufs ausführbar, ohne NX kein Start; CI verlangt `w+x-seiten 0` (auch mit KPTI). Rest: Seiten ohne MAT-Angabe während eines Firmware-Aufrufs W+X. | `kernel/ultar-kern/src/paging/wx.rs:123–141` |
| K-05 | unsafe | 229 von 527 unsafe-Stellen im Kern ohne `SAFETY:`-Begründung (Baseline 233 geduldet); `proc.rs` 20/27 ohne, darunter `read_user`/`write_user`; `paging.rs` 9/9 ohne. **Nachtrag 09.12.2026 (Plan 3.2, PR #56, gemergt):** alle 230 unbegründeten Stellen unter `kernel/` begründet (konkrete Invariante je Stelle, `# Safety` für jedes `unsafe fn`), Baseline-Einträge `unsafe` für `kernel/` 230 → 0. Wiederholtes MMIO/Port-I/O, CPU-Befehle (cli/sti/CR3/RSP) und MSR in kleine Hüllen mit je einer Begründung gebündelt (`arch/cpu.rs`, Treiber-Hüllen in virtio, nvme, ahci, hda, e1000, ixgbe, i8042); `unsafe` im Kern 555 → 487. Klassen der 230: MMIO/Port-I/O inkl. DMA-Puffer 121, CPU-Register/Befehle 43, Firmware/ACPI/SMBIOS 36, statische veränderliche Daten 21, Benutzerspeicher 4, Seitentabellen 4, sonstiges 1. Dabei behoben: Datenwettläufe (`paging` Tabellenvorrat und `map_identity` ohne Sperre, `console` SCREEN/Schriften ohne Sperre, `klog::dump` ohne Konsolensperre, PCI-Paar 0xCF8/0xCFC ohne Sperre) und vom Gerät gesteuerte Längen (virtio-net, e1000, ixgbe lasen über den Empfangspuffer hinaus; NVMe-Blockgröße > 64 KiB ließ über den Datenpuffer schreiben). Beleg: `ultar-check all` ohne Befund, QEMU TCG `geraete`/`kerntest`/`fdtest`/`schutztest` ALLES OK. Offen: `percpu::me()` gibt `&'static mut` aus (Konvention statt Typ), `paging::wx::set_page` ändert die Kern-Tabelle ohne `KMAP`. **Nachtrag 09.12.2026 (Plan 3.2, Teil außerhalb des Kerns)** (PR #57, Belegstufe Linux-Tests): `unsafe` außerhalb `kernel/`, `drivers/`, `system/hal/` von 228 auf 26 Stellen – `ultar-shell`, `ultar-init` und die Dienste rufen nur noch sichere Hüllen in `ultar-hal-linux`, `ultar-hal-gfx`, `ultar-sys` (`integration/system-services.md`); offen: `platform/ultar-wm` 20 (ungenutzt, OFFEN 4.16), `ultar-llm/src/llama.rs` 6 (Modell und Kontext von llama.cpp verweisen aufeinander). | `tools/check-baseline.toml`, Zählung in Abschnitt „Zahlen“ |
| K-06 | CPU-Schutz | SMEP/SMAP und KPTI werden in CI nicht erzwungen: `schutztest` akzeptiert „aus“, KPTI-Prüfung nur wenn an. **Nachtrag 09.12.2026:** geschlossen (PR #53, Plan 3.4) – QEMU mit `+smep,+smap`, `schutztest` verlangt „an“ und provoziert beide Verstöße, zweiter Lauf mit `ultar.kpti=an` (QEMU-CI). | `user/schutztest.c:71,84–136` |
| K-07 | Panics | 9 echte Panic-Stellen im Produktionscode, davon auf Syscall-/Netzpfaden: `proc.rs:395/399`, `syscall.rs:4120`, `socket.rs:732/774` (TCP-Eingang), dazu `gen_xhci.rs:176`, `gen_hda.rs:238`, `ext4.rs:439`, `paging.rs:108`. Erreichbarkeit nicht geprüft. **Nachtrag 09.12.2026 (Plan 3.1, PR #54, gemergt):** belegt erreichbar ohne Rechte – vier Überläufe im ELF-Lader (`proc.rs`: Programmkopftabelle, Segment `off + filesz`, Name des Programmladers, PIE-Segment über das Adressende) hielten den Kern mit einer präparierten Datei an (QEMU, alter Stand), ebenso eine angesteckte Platte (GPT-Eintragsgröße 64, ext4 mit 0 Inodes je Gruppe); jetzt abgewiesen bzw. nicht eingebunden, `unwrap` im Kern 43 → 3 (begründet). Schweregrad dieser Teile: hoch. | `kernel/ultar-kern/src/…` |
| K-08 | Panics | Panic hält andere Kerne nicht an (kein IPI/NMI), kein dauerhaftes Absturzprotokoll im Produktivkern, Neustart nur beim Probestart eines Slots. **Nachtrag 09.12.2026:** geschlossen (PR #53, Plan 3.5) – `panik.rs`, NMI an die anderen Kerne, Absturzprotokoll in `UltarAbsturz`, Neustart-Richtlinie; `panik-test.sh` 25 Prüfungen (QEMU-CI). Rest: Protokoll nicht auf `/data`, Gerät offen. | `main.rs:105–128`, `bootslot.rs:155–162`, `ferntest_off.rs` |
| S-04 | KI | Sperre der Helfer-Einstellungen (`assistant.*`) nur im Agenten selbst; settingsd/busd erlauben `system.agentd` `settings.set` darauf – ein kompromittierter Agent kann sich selbst erweitern. **Nachtrag 10.12.2026 (Zweig `claude/project-thread-xyrk2o`, Plan 5.2): settingsd verweigert dem Helfer `assistant.*`, Panel „assistant“ und jede Einstellung je App/Gerät, auch als Verwalter (`Caller::may_write`); Linux-Tests, Test-Job grün (CI-Lauf 48799485919, `main` 8d7b36cb, 11.12.2026).** | `ultar-agentd/src/toolbox_system.rs:97`, settingsd `access.rs`, `bus-policy.toml` |
| S-05 | KI | `agent.ask` von gekoppelten Geräten (`system.mesh`) gilt als Anfrage der Person, nicht als „von außen“; Sperrzustand wird nur bei Spracheingabe berücksichtigt. **Nachtrag 10.12.2026 (Zweig `claude/project-thread-xyrk2o`, Plan 5.3): Verbund-Anfragen und Abläufe „von außen“, Sperrzustand vom Sperrbildschirm (`lock.state`, unbekannt = gesperrt für Verbund/Sprache), Herkunft im Audit; Linux-Tests, Test-Job grün (CI-Lauf 48799485919, `main` 8d7b36cb, 11.12.2026).** | `bus-policy.toml:526`, `ultar-agentd/src/service.rs:286` |
| S-06 | Audit | fail-closed endet bei „im Socket angenommen“, nicht bei „gespeichert und verkettet“; kein End-to-End-Test mit echtem logd; Kettenschlüssel auf demselben Gerät, keine externe Verankerung. **Nachtrag 10.12.2026 (Zweig `claude/project-thread-xyrk2o`, Plan 5.4): logd bestätigt Helfer-Einträge erst nach Verkettung und fsync, ohne Bestätigung keine Änderung; Anker außerhalb (`ulog head`, `ulog verify --anchor`); Test mit echtem logd (Linux), QEMU-Schritt `confirmed_log` grün lokal QEMU/TCG gegen `main` 9bf8be2a, 11.12.2026, CI-Beleg mit dem nächsten main-Lauf; Transport des Ankers von Hand.** | `ultar-agentd/src/audit.rs`, `ultar-logd/src/chain.rs`, OFFEN-PLAN P6.8 |
| S-07 | CI | `main` nicht grün: `vmware-input` auf `797b04cfc` fehlgeschlagen, auf `f099985d5` nach 90 min abgebrochen (Bau 45 min + Variante usb 35 min). **Nachtrag 09.12.2026 (PR #41, #42):** `vmware-input` auf jedem `main`-Lauf seit 08.12. grün; `a74941cb0` alle zehn Jobs grün (Lauf 48379537197). Vereinzelt rot: `3ddb3b43c` (cargo-deny, zurückgezogene serde-Fassung), `ba0b7ac65` (FOREIGN-APP-KERN), `9a18f65a3` (ultar-init-Test `supervisor`). | Actions-Läufe 47839245439, 47839271311 |
| S-08 | CI | Sicherheitsdienste `ultar-agentd`, `ultar-sshd`, `ultar-netd`, `ultar-mesh`, `ultar-verbund` nicht in `STRICT_PACKAGES` (Clippy `-D warnings`). **Nachtrag 09.12.2026:** geschlossen (PR #41) – alle fünf in `STRICT_PACKAGES`, Job Clippy grün. | `.github/workflows/ci.yml:33` |
| S-09 | Dienste | `verbund` und `updated` laufen als root mit Netz und ohne Systemaufruf-Filter; ohne Filter auch `netd`, `powerd`, `volumed`, `launcher`, `foreign`, `sshd`. **Nachtrag 10.12.2026 (Zweig `claude/project-thread-xyrk2o`, Plan 5.6): `updated` als 841, `verbund` als 852, root nur `ident`/`firstboot` (begründet), Filter für jeden Netzdienst (Profile `app`, `time`, `mount`); launcher/foreign ungefiltert (bauen Zellen). `INIT: ALLES OK` (CI-Lauf 48799485919, `main` 8d7b36cb, 11.12.2026); `dienste-e2e` grün lokal QEMU/TCG gegen `main` 9bf8be2a, 11.12.2026, CI-Beleg mit dem nächsten main-Lauf.** | Dienstdateien unter `rootfs/`, `ROADMAP-SECURITY.md` S1/S4 |

### Niedrig

| ID | Bereich | Befund | Beleg |
|---|---|---|---|
| B-10 | Tests | Lader-Unit-Tests (23) laufen nicht in der CI (`kernel/` nicht im Workspace). **Nachtrag 09.12.2026:** geschlossen (PR #41) – Lader-Host-Tests in `ci.sh` (Release und `labor`). | `Cargo.toml:138`, `tools/kern-test/ci.sh` |
| B-11 | Schlüssel | `sb.sh` erzeugt SB-Schlüssel ohne Passphrase (`-nodes`), RSA-2048, 10 Jahre. **Nachtrag 09.12.2026:** gebaut (PR #46, Plan 2.5) – `sb.sh keys` verschlüsselt (AES-256, Passphrase), PKCS#11-Pfad, Anleitung in `secure-boot.md`; echte Schlüssel: Inhaber. | `tools/secureboot/sb.sh:28` |
| B-12 | Release | Startabbild-Signierung auf dem Server laut Doku nie gelaufen; `test-signd.py`/`ci-release.sh` nicht in der CI. **Nachtrag 09.12.2026:** geschlossen für die CI (PR #46, Plan 2.4) – Job `sign-chain-staging` mit Wegwerfschlüsseln grün; auf dem Release-Server selbst nie gelaufen. | `release.md:254` |
| K-09 | Tests | Tests für Kernel-Stack-Überlauf (`ULTAR_TEST_KSTACK_OVERRUN`) und Watchdog (`ULTAR_TEST_WDT_HANG`) existieren, sind aber nirgends eingehängt. **Nachtrag 09.12.2026:** geschlossen (PR #53, Plan 3.6) – Kernstapel-Überlauf und Wachhund in `panik-test.sh` (`ci.sh`), `stapeltest`, Lücke 1 MiB unter dem Hauptstapel. | `kernel/ultar-kern/src/selftest.rs:64–87` |
| K-10 | Fuzzing | `sysfuzz` nur als `nobody`, nicht abdeckungsgesteuert; kein `cargo-fuzz`; `medien-fuzz.sh` nicht in der CI. **Nachtrag 10.12.2026 (Zweig `claude/project-thread-xyrk2o`, Plan 6.1): `tools/fuzz` (cargo-fuzz, 8 Ziele), Job `fuzz`, dabei 7 Parser-Fehler behoben; `sysfuzz` zusätzlich als root mit Rechten. Job `fuzz` grün (CI-Lauf 48655252339, `main` e65fb01f, 10.12.2026); FAT32 des Kerns nicht gefuzzt, `medien-fuzz.sh` weiter nicht in der CI.** | `tools/kern-test/sysfuzz.sh`, `ci.sh` |
| K-11 | Rechte | Vom Kern gestartete Programme (Init) haben alle Rechte. **Nachtrag 10.12.2026 (Zweig `claude/project-thread-xyrk2o`, Plan 6.3): PID 1 mit `Rights::INIT` (ohne `load_driver`); Konsole, Selbsttest und Entwicklerzugang (jetzt `Rights::DEVELOPER`) bleiben Kern-Starts. `RECHTETEST-INIT: ALLES OK` (CI-Lauf 48655252339, `main` e65fb01f, 10.12.2026).** | `kernel/ultar-kern/src/isolation/rights.rs:3` |
| K-12 | DMA | IOMMU-Quarantäne ohne Obergrenze, Fehlersturm je Gerät statt je Zeit. **Nachtrag 10.12.2026:** Obergrenze 4096 Seiten, Sturm je Sekunde, Ereignisflut maskiert (#70, gemergt 10.12.). | `docs/integration/iommu.md` |
| S-10 | Netz | Firewall ohne Unit-Tests, `angriff-test.sh` nicht in CI, nur eingehend gefiltert, Port 47810 dauerhaft offen (mesh lauscht erst nach Einschalten). **Nachtrag 10.12.2026 (Zweig `claude/project-thread-xyrk2o`, Plan 5.7): Regeln als Kiste mit 20 Host-Tests, ausgehende Sperren, 47810 nur für Sockets von uid 833, Loopback-Rahmen von der Karte verworfen (war eine Lücke), `angriff-test.sh` in `ci.sh`. `ANGRIFF: ALLES OK` und Netztest mit ausgehenden Sperren grün (CI-Lauf 48799485919, `main` 8d7b36cb, 11.12.2026).** | `kernel/ultar-kern/src/firewall.rs`, `rootfs/etc/ultar/firewall` |
| S-11 | Abhängigkeiten | Dependabot aus; cargo-deny erlaubt `multiple-versions`/`wildcards`; 3 RUSTSEC-Ausnahmen ohne Ablaufdatum. **Nachtrag 09.12.2026:** `.github/dependabot.yml` (PR #46), Update-PRs laufen (#47–#52); offen: `multiple-versions`/`wildcards`, Ablaufdaten der RUSTSEC-Ausnahmen. | `deny.toml` |
| S-12 | Doku | Widersprüche zum Code: OFFEN-PLAN P7.6–7.7 („kein CycloneDX/cargo-deny“), P3.5 (Versionsvergleich fehlt), Bedrohungsmodell §2 (Filter fehlt), §3 („keine offenen Ports“), §6 (Besitzer Entwickler-Ordner), `ultar-busd/src/enforce.rs:7` (Kern ignoriere chmod). | jeweilige Dateien |
| S-13 | KI | Keine Rücknahme von Agenten-Aktionen; gespeicherte Abläufe laufen später ohne Markierung „von außen“. **Nachtrag 10.12.2026 (Zweig `claude/project-thread-xyrk2o`, Plan 5.5): `agent.undo` für Änderungen mit bekanntem Gegenteil (30 min, nur bei unverändertem Zustand), Abläufe „von außen“; Linux-Tests. Rest: Knopf in der Oberfläche.** | `ultar-agentd/src/flows.rs:201`, OFFEN-PLAN P6.9 |
| S-14 | Reproduzierbarkeit | Nur Kern, Lader und 6 Programme, beide Bauten auf demselben Runner; Systemabbild nur von Hand. **Nachtrag 10.12.2026 (Zweig `claude/project-thread-xyrk2o`, Plan 6.2): Systemabbild auf zwei getrennten Runnern gebaut und verglichen (`reproducible-image`), Baurechner-Abhängigkeiten in `make-vmware.sh` behoben. Erster grüner Lauf: 225 Einträge gleich, auf 22.04 Kern und Lader gleich (CI-Lauf 48655252339, `main` e65fb01f, 10.12.2026).** | `tools/ci/reproduzierbar.sh` |

## Nachgewiesene Stärken

| Bereich | Nachweis | Stufe |
|---|---|---|
| Kern-Signatur Ed25519, Prüfung im RAM ohne TOCTOU (seit 08.12. Anhang `UKS2` mit Kette, `UKS1` abgelehnt) | `kernsig.rs`, `startbild-signatur.sh` (21 Prüfungen) | QEMU-CI |
| Dev-Schlüssel nicht im Release-Lader | `sig.rs` (`cfg!(feature="labor")`), `check-loader.sh`, startbild.py „release loader refuses … development key“ | QEMU-CI |
| A/B, Rückfall, Rettung | `ab-test.sh` (58 Prüfungen), startbild.py | QEMU-CI |
| IOMMU-Domänen je Gerät, Quarantäne, Bus-Master-Stopp, IOTLB fail-closed | `iommu-fehler.sh` | QEMU-CI (emulierte VT-d) |
| Benutzerzeiger über Seitentabelle mit U/W-Prüfung | `proc.rs:477–520`, `sysfuzz` | QEMU-CI |
| Syscall-Filter, Rechte nur abnehmend, Zellen/Namensräume | `filtertest`, `rechtetest`, `zelltest`, `zell-netz-e2e.sh`, `launcher-e2e` | QEMU-CI |
| Fehlerinjektion Speicherzuteilung | `zuteilfehler.sh` (ENOMEM, keine Lecks, e2fsck sauber) | QEMU-CI |
| Busd alles verboten außer erlaubt | 77 Tests | Unit, CI |
| Agent: feste Werkzeugliste, Bestätigung an Digest/Nonce/Frist, standardmäßig aus | `tools.rs:42`, `grant.rs`, `seed/services.rs:144–162` | Unit, CI |
| Lieferkette: cargo-deny, CycloneDX-SBOM je Commit, reproduzierbare Bauten | Jobs `supply-chain`, `reproducible` | CI |

## Zahlen

| Größe | Wert | Befehl |
|---|---|---|
| `unwrap()` im Kern | 57, davon 15 in Testmodulen → 42 Produktion; 09.12.2026: Baseline `unwrap` im Kern 3 (begründet, PR #54) | `rg -o '\.unwrap\(\)' kernel/ultar-kern/src \| wc -l` |
| `expect(` / `panic!(` im Kern | 1 / 0 | `rg -o '\.expect\(' …`, `rg -o 'panic!\(' …` |
| davon `try_into().unwrap()` auf feste Längen | 34 (nicht scheiternd) → 9 echte Panic-Stellen | `rg -o 'try_into\(\)\.unwrap\(\)' …` |
| unsafe im Kern | 527 (408 Blöcke, 112 fn, 7 impl), 298 begründet = 56,5 %; 09.12.2026: 487, alle begründet (Baseline `kernel/` 0, PR #56) | Zählung `unsafe {`/`unsafe fn`/`unsafe impl` mit `SAFETY` in den 4 Zeilen davor |
| unsafe im Lader | 42, alle begründet; `lib.rs` `#![forbid(unsafe_code)]` | wie oben |
| Tests | ca. 7 030 `#[test]` | `rg -c '#\[test\]'` |

Die in der Vorgabe genannten Zahlen „53 unwrap / 233 unsafe“ sind Baseline-Werte aus `tools/check-baseline.toml`
(unwrap 43 Produktion, unsafe 233 **unbegründet** geduldet), nicht die Gesamtzahl.

## Nicht geprüft

- Jede Aussage zu Geräten (Beelink, ThinkPad, PC), Geräte-Firmware, echter TPM, echter VT-d: **nicht nachgewiesen**.
- Transportverschlüsselung im Verbund (rustls, Noise_XX) im Detail, Wirksamkeit des Injection-Schutzes gegen echte
  Modelle, ob LUKS auf `/data` B-04 entschärft, ob jeder munmap-Pfad die `PROCS`-Sperre hält, Erreichbarkeit der
  Panic-Stellen aus K-07, CodeQL/Secret-Scanning-Einstellungen (API 403).
