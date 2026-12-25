# Ultar-Kern – Prozessor-Schutz (SMEP/SMAP, Spekulation) und Grenzen je Prozess (rlimit)

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 09.12.2026 · geprüft gegen `main` 2e6f341a + Zweig `offen/p3-wx-smep` · Beleg: QEMU (`schutztest` mit `-cpu max,+smep,+smap` mit und ohne erzwungenes KPTI, Gegenprobe `-cpu max,-smep,-smap` und `-cpu max,-nx`; früher `-cpu qemu64`, `-cpu Skylake-Client-v2`; KPTI ohne PCID; am Beelink nicht gelaufen)

## Zweck

Der Kern schützt sich und die Programme voneinander gegen das, was der Prozessor selbst ermöglicht: Zugriffe des
Kerns auf Benutzerspeicher (SMEP, SMAP), Auslesen der Deskriptortabellen (UMIP), ausführbare Daten (NX), Schreiben
auf schreibgeschützte Seiten (WP) und die Seitenkanäle der spekulativen Ausführung (Meltdown, Spectre v2, BHI, MDS
…). Er schaltet je CPU **nur das Nötige** ein: was die CPU in Hardware abdeckt (z. B. Arrow Lake: `RDCL_NO`, eIBRS,
`MDS_NO`), kostet nichts; was nötig ist und fehlt, meldet er laut als `UNGESCHUETZT`. Dazu kommen die Grenzen je
Prozess (`getrlimit`/`setrlimit`/`prlimit64`), die vorher nur vorgetäuscht waren.

## Aufbau

- `drivers/kernel/cpu-schutz` (`ultar-cpu-schutz`, `no_std`, ohne `unsafe`): die reine Entscheidung
  `entscheiden(&Faehigkeiten, KptiSchalter) -> Entscheidung` und die Übersicht `uebersicht`. Eingabe: Hersteller,
  CPUID-Bits (SMEP, SMAP, UMIP, NX, RTM, MD_CLEAR, IBRS/IBPB/STIBP/SSBD, AMD AutoIBRS/SSB_NO/SRSO_NO, BHI_CTRL, PCID,
  INVPCID),
  `IA32_ARCH_CAPABILITIES` und `IA32_MCU_OPT_CTRL`. Ausgabe: CR4-Bits, Spectre-v2-Modus, Werte für `IA32_SPEC_CTRL`
  im Kern und im Benutzermodus, IBPB beim Wechsel, RSB-Füllen, VERW, KPTI (mit/ohne PCID, INVPCID), 16 Zeilen mit
  Zustand. Unbekannte Hersteller gelten wie bei Linux als anfällig. Modul `kpti`: CR3-Werte beider Sichten, Lesen des
  Startschalters, Kollisionsprüfung des Kern-Anteils mit den Benutzerfenstern, Auswertung einer Benutzer-Sicht.
- `kernel/ultar-kern/src/cpuschutz.rs`: misst (`messen`, MSRs nur, wenn CPUID sie meldet), entscheidet einmal
  (`spin::Once`) und schaltet auf jedem Kern ein (`anwenden`, aufgerufen aus `arch::haerten` auf dem ersten Kern und
  in `apic::ap_main`); `wp_an` nach `paging::init`; `wechsel` vor jedem Fortsetzen eines Prozesses
  (`proc.rs` `run_one`); `text` für `/proc/ultar/cpu-schutz`, `kurz` für Startprotokoll und `sicherheit`.
- `kernel/ultar-kern/src/trap.rs` (Ein- und Ausstieg): nach dem bedingten `swapgs` `clac` (nur mit SMAP, Merker
  `ULTAR_SMAP_ON`) und immer `lfence`; altes IBRS: `wrmsr SPEC_CTRL` nach dem Sichern der Register und vor dem
  Wiederherstellen (`ULTAR_IBRS_EIN`); `verw` als letzter Befehl vor `iretq` in den Benutzermodus (Merker in
  `kpti::ULTAR_KPTI`, damit er auch in der Benutzer-Sicht lesbar ist).
- `kernel/ultar-kern/src/kpti.rs`: KPTI (Abschnitt „KPTI“ unten); `/proc/ultar/kpti` mit Selbstprüfung.
- `kernel/ultar-kern/src/arch/msr.rs`: `try_rdmsr` liest ein Prozessorregister, das es vielleicht nicht gibt. Den #GP dieses
  einen Befehls fängt `trap.rs` ab (`no_msr`), statt den Kern anzuhalten: CPUID nennt die Energiezähler nicht, und in einer VM
  sagt auch das Prozessormodell nichts (KVM zeigt das des Wirts und verweigert das Lesen; so hielt am 25.12.2026
  `/proc/ultar/energie` den Kern in QEMU an, gefunden von `rechtetest`). Alle anderen Lesestellen fragen vorher CPUID.
