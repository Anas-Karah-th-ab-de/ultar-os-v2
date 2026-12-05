# Ultar-Kern – Prozessor-Schutz (SMEP/SMAP, Spekulation) und Grenzen je Prozess (rlimit)

Stand: 05.12.2026 · geprüft gegen `main` e1545925 · Beleg: QEMU (`schutztest` mit `-cpu max`, `-cpu qemu64`, `-cpu Skylake-Client-v2`; am Beelink nicht gelaufen)

## Zweck

Der Kern schützt sich und die Programme voneinander gegen das, was der Prozessor selbst ermöglicht: Zugriffe des
Kerns auf Benutzerspeicher (SMEP, SMAP), Auslesen der Deskriptortabellen (UMIP), ausführbare Daten (NX), Schreiben
auf schreibgeschützte Seiten (WP) und die Seitenkanäle der spekulativen Ausführung (Meltdown, Spectre v2, BHI, MDS
…). Er schaltet je CPU **nur das Nötige** ein: was die CPU in Hardware abdeckt (z. B. Arrow Lake: `RDCL_NO`, eIBRS,
`MDS_NO`), kostet nichts; was nötig ist und fehlt, meldet er laut als `UNGESCHUETZT`. Dazu kommen die Grenzen je
Prozess (`getrlimit`/`setrlimit`/`prlimit64`), die vorher nur vorgetäuscht waren.

## Aufbau

- `drivers/kernel/cpu-schutz` (`ultar-cpu-schutz`, `no_std`, ohne `unsafe`): die reine Entscheidung
  `entscheiden(&Faehigkeiten, kpti_gebaut) -> Entscheidung` und die Übersicht `uebersicht`. Eingabe: Hersteller,
  CPUID-Bits (SMEP, SMAP, UMIP, NX, RTM, MD_CLEAR, IBRS/IBPB/STIBP/SSBD, AMD AutoIBRS/SSB_NO/SRSO_NO, BHI_CTRL),
  `IA32_ARCH_CAPABILITIES` und `IA32_MCU_OPT_CTRL`. Ausgabe: CR4-Bits, Spectre-v2-Modus, Werte für `IA32_SPEC_CTRL`
  im Kern und im Benutzermodus, IBPB beim Wechsel, RSB-Füllen, VERW, 16 Zeilen mit Zustand. Unbekannte Hersteller
  gelten wie bei Linux als anfällig.
- `kernel/ultar-kern/src/cpuschutz.rs`: misst (`messen`, MSRs nur, wenn CPUID sie meldet), entscheidet einmal
  (`spin::Once`) und schaltet auf jedem Kern ein (`anwenden`, aufgerufen aus `arch::haerten` auf dem ersten Kern und
  in `apic::ap_main`); `wp_an` nach `paging::init`; `wechsel` vor jedem Fortsetzen eines Prozesses
  (`proc.rs` `run_one`); `text` für `/proc/ultar/cpu-schutz`, `kurz` für Startprotokoll und `sicherheit`.
- `kernel/ultar-kern/src/trap.rs` (Ein- und Ausstieg): nach dem bedingten `swapgs` `clac` (nur mit SMAP, Merker
  `ULTAR_SMAP_ON`) und immer `lfence`; altes IBRS: `wrmsr SPEC_CTRL` nach dem Sichern der Register und vor dem
  Wiederherstellen (`ULTAR_IBRS_EIN`); `verw` als letzter Befehl vor `iretq` in den Benutzermodus (`ULTAR_VERW_AN`).
- `kernel/ultar-kern/src/rlimit.rs`: `Grenzen` je Fadengruppe (`proc::Group::rlim`), `sys_prlimit` für die
  Aufrufe 97, 160, 302, und die Prüfstellen.

## Verhalten und Grenzen

### Zugriffsschutz

