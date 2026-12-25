# Ultar-Kern – Kernstopp (Panik), Absturzprotokoll, Stapel-Schutz und Wachhund

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 24.12.2026 (lauter Start, QEMU `lauter-start.sh`) / 09.12.2026 · geprüft gegen `main` 2e6f341ad + Zweig `offen/p3-panik` · Beleg: QEMU (`tools/kern-test/panik-test.sh`, 25 Prüfungen + 10 in `stapeltest`, QEMU 8.2 TCG, 09.12.2026; am Gerät nicht gelaufen)

## Zweck

Was der Kern tut, wenn er nicht weiterarbeiten darf (Panik, Ausnahme im Kern, beschädigter Kernspeicher), und wie
die Schutzmechanismen gegen übergelaufene Stapel und einen hängenden Kern im Emulator nachgewiesen werden
(SECURITY-AUDIT K-08, K-09; PRE-PRODUCTION-REMEDIATION-PLAN 3.5, 3.6). Ziel: kein anderer Kern arbeitet nach einem
Stopp weiter und verändert Daten, der Grund des Stopps überlebt den Neustart, der Rechner kommt von selbst wieder,
ohne in einer Neustart-Schleife zu enden, und ein neuer Systembereich gilt nach einem Stopp nie als bestätigt.

## Aufbau

| Teil | Datei | Aufgabe |
|---|---|---|
| Kernstopp | `kernel/ultar-kern/src/panik.rs` | `eintritt` (andere Kerne anhalten), `ende` (Protokoll, Neustart-Richtlinie), `firmware_phase`/`melden`/`text` (Protokoll nach dem Neustart) |
| Aufrufer | `main.rs::stop` (Panik, beschädigter Speicher), `arch.rs::fault` (Ausnahmen über die IDT des Kerns, Doppelfehler), `trap.rs` (Ausnahme im Kernmodus) | alle drei: `panik::eintritt()` vor der ersten Zeile, `panik::ende()` danach |
| NMI | `apic.rs::nmi_an_andere` | ICR, Zustellart NMI, „alle außer mir“ |
| Parken | `trap.rs::ultar_trap_rust` | Vektor 2 während eines Stopps → `panik::parken` vor jeder Sperre |
| Firmware-Aufruf | `panik.rs::laufzeit`, `im_aufruf` | Laufzeitdienste mit Kern-Seitentabelle, Unterbrechungen aus, nicht verschachtelt |
| Protokoll-Auszug | `klog.rs::stand`, `auszug` | Position im Kernprotokoll, Auszug ohne Halde |
| Konsole | `console.rs::panik_entsperren` | Ausgabesperre eines angehaltenen Kerns freigeben |
| Lesen | `/proc/ultar/absturz` (`procfs.rs`, root `0400` in `perm.rs`), Konsolenbefehl `absturz` (`shell.rs`, nur Testkern) | Protokoll des letzten Stopps |
| Fehler auf Bestellung | `testfehler.rs`, Konsolenbefehl `testfehler panik\|kstapel\|wachhund\|schleife` | nur im Testkern (`ULTAR_TEST_FEHLER=1` beim Bau) |
| Stapel-Lücke | `vmplace.rs::STACK_GAP` | 1 MiB unter dem Wachstumsbereich des Hauptstapels bleibt frei |
| Tests | `tools/kern-test/panik-test.sh`, `kernel/ultar-kern/user/stapeltest.c` | Tor `PANIK-TEST` in `tools/kern-test/ci.sh` (`PANIK_TEST=0` schaltet es ab) |

## Verhalten und Grenzen

### Lauter Start: ein Rechner bleibt beim Start stehen

Ein installiertes System zeigt beim Start nur das Startbild; das Protokoll geht an die serielle Leitung, die kaum ein Rechner hat.
Liegt auf der Startpartition eine Datei `\ultar\laut` (Inhalt egal, z. B. von einem anderen System aus angelegt), zeigt der Kern bis
zur Sitzung stattdessen sein Protokoll. Bleibt der Rechner stehen, nennt die letzte Zeile die Stelle (OFFEN-PLAN 1.2a). Sonst ändert
sich nichts, kein Schutz wird abgeschaltet; Datei löschen = wieder ruhig. Prüfung: `tools/kern-test/lauter-start.sh`.