- `kernel/ultar-kern/src/rlimit.rs`: `Grenzen` je Fadengruppe (`proc::Group::rlim`), `sys_prlimit` für die
  Aufrufe 97, 160, 302, und die Prüfstellen; die reinen Regeln (FSIZE beim Ändern der Länge, NICE, RTPRIO, fremder
  Prozess) in `rlimit/regel.rs`, auf dem Wirt getestet in `tools/fuzz/kern` (`rlimit_tests.rs`); benutzt von
  `syscall.rs` (`ftruncate`), `memfd.rs` (`ftruncate`, `fallocate`) und `prio.rs` (`setpriority`,
  `sched_setscheduler`, `sched_setparam`).
- Spekulation je Programm: `drivers/kernel/cpu-schutz/src/spek.rs` (`prctl` `PR_GET/SET_SPECULATION_CTRL` als reine
  Logik: Lage je Art, Lesen, Setzen, `execve`, Wert für `SPEC_CTRL`), im Kern `cpuschutz::spek_prctl` und
  `cpuschutz::spek_anwenden` (beim Fortsetzen eines Fadens neben `wechsel`, in `proc.rs` und `proc/lend.rs`),
  `Proc::spek` je Faden (vererbt bei `clone`, `execve` nimmt nur `PR_SPEC_DISABLE_NOEXEC` zurück).

## Verhalten und Grenzen

### Zugriffsschutz

| Maßnahme | Stand |
|---|---|
| SMEP, SMAP, UMIP | gesetzt, wenn CPUID sie meldet (vorher schon: `arch.rs` `haerten`); neu: `clac` beim Eintritt, weil Unterbrechungen und Ausnahmen das AC-Flag eines Programms nicht löschen (`syscall` löscht es über `IA32_FMASK`) |
| stac/clac an Benutzerzugriffen | nicht nötig: der Kern greift nie über Benutzeradressen zu, sondern übersetzt sie über die Seitentabelle und liest die physische Seite über die eigene Abbildung (`proc.rs` `read_user`/`write_user`). SMEP und SMAP sind in der Kern-CI Pflicht: `qtest.py` startet QEMU mit `-cpu max,+smep,+smap` (TCG emuliert beides), `ci.sh` setzt es ausdrücklich (`KCPU`), `schutztest` verlangt `smep an` und `smap an` |
| SMAP/SMEP-Probe | `schutzprobe.rs` (09.12.2026, Plan 3.4/K-06): `prctl` `0x554c5220` (SMAP) bzw. `0x554c5221` (SMEP), nur uid 0, Argument = eine vorhandene Benutzerseite des Aufrufers (für SMEP eine ausführbare, sonst `EFAULT` – ein NX-Fehler zählt nicht als SMEP). Der Kern liest die Seite ohne `stac` bzw. springt mit `call` hinein, Unterbrechungen aus. Der Seitenfehler (Schutzfehler eines Kernzugriffs, `rip` = Probe-Befehl bzw. Zieladresse) wird in `trap.rs` vor dem Anhalten von `schutzprobe::catch` erkannt: die Probe kehrt mit 1 zurück, das Protokoll meldet `[schutz] smap-verstoss gefangen …` bzw. `smep-verstoss gefangen …`, das System läuft weiter. Ohne SMAP gelingt das Lesen (Ergebnis 0, `smap UNGESCHUETZT`); ohne SMEP springt der Kern nicht (das hieße Benutzercode mit Kernrechten) und antwortet `ENODEV` – beides macht `schutztest` rot |
| NX | `paging::init` (EFER.NXE); `sicherheit` meldet jetzt den echten Zustand statt fest „nx an“ |
| WP | weitere Kerne setzen es im Startcode (`apic.rs`, `0x80010023`); neu auch der erste Kern (`cpuschutz::wp_an`) |
| W^X im Kern | `paging/wx.rs` `protect` (06.12.2026; ohne Ausnahmen seit 09.12.2026, Plan 3.3/K-04), gleich nach `mem::init`: das Kernabbild (PE-Abschnitte über `__ImageBase`) bekommt 4-KiB-Seiten – Code nur lesen+ausführen, Nur-Lese-Daten und Kopf nur lesen, Daten schreiben ohne ausführen; jede andere Seite (2-MiB- und 1-GiB-Seiten, Speicher, Geräte, auch die ersten 2 MiB) wird nicht ausführbar. Code außerhalb des Abbilds läuft nur zeitlich begrenzt und nie auf einer beschreibbaren Seite: **Startcode der weiteren Kerne** (`apic.rs` `start_aps`): geschrieben, solange die Seite schreibbar und nicht ausführbar ist, vor jedem INIT-SIPI nur lesen+ausführen (`wx::set_kind`), nach dem Start aller Kerne wieder schreibbar und nicht ausführbar. **Laufzeitcode der Firmware** (Speichertyp 5, `paging/wx/firmware.rs`): die Speicherattribut-Tabelle der Firmware (MAT, vor `ExitBootServices` kopiert) teilt in Code (`EFI_MEMORY_RO`) und Daten (`EFI_MEMORY_XP`); Code ist außerhalb eines Aufrufs nur lesbar und nicht ausführbar, Daten nie ausführbar. `efi.rs` (`reset`, `get_variable`, `set_variable`) läuft über `firmware::call`: nur für die Dauer des Aufrufs wird der Code ausführbar, danach wieder nicht (alle Kerne verwerfen ihre Übersetzungen). Seiten, die die MAT nicht beschreibt (oder keine MAT), sind nur während eines Aufrufs schreib- und ausführbar – die einzige, zeitlich begrenzte Ausnahme; OVMF meldet MAT v2 mit 17 Code-, 23 Daten- und 216 Seiten ohne Angabe (ein Bereich mit Attribut 0). Spätere `map_identity` sind nicht ausführbar. `guard::copy_pd` teilt eine Tabelle mit gemischten Rechten statt sie zu einer 2-MiB-Seite zusammenzulegen. **Ohne NX startet der Kern nicht** (`wx::nx_required` vor `paging::init`: Meldung `START VERWEIGERT … kein NX` auf Bildschirm und serieller Leitung, dann Halt); scheitert `protect` (PE-Kopf nicht lesbar, kein Speicher), ebenso (`START VERWEIGERT: W^X …`). `sicherheit` zeigt `w^x kern an (code …, nur lesen …, daten … seiten; pruefung ok)`, `w+x-seiten N (ausfuehrbar ausserhalb des kernabbilds M; K seitentabellen durchlaufen)` und die Zeile `efi-laufzeit (MAT …)` mit der Zahl der Aufrufe. `w+x-seiten` durchläuft die Seitentabellen (`paging/wx/count.rs`): Kern-Tabelle, KPTI-Vorlage, den Adressraum des Lesenden und mit KPTI dessen Benutzer-Sicht; gezählt werden Kernseiten (eine Ebene ohne U-Bit), Summe über alle Tabellen in 4-KiB-Einheiten. Die Prüfung (`wx::selfcheck`) liest die eigene Abbildung: Code nicht schreibbar, Daten und eine frische Kern-Seite nicht ausführbar |

