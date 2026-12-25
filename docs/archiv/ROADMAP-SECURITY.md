# Sicherheits-Fahrplan S1–S8

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../README.md)

Stand: 11.12.2026 · geprüft gegen `main` a74941cb0 (Prüfskript `ultar/pruefung.sh` des Laborkerns: Zweig `claude/project-thread-9jjrmd`; S4, S6–S8; „Stand 7.2“: Zweig `claude/project-thread-xyrk2o`; übrige Phasen gegen 8faa4d00) · Art: Plan · Gilt: ja

KM Code Craft · Ultar OS v2 · Fahrplan vom 30.11.2026 · gehört zu [`ARCHITECTURE-DECISION-SECURITY.md`](ARCHITECTURE-DECISION-SECURITY.md)

Eigene Namen S1–S8, weil K1–K8 im Kern-Fahrplan und in `integration/boot-ab.md` schon belegt sind. **Achtung:** `S1…S12` in `OFFEN-PLAN.md`/`DRIVER-TARGETS.md` bezeichnen Treiber-/Server-Punkte (z. B. S9 = Direktstart, S3 = E610), `S-4…S-15` in `review/OFFENE-BEFUNDE.md` Befunde – die Namen sind nicht identisch, immer mit Dokument nennen.
Eine Phase ist erst fertig, wenn ihre Abnahme als Test im CI läuft (`tools/kern-test/ci.sh` oder `cargo test`).