**Andere Kerne anhalten.** Der erste Kern, der stoppt, übernimmt den Stopp (Unterbrechungen aus), schickt allen
anderen Kernen einen NMI und wartet bis 200 ms auf ihre Antwort; jeder andere Kern parkt mit gesperrten
Unterbrechungen und kehrt nie zurück (weitere NMIs bleiben gesperrt, da kein `iret` folgt). Danach prüft der
stoppende Kern 50 ms lang, dass kein Zeitgeber-Interrupt eines anderen Kerns mehr kommt (`apic::epoch` steht):
`[panik] 3 von 3 weiteren Kernen angehalten, Zeitgeber still`. Ein Kern, der stoppt, während ein anderer den Stopp
schon hat, parkt ebenfalls. Die Konsolensperre eines angehaltenen Kerns wird freigegeben, damit die Meldung nicht
hängt. Vor dem Start der weiteren Kerne (oder mit nur einem Kern) gibt es nichts anzuhalten.

**Absturzprotokoll.** Ab `ende` läuft der stoppende Kern auf einem eigenen Stapel (64 KiB; ein Doppelfehler kommt
auf einem 8-KiB-IST-Stapel an). Das Protokoll ist Text, höchstens 4096 Bytes: Kopf
(`ULTAR-ABSTURZ 1`, `zeit`, `laufzeit_ms`, `kern`, `slot` mit `probestart`, `folge`, `version`), dann die Zeilen
des Stopps selbst (Meldung, Aufrufer-Adressen, Anhalten der Kerne) und davor bis 1536 Bytes Kernprotokoll ab
Zeilenanfang. Es enthält nur Text, den auch die serielle Konsole zeigt: keinen Speicherauszug, keine Register außer
den Adressen der Stoppzeile, keine Schlüssel (der Kern sieht keine Passphrase; der Datenschlüssel wird vor dem
Neustart gelöscht, `power.rs`). Eingaben an der Kern-Konsole stehen im Kernprotokoll und damit gegebenenfalls im
Kontext; die Konsole ist auf einem installierten System nur mit Entwicklerzugang offen. Gespeichert wird es in der
Firmware-Variable `UltarAbsturz` (eigene GUID, nichtflüchtig, Boot- und Laufzeitzugriff) über die Laufzeitdienste,
mit der Kern-Seitentabelle und gesperrten Unterbrechungen; nimmt die Firmware 4096 Bytes nicht, die ersten 1024.
Gewählt wurde die UEFI-Variable statt eines RAM-Bereichs („pstore“), weil sie einen Kaltstart und Stromausfall
übersteht und auf jedem UEFI-Gerät da ist. Kein Protokoll entsteht, wenn der Stopp vor `paging::init` kommt (die
Laufzeitdienste schlugen von dort in OVMF fehl, `boot-ab.md`) oder einen laufenden Firmware-Aufruf unterbrach
(`im_aufruf`); das steht dann im seriellen Protokoll. Die Variable ist für andere Systeme auf demselben Gerät
lesbar (Linux `efivarfs` als root, Windows mit Rechten), deshalb nur Text des Kernprotokolls.

**Neustart-Richtlinie.** Reihenfolge nach dem Protokoll: Labor-Fernprüfung (`ferntest.rs`, nur Laborkern), dann
`bootslot::start_failed`: ein Probestart eines neuen Systembereichs startet sofort neu, der Lader zählt den
Versuch und fällt nach dem letzten zurück – ein Stopp kann nie als bestätigter Start gelten, weil die Bestätigung
nur der Aktualisierer nach seiner Gesundheitsprüfung schreibt (`boot-ab.md`). Sonst Neustart nach 10 s
(`ULTAR_PANIK_S` beim Bau, Tests 3 s). Der dritte Stopp in Folge, jeder höchstens 5 Minuten nach seinem Start (und
höchstens eine Stunde nach dem vorigen, wenn die Uhr gestellt ist), startet nicht neu: der Rechner bleibt mit der
Meldung stehen, der TCO-Wachhund wird angehalten – keine endlose Schleife, die den Flash der Firmware abnutzt. Ein
Stopp während des Stopps auf demselben Kern startet sofort ohne Protokoll neu, ein weiterer hält an (dann startet
der Wachhund neu).

**Nach dem Neustart.** In der Firmware-Phase (vor ExitBootServices) liest der Kern die Variable in den Speicher und
löscht sie aus der Firmware (Größe 0). Eine Zeile im Startprotokoll:
`[boot] der letzte Start endete mit einem Kernstopp (Folge N, M Bytes Protokoll, aus der Firmware geloescht)`.
Lesbar ist es während dieses Starts unter `/proc/ultar/absturz` (root `0400`) und mit dem Konsolenbefehl `absturz`;
Steuerzeichen außer Zeilenenden erscheinen als `?` (die Variable kann von einem anderen System stammen). Der
nächste Start zeigt `-`, der nächste Stopp überschreibt (ein Protokoll, das neueste). Dauerhaft auf `/data`
übernimmt es noch kein Dienst.

