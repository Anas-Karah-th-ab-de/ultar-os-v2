# CI – Jobauswahl nach der Änderung

Stand: 23.12.2026 (PROD-1, Zweig `offen/prod-ci`, Basis `main` 3d00280d3: eigene Bau-Runner, Bauwurzel, Minuten, Zug-Ergebnis für alle Jobs; Beleg Linux, server3, kein Lauf auf GitHub) / 21.12.2026 (FN-11, Zweig `offen/fn11-apps`, Basis `main` 93c369e; Beleg der neuen Teile: Linux) / 20.12.2026 · geprüft gegen `main` b9e718fd5 (Fuzz-Ziele `bus`/`usb`/`netlink`, Zeitgrenze und Kern-Dateien `gen_xhci/hid.rs`, `rtnl.rs`, `genl.rs` der Auswahl: Zweig `offen/7.30-fuzz-bus-usb` auf `main` 728cc4b, Linux 20.12.2026; Zweig `claude/project-thread-sda9en`; Jobs `fuzz`, `reproducible-image`, `reproducible-image-compare` und die Bereiche `tools/fuzz/`, `image-tools`: Zweig `claude/project-thread-xyrk2o`, Behebungsplan 6.1/6.2, Selbsttest 33 Fälle 10.12.2026, erster CI-Lauf ausstehend) · Beleg: Linux (Selbsttest von `tools/ci/betroffen.py`, 30 zusammengeführte Pull Requests nachgerechnet, `actionlint` 1.7.12; PR #73: `gate` mit Selbsttest und Auswahl-Job auf GitHub grün, Lauf 48580919063)

## Zweck

Die CI (`.github/workflows/ci.yml`) startet nur die Jobs, die eine Änderung erreichen kann. Vorher lief jeder Pull
Request mit allen Jobs (zehn, seit `apps-kern` elf), auch ein reiner Webseiten- oder Doku-Stand (#66): rund 80 Minuten
und so viele belegte Runner-Plätze, dass andere Läufe warteten. Was übersprungen wird, läuft spätestens auf `main` und
in der Nacht.

## Aufbau

| Teil | Ort |
|---|---|
| Regeln (Bereich → Jobs), Auswertung, Selbsttest | `tools/ci/betroffen.py` |
| Job `changes` („Choose the jobs from the change“): ruft das Skript, gibt je Job `true`/`false` aus | `ci.yml` |
| Bedingung je Job: `needs: changes`, `if: needs.changes.outputs.<job> != 'false'` | `ci.yml` |
| Sammel-Job `result` („CI result“): rot, wenn ein gelaufener Job nicht bestanden hat | `ci.yml` |

Jede geänderte Datei fällt in den ersten passenden Bereich; der Bereich nennt die Jobs, die eine Änderung dort sehen
können. `gate` (Format, `ultar-check all`, `doku-check`, Veröffentlichungssperre) läuft immer und steht nicht in der Tabelle.

| Bereich | Pfade | Jobs |
|---|---|---|
| Workflow | `ci.yml`, `tools/ci/betroffen.py` | alle |
| Cargo | `Cargo.toml`, `Cargo.lock` (Wurzel), `rust-toolchain.toml`, `.cargo/`, `.gitattributes`, `tools/release/VERSION` | alle |
| Abbild-Dateien | `rootfs/` (auch README-Dateien: sie kommen ins Abbild) | alle außer `repro_image` (reiner Inhalt) |
| UI-Listen | `docs/ui/` (`CLICKS.md`, `ICONS.md`) | test, design, kernel (`ui-regress.sh`) |
| Tafel-Listen | `design/conformance/` | design, test |
| Design | übriges `design/` (Tokens, Tafeln) | alle außer `repro_image` |
| Doku | `docs/`, jede `*.md`, `tools/release/site/`, `tools/release/site-src/`, `tools/doku-check.py`, `.gitignore`, `.github/dependabot.yml`, andere Workflows | keiner |
| Regeln | `tools/ultar-check/`, `tools/check-baseline.toml`, `tools/check-layers.toml`, `tools/budgets.toml` | test, static |
| Lieferkette | `deny.toml` | supply-chain |
| Lizenztexte | `tools/ci/lieferkette.py`, `tools/ci/fremdbestandteile.toml` | supply-chain, vmware, reproducible-image |
| Reproduzierbar | `tools/ci/reproduzierbar.sh`, `tools/ci/bau-wurzel.sh` | reproducible, repro_image |
| Abbild-Werkzeug | `tools/kern-test/gptimg.py` | QEMU-Gruppe, sign-chain-staging, repro_image |
| Fuzzing | `tools/fuzz/` (eigener Workspace) | fuzz |
| Angriffstest | `tools/angriffstest/` (Vergleich mit Ubuntu, Prompt; eigener Workflow `vergleich.yml`, `docs/integration/angriffstest.md`) | keiner |
| Design-Werkzeug | `tools/design-conformance/` | design |
| Signierdienst | `server/ultar-signd/` | sign-chain-staging |
| Crate | Ordner eines Workspace-Mitglieds (`Cargo.toml` `members`) | test, design, static, sign-chain-staging, reproducible, QEMU-Gruppe; dazu supply-chain, wenn dessen `Cargo.toml` geändert ist |
| Kern | `kernel/`, `drivers/`, `scripts/build-kern.sh`, `scripts/build-loader.sh` | QEMU-Gruppe, test, reproducible |
| Kern-Test | `tools/kern-test/` (ohne `ab-agent`, das ist ein Crate) | QEMU-Gruppe, sign-chain-staging |
| VM | `tools/vm/` | QEMU-Gruppe, test, sign-chain-staging, repro_image |
| unbekannt | alles andere (z. B. `assets/`, `tools/release/`, `scripts/` sonst, `server/` sonst) | alle |

QEMU-Gruppe = `kernel`, `installer`, `vmware-input`, `apps-kern`. Wer welche Datei liest, ist am Code geprüft
(10.12.2026): `ultar-init` liest in Tests `kernel/ultar-kern/src` und `tools/vm/make-vmware.sh`, `ultar-mobile`
`tools/vm/system-apps.sh`, `ultar-driverpkg` `drivers/manifests`, `ultar-desktop` `docs/ui/CLICKS.md`,
`static_checks.py` `docs/ui/ICONS.md`; `sign-chain-staging.sh` ruft `tools/kern-test/gptimg.py` und
`tools/vm/vmware-vm.py`, baut aber keinen Kern; `reproduzierbar.sh` nutzt `tools/vm` im Teil `abbild`.

Zusätzlich (seit 10.12.2026): eine Änderung an einer Kiste, die die Fuzz-Ziele bauen (Pfadabhängigkeiten von
`tools/fuzz`, dazu `ext4.rs`, `ext4/`, `le.rs`, `drivers/gen_xhci/hid.rs`, `rtnl.rs` und `genl.rs` des Kerns), wählt in jedem Bereich auch `fuzz`. `repro_image`
(Jobs `reproducible-image` auf drei Runnern und `reproducible-image-compare`, `integration/release.md`) läuft im PR
nur, wenn sich der Bau des Abbilds ändern kann: `tools/vm/`, `gptimg.py`, `reproduzierbar.sh`, Workflow, Cargo-Dateien
der Wurzel, `Cargo.toml` oder `build.rs` einer Kiste, Unbekanntes – nicht bei Quellcode von Kisten oder `kernel/` (das
deckt `reproducible` ab) und nicht bei `rootfs/`, `design/`; auf `main`, nachts und von Hand immer.

**Fuzz-Job** (`fuzz`, „Fuzzing (cargo-fuzz, coverage-guided)“, Behebungsplan 6.1, SECURITY-AUDIT K-10): `tools/fuzz`
ist ein eigenes cargo-fuzz-Projekt (libFuzzer, `nightly-2026-12-01`, cargo-fuzz 0.13.2) mit zwölf Zielen auf den
Parsern, die fremde Bytes lesen: ext4 des Kerns (unverändert über `tools/fuzz/kern`), exFAT, NTFS, LVM, Lader (GPT,
Slot-Tabelle, Startabbild), Verity, App-Pakete, Netzprotokolle, RAR, seit 20.12.2026 (FUZZ-1, OFFEN-PLAN 7.30 b) das
Routing des Systembusses (`ultar-bus` mit Feature `fuzzing`, nur hier gebaut) und USB (`ultar-usbtreiber`, `ultar-uac`,
HID-Leser des Kerns) und Netlink des Kerns (`rtnl.rs`, `genl.rs` mit nl80211, über Ersatzteile in `tools/fuzz/kern`) (Tabelle in `tools/fuzz/src/lib.rs`). Zeitgrenze des Jobs 85 min (12 × 300 s nachts und der Bau). Lokal:
`rustup toolchain install nightly-2026-12-01 --profile minimal`, `cargo install cargo-fuzz --version 0.13.2 --locked`,
dann `bash tools/fuzz/run.sh [ziel …]`; Variablen `FUZZ_SECONDS` (Vorgabe 60 s je Ziel), `FUZZ_TIMEOUT`, `FUZZ_OUT`
(Vorgabe `out/fuzz`: Korpus, Funde, Protokolle, `summary.txt`). Ein Fund beendet das Skript mit 1 und nennt Eingabe und
Panikort; die Eingabe eines behobenen Funds kommt nach `tools/fuzz/regressions/<ziel>/`, Harness-Test und jeder Lauf
spielen sie erneut ab. In der CI: Harness-Tests, dann `run.sh` mit 60 s je Ziel, nachts 300 s; Werkzeuge, Bau und
Korpus im Cache, Artefakt `fuzz` (30 Tage). Beim Aufbau am 10.12.2026 fand er 5 Fehler (ext4 des Kerns ×3, NTFS ×2;
dazu beim Lesen LVM und Verity), alle behoben. FAT32 des Kerns (`try_fat` in `fs.rs`) ist nicht host-baubar und nicht
gefuzzt. In `tools/fuzz` nur `cargo fmt` ohne `--all` (sonst wird Kern-Code umformatiert).

### Minutenverbrauch und eigene Bau-Runner (PROD-1, 23.12.2026)

Das Repository ist seit dem 23.12.2026 privat: Jobs auf GitHubs Rechnern verbrauchen die Freimenge (GitHub Free: 2000
Minuten im Monat, je Job aufgerundet, Windows zählt doppelt; Artefakte 500 MB; bei erschöpfter Menge ohne Zahlungsmittel starten sie nicht
mehr). Ein gehosteter Rechner hat für ein privates Repository 2 statt 4 Prozessoren; Bauten dauern dort etwa doppelt so
lang. Eigene Runner sind frei. `python3 tools/ci/minuten.py [--tage N]` misst aus den Läufen je Art und Job, rechnet
auf 30 Tage hoch und nennt den Platz der Artefakte (Ende mit 1 über 2000); Selbsttest im Job `gate`.

| Variable (Inhaber, Einstellungen → Actions → Variables) | Wirkung | ohne sie |
|---|---|---|
| `ULTAR_BAU_RUNNER` (z. B. `["self-hosted","ultar-bau"]`) | alle Jobs ohne QEMU: `gate`, `changes`, Signierkette, Lieferkette, Reproduzierbarkeit (Bauer a und c, Vergleich), Design, statischer Bau, Fuzzing, `CI result`, `ui-budgets.yml` | gehostet |
| `ULTAR_BAU2_RUNNER` (z. B. `["self-hosted","ultar-bau2"]`) | Bauer b des Abbilds, muss ein **anderer Rechner** sein | gehostet |
| `ULTAR_STABIL_RUNNER` | `stabilitaet.yml` (sonst `ULTAR_BAU_RUNNER`) | nach Plan gar nicht: die Nacht zählt als nicht gemessen und ist rot; „Run workflow“ läuft gehostet |
| `ULTAR_QEMU_RUNNER` | wie bisher QEMU-Jobs, `test`, `vergleich.yml`, Teile von Ultar Office | gehostet |

- **Vor dem Auschecken:** Der Nachtlauf (`stabilitaet.yml`) fährt die Kernkette auch auf den Bau-Runnern und baut
  `out/foreign-linux` als root. Jeder Job auf eigenen Runnern übernimmt solche Dateien deshalb in einem Schritt **vor**
  `actions/checkout`; danach reicht es nicht, weil das Auschecken ohne `.git` alles löscht, auch mit `clean: false`
  (24.12.2026: dadurch fast alle Bau-Jobs rot).
- **Nicht auf dem Signierrechner:** der erste Schritt jedes Bau-Jobs (`tools/ci/bau-rechner.sh`) bricht ab, wenn der Rechner
  den Signierdienst oder seinen Schlüsselordner trägt. Das Label `qemu-8` taugt darum nicht für `ULTAR_BAU_RUNNER`: es liegt
  auch auf den Runnern des Signierrechners. Dort läuft nichts Zusätzliches.
- **Eigene Instanz:** ein Runner fährt einen Job zur Zeit. Ein Label auf den vorhandenen QEMU-Runnern ließe `changes` und
  `CI result` hinter einem Kern-Job warten; gedacht sind zusätzliche Runner-Instanzen.
- **Was der Rechner braucht:** `git gh curl unzip python3 gcc rustup`, `sudo -n` oder vorab installiert: `build-essential
  binutils clang pkg-config file python3-venv python3-cryptography mmdebstrap ubuntu-keyring mtools dosfstools qemu-utils
  e2fsprogs xz-utils sbsigntool openssl osslsigncode`. Der Design-Abgleich holt Chromium über Playwright in den Ordner des Benutzers.
- **Rückfall:** Variable löschen, dann laufen die Jobs wieder gehostet (und kosten Minuten).
- **Auf `main` nichts doppelt:** ergibt der Merge eines Zugs genau dessen Quellbaum, startet `changes` keinen der Jobs
  `test`, `design`, `static`, `sign_chain`, `reproducible`, `repro_image`, `fuzz`, der im Zug bestanden hat
  (`zug_bestanden.py --jobs`, `betroffen.py --bestanden`); `letzter_erfolg.py` zählt sie an diesem Commit als bestanden. Die QEMU-Jobs
  starten weiter und nehmen den Treffer im ersten Schritt (das Release-Tor will den Job `Ultar kernel in QEMU` im
  `main`-Lauf selbst sehen), `supply_chain` läuft immer (Sicherheitsmeldungen ändern sich ohne Änderung am Baum). Ein
  Fehler der Abfrage startet alles.
- **`repro_image` nur im Zug**, auf `main`, nachts und mit `ci-qemu`/`ci-voll` – wie die QEMU-Jobs; der einzelne Pull
  Request baut Kern, Lader und sechs Programme doppelt (`reproducible`).
- **Artefakte:** gemessen am 23.12.2026 lagen 28,8 GB, davon 26 GB die Dateien der beiden Abbild-Bauer und 2,2 GB der
  Fuzz-Korpus. Beide werden nicht mehr hochgeladen (Dateien nur bei „Run workflow“ oder Label `ci-repro-dateien`; eigene Bauer behalten
  ihre letzten drei unter `~/.cache/ultar-repro/<Lauf>-<Bauer>`); die Listen, Funde und Protokolle bleiben.

Gemessen 16.–23.12.2026 (449 Läufe), auf 30 Tage hochgerechnet; „nachher“ sind dieselben Läufe nach den neuen Regeln
gerechnet, nicht gemessen:

| Lauf | vorher (min/30 Tage) | nachher mit den Variablen | nachher ohne Variablen |
|---|---|---|---|
| Pull Requests | 41 250 | 0 | 37 470 |
| `main` | 17 516 | 0 | 1 371 |
| `stabilitaet.yml` (vier Nächte in der Woche der Messung; jede Nacht: rund 18 000) | 12 990 | 0 | 0 (Nacht fehlt) |
| Merge-Züge | 3 253 | 0 | 6 261 (2 Prozessoren) |
| Nacht und von Hand | 2 665 | rund 215 (sonntags Bauer b und c bei GitHub) | 5 185 |
| `ui-budgets.yml` | 1 054 | 0 | 1 054 |
| Lieferungen und `release.yml` (22 Läufe in der Woche) | 2 815 | 1 630 (Bau gehostet, 1,5-fach) | 1 630 |
| **zusammen** | **81 544** | **rund 1 850** (bei vier bis acht Lieferungen im Monat rund 600) | 52 970 |

Ohne die Variablen reicht die Freimenge also auch nach dem Umbau nicht.

### Bauwurzel: das Abbild auf zwei verschiedenen Rechnern

`tools/ci/bau-wurzel.sh` legt mit `mmdebstrap` ein Ubuntu 24.04 mit festen Paketständen an (`snapshot.ubuntu.com`, Zeitpunkt im
Skript, Signatur des Ubuntu-Archivs geprüft) und führt darin den Bau aus: eigene Namensräume, eigenes `/tmp`, der Benutzer des
Runners. Bauer a und b bauen so mit derselben C-Bibliothek und denselben Abbild-Werkzeugen, auch wenn ihre Rechner
verschiedene Ubuntu-Fassungen haben (server3: 26.10); vorher ging der Vergleich nur zwischen zwei gleichen gehosteten
Rechnern und hing an deren Abbildstand.

Zwei Umgebungen bleiben es, denn was die Bauwurzel nicht festlegt, ist genau das, was nicht durchschlagen darf: Rechner,
Prozessor, laufender Kern, Last, dazu je Variante Ordner, umask, Zeitzone, Sprache, `CARGO_HOME` und Dateizeiten. Jede
Liste nennt ihren Rechner (`# rechner`, ein Kürzel der Rechnerkennung), und `--vergleich … --zwei-rechner` ist rot, wenn a und b
derselbe sind. Bauer c baut Kern und Lader ohne Bauwurzel im Ubuntu seines Rechners. **Sonntags** bauen b und c auf
GitHubs Rechnern (`fremd`), auch bei unverändertem `main`: sonst stünden alle Bauer unter einer Hand, und ein veränderter
eigener Rechner fiele nicht auf.

## Verhalten und Grenzen

- **Pull Request:** bewertet wird der ganze Pull Request gegen `main` – der Merge-Commit gegen seinen ersten Elternteil
  (`--basis HEAD^1`). Ein späterer reiner Doku-Push in einen Pull Request mit Code ändert daran nichts.
- **Push auf `main`:** genau wie ein Pull Request, verglichen mit dem Stand des letzten `main`-Laufs, der bestanden hat
  (seit 17.12.2026; vorher bei jedem Push alle Jobs – 220 Läufe in einer Woche).
- **Merge-Zug (seit 22.12.2026, Inhaber: testen ohne lange Wartezeit und hohen Verbrauch):** ein einzelner Pull
  Request startet keinen QEMU-Job (`kernel`, `installer`, `apps-kern`, `vmware-input`) – Format, Regeln, Clippy, Tests,
  Lieferkette, Fuzzing und Reproduzierbarkeit laufen wie bisher. Fertige Pull Requests kommen zusammen in einen Zweig
  `offen/zug-<Datum>` (jeder mit eigenem Merge-Commit, damit GitHub ihn als gemergt erkennt); dessen Pull Request läuft
  **einmal in voller Tiefe** und wird mit Merge-Commit (nicht Squash) auf `main` gebracht. Der Lauf auf `main` findet
  denselben Quellbaum im Ergebnis-Cache. Gemergt wird nur über einen Zug oder mit dem Label `ci-qemu` (QEMU-Jobs in
  schneller Tiefe) bzw. `ci-voll` (volle Tiefe); reine Doku-Änderungen brauchen beides nicht. Anlass: am 22.12. warteten
  zwölf Pull Requests (der erste über vier Stunden) auf fünf Runner, jeder mit eigenem Kern-Lauf.
- **Kein Internet in den Netz-Toren (22.12.2026):** `nettest` fragt den DNS-Server nach `localhost`; bis dahin wurde
  `USB-TREIBER` bei einem Netzausfall rot (`github.com` nicht auflösbar, Lauf 51066153034).
- **Schnelle Spur (Pull Requests, seit 17.12.2026):** Ausgabe `tiefe` des Jobs `changes` – `schnell` für einen
  Pull Request, `voll` für `main`, Nacht, „Run workflow“ und einen Pull Request mit dem Label `ci-voll` (vor dem Push
  setzen oder danach „Re-run“). Schnell heißt: `kernel` ohne A/B-Startkette, Kernstopp, Secure Boot, Startbild-Signatur,
  Versiegelung, Netz-Angriffe, fremde Programme, Wine, USB-Netz und VMware-ähnliche Hardware, Speichergrenzen nur mit
  512 MiB; `vmware-input` gar nicht (nur `main`, Nacht, „Run workflow“, `ci-voll`); Fuzzing 15 s je Ziel; die Code-Werkstatt mit echter Toolchain nur
  bei `voll`. Was die schnelle Spur auslässt, prüft der Lauf nach dem Merge. Der Ergebnis-Cache führt beide Tiefen
  getrennt; ein voller Pass gilt auch für die schnelle.
- **`reproducible` nur ohne `reproducible-image`:** läuft das Abbild auf zwei Bauern (Kern, Lader und jedes
  Programm, jede Datei verglichen), entfällt der doppelte Bau von Kern, Lader und Programmen auf einem Runner.
- **Tests auf den eigenen Runnern:** `test` (Clippy, Tests, i18n) läuft auf den Runnern aus `ULTAR_QEMU_RUNNER`;
  `target/` bleibt zwischen den Läufen, kein GitHub-Cache dort. Ohne die Variable wie vorher gehostet.
- **Gruppen `ci-main` und je Pull Request `ci-pr-<nr>`** (seit 21.12.2026, Inhaber; vorher eine Gruppe `ci-pr` für
  alle Pull Requests, deren Läufe sich gegenseitig abbrachen): auf `main` (Push, Nacht, „Run workflow“) läuft der
  aktuelle Lauf zu Ende, nur der neueste wartet – ein neuerer Push ersetzt den wartenden, und weil `changes` gegen den
  letzten grünen Stand vergleicht, geht nichts verloren. Pull Requests: ein neuer Push bricht nur den Lauf desselben
  Pull Requests ab; Läufe verschiedener Pull Requests warten auf einen freien Runner.
  QEMU-Jobs eines schon abgebrochenen Laufs beenden sich im ersten Schritt (`bestanden.sh` fragt GitHub).
- **Basis je Job (Push auf `main`, seit 17.12.2026):** jeder Job vergleicht gegen den Commit seines eigenen letzten
  bestandenen `main`-Laufs (`tools/ci/letzter_erfolg.py`, die neuesten 40 Läufe). Ein Job, der bestanden hat, läuft
  nicht wieder, nur weil ein anderer Job desselben Laufs rot war. Ohne bekannten Pass, oder wenn GitHub nicht antwortet:
  die Basis des Laufs wie oben.
- **Nacht (02:17 UTC):** alle Jobs, ohne Vergleich – fängt Änderungen außerhalb des Repos (Sicherheitsmeldungen zu
  Crates, Paketspiegel) und alles, was die Auswahl übersehen hat. Ist `main` seit dem letzten bestandenen Nachtlauf
  unverändert, läuft nur `supply-chain` (Sicherheitsmeldungen). **„Run workflow“:** immer alle Jobs.
- **`Cargo.lock`:** nicht mehr als Ganzes. Die Einträge, die sich gegenüber der Basis ändern, und alles, was davon
  abhängt, ergeben die erreichten Crates des Workspaces; sie zählen wie geänderte `Cargo.toml` dieser Crates, dazu
  `supply-chain`. Ist die alte Datei nicht lesbar oder erreicht die Änderung ein Paket außerhalb des Workspaces: alle Jobs.
- **Teil-QEMU-Jobs:** `installer` und `apps-kern` bauen nur einen Teil (`PARTIAL_QEMU` in `betroffen.py`: die Pakete,
  die ihre Skripte mit `-p` nennen, die System-Apps aus `tools/vm/system-apps.sh`, Kern und Lader, mit allen
  Pfad-Abhängigkeiten). Eine Crate-Änderung außerhalb davon startet sie nicht; `kernel` und `vmware-input` prüfen das
  ganze System und laufen weiter bei jeder Crate-Änderung. Die Pakete werden bei jedem Lauf aus den Skripten gelesen.
- **Kern-Tore in fünf Teilen nebeneinander (23.12.2026, Auftrag des Inhabers: Runner auslasten):** der Kern-Job lief 95
  Minuten nacheinander, während die Rechner fast leer standen (Last 0,35 bei 16 Kernen). `KERN_TEIL=1..5` fährt je einen Teil
  von `tools/kern-test/ci.sh` (Job „Kernel gates in QEMU (part N of 5)“, je rund 20 Minuten); ohne die Variable laufen alle.
  Der Job „Ultar kernel in QEMU“ fasst sie zusammen: grün nur, wenn alle fünf grün sind, und prüft `nachweise.py` über die
  Protokolle aller Teile. Ein neues Tor kommt in genau einen `if teil N`-Block.
- **Treffer über Rechner hinweg (`tools/ci/zug_bestanden.py`; für die übrigen Jobs siehe „Auf `main` nichts doppelt“):** ergibt der Merge eines Zugs (`offen/zug-*`) auf `main` genau
  dessen Quellbaum, gilt je QEMU-Job das grüne Ergebnis des Zugs, auch wenn der Runner ein anderer ist. Nachtlauf und
  „Run workflow“ prüfen weiter alles.
- **Ergebnis-Cache der QEMU-Jobs** (`tools/ci/bestanden.sh`): auf den eigenen Runnern überspringt ein QEMU-Job einen
  Quellbaum (`HEAD^{tree}`), der dort mit denselben Werkzeugen (Rust, QEMU, OVMF, Kernel des Runners) schon bestanden
  hat – typisch der Merge eines Pull Requests, dessen Baum der PR-Lauf schon geprüft hat. Merkt nur bestandene Läufe,
  nie auf gehosteten Runnern, nie nachts oder bei „Run workflow“; Einträge in `~/.cache/ultar-ci-bestanden` (30 Tage).
- **Fail-open:** unbekannter Pfad, nicht lesbare Basis (neuer Zweig, `000…`), fehlende Ausgabe oder ein Fehler im
  Skript → der Job läuft. Scheitert `changes` selbst, werden die Jobs übersprungen und `CI result` ist rot.
- **Übersprungen = bestanden:** GitHub wertet einen per `if` übersprungenen Job als erfolgreich. `CI result` läuft
  mit `always()` und ist rot bei `failure` oder `cancelled` irgendeines Jobs. Seit 10.12.2026
  verlangt der Branch-Schutz von `main` genau diesen einen Check (Quelle GitHub Actions, „up to date“ aus, Admins
  dürfen vorbei; setzt nur der Inhaber).
- **Grenze – Code-PRs:** die QEMU-Gruppe ist nicht teilbar (`ci.sh` prüft das ganze System vom Kern bis zu den Apps),
  darum braucht jede Änderung an Kern, Treibern, Diensten oder Apps weiter die Dauer des längsten Jobs. Gemessen im
  Lauf 48555312641 (10.12.2026, `main`): kernel 78 min (davon AB-TEST 17, PANIK-TEST 7), vmware-input 75 min (Bau rund
  35, dann vier Durchgänge je rund 10), test 30, installer 14, design 12, reproducible 5, die übrigen je 1–2 min.
  Gewinn heute: Doku- und Webseitenstände (rund 2 statt 80 Minuten), Werkzeug-Änderungen, und je Kern-PR drei bis fünf
  Jobs weniger auf den gemeinsamen Runner-Plätzen. Nächster Hebel: OFFEN-PLAN 1.11.
- Seit 21.12.2026 (FN-11, OFFEN-PLAN 1.11) ist `vmware-input` eine Matrix aus zwei Jobs: Teil 1 `usb ps2 usb-hd`, Teil 2
  `usb-xga bt` (`INPUT_RUNS` je Teil); jeder baut das VMware-Abbild selbst, merkt seinen Treffer in `bestanden.sh` unter
  `vmware-1`/`vmware-2` und lädt `vmware-input-logs-1`/`-2` hoch. Erwartung je Teil rund 50 statt 75 min, dafür mehr
  Runner-Minuten; ein Lauf mit `tiefe=voll` steht aus (nur gebaut, YAML geprüft).
- **Grenze – Vertrauen:** die Auswahl trifft das Skript aus dem Pull Request selbst; ein Pull Request kann seine
  eigene CI ändern (wie vorher auch `ci.yml`). Schutz ist die Durchsicht und der volle Lauf auf `main`.
- **Grenze – neue Lesewege:** liest Code künftig Dateien eines anderen Bereichs (z. B. ein Test unter `apps/` eine
  Datei unter `tools/kern-test/`), muss die Tabelle nachgezogen werden; sonst fällt es erst auf `main` auf.

## Prüfung

- `python3 tools/ci/betroffen.py --selbsttest` (Schritt im Job `gate`) – 22 Fälle (darunter #66, #71, #56, #49, #68) und jeder
  Workspace-Ordner fällt in den Bereich „Crate“: `BETROFFEN-SELBSTTEST: ALLES OK` (10.12.2026).
- `python3 tools/ci/betroffen.py --dateien <pfad>…` zeigt die Auswahl für beliebige Pfade.
- Nachgerechnet an den Merge-Commits von #40–#69 (10.12.2026): nur `gate` bei #40, #65, #66, #69; sieben von zehn
  Jobs bei #54, #56 (Kern); fünf bei #68 (Doku + `apps-e2e.sh`); alle bei Lockdatei-Updates (#48–#63).
- `actionlint` 1.7.12 mit shellcheck: keine neuen Befunde (die vier Hinweise SC2086 stehen unverändert in `test`
  und `static-aarch64`).

- Stabilität (OFFEN-PLAN 7.28 b, ab 19.12.2026): Workflow `stabilitaet.yml` fährt nachts (03:41 UTC) die ganze
  Kern-Kette (`ci.sh`) fünfmal nebeneinander auf dem Kopf von `main`; `tools/ci/stabilitaet.py` zählt je Tor die
  bestandenen Läufe (Zustand stabil/wackelt/rot) und fasst die letzten Nächte zusammen; ein Tor, das nicht in jedem Lauf
  besteht, macht den Workflow rot. Selbsttest im Job `gate`. Vier Nächte seit 20.12.2026, alle rot; seit 23.12.2026 nach
  Plan nur auf eigenen Runnern. Der Zähler `release-tor.py stand` nennt die grünen Nächte in Folge (`release.md`).
- Nachweise (OFFEN-PLAN 7.30 a, ab 19.12.2026): `tools/ci/nachweise.py` im Job `gate` (jede PASS-Zeile von
  `PRE-PRODUCTION-READINESS.md` nennt ein Tor, das es gibt) und im Kern-Job bei voller Tiefe gegen die eigene Ausgabe
  (`out/ci-kern.log`): ein PASS, dessen Tor im Lauf rot war, macht den Job rot.

- PROD-1 (23.12.2026, **Linux**, server3 mit Ubuntu 26.10): Abbild in der Bauwurzel (Ubuntu 24.04)
  in Variante a und b nacheinander auf einem Rechner: 287 Einträge gleich (`REPRODUZIERBAR: ALLES OK`), Bauzeit 13 und 16
  Minuten; Kern und Lader ohne Bauwurzel mit Ubuntu 26.10 gleich denen aus der Bauwurzel (Bauer c), erst nachdem
  `reproduzierbar.sh` die Werkzeugkette von rustup erzwingt (`RUST_PAKET=0`; Ubuntus `rustc-1.97` brach ab); `--zwei-rechner` lehnt
  zwei Listen eines Rechners ab. Schritte der Jobs `gate` (ohne Format, `ultar-check`), `design-conformance` (mit
  Tafel-Zeichner), `static-aarch64`, `fuzz` (15 s je Ziel), `sign-chain-staging` (Lieferung) von Hand gelaufen. Zug-Ergebnis gegen die echte
  Historie: für den Merge e344c63cb entfallen alle sieben Jobs. **Nicht gelaufen:** ein Lauf auf GitHub, der Vergleich zweier
  verschiedener Rechner, `stabilitaet.yml` und `ui-budgets.yml` auf einem eigenen Runner.

- Unit-Tests eines einzelnen Pull Requests (OFFEN-PLAN 1.11, seit 24.12.2026): `betroffen.py` gibt mit `pakete` die Kisten aus, die
  eine Änderung erreicht: die geänderten, alle, die von ihnen abhängen (auch nur für Tests), und jede, deren Quellen einen
  geänderten Pfad oder einen Ordner oberhalb der Kisten nennen. Ändert sich außerhalb der Kisten etwas, das der Job `test`
  sieht (rootfs, Werkzeuge, Lockdatei als Ganzes), laufen alle. Zug, `main` und Nacht testen immer alles; Clippy und
  `cargo check` sehen immer den ganzen Arbeitsbereich. Beispiel: nur `apps/ultar-tasks` → 48 von 153 Kisten. Selbsttest mit
  sechs Fällen; ein Lauf auf GitHub steht aus, die gesparte Zeit ist nicht gemessen.
- Zwei Jobs in einem Arbeitsordner (24.12.2026): der Job „System-Apps“ im Lauf 51553013048 endete auf `server1-bau3` ohne ein Wort
  mit 1. Ursache: der abgebrochene Lauf 51550444233 von `vergleich.yml` hatte dort nach dem Abbruch seinen Schritt „Ultar OS“
  noch begonnen (`if: always()`); seine Prozesse liefen elf Minuten weiter (sudo-Protokoll des Rechners bis 10:28:49, eine
  Zehntelsekunde nach dem Ende des neuen Jobs) und bauten mit `launcher-e2e.sh` dasselbe `out/ultar-kern-esp.img`. `mmd` und
  `mcopy` fragen bei einem Namen, den es schon gibt, am Terminal nach und enden ohne Terminal stumm mit 1 (nachgestellt auf
  server1). Dass genau dieser Aufruf getroffen wurde, ist geschlossen, nicht mitgeschrieben. Behoben: der Schritt läuft nur noch
  bei `!cancelled()`, und `runner-prep.sh` beendet zuerst, was ein anderer Job in diesem Arbeitsordner laufen ließ
  (`tools/ci/reste-beenden.sh`, erkannt an `RUNNER_TRACKING_ID`; Test `tools/ci/test-reste-beenden.sh` im Job `gate`, Linux
  24.12.2026).

## Offen

OFFEN-PLAN 1.11, 7.28.

## Verlauf

- 10.12.2026: Jobauswahl nach Bereichen, Sammel-Job `CI result`, Nacht- und Handlauf (CI-1); `CI result` als
  erforderlicher Check für `main` gesetzt.
- 12.12.2026: Bereich „Angriffstest“ (`tools/angriffstest/`, keine Jobs der Haupt-CI); der Vergleich mit Ubuntu
  läuft im eigenen Workflow `vergleich.yml` (`integration/angriffstest.md`).
- 21.12.2026 (FN-11, Zweig `offen/fn11-apps`): `vmware-input` in zwei Matrix-Jobs (OFFEN-PLAN 1.11); AB-TEST/PANIK-TEST
  bleiben im Job `kernel`.
- 23.12.2026 (PROD-1, Zweig `offen/prod-ci`): Bau-Jobs auf eigene Runner, Bauwurzel, Zug-Ergebnis für alle Jobs auf `main`,
  `minuten.py`; Anlass: das Repository ist privat.
- 24.12.2026 (Zweig `offen/w3-kette`): Reste eines abgebrochenen Jobs werden vor dem nächsten beendet.
- 24./25.12.2026 (Zweig `offen/w4-fremd`): Windows-Programme laufen in der Kern-CI (`ci.sh`, Block WINE-KERN:
  `foreign-e2e.sh` mit dem Bereich `out/foreign-windows`, nur mit KVM, rund 10 Minuten; `WINE_E2E=0` schaltet es ab);
  Schritt „App names in the signed manifests, language packs whole“ im Job `gate`; `android-kern.yml` (nur von Hand:
  Android-Laufzeit aus ihren Quellen, dann ART und eine App mit Fenster auf dem Ultar-Kern, `ultar-foreign.md`); die Wächter
  `tools/bus-regeln.py` und `tools/release/app-names.py --selbsttest`.
