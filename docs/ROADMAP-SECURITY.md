# Sicherheits-Fahrplan S1–S8

KM Code Craft · Ultar OS v2 · Stand 30.11.2026 · gehört zu [`ARCHITECTURE-DECISION-SECURITY.md`](ARCHITECTURE-DECISION-SECURITY.md)

Eigene Namen S1–S8, weil K1–K8 im Kern-Fahrplan und in `integration/boot-ab.md` schon belegt sind. **Achtung:** `S1…S12` in `OFFEN-PLAN.md`/`DRIVER-TARGETS.md` bezeichnen Treiber-/Server-Punkte (z. B. S9 = Direktstart, S3 = E610), `S-4…S-15` in `review/OFFENE-BEFUNDE.md` Befunde – die Namen sind nicht identisch, immer mit Dokument nennen.
Eine Phase ist erst fertig, wenn ihre Abnahme als Test im CI läuft (`tools/kern-test/ci.sh` oder `cargo test`).

| Phase | Inhalt | Abnahme | Hängt ab von |
|---|---|---|---|
| **S1 Root-Dienste abbauen** | Die 20 Root-Dienste aus `ROOT_ALLOWED` (dazu 5 Dienstdateien der Editionen ohne `user`) auf eigene uid bringen: zuerst die mit Netzkontakt (`net`, `verbund`), dann die Oberfläche `ui`, dann Einmal-/Testdienste. Root-Arbeit in kleine Helfer hinter dem Bus. `entwickler` nur in Entwicklungsabbildern. `harden.rs`: `refuse_root` auf dem Ultar-Kern durchsetzen | `ROOT_ALLOWED` enthält keinen Dienst mit Netzkontakt und nicht `ui`; Test: nach Start des Desktops hat kein Prozess außer `ultar-init` und den gelisteten Einmal-Diensten uid 0 oder `FILE_ADMIN`; Release-Abbild ohne `entwickler` | – |
| **S2 Objekt-Capabilities** | `SCM_RIGHTS` im Kern; ein Freigabe-Dienst reicht Datei-, Ordner- und Geräte-Handles statt globaler Rechte; Kern-Aufruf zum Entzug von Rechten und Handles eines fremden Prozesses (mit eigenem Recht) | Test: App ohne Handle erreicht die Datei nicht; Entzug wirkt sofort bei laufendem Prozess; Handle lässt sich nicht erweitern (nur lesen bleibt nur lesen) | S1 |
| **S3 DMA V2** | IOMMU: eine Domäne je Gerät mit nur seinen Puffern; Fehler-Unterbrechung mit Protokoll; Prüfung am Beelink (2 Einheiten) | Test: Gerät greift außerhalb seiner Puffer → Fehler protokolliert, Kern läuft weiter; am Beelink belegt | – |
| **S4 Kern-Speicher und Aufrufe** | KPTI auf betroffenen CPUs; Systemaufruf-Filter je Zelle und Dienst; `prlimit` wirksam; CPU-Grenzen in Speichergruppen | Systemaufruf-Fuzzing ohne Kernabsturz; gefilterter Aufruf → `EPERM`; Grenzen werden gelesen und erzwungen | – |
| **S5 Helfer und Fernsteuerung** | `ultar-agentd` und Fernsteuerung (`ultar-sshd`, `screend`) nur mit erklärten Rechten und Handles; Bestätigung an Aktion **und** Parameter gebunden; Fernsteuerung vor der Produktion auf Ansehen + bestätigte Eingabe begrenzt | Test: gefährliche Aktion ohne Bestätigung → abgelehnt; nach der Bestätigung geänderte Parameter → abgelehnt; jede Aktion im Protokoll | S1, S2 |
| **S6 Schlüssel** | Hauptschlüssel offline (Hardware-Token oder Rechner ohne Netz); VPS nur mit delegierten, ablaufenden, widerrufbaren Unterschlüsseln; getrennt für Loader, Kern, System, Store-Pakete; Widerrufsliste auf dem Gerät | Test: mit VPS-Unterschlüssel signierter Loader/Kern wird abgelehnt; abgelaufener oder widerrufener Unterschlüssel wird abgelehnt; Rotation ohne Neuinstallation | – |
| **S7 Integrität und Protokoll** | Verity-Wurzel aus dem Slot-Datensatz in stage0 prüfen (boot-ab K5); Rollback-Index (TPM oder EFI-Variable) – *Vorstufe gebaut 04.12.: Linux-`stage0` prüft `verity.sig` gegen den eingebauten Schlüssel und führt einen Zähler auf der Platte (`docs/integration/verity-start.md`); K5 und der Zähler in Hardware bleiben offen*; Hardware-Watchdog; manipulationsgeschütztes Sicherheitsprotokoll (Rechte, Handles, Netz, Geräte, Helfer) | Test: verändertes System-Abbild startet nicht; ältere Version wird abgelehnt; Protokolleintrag lässt sich nicht unbemerkt löschen | S6 |
| **S8 Secure Boot je Gerät** | PC/Beelink: eigene PK/KEK/db, signierter Loader, TPM-Messung; A30: kein harter Vertrauensanker (offener Bootloader) – im Bedrohungsmodell ausgewiesen | Beelink: unsignierter Loader startet nicht | S6 |