**Fehler auf Bestellung (nur Testkern).** Mit `ULTAR_TEST_FEHLER=1` gebaut, kennt die Kern-Konsole
`testfehler panik` (Panik: derselbe Weg wie der Panic-Handler, `main.rs::stop`), `testfehler kstapel` (ein frischer Kernstapel läuft über sein unteres Ende in die
Schutzseite: Doppelfehler, „Kernel-Stapel übergelaufen (Schutzseite getroffen)“), `testfehler kstapel-aufruf` (dasselbe mit dem
Stapel, auf dem der nächste Systemaufruf eines Programms läuft, in dessen Adressraum) und `testfehler wachhund` (Kern 0
hängt mit gesperrten Unterbrechungen, der TCO-Wachhund startet neu). Der Testkern trägt die Kennung
`ULTAR-KENNUNG:TESTFEHLER=AN`; `tools/release/check-kern-ferntest.sh` lehnt ihn für Systembaum, Release und die
Kern-Prüfung der CI ab (nur `TESTFEHLER_LABOR=1` in `panik-test.sh` lässt ihn zu). Ein ausgelieferter Kern hat den
Befehl nicht; kein Prozess erreicht diese Funktionen. Die älteren Schalter `ULTAR_TEST_WDT_HANG` und
`ULTAR_TEST_KSTACK_OVERRUN` des Selbsttests (`selftest.rs`, für echte Geräte mit `selbsttest.txt`) rufen dieselben
Funktionen.

**Kernstapel.** Jeder Faden hat 128 KiB (`proc::KSTACK`), jeder weitere Prozessor für seinen Planer 256 KiB, darunter je eine
Seite ohne Zugriff (`kstack.rs`). Sie gilt in den Tabellen des Kerns und in denen des Programms, dessen Faden auf dem Stapel
läuft: Ein Programm mit Seiten unter 2 GiB hat ohne KPTI eigene Kopien der Seitenverzeichnisse des Kerns, in denen Kernspeicher als
2-MiB-Seiten steht; die Tabelle mit der Schutzseite des eigenen Stapels wird dort eingehängt, solange der Faden läuft
(`paging/guard.rs`: `show` beim Wechsel in den Adressraum, `hide` beim Verlassen, `copy_pd` beim Kopieren). Bis zum 25.12.2026
fehlte sie dort: Ein Überlauf in einem Systemaufruf schrieb in den Speicher darunter und fiel erst am Ende des Aufrufs auf
(„kernel stack overflow in a system call“), wenn er so weit kam. Tabellen, deren Seiten verschiedene Rechte haben – am Rand des
Kernabbilds, wo in denselben 2 MiB freier Speicher und damit auch Kernstapel liegen –, benutzt das Programm unverändert vom Kern
mit; dort gilt die Schutzseite ohnehin. `hide` stellt deshalb genau den Eintrag wieder her, der vor `show` dort stand, und
berechnet ihn nie aus der Tabelle. Die erste Fassung (6fd4fabb9, nur in Zweigen vom
25.12.2026) machte daraus beim Verlassen eine 2-MiB-Seite ohne Ausführungsrecht: Der nächste Wechsel in den Prozess fand den
Kerncode nicht mehr ausführbar, der Kern hielt mit Doppelfehler an oder der Rechner startete ohne Meldung neu (`weckziel` mit 48
Fäden, 2 Prozessoren, KVM: 8 von 10 Starts; seit 49a20c5a0 0 von 10, mit 4 Prozessoren 0 von 10). `/proc/ultar/sicherheit` sagt
dem fragenden Faden, ob sie gilt
(`kernstapel schutzseite gilt`); `schutztest` und `aslrtest` prüfen das, `panik-test.sh` den Überlauf selbst.
Der Planer des ersten Prozessors läuft auf dem Stapel, den die Firmware übergab: ohne Schutzseite, ringsum mindestens 2 MiB frei.

**Rekursion.** Was ein Programm beliebig tief verschachteln kann, darf der Kern nicht verschachtelt abarbeiten. Begrenzt sind die
Enden von Prozessen, die mit ihrem Elternteil enden (`proc::end_group`, 16 Ebenen, Rest im Planer), und das Schließen von Sockets,
die ineinander unterwegs sind (`pipe/left.rs`: einer nach dem anderen). Durchgesehen am 25.12.2026: Gruppen (6 Ebenen),
Prozess-Namensräume (8), Verweise in Pfaden (40), Bäume in ext4 (5), Skripte als Interpreter von Skripten (`script.rs`, eine Schleife
mit Obergrenze, darüber `ELOOP`); epoll in epoll folgt der Kern nicht (das äußere meldet nie etwas, anders als Linux).