| Phase | Inhalt | Abnahme | Hängt ab von |
|---|---|---|---|
| **S1 Root-Dienste abbauen** | Die 20 Root-Dienste aus `ROOT_ALLOWED` (dazu 5 Dienstdateien der Editionen ohne `user`) auf eigene uid bringen: zuerst die mit Netzkontakt (`net`, `verbund`), dann die Oberfläche `ui`, dann Einmal-/Testdienste. Root-Arbeit in kleine Helfer hinter dem Bus. `entwickler` nur in Entwicklungsabbildern. `harden.rs`: `refuse_root` auf dem Ultar-Kern durchsetzen | `ROOT_ALLOWED` enthält keinen Dienst mit Netzkontakt und nicht `ui`; Test: nach Start des Desktops hat kein Prozess außer `ultar-init` und den gelisteten Einmal-Diensten uid 0 oder `FILE_ADMIN`; Release-Abbild ohne `entwickler` | – |
| **S2 Objekt-Capabilities** | `SCM_RIGHTS` im Kern; ein Freigabe-Dienst reicht Datei-, Ordner- und Geräte-Handles statt globaler Rechte; Kern-Aufruf zum Entzug von Rechten und Handles eines fremden Prozesses (mit eigenem Recht) | Test: App ohne Handle erreicht die Datei nicht; Entzug wirkt sofort bei laufendem Prozess; Handle lässt sich nicht erweitern (nur lesen bleibt nur lesen) | S1 |
| **S3 DMA V2** | IOMMU: eine Domäne je Gerät mit nur seinen Puffern; Fehler-Unterbrechung mit Protokoll; Prüfung am Beelink (2 Einheiten). *Vorstufe 05.12. (Audit): Fail-closed je Einheit über DRHD-Geräte-Scopes, „an“ nur bei allen Einheiten, Abbildung nur der Firmware-RAM-Bereiche, PMR-Zeitüberschreitung als Fehler (`integration/iommu.md` V1b); zweites Audit 05.12. (Zweig `fix/iommu-isolation`, QEMU): 4-KiB-Seiten an unausgerichteten RAM-Rändern statt aufgerundeter 2-MiB-Seiten, eigene Domain-ID und Tabelle je Gerät, keine Grenze von 8 Einheiten (V1c); **V2 gebaut 05.12.** (Zweig `fix/7.12-dma-domaenen`, QEMU): `dma_alloc`/`dma_free` tragen die Puffer in die Domäne des Geräts ein und aus, jede Gerätedomäne bildet nur ihre Puffer und ihre RMRR ab; Treiber der Übergangsliste (WLAN, Intel-/NVIDIA-Anzeige, NPU, USB4) behalten den ganzen RAM in ihrer Domäne (OFFEN-PLAN 7.12); **06.12.: Übergangsliste leer** (alle fünf umgestellt, Programmpuffer von GPU und NPU über `dma_map`/`dma_unmap`), IOTLB-Leerung fail-closed (V2b, QEMU)* | Test: Gerät greift außerhalb seiner Puffer → Fehler protokolliert, Kern läuft weiter; am Beelink belegt; Einheit fällt aus → ihre Geräte ohne Treiber, `sicherheit` nicht „an“ | – |
| **S3b Zufallsdienst** (05.12.2026, Audit; Nachbesserung 05.12.2026 nach zweitem Audit) | `kernel/ultar-kern/src/zufall.rs` + host-getestete Logik `system/core/ultar-zufall`: ChaCha20-DRBG hinter SHA-256-Entropie-Pool, Schlüssel-Löschung je Anfrage, Reseed nach 1 MiB, ein Lock (Unterbrechungen aus). **Jitter nur noch durch Gesundheitstests nach NIST SP 800-90B §4.4** (Repetition Count Test C = 41, Adaptive Proportion Test W = 512/C = 410 für H = 0,5 Bit/Probe, α = 2^-20; Start-up-Test 1024 Proben ohne Kredit; Kredit 1/16 Bit je Probe, Übersammel-Faktor 8; Fehler → Sammlung verworfen, nach 3 Fehlern Quelle aus); vorher galt Jitter allein ungeprüft als 256 Bit. RDSEED/RDRAND: Festwerte (0, `0xFFFF…`) und Wiederholungen → Befehl verworfen. Ungesät gibt der Generator nichts aus: `getrandom` blockiert bzw. `EAGAIN` mit `GRND_NONBLOCK`, `/dev/(u)random` blockiert, Kern-Aufrufer warten; **kein Xorshift-/schwacher Rückfall** | Linux: 18 Host-Tests (`cargo test -p ultar-zufall`); QEMU/TCG 05.12.2026: `-cpu qemu64,-rdrand,-rdseed` → `gesaet, quellen: jitter`, `schutztest` getrandom/urandom ALLES OK; offen: Min-Entropie-Schätzung nach SP 800-90B §6 auf Zielhardware, Prüfung von virtio-rng-Eingaben, Weg „ungesät“ im laufenden Kern nur auf dem Host belegt; Fachdokument `integration/kern-zufall.md` | – |
| **S4 Kern-Speicher und Aufrufe** | KPTI auf betroffenen CPUs; Systemaufruf-Filter je Zelle und Dienst; `prlimit` wirksam; CPU-Grenzen in Speichergruppen | Systemaufruf-Fuzzing ohne Kernabsturz; gefilterter Aufruf → `EPERM`; Grenzen werden gelesen und erzwungen | – |
| **S5 Helfer und Fernsteuerung** | `ultar-agentd` und Fernsteuerung (`ultar-sshd`, `screend`) nur mit erklärten Rechten und Handles; Bestätigung an Aktion **und** Parameter gebunden – *Stand 05.12. (Audit): der Dialog zeigt bei jeder gefährlichen Aktion alle Argumente (Aufgabe/Notiz-Nummer bzw. `all`, App-ID, Ablaufname, Dokument + Werkzeug + Argumente) und bei heiklen Einstellungen Schlüssel + neuen Wert (`agent.action.*` in `locales/agent`); kryptografische Bindung gebaut 05.12. (Zweig `fix/freigabe-aktionsbindung`, Beleg Linux-Tests): SHA-256 über die kanonische Kodierung von Werkzeug + Argumenten (`sysdialog::ActionSubject`, daraus auch der gezeigte Text), der Systemdialog gibt einen Grant mit einmaliger 128-Bit-Nonce (`getrandom`), `ultar-agentd` prüft Digest, Frist (60 s) und verbraucht die Nonce unmittelbar vor der Ausführung (`src/grant.rs`; `docs/integration/ultar-agentd.md`); offen: Protokoll jeder Aktion*; Fernsteuerung vor der Produktion auf Ansehen + bestätigte Eingabe begrenzt. *Ebenso gebaut 05.12. (`OFFEN-PLAN.md` 2.11, erledigt): der Store hält nicht mehr `launcher.admin`; der Starter fragt über `sysdialog.authenticate` (Version 2, an App, Version und Art der Änderung gebunden, Grant geprüft) vor einer neuen App, einem Update mit neuen Rechten und jeder Entfernung (`integration/ultar-launcher.md`)*. *Ebenso 05.12. (Zweig `offen/7.10-7.11-7.6-rechte`, Beleg Linux): der SSH-Schalter `sharing.ssh` und die Schlüsselliste ändern sich nur nach einem geprüften Grant (`ultar-sshd schalter`, `OFFEN-PLAN.md` 7.6); Berechtigungsfragen des Browsers und die Bildschirmfreigabe im Telefon stellt der Systemdialog, nicht die App (7.11); die Kamera hält nur `ultar-camerad`, System-Apps fragen je App (7.10)* | Test: gefährliche Aktion ohne Bestätigung → abgelehnt; nach der Bestätigung geänderte Parameter → abgelehnt; jede Aktion im Protokoll | S1, S2 |
| **S6 Schlüssel** | Hauptschlüssel offline (Hardware-Token oder Rechner ohne Netz); VPS nur mit delegierten, ablaufenden, widerrufbaren Unterschlüsseln; getrennt für Loader, Kern, System, Store-Pakete; Widerrufsliste auf dem Gerät | Test: mit VPS-Unterschlüssel signierter Loader/Kern wird abgelehnt; abgelaufener oder widerrufener Unterschlüssel wird abgelehnt; Rotation ohne Neuinstallation | – |
| **S7 Integrität und Protokoll** | Verity-Wurzel aus dem Slot-Datensatz beim Start prüfen (boot-ab K5); Rollback-Index (TPM oder EFI-Variable) – *gebaut 05.12. im Ultar-Kern (Zweig `offen/7.3-7.5-startkette`, QEMU): der Kern hängt die Systempartition des Slots nur über eine prüfende Blockschicht ein (signierte `verity.conf` gegen den eingebauten Release-Schlüssel, Wurzel = Slot-Datensatz, Fassung ≥ Zähler des Updaters, jeder 4-KiB-Block gegen den SHA-256-Hash-Baum beim Lesen → sonst EIO bzw. Rückfall im Probestart); Release-Kern verlangt Verity, nur der Laborkern startet ungeprüft (`OFFEN-PLAN.md` 7.3a – sichere Variante, Inhaber kann widersprechen); Bauschritt `mkverity.sh`, Signatur auf dem Release-Server (`docs/integration/verity-start.md`). Linux-`stage0` (04.12.) bleibt für die A30-Kette. Offen: Zähler in Hardware (7.3d), Lauf am Gerät*; Hardware-Watchdog – *gebaut 05.12. (QEMU): TCO-Wächter scharf im Probestart, entschärft nach der Bestätigung, Hänger → Neustart → Rückfall (`OFFEN-PLAN.md` 7.5, `integration/boot-ab.md`)*; manipulationsgeschütztes Sicherheitsprotokoll (Rechte, Handles, Netz, Geräte, Helfer) – *Teil gebaut 05.12. (`OFFEN-PLAN.md` 7.8, erledigt): die Kette von `ultar-logd` ist HMAC-SHA-256 mit einem geräteeigenen Schlüssel, den der Dienst beim ersten Start macht (`integration/ultar-service-logd.md`); wer root hat, liest den Schlüssel mit – Schutz gegen Änderung der Protokolldateien allein und gegen kopierte Protokolle* | Test: verändertes System-Abbild startet nicht; ältere Version wird abgelehnt; Protokolleintrag lässt sich nicht unbemerkt löschen | S6 |
| **S8 Secure Boot je Gerät** | PC/Beelink: eigene PK/KEK/db, signierter Loader, TPM-Messung; A30: kein harter Vertrauensanker (offener Bootloader) – im Bedrohungsmodell ausgewiesen | Beelink: unsignierter Loader startet nicht | S6 |