| Maßnahme | Stand |
|---|---|
| SMEP, SMAP, UMIP | gesetzt, wenn CPUID sie meldet (vorher schon: `arch.rs` `haerten`); neu: `clac` beim Eintritt, weil Unterbrechungen und Ausnahmen das AC-Flag eines Programms nicht löschen (`syscall` löscht es über `IA32_FMASK`) |
| stac/clac an Benutzerzugriffen | nicht nötig: der Kern greift nie über Benutzeradressen zu, sondern übersetzt sie über die Seitentabelle und liest die physische Seite über die eigene Abbildung (`proc.rs` `read_user`/`write_user`). SMAP ist in jedem QEMU-Lauf mit `-cpu max` (Vorgabe von `qtest.py`) an und deckt jeden Verstoß als Seitenfehler auf |
| NX | `paging::init` (EFER.NXE); `sicherheit` meldet jetzt den echten Zustand statt fest „nx an“ |
| WP | weitere Kerne setzen es im Startcode (`apic.rs`, `0x80010023`); neu auch der erste Kern (`cpuschutz::wp_an`) |

Die Übersicht prüft SMEP/SMAP/UMIP/NX/WP am laufenden Kern nach: ein nicht gesetztes Bit steht als `UNGESCHUETZT`.

### Spekulation: was bei welchen Fähigkeiten

| Zeile | an, wenn | nicht nötig, wenn | sonst |
|---|---|---|---|
| `kpti` | – (nicht gebaut) | AMD oder `RDCL_NO` | **UNGESCHUETZT (Meltdown/L1TF)** – OFFEN-PLAN 7.14 |
| `spectre-v2-kern` | eIBRS (`IBRS_ALL`: SPEC_CTRL.IBRS einmal je Kern) · AMD AutoIBRS (EFER Bit 21) · sonst altes IBRS beim Eintritt (teuer, nur CPUs ohne eIBRS) | – | UNGESCHUETZT (kein IBRS im Mikrocode) |
| `bhi` | eIBRS + `BHI_DIS_S` (SPEC_CTRL Bit 10) | AMD, `BHI_NO`, altes IBRS | UNGESCHUETZT (eIBRS ohne BHI_DIS_S: Löschschleife nicht gebaut) |
| `ibpb` | IBPB vorhanden: beim Wechsel zu einem Prozess mit anderer uid oder anderen Rechten (nicht bei jedem Wechsel: teuer) | – | UNGESCHUETZT |
| `rsb-fuellen` | immer bei Wechsel des Adressraums (32 Aufrufe, billig) | – | – |
| `stibp` | – | eIBRS (Intel) | aus wie Linux-Voreinstellung (nur Geschwister-Threads) |
| `swapgs-lfence` | immer (`lfence` nach dem bedingten `swapgs`) | – | – |
| `verw-mds` | MDS ohne `MDS_NO`, TAA (RTM ohne `TAA_NO`), MMIO (`FB_CLEAR` ohne die drei `*_NO`), RFDS (`RFDS_CLEAR` ohne `RFDS_NO`), wirksam mit MD_CLEAR/FB_CLEAR/RFDS_CLEAR | AMD; alle `*_NO` | UNGESCHUETZT (Mikrocode ohne MD_CLEAR; `verw` wird trotzdem ausgeführt) |
| `ssbd` | – | `SSB_NO` | aus wie Linux-Voreinstellung (kostet Leistung; Anforderung je Programm nicht gebaut) |
| `gds` | Mikrocode-Schutz (`GDS_CTRL`, `GDS_MITG_DIS` = 0) | AMD, `GDS_NO` | UNGESCHUETZT (abgeschaltet) oder UNGEKLAERT (weder `GDS_NO` noch `GDS_CTRL`) |
| `amd-retbleed-srso` | – | nicht AMD, `SRSO_NO` | UNGEKLAERT (kein Rücksprung-Training gebaut) |

Arrow Lake H (Core Ultra 9 285H) laut Intels Tabelle: `RDCL_NO`, eIBRS, `MDS_NO`, `TAA_NO`, `GDS_NO`, `RFDS_NO`, die
MMIO-`*_NO`, `SSB_NO`, `BHI_DIS_S` vorhanden → kein KPTI, kein VERW, kein Umschalten beim Eintritt; nur SPEC_CTRL
einmal (IBRS, BHI_DIS_S, falls kein `BHI_NO`), IBPB bei Rechtewechsel, RSB-Füllen. Das ist ein Testprofil, am Gerät
nicht abgelesen.