Die Übersicht prüft SMEP/SMAP/UMIP/NX/WP am laufenden Kern nach: ein nicht gesetztes Bit steht als `UNGESCHUETZT`.

### Spekulation: was bei welchen Fähigkeiten

| Zeile | an, wenn | nicht nötig, wenn | sonst |
|---|---|---|---|
| `kpti` | CPU ohne `RDCL_NO` (nicht AMD), oder Startschalter `\ultar\kpti` | AMD oder `RDCL_NO` (Arrow Lake) | UNGESCHUETZT nur, wenn die Einrichtung scheitert (Grund in der Zeile) |
| `spectre-v2-kern` | eIBRS (`IBRS_ALL`: SPEC_CTRL.IBRS einmal je Kern) · AMD AutoIBRS (EFER Bit 21) · sonst altes IBRS beim Eintritt (teuer, nur CPUs ohne eIBRS) | – | UNGESCHUETZT (kein IBRS im Mikrocode) |
| `bhi` | eIBRS + `BHI_DIS_S` (SPEC_CTRL Bit 10); eIBRS ohne `BHI_DIS_S`: seit 21.12.2026 Löschschleife bei jedem Eintritt aus dem Benutzermodus (`ultar_bhb_loeschen`, Intels lange Folge 12 × 7 wie Linux `clear_bhb_loop`; `trap.rs`, Merker `ULTAR_BHI_SCHLEIFE`) | AMD, `BHI_NO`, altes IBRS | UNGESCHUETZT nur ohne IBRS |
| `ibpb` | IBPB vorhanden: beim Wechsel zu einem Prozess mit anderer uid oder anderen Rechten (nicht bei jedem Wechsel: teuer) | – | UNGESCHUETZT |
| `rsb-fuellen` | immer bei Wechsel des Adressraums (32 Aufrufe, billig) | – | – |
| `stibp` | je Programm über `prctl` (`PR_SPEC_INDIRECT_BRANCH`), wo steuerbar | eIBRS (Intel) | aus wie Linux-Voreinstellung (nur Geschwister-Threads) |
| `swapgs-lfence` | immer (`lfence` nach dem bedingten `swapgs`) | – | – |
| `verw-mds` | MDS ohne `MDS_NO`, TAA (RTM ohne `TAA_NO`), MMIO (`FB_CLEAR` ohne die drei `*_NO`), RFDS (`RFDS_CLEAR` ohne `RFDS_NO`), wirksam mit MD_CLEAR/FB_CLEAR/RFDS_CLEAR | AMD; alle `*_NO` | UNGESCHUETZT (Mikrocode ohne MD_CLEAR; `verw` wird trotzdem ausgeführt) |
| `ssbd` | je Programm über `prctl` (`PR_SPEC_STORE_BYPASS`), wo steuerbar | `SSB_NO` | aus wie Linux-Voreinstellung (kostet Leistung) |
| `gds` | Mikrocode-Schutz (`GDS_CTRL`, `GDS_MITG_DIS` = 0) | AMD, `GDS_NO` | UNGESCHUETZT (abgeschaltet) oder UNGEKLAERT (weder `GDS_NO` noch `GDS_CTRL`) |
| `amd-retbleed-srso` | seit 21.12.2026 IBPB bei jedem Eintritt aus dem Benutzermodus (wie Linux `spec_rstack_overflow=ibpb`; teuer; Merker `ULTAR_IBPB_EIN`) | nicht AMD, `SRSO_NO` | UNGESCHUETZT (Mikrocode ohne IBPB) |