**Stand je Phase (05.12.2026; Offenes mit Nummer in `docs/OFFEN-PLAN.md`):** S1 gebaut bis auf die bewusst als root
belassenen Dienste (unten „Stand 7.2“; OFFEN-PLAN 7.2) · S2 teilweise – Deskriptor-Übergabe am Bus ist gebaut und am
Gerät belegt (`fd_pass`; OFFEN-PLAN 6.1, 9.2), ein Freigabe-Dienst und der Entzug von Rechten fehlen (9.5) · S3 gebaut, am Gerät offen –
jede Gerätedomäne bildet nur ihre Puffer ab, Übergangsliste leer und Fehler-Unterbrechung gebaut seit 06.12. (QEMU, `iommu-fehler.sh` in der CI); Beleg am Beelink fehlt (OFFEN-PLAN 7.12, `integration/iommu.md`), Treiber-Reste 7.18 (`integration/treiber-sicherheit.md`) · S4 teilweise – Prozessor-Schutz gebaut (05.12.,
`integration/kernel-cpu-schutz.md`): je CPU nur die nötigen Gegenmaßnahmen nach CPUID und `IA32_ARCH_CAPABILITIES`,
Übersicht `/proc/ultar/cpu-schutz`; KPTI gebaut (Zweig `fix/7.14-kpti`): eine betroffene CPU (ohne `RDCL_NO`)
bekommt getrennte Benutzer-Seitentabellen mit CR3-Wechsel an jedem Eintritt, PCID wenn vorhanden – QEMU 05.12.2026 ohne
PCID (`-cpu Skylake-Client-v2` und erzwungen), Arrow Lake braucht es laut Intel nicht (OFFEN-PLAN 7.14: PCID-Weg und Gerät offen);
`prlimit` wirksam für NOFILE, AS, NPROC, CPU, FSIZE, STACK (Rest 7.15; Spekulation Rest 7.16); Systemaufruf-Filter gebaut
(05.12.: Profil `app` für App-Zellen und die Dienste `logd`, `bus`, `settingsd`, Abnahme `filtertest` mit Fuzz in
`ci.sh`, QEMU; Reste OFFEN-PLAN 7.13) · S5 teilweise – Bestätigung des Helfers an Aktion und Parameter gebunden (Digest, einmalige Nonce, Frist; gebaut, Linux-Tests 05.12.), Rechte/Handles und Fernsteuerung nicht am Code geprüft · S6: am 05.12. nicht am Code geprüft · S7 teilweise – geprüfter Start und Probestart-Wächter im Ultar-Kern gebaut (QEMU 05.12.), offen 7.3a (Inhaber, Gerät) und 7.3d ·
S8 teilweise – eigene PK/KEK/db, mit db signierter Lader, Kern mit Authenticode und Startabbild-Signatur, TPM-Messung
des gestarteten Abbilds (PCR 9) gebaut und in QEMU geprüft (`integration/secure-boot.md`, `tools/kern-test/secureboot.sh`,
07.12.2026); offen: Einschreiben der Schlüssel auf dem Gerät, Signieren im Release, Abnahme auf dem Beelink (OFFEN-PLAN P3.1).

