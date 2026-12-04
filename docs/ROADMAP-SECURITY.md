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

Root-Dienste nach Risiko (aus `rootfs/etc/ultar/services/*.toml` und `ROOT_ALLOWED`):

| Gruppe | Dienste | Grund laut Datei | Weg zur eigenen uid |
|---|---|---|---|
| **A – Netzkontakt** | `net` | Adressen/Routen setzen, DHCP auf Port 68, wpa_supplicant über den Compat-Läufer | Adress-/Routen-Teil als kleiner Helfer mit `net_admin`; DHCP und WLAN als eigene uid; Port 68 über Recht statt uid 0. Stand 04.12.: nicht in den Release-Abbildern, dort `netd` (uid 826) – siehe „Stand 7.2“ |
| | `verbund` | tauscht Bildschirm und Dateien über root-eigene Dateien der Oberfläche in `/run/ultar` | Oberfläche legt die Dateien für eine Gruppe an; danach eigene uid ohne Recht |
| | `entwickler` | Verwaltungs-Shell über SSH (fast alle Rechte) | nur in Entwicklungsabbildern; im Release nicht enthalten |
| **B – Oberfläche** | `ui` | lädt Treiber, WLAN, Zellen, Pakete, Uhr, Neustart, Apps beenden, fb0 | jede Aufgabe zum zuständigen Dienst über den Bus (`drivers`, `netd`, `launcher`, `foreign`, `settingsd`, `powerd`, `compositor`) |
| **C – System, dauerhaft** | `seat`, `updated`, `drivers`, `compat-bind`, `netzregeln`, `modem`, `ril` | Gerätenoden, A/B-Rohpartitionen, Module, Bind-Mount, Brandmauer, Modem | Kern: Rohpartitionen und Noden mit eigener Gruppe/Recht statt „nur root“; dann eigene uid |
| **D – Handy-Hersteller-HAL** | `fingerabdruck`, `gnss` | Hersteller-HAL in chroot | bleiben vorerst (nur `phone`), abgeschottet in Zelle |
| **E – manuell/Test** | `selftest`, `tontest`, `webtest`, `wifitest`, `shell`, `llm-compat`, `firstboot` | Testläufe, Einmal-Einrichtung | nicht im Release-Abbild oder einmalig vor dem ersten Login |

Erste Umsetzungsschritte: (1) `verbund` – Gruppe für `/run/ultar/shell.fern` und `bildschirm.raw`, Dienst auf eigene
uid; (2) `net` aufteilen; (3) Release-Abbild ohne Gruppe E und `entwickler`; (4) `ui` Aufgabe für Aufgabe abbauen.
Offen zu klären: ob `ui` in der Desktop-Ausgabe neben `ultar-desktop` überhaupt noch gestartet wird (beide Dateien
nennen `desktop` in `editions`).

### Stand 7.2 (04.12.2026): `net`, `seat`, `drivers`, `netzregeln`, `ril`

Am Code geprüft, **keiner der fünf hat eine eigene uid bekommen**. Gelaufen sind nur die Tests von `ultar-init`;
kein Lauf in QEMU oder am Gerät. Zwei Befunde gelten für alle fünf:

- **Release-Abbilder starten vier der fünf gar nicht.** `tools/vm/make-vmware.sh` (`SERVICES_UP`, eine Liste für das
  PC-Abbild und den Galaxy-A30-Baum) nimmt nur `seat` auf. Als root laufen dort `seat` und `updated` (im
  Installationsabbild dazu einmalig `firstboot`); das hält der Test
  `the_release_image_starts_only_the_seat_and_the_updater_as_root` (`ultar-init/tests/shipped_services.rs`) fest.
  `net`, `drivers`, `netzregeln`, `ril` startet nur noch das alte Linux-Abbild (`scripts/build-initramfs.sh`).
- **Auf dem Linux-Kern überlebt kein Recht den Wechsel der uid.** Auf dem Ultar-Kern hängen Rechte nicht an der uid
  (`isolation/rights.rs`), der Starter lässt genau die erklärten übrig. Auf Linux setzt der Starter nur die uid
  (`ultar-init/src/launch.rs`): ein Dienst mit eigener uid hat dort keine Capability mehr. Jeder der fünf braucht
  auf Linux eine, und Linux ist der Kern des alten Abbilds und des A30-Baums.

| Dienst | Stand | Braucht als root | Was fehlt |
|---|---|---|---|
| `net` | offen (nur altes Linux-Abbild) | `SIOCSIF*`/`SIOCADDRT`, Port 68, schreibt `/run/ultar/resolv.conf` und `/data/ultar/wifi.conf`, startet `wpa_supplicant` über den Compat-Läufer (unshare, mount, chroot), beendet fremde `wpa_supplicant` | In den Release-Abbildern ersetzt durch `netd` (uid 826, `net_admin`, `set_time`). Im alten Abbild erst mit Capability-Weitergabe in `ultar-init` |
| `seat` | bleibt root, kleinster Teil schon abgetrennt | `chown`/`chmod` der Sitz-Noden unter `/dev` (root:seat 0660, `uinput` 0600), Gruppe der Lampen-Datei in `/sys` | Kern: kein Recht nur für Gerätenoden; `file_admin` besteht jede Dateiprüfung, eine eigene uid nähme dem Dienst damit nichts. Linux (A30): `CAP_CHOWN`/`CAP_FOWNER` gingen mit der uid verloren, der Compositor käme nicht an Bildschirm und Eingabe |
| `drivers` | offen (nur altes Linux-Abbild) | `finit_module` über `modprobe` im Ubuntu-Bereich (unshare, mount, chroot), `/sys/module/firmware_class/parameters/path` | Einmal-Dienst, auf Linux ganz root-Arbeit. Die Datei nennt nur `load_driver`; auf dem Ultar-Kern bräuchte derselbe Weg auch `mount` |
| `netzregeln` | offen (nur altes Linux-Abbild) | `nft` (`CAP_NET_ADMIN`), liest `/data/ultar/zellen/netz.toml` | Mit eigener uid würden die Regeln auf Linux nicht gesetzt, „Gerät aus“ gälte nicht. Der Ultar-Kern hat seine eigene Brandmauer und kein nftables |
| `ril` | offen (nur altes Linux-Abbild) | IPC-Noden des Samsung-Modems, Adresse und Routen der Mobilfunk-Schnittstelle | Gruppe für die Modem-Noden und `CAP_NET_ADMIN` über den uid-Wechsel. Nicht im A30-Baum der Release |

Was daraus folgt, in dieser Reihenfolge:

1. **Entscheidung des Inhabers:** bleibt das alte Linux-Abbild (`scripts/build-initramfs.sh`, `build-pc-image.sh`,
   `make-release.sh`)? Fällt es weg, fallen `net`, `drivers`, `netzregeln`, `ril` samt ihren Zeilen in
   `ROOT_ALLOWED` mit weg und Gruppe A ist für `net` erledigt.
2. **`ultar-init` auf Linux:** erklärte Rechte als Capabilities über den uid-Wechsel behalten (`PR_SET_KEEPCAPS`,
   `capset`, Ambient-Satz). Das gibt auf dem A30 auch den rund 30 Diensten mit eigener uid ihre erklärten Rechte,
   die sie dort heute nicht haben – deshalb eine eigene Entscheidung und kein Beifang von 7.2.
3. **Kern:** ein Recht nur für Besitzer und Modus von Gerätenoden unter `/dev`. Erst damit lohnt eine eigene uid
   für `seat`.