Begründung der Reihenfolge: S1 zuerst, weil jeder Root-Dienst mit Netzkontakt jede spätere Capability umgeht. S3
früh und unabhängig, weil V1 Geräten den Kernspeicher offenlässt – für die Workstation (USB4/Thunderbolt) die
größte Lücke. S6 vor S7/S8, weil Integrität nur so stark ist wie ihr Schlüssel.

## S1 im Einzelnen (Stand main fb320e9)

**Stand 04.12.2026:** Von den Diensten dieser Tabelle sind nur noch `seat`, `updated`, `firstboot` und `verbund`
im Baum; alle anderen sind gestrichen. Die geltende Liste mit Gründen steht unter „Stand 7.2“.

Root-Dienste nach Risiko (aus `rootfs/etc/ultar/services/*.toml` und `ROOT_ALLOWED`):

| Gruppe | Dienste | Grund laut Datei | Weg zur eigenen uid |
|---|---|---|---|
| **A – Netzkontakt** | `net` | Adressen/Routen setzen, DHCP auf Port 68, wpa_supplicant über den Compat-Läufer | Adress-/Routen-Teil als kleiner Helfer mit `net_admin`; DHCP und WLAN als eigene uid; Port 68 über Recht statt uid 0. Erledigt 04.12.: Dienst mit dem alten Linux-Abbild gestrichen; `netd` (uid 826) macht DHCP und WLAN – siehe „Stand 7.2“ |
| | `verbund` | tauscht Bildschirm und Dateien über root-eigene Dateien der Oberfläche in `/run/ultar` | Oberfläche legt die Dateien für eine Gruppe an; danach eigene uid ohne Recht |
| | `entwickler` | Verwaltungs-Shell über SSH (fast alle Rechte) | nur in Entwicklungsabbildern; im Release nicht enthalten |
| **B – Oberfläche** | `ui` | lädt Treiber, WLAN, Zellen, Pakete, Uhr, Neustart, Apps beenden, fb0 | jede Aufgabe zum zuständigen Dienst über den Bus (`drivers`, `netd`, `launcher`, `foreign`, `settingsd`, `powerd`, `compositor`) |
| **C – System, dauerhaft** | `seat`, `updated`, `compat-bind`, `modem` (`drivers`, `netzregeln`, `ril` am 04.12. gestrichen) | Gerätenoden, A/B-Rohpartitionen, Module, Bind-Mount, Brandmauer, Modem | Kern: Rohpartitionen und Noden mit eigener Gruppe/Recht statt „nur root“; dann eigene uid |
| **D – Handy-Hersteller-HAL** | `fingerabdruck`, `gnss` | Hersteller-HAL in chroot | bleiben vorerst (nur `phone`), abgeschottet in Zelle |
| **E – manuell/Test** | `selftest`, `tontest`, `webtest`, `wifitest`, `shell`, `llm-compat`, `firstboot` | Testläufe, Einmal-Einrichtung | nicht im Release-Abbild oder einmalig vor dem ersten Login |

Erste Umsetzungsschritte: (1) `verbund` – Gruppe für `/run/ultar/shell.fern` und `bildschirm.raw`, Dienst auf eigene
uid; (2) `net` aufteilen – entfallen, Dienst gestrichen (04.12.); (3) Release-Abbild ohne Gruppe E und `entwickler`; (4) `ui` Aufgabe für Aufgabe abbauen.
Offen zu klären: ob `ui` in der Desktop-Ausgabe neben `ultar-desktop` überhaupt noch gestartet wird (beide Dateien
nennen `desktop` in `editions`).

### Stand 7.2 (04.12.2026): Dienste ohne eigenen Benutzer