### Grenzen je Prozess

Vererbt über `fork`, bleiben über `execve`. Senken darf jeder; den harten Wert heben nur mit dem Recht
`manage_groups` (wie `CAP_SYS_RESOURCE`). Einen anderen Prozess (`prlimit64` mit pid, im Namensraum des Aufrufers)
nur mit denselben realen/effektiven/gespeicherten Kennungen oder `manage_groups`. Voreinstellung wie Linux, außer
`RLIMIT_NOFILE` = 65536/65536 (so viele erlaubte der Kern schon bisher; vorher meldete `getrlimit` 1024/4096,
erzwang aber 65536).

| Grenze | durchgesetzt |
|---|---|
| `NOFILE` | neue Deskriptoren `EMFILE`; `dup2`/`dup3` darüber `EBADF`, `F_DUPFD` darüber `EINVAL` |
| `AS` | `mmap`, `brk`, `mremap` → `ENOMEM` (Summe der Bereiche nur gebildet, wenn eine Grenze gesetzt ist) |
| `NPROC` | `fork`/`clone` → `EAGAIN`, gezählt Fäden je realer uid; uid 0 und `manage_groups` ausgenommen (wie Linux) |
| `CPU` | `SIGXCPU` je Sekunde ab dem weichen, `SIGKILL` am harten Wert (Rechenzeit der Gruppe) |
| `FSIZE` | Schreiben in Dateien gekürzt; an der Grenze `EFBIG` und `SIGXFSZ` |
| `STACK` | Wachstum des Hauptstapels, höchstens 8 MiB (der freigehaltene Bereich) |
| übrige | gespeichert und gemeldet, nicht erzwungen – OFFEN-PLAN 7.15 |

## Prüfung

- `cargo test --manifest-path drivers/kernel/cpu-schutz/Cargo.toml` – 14 Tests mit Profilen: Skylake (betroffen,
  mit und ohne Mikrocode), Arrow Lake (mit und ohne `BHI_NO`, ohne `BHI_DIS_S`, mit RFDS/MMIO/TSX), QEMU `qemu64`,
  QEMU `-cpu max`, AMD Zen 4, unbekannter Hersteller, Übersicht (05.12.2026: 14 passed).
- `schutztest` (in `ci.sh`) liest `/proc/ultar/cpu-schutz` (jede der 16 Maßnahmen mit Zustand, `wp`/`nx` an) und
  prüft die Grenzen NOFILE, AS, NPROC, CPU (weich und hart), FSIZE, STACK, `prlimit` auf einen anderen Prozess.
  05.12.2026 QEMU TCG: `-cpu max` und `-cpu qemu64` je `SCHUTZTEST: ALLES OK`, `kerntest` `Ergebnis: ALLES OK`;
  `-cpu max`: 3 Lücken (Spectre v2 ohne IBRS, kein IBPB, AMD Retbleed/SRSO – TCG meldet AuthenticAMD ohne
  Spekulations-Bits), `qemu64` zusätzlich SMEP und SMAP; `-cpu Skylake-Client-v2` (GenuineIntel): `kpti UNGESCHUETZT
  (Meltdown/L1TF …)`, VERW läuft bei jedem Rücksprung, `SCHUTZTEST: ALLES OK`.
- Nicht in QEMU prüfbar (TCG kennt `SPEC_CTRL`, `PRED_CMD`, `ARCH_CAPABILITIES` nicht, KVM fehlt auf der
  Baumaschine): die `wrmsr`-Wege für eIBRS, BHI_DIS_S, altes IBRS beim Eintritt, IBPB, AutoIBRS – nur am Gerät.

## Offen

OFFEN-PLAN 7.14, 7.15, 7.16.

## Verlauf

- 05.12.2026: angelegt (Zweig `fix/s4-cpu-haertung`): Entscheidung als eigenes Crate, `/proc/ultar/cpu-schutz`,
  `clac`/`lfence`/`verw`/IBRS/IBPB/RSB, CR0.WP auf dem ersten Kern, Grenzen je Prozess.