Arrow Lake H (Core Ultra 9 285H) laut Intels Tabelle: `RDCL_NO`, eIBRS, `MDS_NO`, `TAA_NO`, `GDS_NO`, `RFDS_NO`, die
MMIO-`*_NO`, `SSB_NO`, `BHI_DIS_S` vorhanden → kein KPTI, kein VERW, kein Umschalten beim Eintritt; nur SPEC_CTRL
einmal (IBRS, BHI_DIS_S, falls kein `BHI_NO`), IBPB bei Rechtewechsel, RSB-Füllen. Das ist ein Testprofil, am Gerät
nicht abgelesen.

### Spekulation je Programm (`PR_SET_SPECULATION_CTRL`, seit 21.12.2026)

Wie Linux (`Documentation/userspace-api/spec_ctrl.rst`): ein Faden schaltet für sich und seine späteren Kinder
Speculative Store Bypass (SSBD) oder indirekte Sprünge über Geschwister-Threads (STIBP) ab; `PR_SPEC_FORCE_DISABLE`
lässt sich nicht zurücknehmen (`EPERM`), `PR_SPEC_DISABLE_NOEXEC` gilt bis `execve`. Antwort von
`PR_GET_SPECULATION_CTRL`: 0 nur, wenn der Prozessor sich als nicht betroffen meldet (`SSB_NO`; STIBP bei Intel-eIBRS);
betroffen, aber nicht steuerbar: `PR_SPEC_ENABLE` ohne `PR_SPEC_PRCTL`, Setzen dann `ENXIO`; `PR_SPEC_L1D_FLUSH` und
Unbekanntes `ENODEV`. Bis 21.12.2026 antwortete der Kern auf jede unbekannte `prctl`-Option mit 0 – für diese Frage
hieß das fälschlich „nicht betroffen“.

Steuerbar ist eine Art nur, wenn CPUID das Bit meldet (SSBD bzw. STIBP, dann gibt es `IA32_SPEC_CTRL`) und der Kern
`SPEC_CTRL` nicht beim Eintritt umschaltet: bei altem IBRS (`IbrsEintritt`) schreibt der Rücksprung einen Wert für
alle Fäden, dort bleibt es „nicht steuerbar“. Sonst schreibt `spek_anwenden` beim Fortsetzen eines Fadens
`spec_ctrl_kern | SSBD | STIBP` nach dessen Wahl, nur wenn sich der Wert auf diesem Kern ändert; der Kern läuft bis zum
nächsten Wechsel mit dem Wert des Fadens (kostet höchstens Leistung).

### Retpoline (Bau-Option)

`KERN_FEATURES=retpoline scripts/build-kern.sh` baut den Kern mit `-Zretpoline` (jeder indirekte Sprung und Aufruf über
eine Rücksprung-Folge; die `rustflags` der Cargo-Konfiguration werden ergänzt, nicht ersetzt); `/proc/ultar/cpu-schutz`
nennt den Bau (`retpoline an (Bau)` / `aus`). Vorgabe bleibt ohne Retpoline: CPUs ohne eIBRS/AutoIBRS schützt der Kern mit
IBRS beim Eintritt (teurer, aber ohne zweite Bauart); die Option ist für den Fall, dass eine solche CPU als Zielgerät
dazukommt und IBRS dort zu teuer ist. Beide Bauarten laufen durch dieselben QEMU-Prüfungen.

### KPTI (getrennte Benutzer-Seitentabellen)

Der Kern liegt als Identitätsabbildung in jedem Adressraum. Auf einer CPU, die Meltdown/L1TF braucht (kein
`RDCL_NO`, nicht AMD), bekommt jeder Adressraum zwei oberste Tabellen in einem 8-KiB-Block (`paging.rs`
`AddrSpace::new`): die **Kern-Sicht** (wie ohne KPTI) auf der geraden Seite und die **Benutzer-Sicht** direkt
dahinter. Umschalten heißt CR3 Bit 12 setzen/löschen; mit PCID kommt Bit 11 dazu (Kennung 0 = Kern, 0x800 = Benutzer).

- **Kern-Anteil der Benutzer-Sicht** (`kpti::init`, die *Vorlage*, nur 4-KiB-Seiten): der Eintrittscode (`trap.rs`
  zwischen `ultar_eintritt_anfang` und `ultar_eintritt_ende`, auf eigenen Seiten: alle Einsprünge, `ultar_syscall`,
  Rücksprung), IDT, GDT, TSS, Doppelfehler-Stapel (IST 1), die Daten je Kern (`percpu::CPUS`, für `swapgs`/`gs:`), je
  Kern ein 16-KiB-Eintrittsstapel und die Merker `ULTAR_KPTI` – in QEMU 198 Seiten. Jedes liegt in `kpti::Eigen`
  (eigene, ganze Seiten), damit kein Nachbar aus den Kerndaten mit abgebildet wird. Liegt eine dieser Seiten im
  ersten Benutzerfenster oder im oberen Benutzerbereich, bleibt KPTI aus und die Zeile meldet `UNGESCHUETZT`.