**Nachtrag 09.12.2026 (Behebungsplan Phasen 1–3, PR #43–#46, #53–#56; Beleg: QEMU-CI auf `main` a74941cb0, Lauf
48379537197; Gerät nirgends):** S4 – SMEP/SMAP sind in der Kern-CI Pflicht (Verstöße provoziert und gefangen), zweiter
Lauf mit KPTI, W^X im Kern ohne Dauer-Ausnahme (`w+x-seiten 0`), ohne NX kein Start; definierter Kernstopp (NMI an die
anderen Kerne, Absturzprotokoll in `UltarAbsturz`, `integration/kernel-stopp.md`); Fehlerrückgabe statt Kernstopp auf
Systemaufruf-, Netz-, Platten- und Treiberpfaden (`unwrap` im Kern 43 → 3); `unsafe` im Kern begründet (Baseline 0;
außerhalb des Kerns seit 10.12.2026 keine geduldete Stelle mehr: `ultar-wm` entfernt, `llama.rs` über `self_cell`) – teilweise, Reste OFFEN-PLAN P1.3, 7.13, 7.15. S6 teilweise – Startabbilder über
Wurzel → Unterschlüssel (`UKS2`, Rollen, Versionsbereich, eingebaute Widerrufsliste), Widerruf von Paket-/Store-Schlüsseln
in `ultar-pkg` und Launcher (nur Linux-Tests); offen: Offline-Wurzel (Schlüsselzeremonie des Inhabers, B-01),
Unterschlüssel für Verity/Manifest/Store, Rotation der Lader-Wurzeln (OFFEN-PLAN P3.4). S7 – Untergrenze mit
TPM-NV-Anker, eigene Untergrenze für `RESCUE.EFI`, System-Untergrenze vom Lader (swtpm); offen: Hardware-TPM am Gerät
(P3.3, 7.3d). S8 – Authenticode in der Release-Kette (`sign-verity.sh`, db-Schlüssel verschlüsselt oder PKCS#11),
Release-Lader und Medium unter Secure Boot geprüft, Veröffentlichungssperre für Laborbauten, Signier-Staging und
Provenance in der CI; offen: echte SB-Schlüssel, Einschreiben am Beelink, dbx/Rotation (P3.1).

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

**Nachtrag 10.12.2026 (Behebungsplan 5.1 und 5.6, SECURITY-AUDIT S-03, S-09; Zweig `claude/project-thread-xyrk2o`):**
Die Entscheidung vom 05.12. (unten) ist für `updated`, `verbund` und `ultar-sshd` überholt – nach der Anweisung des
Inhabers vom 10.12.2026, offene Fragen nach bester Sicherheit selbst zu entscheiden, und dem Behebungsplan. `updated`
läuft als eigener Benutzer 841 und behält nur `raw_device`; der Ultar-Kern öffnet die A/B-Knoten (ULTAR-BOOTCTL,
kernel/system a/b) nur für root oder diesen Benutzer und nur mit dem Recht, den Knoten der gesperrten Datenpartition nie
für 841 (Benutzer statt Gruppe, weil busd und logd Mitglieder der Gruppe 841 sind). Der Verbund der Testplatte läuft als
852 ohne Rechte; die Altoberfläche gibt ihm ihre Austauschdateien über seine Gruppe, der Fehlversuchszähler der
Kopplung wird per Umbenennen geschrieben (geht das nicht, verfällt der Code – sonst unbegrenzte Rateversuche). Die
Sitzungen des Entwicklerzugangs laufen als 851 ohne Rechte (`integration/ssh.md`). Als root bleiben nur `ident`
(`/proc/ultar/ident` nur für uid 0) und einmalig `firstboot` (Antwortsatz in BOOTCTL, Übergabe an authd), je mit Grund in
Dienstdatei und Test. Jeder Dienst außer `launcher` und `foreign` (bauen Zellen) läuft unter dem Systemaufruf-Filter
(S4): `app`, dazu die Dienstprofile `time` (app + `clock_settime`, `netd`) und `mount` (app + `mount`/`umount2`,
`volumed`), die nur mit ihrem Kern-Recht erlaubt sind. Belege: Host-Test `shipped_services.rs` (feste Root-Liste mit
Gründen, feste Liste der 9 Netzdienste ohne root und mit Profil) und strace der Host-Tests (kein von `app` verbotener
Aufruf in den Diensten), Linux 10.12.2026; in der CI prüft QEMU über `/proc/ultar/rechte` (`dienste-e2e`, `init-e2e`),
dass außer Test und init kein Prozess uid 0 hat und jeder Dienst Benutzer, Rechte und Filter seiner Datei trägt; der
A/B-Test startet den Updater als 841 mit Filter (CI ausstehend). Grenze: die Netz-Ausnahme „Gerät aus“ (Gruppe 47900)
gibt init nur Diensten ohne `user` – heute ohne Wirkung (ultar-zellen/nftables in keinem Abbild).

**Entscheidung des Inhabers (05.12.2026):** `updated`, `firstboot`, `verbund` und der Entwickler-Zugang `ultar-sshd`
laufen **bewusst weiter als root**; die Begründungen unten gelten, die genannten Auswege sind keine Arbeit vor der
Freigabe. Der Verbund ist bei der Installation wählbar, eine Lieferung ohne Verbund ist auf Kundenwunsch möglich.
Das alte Linux-Abbild ist gestrichen; Updates alter A30-Installationen entfallen. `seat` mit Benutzer 848 ist in
QEMU und seit dem 05.12. am Gerät belegt (`/proc/ultar/rechte`, Abbild 634cfaa4: `ultar-devd-seat` uid/gid 848,
Rechte-Maske 0x10000 = nur `device_nodes`).

**Klarstellung (05.12.2026, am Code geprüft):** `verbund` meint hier die Dienstdatei des alten Dienstes
`ultar-verbund` (v1; am 24.12.2026 samt Kernteil und Benutzer 852 entfernt). Sie lag nur auf der Kern-Testplatte (`tools/kern-test/make-test-disk.sh`), in keinem
Release-Abbild. Der Verbund der Release-Abbilder ist der Dienst `mesh` (`ultar-mesh`, v2): Benutzer 833, kein
Kern-Recht, untätig bis `mesh.enabled`. „Bei der Installation wählbar“: der Installer hält die Wahl „mesh“ in
`selection.toml` fest; eine Wirkung der Abwahl auf Dienst oder Abbild und ein Bau ohne `ultar-mesh` sind im Baum
nicht zu finden (`OFFEN-PLAN.md` 6.6). `ultar-sshd` steht nicht in `ROOT_ALLOWED` (keine Dienstdatei), sondern in
`KERNEL_STARTED` (unten). Am Gerät ist der Entwickler-Zugang derzeit eingeschaltet (`/data/ultar/entwickler/an`).

**Ergebnis (Stand 04.12.2026 nachts, zweite Runde, Zweig `offen/sshd-seat`):** Im Baum sind noch **drei** Dienste ohne eigenen Benutzer
beschrieben: `updated`, `firstboot`, `verbund`. Jeder steht mit drei prüfbaren Angaben in `ROOT_ALLOWED`
(`ultar-init/tests/shipped_services.rs`) und wortgleich in seiner Dienstdatei (`# root:` Vorrecht, `# root-why:`
warum kein einzelnes Kern-Recht reicht, `# root-until:` was fehlen muss, damit root entfällt). Der Test schlägt fehl,
wenn ein Dienst ohne Benutzer keinen Eintrag hat, ein Eintrag keinen root-Dienst mehr hat, ein Grund fehlt oder in
der Datei anders lautet. Kein Dienst hält mehr alle Rechte. In den Release-Abbildern (`tools/vm/make-vmware.sh`,
`SERVICES_UP`) läuft auf dem Ultar-Kern als root nur noch `updated`, im Installationsabbild einmalig `firstboot`.

**`seat` hat einen eigenen Benutzer** (`seatd`, 848, in keiner Gruppe) mit dem einen neuen Kern-Recht
`device_nodes` (Bit 16, siehe „Kern-Recht `device_nodes`“ unten). Auf Linux (A30-Baum) bleibt der Dienst root
(`root_on_linux = true`, begründet in `LINUX_ROOT_ALLOWED` und als `# root-on-linux:` in der Dienstdatei), weil dort
kein Recht den Wechsel der uid überlebt.

Die erste Runde (04.12. tagsüber) lief ohne Abbild-Bau und ohne QEMU; sie hat nur gestrichen und begründet. Die zweite Runde
(04.12. nachts) hat den Kern geändert und in QEMU belegt – was gelaufen ist, steht unter „Belege der zweiten Runde“.

| Dienst | Folge | Wer startet ihn | Benutzer oder Grund für root | Was nötig wäre, um root loszuwerden |
|---|---|---|---|---|
| `seat` | **eigener Benutzer** (04.12.) | Release-Abbild, Installationsabbild, A30-Baum | Ultar-Kern: Benutzer `seatd` (848), keine Gruppe, einziges Recht `device_nodes` – setzt Gruppe und Modus der Sitz-Noden unter `/dev` (root:seat 0660) und meldet Eingabeknoten neu an. Linux (A30): bleibt root (`root_on_linux`), weil `CAP_CHOWN`/`CAP_FOWNER` beim uid-Wechsel verloren gehen | **A30:** Rechte als Capabilities über den uid-Wechsel (Offen 5), dann entfällt `root_on_linux`. Die Lampen-Datei unter `/sys` setzt der Dienst nur auf Linux (der Ultar-Kern lässt `chown` in `/sys` für niemanden zu) |
| `updated` | root bleibt | Release-Abbild (nicht A30) | schreibt den inaktiven A/B-Bereich und die Startsteuerung (`ULTAR-BOOTCTL`, `ultar-kernel-a/b`, `ultar-system-a/b`). Kern-Stelle: `kernel/ultar-kern/src/rawpart.rs`, `open()` (Zeile 257–259): `!raw_right \|\| euid != 0` → `EACCES` – verlangt wird uid 0 **und** `raw_device`; weder das Recht allein noch eine Gruppe öffnet die Knoten (anders als die Installer-Platten, `open_installer()`, die Benutzer/Gruppe 840 prüfen) | **Kern:** `rawpart::open` nach dem Muster von `open_installer` auf Gruppe 841 + `raw_device` umstellen (eine Zeile). **Beleg fehlt:** `ab-test.sh` startet `ultar-updated` über `ab-agent` als root, nicht über die Dienstdatei – der Lauf mit eigener uid braucht erst einen Test. Dann Benutzer 841 |
| `firstboot` | root bleibt | Installationsabbild, einmal vor dem ersten Login; `installer-e2e.sh` | liest und löscht die Antworten des Installers in `ULTAR-BOOTCTL` (dieselbe Kern-Stelle `rawpart.rs` `open()`: uid 0 und `raw_device`) und übergibt die erste Kontodatei an `authd` (Besitzer 813, braucht `file_admin`) | **Kern:** wie `updated`; dazu übernimmt `authd` seine Kontodatei aus einem Übergabe-Ordner. Dann eigene uid ohne `file_admin`. Solange `file_admin` nötig ist, wäre eine eigene uid kein Gewinn |
| `verbund` | root bleibt | nur die Kern-Testplatte (`tools/kern-test/make-test-disk.sh`), kein Release-Abbild | tauscht Bildschirm und Dateien über `/run/ultar/shell.fern` und `bildschirm.raw`, die `ultar-shell` als root ohne Gruppenzugriff anlegt; schreibt nach `/data/Empfangen`. Hält kein Kern-Recht, braucht nur root als Besitzer dieser Dateien | `ultar-shell` legt die beiden Dateien für eine Gruppe an (oder der Austausch geht über Bus-Aufrufe des Compositors). Dann Benutzer und Gruppe `verbund`. Kein Kern-Recht nötig |
| `compat-bind` | gestrichen | niemand (nur altes Linux-Abbild, A30) | – | kommt `/data/compat` am A30 zurück: Bind-Mount braucht auf Linux `CAP_SYS_ADMIN` über den uid-Wechsel |
| `entwickler` | gestrichen | niemand; den Entwickler-Zugang startet der Kern selbst (`ultar-sshd`, wenn eingeschaltet) | – | steht jetzt in der Liste der vom Kern gestarteten Programme (unten), geprüft durch `ultar-init/tests/kernel_started.rs` |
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
(`isolation/rights.rs`), der Starter lässt genau die erklärten übrig. root ohne `file_admin` besteht dort nur noch
die Prüfungen für Dateien, die root gehören (`perm.rs`, `allows()`: Besitzer-Bits) – und ist der Einzige, für den
der Kern die A/B-Rohnoden öffnet. Auf Linux setzt der Starter nur die uid (`ultar-init/src/launch.rs`): ein Dienst
mit eigener uid hat dort keine Capability mehr. Linux ist nur noch der Kern des A30-Baums.

#### Kern-Recht `device_nodes` (04.12.2026)

17. Recht, Bit 16 (`kernel/ultar-kern/src/isolation/rights.rs`; das Feld ist 64 Bit breit, `ALL` = `0x1ffff`). Die
Prüfung steht in `perm/dev.rs` (`node_admin`, `node_change`) und `perm.rs` (`target`, `chmod_host`, `chown_host`):

| Erlaubt | Nicht erlaubt |
|---|---|
| `chmod`/`chown` auf einem Geräteknoten unter `/dev`, dessen Besitzer/Gruppe/Modus über das Öffnen entscheidet (`input/event*`, `fb*`, `dri/card*`, `null` …) | gewöhnliche Dateien, `/proc`, `/sys`, jeder andere Baum (`EPERM`) |
| Gruppe setzen – nur auf eine Gruppe, der der Halter **nicht** angehört | Besitzer ändern (bleibt root; root als Besitzer öffnet nichts), Knoten an die eigene Gruppe geben |
| Modus setzen – Bits für „alle“ dürfen nur gleich bleiben oder schrumpfen | Bits für „alle“ erweitern, Set-Id-Bits (werden verworfen) |
| Eingabeknoten neu anmelden (`/sys/class/input/eventN/uevent`; vorher `file_admin`) | Knoten, die der Kern selbst bewacht: `/dev/ultar/…` (Dienstknoten mit eigenem Recht, A/B-Rohnoden, Installer-Platten), Terminals `/dev/pts/…` |
| | das Gerät selbst öffnen: der Halter kommt durch nichts, was er setzt, an ein Gerät |
| | alles aus einer Zelle heraus: in einer eingeengten Sicht gilt das Recht nicht (`zellbind`: `EPERM`) |

Wer es halten darf, steht fest in `ultar-init` (`DEVICE_NODE_SERVICES = ["seat"]`); der Launcher lehnt es für Pakete
ab (`INTERNAL_RIGHTS`). `PR_CAPBSET_DROP(CAP_CHOWN)` gibt es mit ab. Restrisiko: Der Halter kann Knoten wie
`/dev/null` für alle sperren (Störung, kein Zugewinn) und Sitz-Knoten einer fremden Gruppe geben (braucht einen
zweiten übernommenen Dienst in dieser Gruppe).

#### Vom Kern selbst gestartete Programme

Der Kern startet Programme über genau drei Aufrufe (`proc::spawn`, `spawn_hintergrund`, `spawn_init`); jedes
beginnt als uid 0 mit allen 17 Rechten (`isolation/mod.rs`, `Isolation::initial`). Die Liste `KERNEL_STARTED` in
`system/core/ultar-init/tests/kernel_started.rs` führt jede Aufrufstelle mit Bedingung und Begründung; der Test
liest die Kern-Quellen und schlägt fehl, wenn eine Stelle dazukommt, wegfällt, ein vierter Startaufruf entsteht
oder der Entwickler-Zugang nicht mehr hinter seinem Schalter steht.

| Programm | Aufruf (Datei) | Startet wann | Warum root mit allen Rechten |
|---|---|---|---|
| `ultar-init` (PID 1) | `spawn_init` (`start.rs`: `init_starten`, gerufen von `install.rs` und `start::sitzung`; dazu der Befehl `init` der Konsole eines Testkerns) | installiertes System mit `/etc/ultar/session` = `init`, nach seinem Ende höchstens dreimal hintereinander neu | Dienstverwalter: gibt jedem Dienst Benutzer und Rechte seiner Dienstdatei und legt den Rest ab |
| `ultar-shell` | `spawn` (`start.rs`: `desktop_starten`) | nur wenn kein Dienstverwalter startete und ein Bildschirm da ist (Installationsmedium, Testplatte) | das Release-Abbild enthält kein `ultar-shell` |
| beliebiges Programm von der Kern-Konsole | `spawn` (`shell.rs`: `run_program`) | nur Testkern (cargo-Feature `konsole`) und nur bei offener Konsole (`console_open`) | im ausgelieferten Kern nicht enthalten (`konsole_aus.rs`; `tools/release/check-kern-konsole.sh`, `konsole-zu.sh`) |
| **`ultar-sshd`** (Entwickler-Zugang, Port 2222) | `spawn_hintergrund_als` (`start.rs`: `entwickler_starten`) | nur mit Schalter: `/etc/ultar/entwickler` (Entwicklungsabbild) oder `/data/ultar/entwickler/an`, und kein `…/aus` (`fs::developer`); lauscht erst, wenn ein Schlüssel erlaubt ist | gewollte root-Shell des Entwicklers: Sitzungen laden Treiber, schreiben die Kern-Partition, starten neu; Rechte können nur schrumpfen, also hält der Lauscher, was eine Sitzung braucht. Ausgeliefert ohne Schalter: startet nicht |
| `/bin/sh` (Aufzeichnung des Fern-Tests) | `spawn_hintergrund` (`ferntest.rs`) | nur Laborkern (cargo-Feature `ferntest`) **und** Datei `ultar/ferntest` auf einer Startpartition | im ausgelieferten Kern nicht enthalten (`ferntest_off.rs`); jeder Kernbau prüft es an der Kerndatei: Kennung `ULTAR-KENNUNG:FERNTEST=AUS` verlangt, die des Laborkerns verboten (`tools/release/check-kern-ferntest.sh` in `scripts/build-kern.sh`, `tools/vm/make-vmware.sh`, `tools/release/build-release.sh`, CI-Kernprüfung `tools/kern-test/ci.sh`; Linux 05.12.2026) |
| `/bin/sh` mit dem Prüfskript des Labors (`ultar/pruefung.sh`) | `spawn_hintergrund` (`ferntest.rs` `pruefung`), einmal je Start, uid 0 mit allen Rechten | nur Laborkern (cargo-Feature `ferntest`) **und** `ultar/ferntest` **und** `ultar/pruefung.sh` (UTF-8, höchstens 16 KiB) auf einer Startpartition; Ausgabe `/data/ultar/ferntest/pruefung.txt` | Prüfweg für WLAN beitreten, `ulaunch`, Browser-Engine und `ultar-ctl`, seit die SSH-Sitzung (uid 851) ohne Rechte und Systembus läuft (OFFEN-PLAN 5.1, 11.12.2026); das Release-Abbild bleibt unverändert, der ausgelieferte Kern liest die Datei nie (`ferntest_off.rs`, Kennung wie oben). Wer die Startpartition beschreiben kann, kann ohnehin den Kern tauschen |
| Kern-Prüfprogramme (`kerntest`, `rechtetest` …) | `spawn` ×4 (`selftest.rs`) | nur mit `ultar-kern/selbsttest.txt` auf der FAT-Startpartition oder Feature `remote-test` | Selbsttest der Testabbilder; im Release weder Datei noch Programme |

#### Entwickler-Zugang `ultar-sshd`: wie er läuft

Festgestellt am Quelltext, am Testgerät (192.168.100.70, nur lesend) und in QEMU (`ssh-e2e.sh`, Schritt i):

| Frage | Befund | Beleg |
|---|---|---|
| uid, Gruppe, Rechte des Dienstes | uid 0, gid 0, alle Rechte (`1ffff`), Ressourcen-Gruppe 1 (`SYSTEM`) | `start.rs` `entwickler_starten` → `proc::spawn_hintergrund`; Gerät: `/proc/ultar/rechenzeit` zeigt `ultar-sshd` pid 2 Gruppe 1; QEMU: `/proc/ultar/rechte` |
| Als wer laufen Sitzungen | uid 0, alle Rechte (erben vom Dienst; kein Benutzerwechsel, der Anmeldename wird nicht ausgewertet) | Gerät: `id` → `uid=0(root) gid=0(root)`; `ultar-sshd/src/main.rs` `starten()`; QEMU: `UltarRights: 1ffff` |
| Wann startet er | nur wenn `fs::developer()` beim Start des Kerns gilt und das Programm da ist; kein Laborbau nötig. Ohne Schalter kein Prozess, kein offener Port in der Brandmauer | `start.rs`, `fs.rs`; QEMU: `ssh-e2e.sh` Schritt j (Abbild mit Programm und Schlüssel, ohne Schalter) |
| Wer darf sich anmelden | nur öffentliche Schlüssel aus `/data/ultar/entwickler/authorized_keys` (Ordner root 0700) und `/etc/ultar/entwickler.keys`; kein Kennwort, keine Tastatur-Abfrage | `main.rs` `erlaubte_schluessel`, `MethodSet` nur `PublicKey`; QEMU: fremder Schlüssel und Kennwort abgewiesen |
| Werkzeuge | `kernlog`, `info` immer; Bildschirmfoto, Tippen, Wischen, Fernbild nur mit `sharing.remote_control = true` (bei jedem Befehl gelesen) | `ultar-sshd/src/steuern.rs`, `fernbild.rs` |

Nicht verringert, mit Grund: Ein Lauscher mit eigenem Benutzer könnte keine root-Sitzung mehr starten (Rechte
schrumpfen nur). Eine Trennung in rechtlosen Lauscher und privilegierten Helfer wäre nur dann ein Gewinn, wenn der
Helfer die Anmeldung selbst nachprüft (Signatur über die Sitzungskennung); das gibt `russh` dem Dienst nicht
heraus. Bis dahin gilt: root ist für den Entwickler-Zugang gewollt, er steht in der Liste und startet ausgeliefert
nicht.

**Offener Befund daraus:** Ein Dienst mit uid 0 ohne `file_admin` (`updated`) darf in root-eigene Ordner
schreiben, also auch `/data/ultar/entwickler/an` und `authorized_keys` anlegen – nach dem nächsten Neustart wäre
das eine root-Shell mit allen Rechten. Das schließt erst `updated` mit eigener uid (Offen 1).

#### Belege der zweiten Runde (04.12.2026, Bauserver, QEMU)

Alle Läufe mit dem Kern dieses Zweigs (`IMG=1 scripts/build-kern.sh`), eigene Variablen-Datei.

| Lauf | Ergebnis | Belegt |
|---|---|---|
| `rechtetest` (in der Grundprüfung) | `RECHTETEST: ALLES OK`, 20 Prüfungen „Knoten“ | mit `device_nodes` (uid 848): `chmod` 0666→0660 und `chown` root:812 auf `/dev/random` gehen; Besitzer ändern, eigene Gruppe, Bits für alle erweitern, gewöhnliche Datei, `/dev/ultar/uinput`, `/proc/uptime` → `EPERM`; Halter öffnet das Gerät nicht (`EACCES`), Mitglied der Gruppe öffnet es; ohne das Recht nichts, auch keine Neuanmeldung über `uevent` |
| Grundprüfung aus `ci.sh` (erster Start, `qtest.py` mit `busck`) | 13 von 13 Zeilen | `kerntest`, `busck`, `zelltest`, `rechtetest`, `geraetetest`, `weckertest`, `spawntest`, `fenstertest`, `bttest uinput`, `avxtest`, `schutztest`, `fdtest`, alle Geräte mit Treiber |
| `zell-bind-e2e.sh` | `ZELL-BIND: ALLES OK` | eine Zelle, die `device_nodes` behalten hat, ändert keinen Geräteknoten (`EPERM`) |
| `desktop-e2e.sh` | `DESKTOP: ALLES OK` | `seat` läuft als uid 848, meldet `kept`; `/dev/fb0` und 4 Eingabeknoten sind root:812 0660 (neue Prüfung in `desktoptest`); Compositor zeigt, Sperre, Tastatur gehen |
| `dienste-e2e.sh` | `DIENSTE: ALLES OK` | 12 Dienste, jeder endet mit Code 0 |
| `ssh-e2e.sh` | `SSH: ALLES OK` | wie bisher (Befehl, scp, sftp, fremder Schlüssel und Kennwort abgewiesen); neu: Sitzung und Dienst uid 0 mit `1ffff`; Abbild ohne Schalter: kein Start, Port 2222 stumm; Abbild mit `/data/ultar/entwickler/an`: erreichbar |
| `konsole-zu.sh` | `KONSOLE-ZU: ALLES OK (17 checks)` | installiertes System ohne Entwickler-Zugang: Kern-Konsole zu |
| `devd-qemu.sh`, `grenztest` | `DEVD-QEMU: ALLES OK`, `GRENZTEST: ALLES OK` | `ultar-devd-seat --once` als root; Rechte-Maske `0x1ffff` in den Prüfprogrammen |
| `cargo test` | `ultar-init`, `ultar-service`, `ultar-launcher`, `ultar-devd`, `ultar-check`, `ultar-busd`, `ultar-logd`, `ultar-desktop` grün | `shipped_services.rs` (11 Tests), `kernel_started.rs` (3 Tests) |

Nicht gelaufen: A30 (Linux) – dort ändert sich nichts (`root_on_linux`), belegt nur durch den Test in
`start_tests.rs`. Echte Hardware: in dieser Runde keine (`seat` am Gerät: 05.12., siehe oben). `ab-test.sh`, `installer-e2e.sh`: nicht gelaufen (`updated`, `firstboot`
unverändert bis auf den Begründungstext).

Offen, in dieser Reihenfolge:

1. **`updated` mit eigener uid** (schließt auch den Befund oben): `rawpart::open` auf Gruppe 841 + `raw_device`,
   ein Test, der `ultar-updated` über seine Dienstdatei startet, dann Benutzer 841. Danach `firstboot`
   (`authd` übernimmt die Kontodatei aus einem Übergabe-Ordner).
2. **`ultar-sshd` trennen** (S5): rechtloser Lauscher, Helfer prüft die Signatur selbst. Schalter `sharing.ssh`
   über den Bus gebaut 05.12.2026 (`OFFEN-PLAN.md` 7.6, Beleg Linux): eigener Dienst `system.sshd` (Benutzer 850),
   Einschalten und Schlüsselliste nur nach Systemdialog-Grant, Anzeige am Sperrbildschirm; Rest 7.6a. Strenge
   Prüfung der Schlüsseldateien (Besitzer root **oder 850**, nicht für andere schreibbar) im Dienst.
3. **Rechte in `/proc`:** `/proc/<pid>/status` zeigt jetzt die echten Kennungen und `UltarRights`,
   `/proc/ultar/rechte` alle Prozesse – ein Test „nach dem Start des Desktops hält kein Prozess außer den
   gelisteten uid 0 oder Rechte“ (Abnahme S1) lässt sich darauf bauen.
4. **`verbund`** (v1, nur Kern-Testplatte, kein Release-Abbild)**:** Gruppe für die Austauschdateien in `ultar-shell`, dann eigene uid (kein Kern-Recht nötig).
5. **`ultar-init` auf Linux (nur A30):** erklärte Rechte als Capabilities über den uid-Wechsel behalten
   (`PR_SET_KEEPCAPS`, `capset`, Ambient-Satz). Das gibt auf dem A30 auch den rund 30 Diensten mit eigener uid ihre
   erklärten Rechte, die sie dort heute nicht haben. Voraussetzung für Modem, Funk, Fingerabdruck und GNSS am A30.
6. `scripts/make-compat.sh` (Ubuntu-Bereich) hat keinen Aufrufer mehr; für die WLAN-Firmware gibt es im
   Release-Bau keinen Schritt wie für Bluetooth.