**Benutzerstapel.** Der Hauptstapel wächst bis `RLIMIT_STACK` (höchstens 8 MiB, `rlimit.rs`); darunter hält
`vmplace.rs` jetzt 1 MiB frei wie Linux' `stack_guard_gap`: ein Adresswunsch oder `MAP_FIXED_NOREPLACE` dort wird
nicht erfüllt. Vorher konnte eine Abbildung direkt unter dem Stapelbereich liegen und ein übergelaufener Stapel sie
ohne Seitenfehler überschreiben. `MAP_FIXED` darf weiterhin dorthin (wie unter Linux: das Programm verlangt genau
diese Adresse). Ein Rahmen größer als die Lücke kann sie überspringen; dagegen hilft nur Stack-Probing beim
Übersetzen (`-fstack-clash-protection`, bei Ubuntus gcc Voreinstellung). Fadenstapel schützt die C-Bibliothek mit
einer `PROT_NONE`-Seite; der Kern hält sie ein.

**Wachhund.** Unverändert `wachhund.rs` (TCO, 60 s, von Kern 0 nachgeladen; `boot-ab.md`). Im Test mit
`ULTAR_WDT_S=10` gebaut; QEMU braucht `-global ICH9-LPC.noreboot=false`.

## Prüfung

`tools/kern-test/panik-test.sh` (Tor in `ci.sh`), QEMU 8.2 TCG, 09.12.2026: `PANIK-TEST: ALLES OK (25 checks)`.

- Ausgelieferter Kern: `testfehler` unbekannt, `absturz` = `-`, `stapeltest` (10 Prüfungen): Adresswunsch und
  `MAP_FIXED_NOREPLACE` in der Lücke abgelehnt, Hauptstapel 12 MiB tief → SIGSEGV, Markierseite unter der Lücke
  unberührt; Fadenstapel über die `PROT_NONE`-Seite → SIGSEGV, Markierseite darunter unberührt; dazu je eine
  eingebaute Gegenprobe (Markierseite per `MAP_FIXED` direkt unter dem Stapelbereich bzw. Schutzseite beschreibbar:
  dann wird überschrieben, und der Test sieht es).
- Testkern, 4 Kerne, Neustart in derselben QEMU: `3 von 3 weiteren Kernen angehalten, Zeitgeber still`,
  Protokoll gesichert, Neustart nach 3 s; der nächste Start meldet den Stopp, `absturz` zeigt Kopf, Panikmeldung
  und Anhalte-Zeile (unter 4096 Bytes); ein weiterer Start zeigt `-`. Drei Paniken in Folge: Folge 1, 2, 3, der
  dritte Stopp bleibt stehen (QEMU läuft noch), der nächste Start zeigt `folge 3`.
- `testfehler kstapel`: Schutzseite getroffen, Protokoll gesichert, Neustart; `testfehler kstapel-aufruf`: ebenso im Systemaufruf
  eines Programms (seit 25.12.2026).
- `testfehler wachhund`: Wachhund aktiv (10 s), Neustart durch den TCO; Gegenprobe mit `-action watchdog=none`:
  derselbe Hänger bleibt eine Minute stehen.
- Freigabe-Prüfung lehnt den Testkern ab; danach wird der ausgelieferte Kern wieder gebaut und geprüft.

Mitgelaufen am 09.12.2026 mit diesem Zweig (QEMU TCG): `ab-test.sh` `AB-TEST: ALLES OK (58 checks)` (Fall C: der
panische Probestart startet bei jedem seiner 3 Versuche neu, danach Rückfall), der erste Startblock von `ci.sh`
(kerntest bis weckziel, ohne `busck`), `sysfuzz.sh`, `wine-kern.sh`: alle grün.

Gegenproben am Code (09.12.2026, einmal von Hand, nicht Teil der CI): ohne NMI → „weiteren Kernen angehalten“ rot;
ohne Schreiben der Variable → Meldung beim nächsten Start, Inhalt von `absturz` und Folge rot; `STACK_GAP = 0` →
`stapeltest` rot (Adresswunsch und `MAP_FIXED_NOREPLACE` in der Lücke angenommen); Kernstapel ohne Schutzseite →
„Kernel-Stapel übergelaufen“ rot.

Nicht geprüft: echtes Gerät (Firmware-Größengrenzen der Variable, TCO v6), ein Stopp während eines Firmware-Aufrufs,
der Stopp eines Probestarts mit Protokoll (der A/B-Test `ab-test.sh` löst seine Panik vor `paging::init` aus, dort ohne Protokoll).

## Offen

SECURITY-AUDIT K-08/K-09 und PRE-PRODUCTION-REMEDIATION-PLAN 3.5/3.6; Einträge in `OFFEN-PLAN.md` führt der Inhaber.

## Verlauf

- 09.12.2026: angelegt mit Zweig `offen/p3-panik` (Kernstopp mit NMI, Absturzprotokoll in `UltarAbsturz`,
  Neustart-Richtlinie, Stapel-Lücke, `panik-test.sh` in `ci.sh`).