- **Oberer Benutzerbereich (ab 16 TiB) in beiden Sichten gleich:** beide zeigen auf dieselben Tabellen
  (`Sicht::mitziehen`). **Darunter hängen die Seiten des Programms allein in der Benutzer-Sicht** (`paging/sicht.rs`
  `Sicht::top`, seit 24.12.2026, OFFEN-PLAN 3.16; vorher zogen „Schattentabellen“ gemischte Tabellen nach, höchstens acht
  je Adressraum): die Kern-Sicht behält dort ihre 1:1-Abbildung. Der Kern greift nie über eine Benutzeradresse zu, immer
  über den Rahmen (`translate`, `writable_page`; es gibt kein `stac`), also fehlt ihm nichts. Neben den Eintrittsseiten legt
  `AddrSpace::next` eine eigene Kopie der Tabelle an; `leaf` lehnt eine vorhandene Seite ohne Benutzer-Bit ab, `Drop` und
  `fork` gehen auch über diese Hälfte. Folge: die Fenster unter 2 GiB sind offen, gleich was die Firmware dort hält (außer der
  Kern liegt selbst darin: unter 1,25 GiB Speicher), und kosten keinen Speicher (`kern-wine.md`, „Room below 4 GiB“).
- **Eintritt** (`trap.rs`): aus dem Benutzermodus legt die CPU den Rahmen auf den Eintrittsstapel (TSS.RSP0 bleibt
  mit KPTI fest darauf); der Einsprung schaltet CR3 auf die Kern-Sicht (mit PCID NOFLUSH) und zieht den Rahmen auf den
  Kernstapel des Fadens (`gs:[8]`) um. `syscall`: Umschalten mit `rsp` als Zwischenregister. Aus dem Kernmodus (NMI,
  #MC, #GP am `iretq` im kurzen Fenster des Rücksprungs) wird CR3 geprüft, bei Benutzer-Sicht umgeschaltet und der
  alte Wert im Rahmen (`_pad`) gemerkt; der Rücksprung in den Kernmodus stellt ihn her. Doppelfehler (IST 1): eigener
  Einsprung `ultar_doppelfehler_eintritt` schaltet zuerst um.
- **Rücksprung** (`ultar_kpti_aus`): Register zurück, `iretq`-Rahmen samt `rax`/`rdi` auf den Eintrittsstapel, CR3 auf
  die Benutzer-Sicht, `swapgs`, `verw`, `iretq` – ab dem CR3-Wechsel nur noch abgebildeter Speicher.
- **TLB:** ohne PCID leert jeder CR3-Wechsel. Mit PCID lädt der Rücksprung die Benutzer-Kennung mit NOFLUSH, außer der
  Merker je Kern `benutzer_flush` (`gs:[96]`) verlangt das Verwerfen – gesetzt bei Wechsel des Adressraums
  (`activate`), bei jedem Shootdown (`paging::flush_all`, auf den anderen Kernen über `VEC_TLB`, also für beide
  Kennungen) und bei `invlpg` einer Benutzeradresse ohne INVPCID (`kpti::invlpg_benutzer`; mit INVPCID gezielt Typ 0
  für Kennung 0x800).
- **Schalter:** ohne Schalter entscheidet die CPU allein (Arrow Lake: aus; jede Prüfung im Einsprung ist ein Sprung über
  einen Merker). Datei `\ultar\kpti` auf der Startpartition (wie `\ultar\sprache`) oder Ladeoption `ultar.kpti=…`:
  `an` erzwingt KPTI, `an-ohne-pcid` erzwingt es ohne PCID (für Tests). Abschalten auf einer betroffenen CPU gibt es
  nicht.
- **`/proc/ultar/kpti`:** Zustand, PCID/INVPCID und für den lesenden Prozess eine Selbstprüfung seiner Benutzer-Sicht:
  jede abgebildete Seite ohne Benutzer-Bit muss im Kern-Anteil liegen (`fremde-kernseiten 0`), dazu Stichproben
  (Kerncode, Kern-Tabelle, Halde, Kernstapel, eigene Kern-Tabelle: in der Benutzer-Sicht nicht abgebildet, in der
  Kern-Sicht schon; Eintrittscode und -stapel: in beiden abgebildet).
- **Kosten (QEMU TCG 05.12.2026, `getppid` in `schutztest`, 200 000 Runden, grob):** `-cpu max` ohne KPTI 2,8 µs, mit
  erzwungenem KPTI 12,3 µs (je allein gelaufen; mit zwei bis drei QEMU gleichzeitig 4,3–4,6 gegen 13–17 µs). TCG kennt
  kein PCID, jeder CR3-Wechsel leert den emulierten TLB ganz – die Zahlen sagen nichts über ein Gerät.

### Grenzen je Prozess

Vererbt über `fork`, bleiben über `execve`. Senken darf jeder; den harten Wert heben nur mit dem Recht
`manage_groups` (wie `CAP_SYS_RESOURCE`). Einen anderen Prozess (`prlimit64` mit pid, im Namensraum des Aufrufers)
nur mit denselben realen/effektiven/gespeicherten Kennungen oder `manage_groups`. Voreinstellung wie Linux;
`RLIMIT_NOFILE` weich 1024, hart 65536 (so viele erlaubte der Kern schon bisher; den weichen Wert heben Programme
selbst bis zum harten, der Bus auf 1024). Bis 05.12.2026 war auch der weiche Wert 65536: `ultar-service` schließt
beim Start jedes Dienstes geerbte Deskriptoren bis zum weichen Wert – 65 533 `fcntl` je Dienst, unter QEMU TCG
mehrere Sekunden; `make-vmware.sh` scheiterte daran mit `ready_timeout` (settingsd meldete nie `READY`).

| Grenze | durchgesetzt |
|---|---|
| `NOFILE` | neue Deskriptoren `EMFILE`; `dup2`/`dup3` darüber `EBADF`, `F_DUPFD` darüber `EINVAL` |
| `AS` | `mmap`, `brk`, `mremap` → `ENOMEM` (Summe der Bereiche nur gebildet, wenn eine Grenze gesetzt ist) |
| `NPROC` | `fork`/`clone` → `EAGAIN`, gezählt Fäden je realer uid; uid 0 und `manage_groups` ausgenommen (wie Linux) |
| `CPU` | `SIGXCPU` je Sekunde ab dem weichen, `SIGKILL` am harten Wert (Rechenzeit der Gruppe) |
| `FSIZE` | Schreiben in Dateien gekürzt; an der Grenze `EFBIG` und `SIGXFSZ`; seit 21.12.2026 auch `ftruncate` (Datei, memfd) und `fallocate` (memfd) über die Grenze: `EFBIG` und `SIGXFSZ`, Kürzen geht immer (Linux `inode_newsize_ok`), und `sendfile`/`sendmsg` in eine Datei (`write_bytes`). `copy_file_range` und `splice` gibt der Kern nicht (`ENOSYS`, die C-Bibliothek liest und schreibt dann) |
| `STACK` | Wachstum des Hauptstapels; der Raum dafür wird bei `execve` nach dem weichen Wert freigehalten (seit 21.12.2026, `rlimit::regel::stapel_raum`: 128 KiB bis 512 MiB, unbegrenzt = 512 MiB; vorher fest 8 MiB) |
| `DATA` | seit 21.12.2026: `brk` über die Grenze → bleibt stehen (`ENOMEM` bei `sbrk`); private Abbildungen werden nicht gezählt (wie Linux vor 4.7) |
| `NICE` | seit 21.12.2026: `setpriority` senkt die Nettigkeit nur bis `20 − weicher Wert`, sonst `EACCES` (Linux `can_nice`); Vorgabe 0 = nur freundlicher werden; `manage_groups` (wie `CAP_SYS_NICE`) ausgenommen |
| `RTPRIO` | seit 21.12.2026: `SCHED_FIFO`/`SCHED_RR` nur mit weichem Wert > 0 und nicht über ihm, sonst `EPERM`; `manage_groups` ausgenommen |
| fremder Prozess | seit 21.12.2026: Klasse und Nettigkeit eines anderen Prozesses nur bei gleicher wirksamer oder realer Kennung (nach außen) oder mit `manage_groups`, sonst `EPERM` – vorher ohne jede Prüfung (VULNERABILITY-REGISTER N-14) |
| übrige | gespeichert und gemeldet, nicht erzwungen – OFFEN-PLAN 7.15 |

## Prüfung

- `cargo test --manifest-path drivers/kernel/cpu-schutz/Cargo.toml` – 19 Tests mit Profilen: Skylake (betroffen,
  mit und ohne Mikrocode, mit PCID/INVPCID), Arrow Lake (mit und ohne `BHI_NO`, ohne `BHI_DIS_S`, mit RFDS/MMIO/TSX,
  KPTI nur erzwungen), QEMU `qemu64`, QEMU `-cpu max`, AMD Zen 4, unbekannter Hersteller, Übersicht; KPTI: CR3-Werte,
  Startschalter, Kollision mit Benutzerfenstern, Auswertung der Benutzer-Sicht (05.12.2026: 19 passed).
- `schutztest` (in `ci.sh`) liest `/proc/ultar/cpu-schutz` (jede der 16 Maßnahmen mit Zustand, `wp`/`nx` an, seit 09.12.2026
  `smep an` und `smap an` Pflicht), `/proc/ultar/sicherheit` (`w+x-seiten 0 (ausfuehrbar ausserhalb des kernabbilds 0;`),
  löst die SMAP- und die SMEP-Probe aus (beide 1 = gefangen; dazu SMEP-Probe auf eine nicht ausführbare Seite und eine
  Probe auf eine nicht abgebildete Seite → `EFAULT`; danach läuft ein Kind normal) und
  prüft die Grenzen NOFILE, AS, NPROC, CPU (weich und hart), FSIZE, STACK, `prlimit` auf einen anderen Prozess;
  seit 21.12.2026 auch FSIZE bei `ftruncate`/`fallocate` (mit `SIGXFSZ`), NICE/RTPRIO und fremden Prozess ohne Recht,
  dasselbe mit Recht, `PR_GET/SET_SPECULATION_CTRL` (steuerbar: abschalten, erzwingen, vererbt; sonst `ENXIO`) und den
  Zähler `/proc/ultar/sysfilter`; in der zweiten Runde SEC-7 (21.12.2026) dazu 32 MiB Stapeltiefe mit
  `RLIMIT_STACK` = 64 MiB vor `execve` (läuft) und mit der Vorgabe 8 MiB (`SIGSEGV`, Gegenprobe), `RLIMIT_DATA` (`sbrk` über die Grenze `ENOMEM`, darunter möglich)
  und `FSIZE` bei `sendfile` in eine Datei (gekürzt, darüber `EFBIG`; mit `offset`-Zeiger – diese Prüfung fand N-19).
  QEMU/KVM 21.12.2026 auf dem Bauserver: `SCHUTZTEST: ALLES OK` mit dem Kern ohne Retpoline; Kern mit Retpoline siehe
  OFFEN-PLAN 7.16.
- `cargo test --manifest-path drivers/kernel/cpu-schutz/Cargo.toml` (seit 21.12.2026 24 Tests, davon 5 für `spek`) und
  `cargo test --manifest-path tools/fuzz/Cargo.toml -p ultar-fuzz-kern --lib` (`rlimit_tests` 7 und `userns_tests` 3 Tests) – Linux
  21.12.2026, je mit Gegenprobe (Regel ausgebaut → Test rot).
  05.12.2026 QEMU TCG (vor der SMEP/SMAP-Pflicht): `-cpu max` und `-cpu qemu64` je `SCHUTZTEST: ALLES OK`, `kerntest` `Ergebnis: ALLES OK`;
  `-cpu max`: 3 Lücken (Spectre v2 ohne IBRS, kein IBPB, AMD Retbleed/SRSO – TCG meldet AuthenticAMD ohne
  Spekulations-Bits), `qemu64` zusätzlich SMEP und SMAP; `-cpu Skylake-Client-v2` (GenuineIntel): `kpti UNGESCHUETZT
  (Meltdown/L1TF …)`, VERW läuft bei jedem Rücksprung, `SCHUTZTEST: ALLES OK`.
- KPTI (Zweig `fix/7.14-kpti`, 05.12.2026, QEMU TCG, `IMG=1 bash scripts/build-kern.sh`, dann `qtest.py` mit der
  Programmliste aus `ci.sh` – `kerntest`, `zelltest`, `rechtetest`, `geraetetest`, `weckertest`, `spawntest`,
  `fenstertest`, `bttest uinput`, `avxtest`, `schutztest`, `fdtest`, `filtertest`, `weckziel 48 300` – und
  `schlaftest`, `SMP=2`): mit `-cpu Skylake-Client-v2` (KPTI von selbst an, `kpti an (… ohne PCID …)`), mit `-cpu max`
  und `\ultar\kpti` = `an` (erzwungen) und mit `-cpu max` ohne Schalter (aus) jeweils alles `ALLES OK`; `grenztest`
  (512 MiB) mit erzwungenem KPTI `GRENZTEST: ALLES OK`. `schutztest` liest `/proc/ultar/kpti` vor und nach mmap
  (64 MiB und `MAP_32BIT` im niedrigen Fenster), Fäden, `fork` und `munmap`: `fremde-kernseiten 0`, alle Stichproben
  wie verlangt, `selbstpruefung ok`; dazu die grobe Dauer eines Systemaufrufs (Zahlen oben).
- Auf der CPU des Rechners unter KVM (`tools/kern-test/cpu-schutz-kvm.sh`, seit 24.12.2026 in `ci.sh`): QEMUs
  eigene Emulation (TCG) kennt PCID, INVPCID, `SPEC_CTRL`, `PRED_CMD` und `ARCH_CAPABILITIES` nicht. Drei Starts mit
  `-cpu host` (ohne Schalter; `\ultar\kpti` = `an`; `an-ohne-pcid`), je mit zwölf Prüfprogrammen, darunter `schutztest`,
  `schlaftest`, `fenstertest`, `weckziel`. **24.12.2026, Intel Core Ultra 9 285H (Arrow Lake, wie der Beelink G1), QEMU/KVM,
  4 Kerne:** `CPU-SCHUTZ-KVM: ALLES OK`; ohne Schalter `kpti nicht noetig (RDCL_NO)`, `spectre-v2-kern an (eIBRS)`,
  `bhi an (BHI_DIS_S)`, `ibpb an`; erzwungen `pcid an`, `invpcid an`, `fremde-kernseiten 0`, `selbstpruefung ok`.
- Weiter ohne Beleg: altes IBRS beim Eintritt, AutoIBRS und IBPB beim Eintritt (AMD), der Lauf ohne Hypervisor am Gerät.

- W^X (06.12.2026, QEMU TCG, `-cpu max`): `sicherheit` → `w^x kern an (code 649, nur lesen 428, daten 470 seiten;
  pruefung ok)`; Programmliste aus `ci.sh` mit `SMP=4` (von `kerntest` bis `weckziel netz 48 300`) jeweils
  `ALLES OK`; mit erzwungenem KPTI (`\ultar\kpti` = `an`, `SMP=2`) `kerntest`, `spawntest`, `schutztest`, `zelltest`
  `ALLES OK`, `selbstpruefung ok`; `ausschalten.sh` (Neustart über ACPI, PIIX4, SMP4 und UEFI `ResetSystem`)
  `AUSSCHALTEN: ALLES OK`. `ci.sh` verlangt jetzt `pruefung ok)`. Am Gerät nicht gelaufen.
- W^X ohne Ausnahmen und SMEP/SMAP-Pflicht (09.12.2026, QEMU TCG, Zweig `offen/p3-wx-smep`, `IMG=1 bash
  scripts/build-kern.sh`): Programmliste aus `ci.sh` (ohne `busck`) mit `CPU=max,+smep,+smap`, `SMP=2` und zweiter
  e1000: alle `ALLES OK`, `w+x-seiten 0 (ausfuehrbar ausserhalb des kernabbilds 0; …)`, `smap-verstoss gefangen`
  (Seitenfehler 0x1), `smep-verstoss gefangen` (0x11), `SCHUTZTEST: ALLES OK`. Zweiter Lauf mit `\ultar\kpti` = `an`
  (`sicherheit`, `kerntest`, `schutztest`): `fremde-kernseiten 0`, `selbstpruefung ok`, `w+x-seiten 0` über 4
  Tabellen, beide Verstöße gefangen, alles `ALLES OK`. `SMP=4`: `schutztest` dreimal, `spawntest`, `mehrkern` je
  `ALLES OK`, `w+x-seiten 0`. `ausschalten.sh` (auch UEFI-`ResetSystem` über `firmware::call`) `AUSSCHALTEN: ALLES OK`.
  Gegenproben: `-cpu max,-smep,-smap` → `schutztest` rot (`smep an (Pflicht)`, `smap an (Pflicht)`, SMAP-Probe 0 =
  Lesen gelang, SMEP-Probe `ENODEV`); `-cpu max,-nx` → `START VERWEIGERT: der Prozessor meldet kein NX …`, Kern hält
  an; Seiten ohne MAT-Angabe dauerhaft schreib+ausführbar (Probe-Umbau) → `w+x-seiten 216` bzw. 432, `schutztest` und
  die CI-Erwartung rot; Firmware-Code im Aufruf nicht geöffnet (Probe-Umbau) → `ausschalten.sh` `FAIL aus:
  uefi-fallback`. `ci.sh` prüft beide Läufe (Erwartungen `w+x-seiten 0 (…`, `smap-verstoss gefangen`,
  `smep-verstoss gefangen`, im KPTI-Lauf zusätzlich `fremde-kernseiten 0`). Am Gerät nicht gelaufen (MAT des Beelink
  unbekannt).

## Offen

OFFEN-PLAN 7.14, 7.15, 7.16.

## Verlauf

- 24.12.2026: Benutzer-Sicht unter 16 TiB allein für das Programm, Schattentabellen entfallen (Zweig `offen/w4-kern`, 3.16).
- 21.12.2026: Spekulation je Programm (`PR_SET_SPECULATION_CTRL`, SSBD/STIBP beim Fortsetzen), FSIZE bei
  `ftruncate`/`fallocate`, NICE/RTPRIO und Prüfung fremder Prozesse bei Klasse und Nettigkeit (Zweig
  `offen/sec7-reste`, SEC-7; QEMU/KVM auf dem Bauserver, am Gerät offen).

- 09.12.2026: W^X ohne Ausnahmen (Startcode der Kerne, EFI-Laufzeit über MAT), Start ohne NX verweigert, Zählung
  `w+x-seiten`; SMEP/SMAP in der Kern-CI Pflicht mit Verstoß-Proben, zweiter Lauf mit KPTI (Zweig
  `offen/p3-wx-smep`, Plan 3.3/3.4, K-04/K-06).
- 06.12.2026: W^X im Kern (Zweig `fix/kern-wx`, PRE-PRODUCTION-READY P1.1).
- 05.12.2026: KPTI gebaut (Zweig `fix/7.14-kpti`): zwei Sichten je Adressraum, Eintritt/Rücksprung mit CR3-Wechsel,
  PCID mit NOFLUSH, Startschalter `\ultar\kpti`/`ultar.kpti=`, `/proc/ultar/kpti` mit Selbstprüfung; QEMU ohne PCID.

- 05.12.2026: angelegt (Zweig `fix/s4-cpu-haertung`): Entscheidung als eigenes Crate, `/proc/ultar/cpu-schutz`,
  `clac`/`lfence`/`verw`/IBRS/IBPB/RSB, CR0.WP auf dem ersten Kern, Grenzen je Prozess.