**Ergebnis:** Im Baum sind noch **vier** Dienste ohne eigenen Benutzer beschrieben: `seat`, `updated`, `firstboot`,
`verbund`. Jeder steht mit drei prüfbaren Angaben in `ROOT_ALLOWED` (`ultar-init/tests/shipped_services.rs`) und
wortgleich in seiner Dienstdatei (`# root:` Vorrecht, `# root-why:` warum kein einzelnes Kern-Recht reicht,
`# root-until:` was fehlen muss, damit root entfällt). Der Test schlägt fehl, wenn ein Dienst ohne Benutzer keinen
Eintrag hat, ein Eintrag keinen root-Dienst mehr hat, ein Grund fehlt oder in der Datei anders lautet. Kein Dienst
hält mehr alle Rechte. In den Release-Abbildern (`tools/vm/make-vmware.sh`, `SERVICES_UP`, eine Liste für PC-Abbild
und Galaxy-A30-Baum) laufen als root nur `seat` und `updated`, im Installationsabbild einmalig `firstboot`.

Gelaufen: Tests von `ultar-init` (dazu vier Gegenproben, bei denen der Test fehlschlagen muss und es tat),
`ultar-busd`, `ultar-logd`, `ultar-check`; `cargo check -p ultar-shell`. **Kein Abbild-Bau, kein Lauf in QEMU oder
am Gerät.** Eine eigene uid hat keiner der Dienste bekommen: für keinen ließ sich ohne Kern-Änderung und ohne
Lauf belegen, dass er danach startet.

| Dienst | Folge | Wer startet ihn | Benutzer oder Grund für root | Was nötig wäre, um root loszuwerden |
|---|---|---|---|---|
| `seat` | root bleibt | Release-Abbild, Installationsabbild, A30-Baum | Besitzer/Modus der Sitz-Noden unter `/dev` (root:seat 0660, `uinput` 0600), Gruppe der Lampen-Datei in `/sys`. Der Kern kennt kein Recht nur dafür; `file_admin` besteht jede Dateiprüfung, eine eigene uid damit wäre nicht weniger als root. Linux (A30): `CAP_CHOWN`/`CAP_FOWNER` gehen beim uid-Wechsel verloren | **Kern:** Recht nur für Besitzer und Modus von Gerätenoden unter `/dev`; für den A30 dazu Rechte als Capabilities über den uid-Wechsel. Dann eigene uid mit diesem einen Recht |
| `updated` | root bleibt | Release-Abbild (nicht A30) | schreibt den inaktiven A/B-Bereich und die Startsteuerung (`ULTAR-BOOTCTL`, `ultar-kernel-a/b`, `ultar-system-a/b`). Der Kern öffnet diese Rohnoden nur für root; `raw_device` kommt dazu, ersetzt root dort nicht | **Kern:** A/B-Noden über eigene Gruppe oder eigenes Recht statt „nur root“. Dann eigene uid (Gruppe 841 gibt es schon) |
| `firstboot` | root bleibt | Installationsabbild, einmal vor dem ersten Login; `installer-e2e.sh` | liest und löscht die Antworten des Installers in `ULTAR-BOOTCTL` (nur root) und übergibt die erste Kontodatei an `authd` (Besitzer 813, braucht `file_admin`) | **Kern:** wie `updated`; dazu übernimmt `authd` seine Kontodatei aus einem Übergabe-Ordner. Dann eigene uid ohne `file_admin` |
| `verbund` | root bleibt | nur die Kern-Testplatte (`tools/kern-test/make-test-disk.sh`), kein Release-Abbild | tauscht Bildschirm und Dateien über `/run/ultar/shell.fern` und `bildschirm.raw`, die `ultar-shell` als root ohne Gruppenzugriff anlegt; schreibt nach `/data/Empfangen`. Hält kein Kern-Recht, braucht nur root als Besitzer dieser Dateien | `ultar-shell` legt die beiden Dateien für eine Gruppe an (oder der Austausch geht über Bus-Aufrufe des Compositors). Dann Benutzer und Gruppe `verbund`. Kein Kern-Recht nötig |
| `compat-bind` | gestrichen | niemand (nur altes Linux-Abbild, A30) | – | kommt `/data/compat` am A30 zurück: Bind-Mount braucht auf Linux `CAP_SYS_ADMIN` über den uid-Wechsel |
| `entwickler` | gestrichen | niemand; den Entwickler-Zugang startet der Kern selbst (`ultar-sshd`, wenn eingeschaltet) | – | siehe „Offen“ 3: `ultar-sshd` läuft außerhalb dieser Liste |
| `fingerabdruck`, `gnss` | gestrichen | niemand (nur altes Linux-Abbild, A30) | – | Skripte bleiben (`tools/android-fp`, `tools/android-gnss`). Neue Dienstdatei nur mit Begründung: Hersteller-Dienste erwarten uid 0, chroot/mount/chmod brauchen Capabilities über den uid-Wechsel oder eine Zelle mit eigenem Benutzer-Namensraum |
| `modem` | gestrichen | niemand (nur altes Linux-Abbild, A30) | – | Programm `ultar-modem` bleibt. Neue Dienstdatei: Gruppe für die Modem-Noden, `mount` als Capability über den uid-Wechsel |
| `llm-compat` | gestrichen | niemand (Rückfall von Hand) | – | `llm` (uid 810) ist der Dienst |
| `ui` | gestrichen | niemand; das Release-Abbild hat kein `ultar-shell`, die Testmedien starten es ohne diese Datei | – | Programm `ultar-shell` bleibt für Installationsmedium und Testplatte |
| `shell` | gestrichen | niemand (Rettungseintrag des alten Abbilds) | – | – |
| `selftest`, `tontest`, `webtest`, `wifitest` | gestrichen | niemand (Testläufe des alten Abbilds), samt `selftest.sh`, `wifitest.sh` | – | – |
| `net`, `drivers`, `netzregeln`, `ril` | gestrichen (erste Runde) | niemand | – | `netd` (uid 826) ersetzt `net`; Mobilfunk am A30 braucht eine neue Dienstdatei für `ultar-ril` (Gruppe für die Modem-Noden, `net_admin` über den uid-Wechsel) |

