# CI – Jobauswahl nach der Änderung

Stand: 21.12.2026 (FN-11, Zweig `offen/fn11-apps`, Basis `main` 93c369e; Beleg der neuen Teile: Linux) / 20.12.2026 · geprüft gegen `main` b9e718fd5 (Fuzz-Ziele `bus`/`usb`/`netlink`, Zeitgrenze und Kern-Dateien `gen_xhci/hid.rs`, `rtnl.rs`, `genl.rs` der Auswahl: Zweig `offen/7.30-fuzz-bus-usb` auf `main` 728cc4b, Linux 20.12.2026; Zweig `claude/project-thread-sda9en`; Jobs `fuzz`, `reproducible-image`, `reproducible-image-compare` und die Bereiche `tools/fuzz/`, `image-tools`: Zweig `claude/project-thread-xyrk2o`, Behebungsplan 6.1/6.2, Selbsttest 33 Fälle 10.12.2026, erster CI-Lauf ausstehend) · Beleg: Linux (Selbsttest von `tools/ci/betroffen.py`, 30 zusammengeführte Pull Requests nachgerechnet, `actionlint` 1.7.12; PR #73: `gate` mit Selbsttest und Auswahl-Job auf GitHub grün, Lauf 48580919063)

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
| Reproduzierbar | `tools/ci/reproduzierbar.sh` | reproducible, repro_image |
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
- **Treffer über Rechner hinweg (`tools/ci/zug_bestanden.py`):** ergibt der Merge eines Zugs (`offen/zug-*`) auf `main` genau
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
  besteht, macht den Workflow rot. Selbsttest im Job `gate`. Erster Lauf steht aus.
- Nachweise (OFFEN-PLAN 7.30 a, ab 19.12.2026): `tools/ci/nachweise.py` im Job `gate` (jede PASS-Zeile von
  `PRE-PRODUCTION-READINESS.md` nennt ein Tor, das es gibt) und im Kern-Job bei voller Tiefe gegen die eigene Ausgabe
  (`out/ci-kern.log`): ein PASS, dessen Tor im Lauf rot war, macht den Job rot.

## Offen

OFFEN-PLAN 1.11, 7.28.

## Verlauf

- 10.12.2026: Jobauswahl nach Bereichen, Sammel-Job `CI result`, Nacht- und Handlauf (CI-1); `CI result` als
  erforderlicher Check für `main` gesetzt.
- 12.12.2026: Bereich „Angriffstest“ (`tools/angriffstest/`, keine Jobs der Haupt-CI); der Vergleich mit Ubuntu
  läuft im eigenen Workflow `vergleich.yml` (`integration/angriffstest.md`).
- 21.12.2026 (FN-11, Zweig `offen/fn11-apps`): `vmware-input` in zwei Matrix-Jobs (OFFEN-PLAN 1.11); AB-TEST/PANIK-TEST
  bleiben im Job `kernel`.