Mit dem alten Linux-Abbild gestrichen (erste Runde): `scripts/build-initramfs.sh`, `build-pc-image.sh`,
`make-release.sh`, `run-qemu.sh`, `ui-test.py`, der Ordner `editions/` (5 root-Dienste), der Zweig `DESKTOP_IMG` in
`tools/kern-test/make-install-medium.sh`, die initramfs-Schritte und der Lauf `pc-images` in
`.github/workflows/release.yml`. Die Programme `ultar-net`, `ultar-ril`, `ultar-compat`, `zelle`, `ultar-modem`,
`ultar-sshd`, `ultar-shell` und der Bus-Zugang `system.ril` bleiben.

Nachgezogen: Die Intel-Bluetooth-Firmware legt jetzt `tools/vm/bt-firmware.sh` ins Systemabbild (vorher nur im
gestrichenen PC-Abbild-Skript). Updates alter A30-Installationen entfallen (Entscheidung des Inhabers): Ultar Flash
erwartet weiter `ultar-initramfs-aarch64.cpio.gz`, `ultar-shell/src/update.rs` und `rootfs/etc/ultar/update.toml`
suchen weiter `ultar-initramfs-<arch>.cpio.zst` – beides baut niemand mehr, der Code steht mit Vermerk noch da.

**Auf dem Linux-Kern überlebt kein Recht den Wechsel der uid.** Auf dem Ultar-Kern hängen Rechte nicht an der uid
(`isolation/rights.rs`), der Starter lässt genau die erklärten übrig; root ohne `file_admin` besteht dort keine
Dateiprüfung, bleibt aber der Einzige, für den der Kern die A/B-Rohnoden öffnet. Auf Linux setzt der Starter nur
die uid (`ultar-init/src/launch.rs`): ein Dienst mit eigener uid hat dort keine Capability mehr. Linux ist nur noch
der Kern des A30-Baums.

Offen, in dieser Reihenfolge (der Kern wurde nicht geändert):

1. **Kern: Recht nur für Besitzer und Modus von Gerätenoden unter `/dev`** → `seat` mit eigener uid.
2. **Kern: A/B-Rohnoden über Gruppe oder eigenes Recht statt „nur root“** → `updated` und `firstboot` mit eigener uid.
3. **`ultar-sshd` im Release-Abbild:** laut `make-vmware.sh` startet der Kern den Entwickler-Zugang selbst, wenn er
   eingeschaltet ist – also nicht über `ultar-init` und damit außerhalb von `ROOT_ALLOWED` und diesem Test. Mit
   welcher uid und welchen Rechten, ist hier nicht geprüft. Gehört in dieselbe Liste oder unter `ultar-init`.
4. **`verbund`:** Gruppe für die Austauschdateien in `ultar-shell`, dann eigene uid (kein Kern-Recht nötig).
5. **`ultar-init` auf Linux (nur A30):** erklärte Rechte als Capabilities über den uid-Wechsel behalten
   (`PR_SET_KEEPCAPS`, `capset`, Ambient-Satz). Das gibt auf dem A30 auch den rund 30 Diensten mit eigener uid ihre
   erklärten Rechte, die sie dort heute nicht haben. Voraussetzung für Modem, Funk, Fingerabdruck und GNSS am A30.
6. `scripts/make-compat.sh` (Ubuntu-Bereich) hat keinen Aufrufer mehr; für die WLAN-Firmware gibt es im
   Release-Bau keinen Schritt wie für Bluetooth.
