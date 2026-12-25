# Hardware-Prüfung Ultar OS – Prüfliste A bis Z mit Berichtsvorlage

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../README.md)

Stand: 21.12.2026 (Labor und Labor+: Rollback-Nummer des Laborkerns, `RESCUE.EFI` beiseite, Hilfsprogramme in `/boot/efi/bin`, HW-13 Teil 2, Zweig `offen/hw13-geraet-teil2`) / 13.12.2026 · geprüft gegen `main` 5f25456e (X7: Zweig `claude/project-thread-irjzsb` auf `main` 41b7fef; 0.4 „Labor+“, D3, E2, F2, Anhang B: Zweig `claude/project-thread-9jjrmd`, PR #100); A3, C5, C15, E2, E3, F5, G5, G8, G9, I2, K4, K5, Q1, T1 und Anhang B nach dem Gerätebericht HW-3 gegen `main` 8d7b36cb (Zweig `claude/project-thread-masay7`); B5, C1, C15, E1, E3, F12, G4, I3, K1, Z1 nach dem Gerätebericht HW-8d7b36cb gegen `main` eaf94e2a (HW-5, derselbe Zweig); A3, B4, C1, E3, F9, G8, I3, K4, Q1, T1 und Anhang B (T1) nach dem Gerätebericht HW-5f70e717 gegen `main` 5f70e717 (HW-6, derselbe Zweig); C1, D2, E3, I3, K4, T1 und Anhang B (K4) nach dem Gerätebericht HW-7 gegen `main` 937be42f (Zweig `claude/project-thread-pcqd38`) · Art: Regel · Gilt: ja (für jeden Stand ab `main` 5f25456e; ersetzt die Fassung für 0.9.5 vom 10.12.)

Diese Anleitung sagt dem Prüfer (Agent auf dem Bau-Rechner .68 oder dem Inhaber), **was** am Beelink GTi15 Ultra
(server3) zu prüfen ist, **auf welchem Weg** (Agent allein, Laborkern, Person am Gerät), **wie** (Befehl oder
Bedienschritt) und **was** herauskommen muss. Sie ist zugleich die feste Vorlage für den Bericht (Anhang A): jeder
Punkt dieser Liste erscheint dort genau einmal. Ergebnisse gehören nach den Regeln in `docs/README.md` in
`STAND.md`, `OFFEN-PLAN.md`, `TREIBER-STAND.md` und `PRE-PRODUCTION-READINESS.md` (Zeile „Hardware“), nicht in dieses
Dokument.

Grundlagen: `OFFEN-PLAN.md` (alle Zeilen mit „Gerät“ in der Spalte „Wo“), `STAND.md` 1.0/1.0b, `TREIBER-STAND.md`
(Freigabeliste Beelink B1–B14), `PRE-PRODUCTION-READINESS.md`, `PRE-PRODUCTION-REMEDIATION-PLAN.md` (Phasen 5/6), die
Beelink-Prüfliste der App-Welle 4 (PR #96, W4.1–W4.17), die Prüfliste Konto/Portal (PR #88, Schritte 1–9),
`integration/wlan.md` („Datenpfad am Gerät“), `integration/ssh.md`, der Gerätebericht zu `main` e65fb01f vom
11.12.2026.

## 0. Regeln für den Prüfer (verbindlich)

### 0.1 Ablauf

1. Die Abschnitte **A bis Z der Reihe nach**, innerhalb eines Abschnitts die Punkte der Reihe nach.
2. Punkte mit „Wer“ = **Person** oder **Inhaber** überspringt der Agent im ersten Durchgang und trägt sie sofort
   mit dem Vermerk „wartet auf Person“ in den Bericht ein. Sie werden gesammelt in **einem** Termin mit der Person
   abgearbeitet (Abschnitt Z, Punkt Z3). Was danach noch fehlt, ist `NICHT GEPRÜFT` mit Grund `P` oder `I`.
3. **Jeder Punkt bekommt genau eine Berichtszeile.** Kein Punkt wird ausgelassen, zusammengelegt, umbenannt oder
   umformuliert. Beobachtungen außerhalb der Liste kommen unter „Zusätzliche Befunde“ mit eigenen Nummern ZB1, ZB2, …
4. **Befehle wörtlich.** Musste ein Befehl geändert werden (anderer Pfad, andere Zahl), steht im Bericht der
   wirklich ausgeführte Befehl und im Abschnitt „Abweichungen“ der Grund.
5. **Nichts schönen.** `PASS` nur, wenn alles unter „Erwartet“ gesehen wurde. Teilweise erfüllt ist `FAIL` mit
   Angabe, was fehlt. Eine Vermutung zur Ursache wird als „Vermutung“ markiert, nie als Befund.
6. Nach einem `FAIL` geht es mit dem nächsten Punkt weiter, außer bei den Toren in 0.6.
7. Keine Änderung am Code, kein Commit und kein Push auf `main`. Laborkerne, Laborabbilder und Laborbündel nie
   weitergeben und nie in `out/release/` legen. Kennwörter und Schlüssel nie in Logs, Bildschirmfotos oder den
   Bericht (dort `***`).
8. Am Ende startet server3 wieder Ubuntu und hat den **Release-Kern** im Ultar-Slot (Z1). Ohne Z1 ist die Prüfung
   nicht abgeschlossen.

### 0.2 Welcher Stand

Geprüft wird `main` ab 5f25456e (darin #95, #96, #97). Ist `main` neuer, nennt der Bericht `git rev-parse HEAD` und
`git log --oneline 5f25456e..HEAD`. Die Änderungen aus der Sitzung „Befunde der
Hardware-Prüfung beheben“ (Hänger im Schritt `grenztest` des Fernprüfkerns, Diagnose der WECKERTEST-Zeile, Prüfweg
„Labor+“ nach 5.1) kommen mit PR #100; ob sie da sind, stellt A4 fest. Der Fehler `SPAWNTEST … setpgid auf den Elternteil: ESRCH` aus dem
Bericht zu e65fb01f lag am Test und ist mit #95 (ca0b6f07) behoben: erwartet wird `SPAWNTEST: ALLES OK`.

### 0.3 Geräte

| Kürzel | Gerät | Rolle |
|---|---|---|
| G1 | Beelink GTi15 Ultra „server3“ (Core Ultra 9 285H, Arc 140T, 2× NVMe, E610, BE200, NPU), Ubuntu + Ultar | Prüfling |
| G2 | Bau-Rechner .68 (192.168.100.68) | Bauen, QEMU/KVM, Gegenstelle im Netz, Ablage der Logs und des Berichts |
| PC | Rechner des Inhabers (Windows, WSL) | Stick schreiben, VMware-Maschine, zweites Gerät im Verbund, `pdfsig` |
| VPS | Konto- und Portal-Server | nur der Inhaber (Abschnitt V) |

### 0.4 Prüfwege (Spalte „Weg“)

| Weg | Was | Wer | Belegstufe im Bericht |
|---|---|---|---|
| Bau | auf G2 bauen, Host-Tests (`cargo test`) | Agent | Linux / gebaut |
| KVM | QEMU/KVM auf G2 (`tools/kern-test/*`) | Agent | QEMU/KVM |
| KVM-G1 | `kvm-on-target` auf G1 unter Ubuntu (echter Prozessor, alle Kerne, echtes SMBIOS) | Agent | QEMU/KVM (G1) |
| Ubuntu | G1 unter Ubuntu als root: Platten schreiben und zurücklesen, `remote-boot.sh`, `efibootmgr`, `mokutil`, `e2fsck`, UEFI-Variablen | Agent | – (Vor- und Nacharbeit) |
| Fern | Fernprüfkern `remote-test` einmal direkt gestartet (`remote-boot.sh`); kehrt selbst zu Ubuntu zurück | Agent | Gerät (Labor) |
| Labor | Laborkern `verity-labor ferntest` in `ultar-kernel-a`, Datei `ultar/ferntest` mit Frist und `kalt` auf der Startpartition der Ultar-Platte; Prüfung per SSH als uid 851. Den Laborkern **mit der Rollback-Nummer des installierten Abbilds** signieren (`kern-sign --version`, aus dem Anhang von `ultar-kernel-a` gelesen), nie höher – sonst hebt der Lader die Untergrenze für immer an und das installierte Abbild startet nicht mehr (`integration/boot-ab.md`, `STAND.md` 1.1m); für den Lauf `\EFI\ULTAR\RESCUE.EFI` beiseitelegen, dann kehrt ein abgelehnter Kern zur Firmware (Ubuntu) zurück | Agent | Gerät (Labor) |
| Labor+ | wie Labor, dazu `ultar/pruefung.sh` auf der Startpartition (UTF-8, höchstens 16 KiB, ohne NUL – sonst nennt das Kernprotokoll den Grund und das Skript läuft nicht; ein Kern vor dem 21.12.2026 führte Skripte über 4 KiB nicht aus, `sh: Bad address`; `rechtetest` und `grenztest` brauchen `hallo`, `ausbruch` und sich selbst in `/boot/efi/bin`): der Laborkern startet es einmal in `ferntest::starten` nach dem Einhängen als root mit allen Rechten, Ausgabe in `/data/ultar/ferntest/pruefung.txt` (0644 im Ordner 0755, für die SSH-Sitzung 851 lesbar; erste Zeile `start <uptime>`, letzte Zeile `ende rc=<n> <uptime>`; Vorlage: Anhang B). Nur wenn A4 `PASS` | Agent | Gerät (Labor) |
| Release | Release-Kern über den Lader (Normalstart) | Person für den Rückweg | Gerät |
| Konsole | Terminal-App an G1 (die Kern-Konsole gibt es seit 23.12.2026 nur noch in Testkernen): eine Person tippt die vorgegebenen Befehle, gibt Ausgabe oder Foto zurück | Person | Gerät |
| Hand | Person bedient G1 (Klicks, Stecker, Bildschirm ansehen, Ton hören) | Person | Gerät |
| Inhaber | nur der Inhaber (BIOS, Secure-Boot-Schlüssel, Strom ziehen, Drucker, zweites Gerät, VPS) | Inhaber | Gerät |

Grenzen, die selbst Prüfgegenstand sind: Seit 5.1 (S-03) läuft jede SSH-Sitzung als **uid 851 ohne Rechte**, ohne
Zugang zum Systembus, ohne Neustart (`integration/ssh.md`). Über SSH (Weg Labor) gehen nur Lesen und Programme ohne
Rechte. Was Bus, root oder Neustart braucht (WLAN beitreten, `ulaunch`, `ultar-ctl`, `uupdate`, Browser, `ulog`),
läuft über **Labor+**, sonst über **Konsole** mit Person. Diese Grenzen werden nicht umgangen (nichts an Rechten,
Gruppen oder Dateien von Ubuntu aus verbiegen außer A6). Ein Release-Kern kehrt ohne Person nicht zu Ubuntu zurück:
Weg Release nur im Termin mit Person (Z3), Ende über das Ein/Aus-Menü (Punkt M8).

### 0.5 Ergebniswerte und Gründe

`PASS` – alles unter „Erwartet“ gesehen · `FAIL` – abweichend (Befund mit Log) · `NICHT GEPRÜFT` – nur mit einem
dieser Gründe:

| Grund | Bedeutung |
|---|---|
| `P` | eine Person am Gerät war nötig und nicht da |
| `I` | nur der Inhaber kann es (BIOS, Schlüssel, VPS, Strom, zweites Gerät) |
| `H:<was>` | Hardware oder Zubehör fehlt (z. B. `H:SD-Karte`, `H:Drucker`) |
| `B:<ID>` | blockiert durch das `FAIL` von Punkt `<ID>` |
| `W` | Prüfweg fehlt auf diesem Stand („Labor+“ nicht auf `main`, siehe A4) |
| `Z` | Zeit: nur zulässig, wenn sonst Z1 nicht mehr erreichbar wäre |

„Bekannt“ unter „Erwartet“ heißt: die Lücke steht in `OFFEN-PLAN.md`; `PASS`, wenn das Gerät sie genau so zeigt,
`FAIL`, wenn mehr oder anderes fehlt.

### 0.6 Tore und Abbruch

1. Abschnitt B (Bau, B1–B4) scheitert → C bis Y `NICHT GEPRÜFT` mit `B:<ID>`; Bericht trotzdem vollständig abgeben.
2. G1 kehrt nach einem Lauf „Fern“, „Labor“ oder „Labor+“ nicht von selbst zu Ubuntu zurück (Frist + 2 min) →
   nichts weiter versuchen, Inhaber informieren (Ein/Aus-Knopf), Stand und letzte Zeilen von `ultar/kernlog.txt` in
   den Bericht.
3. Auf der Ubuntu-Platte nur: `/root/hw<k>/`, der Checkout für D1 samt den Paketen, die `target-stage1.sh`
   installiert, und was `remote-boot.sh` auf der EFI-Partition anlegt und mit `collect`/`cleanup` wieder entfernt.
   Installation (Abschnitt O) nur auf eine Platte, die der Inhaber ausdrücklich freigibt.
4. Startet der Laborkern nicht bis SSH (F2 `FAIL`) → G bis L als `B:F2`; die Gründe aus `ultar/kernlog.txt` und den
   UEFI-Variablen `UltarKernLog0..2` lesen (Weg Ubuntu).

### 0.7 Logs und Ablage

`<k>` = die ersten 8 Zeichen von `git rev-parse HEAD`. Auf G2 `/root/hwv-<k>/logs/<ID>.txt` (eine Datei je Punkt,
Bildschirmfotos `<ID>.png`), Kerne unter `/root/hwv-<k>/kerne/`, Bericht `/root/hwv-<k>/BERICHT.md`. Auf G1
(Ubuntu) `/root/hw<k>/logs/`. Aus Ultar: `/data/ultar/ferntest/*` (Laborkern), `ultar/kernlog.txt` der
Startpartition, `/proc/ultar/protokoll`.

## A – Vorbereitung und Stand

| ID | Wer | Weg | Schritt / Befehl | Erwartet | OP |
|---|---|---|---|---|---|
| A1 | Agent | Bau | `git fetch origin && git checkout --detach origin/main`; `git rev-parse HEAD`; `git log --oneline 5f25456e..HEAD` | HEAD ist 5f25456e oder neuer; neuere Commits stehen im Bericht | – |
| A2 | Agent | Bau | `cat tools/release/VERSION`; `grep -A1 '^\[workspace.package\]' Cargo.toml`; `git status --short` | beide Versionen gleich (zurzeit `0.9.5`), Baum sauber | – |
| A3 | Agent | Bau | `bash tools/kern-test/runner-prep.sh` (ohne Paketnamen: das Skript prüft dann die Paketliste des Kern-Jobs, u. a. `python3-virt-firmware` für `virt-fw-vars` und `swtpm`; Zeile `prep: no packages named - the kernel job's list (N packages)`) | Pakete und `/dev/kvm` da, Ende ohne Fehler; fehlt ein Paket, mit `NEED_SUDO=1` nachinstallieren lassen und erneut prüfen. Seit HW-6 installiert das Skript auch, wenn `apt-get update` an einer fremden Paketquelle scheitert (Zeile `prep: apt-get update reported a problem … installing with the lists there are` ist kein Fehler) | – |
| A4 | Agent | Bau | Prüfweg „Labor+“ vorhanden? `grep -c 'pruefung' kernel/ultar-kern/src/ferntest.rs` und den Kommentar dort lesen | `PASS`: Zahl > 0, Datei- und Ausgabename wie in 0.4 (sonst die Namen aus `ferntest.rs` nehmen und in „Abweichungen“ nennen). Zahl 0 → `NICHT GEPRÜFT (W)`; alle Punkte mit Weg „Labor+“ dann über „Konsole“ im Termin Z3 | 5.1 |
| A5 | Agent | Ubuntu | auf G1: `tools/kern-test/remote-boot.sh check`; `mokutil --sb-state`; `lsblk -f`; `efibootmgr -v` | „OK – suitable“; Secure Boot aus; Ubuntu- und Ultar-Platte benannt; Bootreihenfolge (Ubuntu zuerst) im Log | – |
| A6 | Agent | Ubuntu | Entwicklerordner auf der Ultar-Datenpartition (unter Ubuntu eingehängt): `stat -c '%u %a %n' <ultar-data>/ultar/entwickler <ultar-data>/ultar/entwickler/*` | Ordner `850 700`, Dateien `850 600` (wie `ultar-firstboot` sie anlegt, `integration/ssh.md`); sonst einmal so setzen und im Bericht nennen | 5.1 |
| A7 | Agent | Ubuntu+Bau | Log-Ordner nach 0.7 anlegen; auf G1 `uptime; free -g; sensors` (falls vorhanden) | angelegt; Ausgangswerte im Log | – |

## B – Bau und Host-Tests (G2)

| ID | Wer | Weg | Schritt / Befehl | Erwartet | OP |
|---|---|---|---|---|---|
| B1 | Agent | Bau | Laborkern: `FERNTEST_LABOR=1 KERN_FEATURES="verity-labor ferntest" bash scripts/build-kern.sh`, Kerndatei nach `kerne/labor.efi` kopieren | Bau ohne Fehler; `KERN-FERNTEST: Laborkern (FERNTEST_LABOR=1)` | 7.1b |
| B2 | Agent | Bau | Release-Kern danach: `IMG=1 bash scripts/build-kern.sh`, Kerndatei nach `kerne/release.efi` | `KERN-FERNTEST: OK (ohne ferntest)`; `out/ultar-kern-esp.img` entsteht | 7.1b, 7.3a |
| B3 | Agent | Bau | `INTEL_FIRMWARE=1 bash tools/vm/make-vmware.sh` | `MAKE-VMWARE: ALLES OK`; Zeile `intel-firmware: … MiB in /lib/firmware`; GuC (`i915/mtl_guc_70.bin`), NPU (`intel/vpu/vpu_37xx_v1.bin`) und WLAN-Firmware im Systembaum | 4.21 |
| B4 | Agent | Bau | `INTEL_FIRMWARE=1 bash tools/release/build-release.sh`; danach `sha256sum -c` auf jede erzeugte `.sha256` | `out/release/ultar-os-<version>-installer-x86_64.img.xz`, `.sha256`, Update-Ordner `out/release/update-*/`; alle Prüfsummen OK; `build-release.sh` lehnt keinen Kern ab. Seit HW-6 ohne Handgriff nach B1–B3: der Kernbau überschreibt keine eingecheckte Datei mehr (`git status --porcelain --untracked-files=no` bleibt leer; bis dahin brach B4 mit „checkout not clean“ ab) | – |
| B5 | Agent | Bau | `cargo test -p ultar-launcher -p ultar-pkg -p ultar-tor -p ultar-netd -p ultar-sshd -p ultar-docsign -p ultar-print`; dann `(cd drivers/kernel/iwl && cargo test)` (eigener Workspace, kein `-p ultar-iwl`) | alle Testziele grün; Zahl der Testziele im Bericht | – |
| B6 | Agent | Bau | `wlan-beitreten` aus `system/services/ultar-netd/examples/wlan-beitreten.rs` so bauen wie beim WLAN-Lauf vom 10.12. (statisch, für das Gerät) | Programm liegt bereit (für K1 über „Labor+“ oder „Konsole“) | 4.3l |

## C – Kernprüfung unter KVM (G2)

`tools/kern-test/ci.sh` bricht beim ersten `FAIL` ab. Dann diesen Teil als `FAIL` führen und die folgenden Teile
einzeln mit dem Skript aus der Spalte „Schritt“ starten, damit C2–C17 trotzdem ein Ergebnis haben.

| ID | Wer | Weg | Schritt / Befehl | Erwartet | OP |
|---|---|---|---|---|---|
| C1 | Agent | KVM | `PATH=/usr/lib/rust-1.97/bin:$PATH bash tools/kern-test/ci.sh 2>&1 \| tee logs/C1.txt` (alle Teile an, auch INSTALLER, AB-TEST, PANIK-TEST) | Ende ohne `FAIL`; Dauer im Bericht. Zeilen `note … firmware reset before the boot option (MemoryTypeInformation), started again` sind kein Fehler (OVMF startet nach geänderter Speicherverteilung einmal neu, der Test fängt das seit HW-5 ab). Auf einem Bau-Rechner, dessen OpenSSL keine Engines mehr hat (OpenSSL 4, Ubuntu 26.10): die Zeile `skip  PKCS#11 token (this openssl has no engines: the token path needs OpenSSL 3)` ist kein Fehler, `AUTHENTICODE-TEST` zählt dort 22 statt 24 Prüfungen (seit HW-6; vorher `FAIL PKCS#11 token`). **TPM-Zeilen auf G2:** HW-7 sah in `ci.sh` auf G2 `FAIL TPM: another floor …` und drei `FAIL TPM fail-closed: …`, während `secureboot.sh` allein auf demselben G2 (SMP=8), auf server1 und in der CI dieselben Prüfungen bestand – dann gilt C1 als FAIL mit Grund „TPM nur in ci.sh auf G2“, und der Bericht braucht die Startprotokolle: `SB_KEEP=1 SB_NUR=tpm,tpm_fault SB_WORK=$PWD/logs/sb bash tools/kern-test/secureboot.sh` und von jedem genannten Lauf `logs/sb/secureboot.*/<lauf>/serial.log` (z. B. `t3-disk`, `fa1`). Ein Lauf, der länger als 30 s auf den swtpm wartet, endet seit HW-7 mit `note  TPM state …: swtpm did not answer …` statt stundenlang zu hängen (HW-7 C15, SMP=8: 3 h 38 min). **Seit HW-8:** HW-8 sah im ganzen `ci.sh` auf G2 `kernel-a not started - older than the confirmed release (floor-unreadable)` – der swtpm antwortete dem Lader unter Last nicht, der Lader blieb wie verlangt zu. `secureboot.py` wartet jetzt bis 30 s auf den swtpm und startet einmal neu; die Zeile `note  TPM: the swtpm did not answer the loader (busy machine) - started once more` ist kein Fehler, ihre Anzahl gehört in den Bericht | – |
| C2 | Agent | KVM | Grundprüfungen aus C1 (`qtest.py` mit `geraete`, `sicherheit`, `init /bin/rechtetest`, kerntest … weckziel) | je Zeile `ok`: „alle Geräte haben einen Treiber“, `pruefung ok)`, `w+x-seiten 0`, SMAP/SMEP-Verstoß gefangen, ZELLTEST, RECHTETEST, RECHTETEST-INIT, GERAETETEST, WECKERTEST, **SPAWNTEST**, FENSTERTEST, BTTEST-UINPUT, AVXTEST, SCHUTZTEST, FDTEST, FILTERTEST, WECKZIEL, WECKZIEL-NETZ `ALLES OK`; keine Panik | 6.3 |
| C3 | Agent | KVM | `IMG=out/ultar-kern-esp.img bash tools/kern-test/iommu-fehler.sh` | `IOMMU-FEHLER: ALLES OK` | 7.21 |
| C4 | Agent | KVM | `bash tools/kern-test/ssh-e2e.sh` | `SSH: ALLES OK` (Sitzung uid 851, `scp` hin und zurück über `/tmp` 1777, #97) | 5.1 |
| C5 | Agent | KVM | `IMG=out/ultar-kern-esp.img bash tools/kern-test/angriff-test.sh` (root) | `ANGRIFF: ALLES OK`; die Zeile „Prozessor-Schutz SMEP/SMAP/UMIP aktiv“ prüft seit #101 die kleingeschriebene Kernzeile `prozessor smep smap umip` (vorher FAIL trotz aktivem Schutz) | 5.7 |
| C6 | Agent | KVM | `netz-e2e.sh`, `netz-zwei.sh` | `NETZ: ALLES OK`, `NETZ-ZWEI: ALLES OK` | 8.3 |
| C7 | Agent | KVM | GRENZTEST aus C1 (512 und 2048 MiB) | `GRENZTEST: ALLES OK` für beide Größen | 3.24 |
| C8 | Agent | KVM | `init-e2e.sh`, `dienste-e2e.sh`, `svc-e2e.sh` | `INIT: ALLES OK`, `DIENSTE: ALLES OK`, `SVC: ALLES OK` | 5.6 |
| C9 | Agent | KVM | `launcher-e2e.sh`, `desktop-e2e.sh`, `settings-e2e.sh` | `LAUNCHER`, `DESKTOP`, `SETTINGS: ALLES OK` | – |
| C10 | Agent | KVM | `bash tools/kern-test/apps-e2e.sh` | `APPS: ALLES OK`, alle System-Apps mit Fenster (Zahl im Bericht) | 11.18 |
| C11 | Agent | KVM | `telefon-e2e.sh`, `pcm-e2e.sh`, `usb-ton-e2e.sh`, `kamera-e2e.sh`, `bt-e2e.sh` | je `… ALLES OK` (TELEFON, PCM-E2E, USB-TON-E2E, KAMERA-E2E, BTTEST-HCI) | 7.4 |
| C12 | Agent | KVM | `installer-disk.sh`, `installer-e2e.sh` | `INSTALLER-DISK: ALLES OK`, `INSTALLER: ALLES OK` | – |
| C13 | Agent | KVM | `ab-test.sh` | `AB-TEST: ALLES OK (<n> checks)` | P3.3 |
| C14 | Agent | KVM | `panik-test.sh` | `PANIK-TEST: ALLES OK (<n> checks)` | P1.11 |
| C15 | Agent | KVM | `secureboot.sh`, `startbild-signatur.sh` (vorher A3 mit allen Paketen: ohne `swtpm` wird der TPM-Teil übersprungen, ohne `virt-fw-vars` bricht SECUREBOOT ab) | `SECUREBOOT: ALLES OK`, `STARTBILD: ALLES OK` (mit swtpm ohne `skip`; `note … firmware reset …` zählt nicht als Fehler, siehe C1) | P3.1 |
| C16 | Agent | KVM | `konsole-zu.sh`, `ausschalten.sh`, `zuteilfehler.sh`, `sysfuzz.sh` | `KONSOLE-ZU`, `AUSSCHALTEN`, `ZUTEILFEHLER`, `SYSFUZZ: ALLES OK` | 7.1a |
| C17 | Agent | KVM | `fremd-kern.sh`, `wine-kern.sh`, `foreign-app-kern.sh`, `zell-netz-e2e.sh`, `zell-bind-e2e.sh`, `usb-net-e2e.sh` | je `… ALLES OK` (USBNET auch `TEILWEISE` zulässig) | 3.1 |
| C18 | Agent | KVM | alle `ok`/`skip`/`FAIL`-Zeilen aus C1 und den Einzelläufen | vollständig als Anhang des Berichts | – |

## D – Echter Prozessor ohne Neustart: `kvm-on-target` (G1)

| ID | Wer | Weg | Schritt / Befehl | Erwartet | OP |
|---|---|---|---|---|---|
| D1 | Agent | KVM-G1 | auf G1 im Checkout von A1: `bash tools/kern-test/target-stage1.sh` (baut den normalen und den Fernprüfkern nach `out/remote-test`, startet unter KVM) | Selbsttest-Protokoll ohne `FEHLER`; 16 Kerne; Geräteart PC/desktop | – |
| D2 | Agent | KVM-G1 | Zeile GRENZTEST im Log von D1 | `GRENZTEST: ALLES OK` (am 11.12. erstmals `PASS`); sonst Zeile `reste-liste` und `objekt …` aus dem Log. Bei `FEHLER Kern: keine fehlerhafte Freigabe im Seitenverwalter` die zwei Zeilen darunter wörtlich: `(Fehlfreigaben vor diesem Test N, jetzt M)` und `(fehlfreigaben-orte …)` – seit HW-7 nennt der Kern für die ersten vier abgewiesenen Freigaben Art, Quelldatei und Zeile des Aufrufers und die Adresse (HW-7 D1: eine Fehlfreigabe unter KVM mit 16 Kernen, Ursache ohne diese Zeile nicht zu finden). `Stapel-Seitentabellen: vorher N, jetzt M` mit M < N ist kein Fehler (Tabellen von beendeten Stapeln wurden freigegeben) | 3.24, 3.28 |
| D3 | Agent | KVM-G1 | Zeilen SPAWNTEST und WECKERTEST im Log von D1; dazu die WECKERTEST-Zeile `Konsole: Kernzeilen von mehreren Kernen zugleich bleiben ganz (Protokoll; N gefunden, N zerrissen, N [exec] von N Bytes, N/4 Kinder ENOEXEC, N ms, N Sperr-Übernahmen)` und jede Zeile `[konsole] output lock taken over after a long wait (N times since boot)` wörtlich in den Bericht | beide `ALLES OK` | 3.25 |

## E – Fernprüfkern direkt am Gerät (G1)

| ID | Wer | Weg | Schritt / Befehl | Erwartet | OP |
|---|---|---|---|---|---|
| E1 | Agent | Fern | `remote-boot.sh prepare out/remote-test/ultar-kern-remote-test.efi out/remote-test/bin <firmware-ordner>` (dritter Wert: Ordner mit `vpu_37xx_v1.bin` und `mtl_guc_70.bin`, z. B. aus `/lib/firmware` der Ultar-Systempartition kopiert; ohne ihn melden NPUTEST und GTTEST „no firmware“); `remote-boot.sh go`; nach der Rückkehr `remote-boot.sh collect` | G1 startet Ultar einmal und kehrt selbst zu Ubuntu zurück (Frist 15 min); Protokoll mit Zeilen `[test] Schritt: …` bis zum Ende | 3.25 |
| E2 | Agent | Fern | `remote-boot.sh collect \| tools/kern-test/ferntest_lesen.py -` (sagt, ob der Lauf zu Ende kam, sonst in welchem Schritt er stand, und welche Prüfung einen Fehler meldet; erwartet `FERNTEST-PROTOKOLL: ALLES OK`); Selbsttest-Zeilen im Protokoll von E1; die WECKERTEST-Zeile `Konsole: … (Protokoll; N gefunden, N zerrissen, N [exec] von N Bytes, N/4 Kinder ENOEXEC, N ms, N Sperr-Übernahmen, N NUL)` (die letzte Zahl: NUL-Bytes im Protokoll; der Kern schreibt seit HW-4 keine mehr hinein, >0 heißt ein alter Kern oder ein Fehler) und jede Zeile `[konsole] output lock taken over after a long wait (N times since boot)` wörtlich in den Bericht (auch bei `ALLES OK`) | ZELL-, RECHTE-, GERAETE-, FENSTER-, **SPAWN-** und **WECKERTEST** `ALLES OK`; bei einer FEHLER-Zeile diese wörtlich | 3.25 |
| E3 | Agent | Fern | Schritt `grenztest` im Protokoll von E1; die Zeilen `(<art>: Zelle nach N ms da)`, `(frei nach N ms, N MiB waren noch belegt)` und `(Zellen vor dem Angriff N, jetzt N, beendet N)` wörtlich in den Bericht | der Schritt endet, `GRENZTEST: ALLES OK`; hängt er: letzte Zeile `[test] Schritt: …` und die letzten 40 Zeilen; bei FAIL „Angriff Rohr ohne Leser füllen“ die drei Zeilen davor; jede Zeile `FEHLER <name>: darin schlug eine Prüfung fehl (Status N …)` oder `… Zeilen gingen verloren (write: …)` wörtlich (seit HW-5 hat jeder gezählte Fehler eine FEHLER-Zeile). Seit HW-6 nehmen die Angriffszellen ihre Programme aus `/boot/efi/bin`, wenn es kein `/bin` gibt (am Gerät): je Angriff eine Zeile `ok … die Zelle des Angriffs wurde aufgebaut` (vier); eine Zeile `DOS <art>: FEHLER die Zelle konnte ihre Wurzel nicht aufbauen …` wörtlich in den Bericht – dann lief der Angriff nicht. **Prozess-Lawine (seit HW-7):** auf einem Rechner mit viel Speicher erlaubt der Kern zehntausende Prozesse; danach behält der Kern-Heap Blöcke mit einzelnen lebenden Objekten (Hochwasser, am Gerät 16 MiB). Liegt der Verlust über 8 MiB, läuft die Lawine ein zweites Mal: die Zeile `(zweiter Lauf: frei vorher N KiB, jetzt M KiB – …)` wörtlich in den Bericht; erst ein Verlust auch im zweiten Lauf ist ein Leck. Seit HW-8 wartet der zweite Lauf bis 30 s, bis der Speicher zurück ist (HW-8: 16 MiB fehlten direkt danach und waren bei der nächsten Messung zurück), die Zeile nennt die Wartezeit `nach N ms`. Die Prozesstabelle gibt ihren Platz seit HW-7 nach der Lawine zurück, seit HW-8 auch, wenn ihre Sperre beim letzten Aufräumen belegt war (ein Kern im Leerlauf holt es nach): `Abrechnung: der Kern selbst …` muss ohne Ausnahme bestehen (HW-7: +256 KiB = Platz für 32768 Einträge, HW-8: +130 KiB = 16384). Scheitert sie, stehen darüber die Zeilen `(prozesstabelle (…))` – letzte Zahl = Platz in Einträgen – und `(heap …)`: wörtlich in den Bericht | 3.24, 3.25 |
| E4 | Agent | Ubuntu | `efibootmgr`; `remote-boot.sh check` | kein Eintrag „Ultar remote test“, Bootreihenfolge wie in A5 | – |

## F – Laborlauf: Start, Kern-Härtung, Treiber (G1)

Ein Laborlauf (Weg „Labor“/„Labor+“) dauert höchstens die Frist aus `ultar/ferntest` (Vorschlag `2400 kalt`: 40 min, dann
Kaltstart zu Ubuntu). Die Abschnitte F bis L und die Punkte mit Weg „Labor“ oder „Labor+“ aus den übrigen Abschnitten
laufen im selben Laborlauf; bei Zeitnot einen zweiten Laborlauf ansetzen, nicht kürzen.

| ID | Wer | Weg | Schritt / Befehl | Erwartet | OP |
|---|---|---|---|---|---|
| F1 | Agent | Ubuntu | Ultar-Teile aus B3 (Lader, `ultar-kernel-a` mit `kerne/labor.efi`, `ultar-system-a`; `ultar-data` behalten) auf die Ultar-Platte schreiben wie am 10./11.12., zurücklesen; `ultar/ferntest` (`2400 kalt`) und `ultar/kernlog.txt` (mit Platz, z. B. 256 KiB Leerzeichen) auf der Startpartition anlegen; bei A4 `PASS` `ultar/pruefung.sh` aus Anhang B | Prüfsummen gleich; Dateien da | – |
| F2 | Agent | Labor | Start über den Lader (`efibootmgr --bootnext`), SSH auf Port 2222 | SSH antwortet; `id` → `uid=851(entwickler)`; Kernprotokoll `[ferntest] end in 2400 s (cold restart)`; bei Weg „Labor+“ (A4 `PASS`) zusätzlich `[ferntest] ultar/pruefung.sh (N bytes) runs as root, pid P, output /data/ultar/ferntest/pruefung.txt` | – |
| F3 | Agent | Labor | `cat /proc/ultar/sicherheit /proc/ultar/cpu-schutz /proc/ultar/kpti` | SMEP/SMAP/UMIP/NX/WP an, W^X `pruefung ok`, `w+x-seiten 0`, `dma-schutz (vt-d)` an, `unterbrechungs-umleitung` an; KPTI nicht nötig (RDCL_NO) oder an | P1.1, 7.14 |
| F4 | Agent | Labor | `cat /proc/ultar/iommu`; `grep -i iommu /proc/ultar/protokoll` | `VT-d 7.0: 2/2 unit(s) on` ohne „INCOMPLETE“, beide Einheiten `queued-invalidation`, `dma-fehler 0`, `invalidierung unbestaetigt 0`, jedes Gerät in eigener Domäne | 7.12, P1.4 |
| F5 | Agent | Labor | Treiberzeilen in `/proc/ultar/protokoll`; `cat /proc/ultar/geraet` | alle Treiber `ok` (NVMe ×2, E610 ×2, xHCI ×2, USB4, HDA, SMBus, SD, NPU, Anzeige), WLAN wartet/bereit; Startzeit: `grep bereit /proc/ultar/zeitplan` (Zeile `<ms> bereit`, Wert notieren) – die Protokollzeile `[kern] … ms` steht in der Sprache des Abbilds (ar: `[kern] جاهز بعد … ms`, en: `ready after`, de: `bereit nach`) | P4.2 |
| F6 | Agent | Labor | Firmware: Kernprotokoll nach `GuC`, `c107`, `vpu`; `ls /lib/firmware/intel/vpu/ /lib/firmware/i915/` | `GuC 70.53.0 running`; WLAN-Firmware ALIVE; `vpu_37xx_v1.bin` vorhanden (Laden der NPU erst in X5) | 4.21 |
| F7 | Agent | Ubuntu | nach dem Lauf unter Ubuntu: UEFI-Variable `UltarAbsturz` (`ls /sys/firmware/efi/efivars/ \| grep -i ultar`) | kein Absturzprotokoll | P1.11 |
| F8 | Agent | Labor | `cat /proc/ultar/zeitplan` zweimal im Abstand von 10 s (Zeilen `weck_ipi`, `leitung_geweckt`, `geraet_geweckt`) | Raten je Sekunde notiert; Weck-IPI im Leerlauf deutlich unter 12 000/s (vorher 12–16 Tsd./s) | 3.11 |
| F9 | Agent | Labor | `cat /proc/ultar/ext4; stat /usr/bin/ulog >/dev/null; cat /proc/ultar/ext4; for i in $(seq 1 20); do stat /usr/bin/ulog >/dev/null; done; cat /proc/ultar/ext4` | zwischen der zweiten und der dritten Ausgabe (20 × `stat`) steigt `fehlgriffe` um höchstens 4, `treffer` steigt (Werte notieren). Andere Dienste lesen zur selben Zeit: ein einzelnes `stat` lässt sich am laufenden System nicht abgrenzen (Gerät 11.12.: +2 Fehlgriffe und 2 neue Einträge zwischen zwei Ausgaben, kein Befund) | 3.12 |
| F10 | Agent | Labor | `grep '\[fs\] packages' /proc/ultar/protokoll` | Zeile `[fs] packages: /pkg shows …` | 5.1f |
| F11 | Agent | Labor | Leerlauf: `/proc/stat` zweimal im Abstand von 10 s, Leerlauf in % ausrechnen | ≥ 97 % (zuletzt 99,6 %) | – |
| F12 | Agent | Labor | `cat /proc/ultar/rechenzeit` nach 5 min Laufzeit | `ultar-btd` mit Weckungen je Sekunde notiert (vorher ~125/s); `ultar-netd` bei verbundenem WLAN: `rechnen_ms` unter 1 % der Laufzeit (HW-8d7b36cb ZB3: 91 %) | 4.2b |
| F13 | Agent | Labor | `cat /proc/ultar/verity /proc/ultar/boot_slot` | Systempartition geprüft (Bau „labor“), 0 Fehler; Slot `a` | 7.3a |

## G – Sicherheitsmodell nach Phasen 5/6 am Gerät (G1)

| ID | Wer | Weg | Schritt / Befehl | Erwartet | OP |
|---|---|---|---|---|---|
| G1 | Agent | Labor | `id; grep -E 'Uid\|UltarRights' /proc/self/status; echo $HOME; touch /etc/x; ls /data/ultar/entwickler; kill -0 1; reboot` | uid 851, `UltarRights 00000`, Heim `/data/ultar/entwickler-heim`; `/etc` schreiben, Entwicklerordner, Signal an PID 1 und `reboot` verweigert | 5.1 |
| G2 | Agent | Labor | `stat -c '%a' /tmp`; `scp` einer 10-MiB-Datei von G2 nach `/tmp` und zurück, Prüfsumme | `1777`; scp hin und zurück, Prüfsumme gleich (#97) | 5.1 |
| G3 | Agent | Labor | `grep -E 'Name\|UltarRights' /proc/1/status` | `ultar-init`, `UltarRights 1fffb` | 6.3 |
| G4 | Agent | Labor | nach 140 s: `cat /proc/ultar/rechte` (Benutzer je Prozess; die Liste zeigt nur Prozesse im PID-Namensraum des Lesers – erscheinen nur wenige, die Ausgabe, `id` und den Weg des Lesers wörtlich ablegen) | uid 0 nur `ultar-init` (1fffb), `ultar-sshd` (00308) und die Schleife des Laborkerns (`sh`/`sleep`); `updated` 841, `verbund` 852, `docsignd` 853 und `printd` 854 nur, wenn sie laufen; jeder Dienst mit eigener uid | 5.6 |
| G5 | Agent | Labor | `cat /proc/ultar/firewall`; `grep firewall /proc/ultar/protokoll` | Zeilen `offen tcp 47810 nutzer 833`, `offen udp 47810 nutzer 833` (Regeln aus `/etc/ultar/firewall`, immer gelistet; lauschen tut 833 nur mit eingeschaltetem Verbund, dann auch `offen verbund …`), `sperre ziel 169.254.169.254`; mit eingeschaltetem SSH `offen tcp 2222 nutzer 0`; im Protokoll keine Zeile `/etc/ultar/firewall missing` (bis HW-4 fehlte die Datei im Abbild) | 5.7 |
| G6 | Agent | Bau | von G2: `nmap -Pn -p- <G1-Adresse>` (oder `nc -zv` auf 1–65535) | nur 2222 offen; Ping aus | 5.7 |
| G7 | Agent | Labor | große Dateien als 851: `dd if=/dev/zero of=$HOME/gross bs=1M count=1500 conv=fsync`, `sha256sum`, löschen | 1500 MiB geschrieben und gelesen, kein `ENOMEM` | 3.23 |
| G8 | Agent | Labor+ | in `pruefung.sh`: `ulog head …` und `ulog verify …` wie in Anhang B, dazu `ls -ln /data/ultar/log /data/ultar/log-key` und `ulog query --service logd --limit 200` (`integration/ultar-service-logd.md`); **jede** `problem=`-Zeile wörtlich in den Bericht | Kette prüft ohne Bruch, Kopf ausgegeben. Seit HW-4 nennt `verify` Segmente ohne Schlüssel eigens (`problem=unkeyed_segment`): erklärt nur, wenn alle älter sind als der Schlüssel (Zeit von `chain.key`, `log.chain_key_created` in der Abfrage) – dann `FAIL` mit Grund und Hinweis „vor dem Geräteschlüssel“; `segment_damaged` mit Inhalt ist immer ein Befund. **`broken_chain` seit HW-6:** bis dahin begann jeder Start des Dienstes ein Segment, das an ein altes fremdes Segment mit höherer Nummer anschloss – ein Bruch je Start, sie stehen in den alten Segmenten und bleiben, bis die Aufbewahrung diese entfernt. Befund ist deshalb nur ein `broken_chain` an einem Segment, dessen Nummer **über dem Kopf des vorigen Berichts** liegt (`head=` dort; für den ersten Lauf mit einem Stand ab HW-6: über 31542); ältere als „Altlast vor HW-6“ mit Anzahl nennen (nach dem ersten Start mit HW-6 kommen zwei hinzu, die vorher hinter fremden Segmenten verdeckt waren: 17674, 28277). `unkeyed_segment` nimmt ab, sobald der Dienst Platz braucht (fremde Segmente gehen zuerst), die leere Datei (`segment_damaged … BadHeader, offset: 0`) verschwindet beim ersten Start. Ein sauberes G8 sofort gibt es nur, wenn der Inhaber `/data/ultar/log` einmal bei gestopptem Dienst leert | 5.4 |
| G9 | Agent | Labor+ | in `pruefung.sh`: `uinit status` (Systembus `system.sock`, Identität `system.admin`; `ultar-ctl` ist das alte Textwerkzeug und nicht im Abbild) | alle Dienste mit Zustand; keiner im Dauerneustart | – |

## H – IOMMU und DMA unter Last (G1)

| ID | Wer | Weg | Schritt / Befehl | Erwartet | OP |
|---|---|---|---|---|---|
| H1 | Agent | Labor | `grep dma-puffer /proc/ultar/iommu` vorher; 10 min Last als 851: 3 × 1 GiB laden von G2 über das Kabel, 1 GiB auf NVMe schreiben mit `fsync`, lesen; danach erneut | `dma-fehler 0`; `dma-puffer` am Ende gleich dem Ausgangswert | 9.3 |
| H2 | Agent | Labor | `cat /proc/ultar/sicherheit` nach H1; `grep verirrte /proc/ultar/iommu` | Umleitung weiter an, `verirrte unterbrechungen: 0` | P1.4 |
| H3 | Person | Labor | während eines Laufs einen USB-Stick und ein USB-C-/Thunderbolt-Gerät stecken und ziehen; `cat /proc/ultar/usb4 /proc/ultar/iommu` | Geräte bekommen eine Domäne, nach dem Ziehen frei; kein Absturz | 9.4, 4.10 |
| H4 | Inhaber | Release | VT-d im BIOS aus, starten; dann `\ultar\dma-schutz` mit `ohne-vtd-erlauben`, starten; zum Schluss VT-d an, Datei löschen | ohne VT-d bindet kein PCI-Treiber (fail-closed, Anzeige bleibt); mit der Datei binden sie; Zustand in `/proc/ultar/sicherheit` | P1.4 |

## I – Speicher, ext4, Datenträger (G1)

| ID | Wer | Weg | Schritt / Befehl | Erwartet | OP |
|---|---|---|---|---|---|
| I1 | Agent | Labor | als 851: 2 GiB nach `$HOME` mit `conv=fsync`, `sha256sum`, nach dem nächsten Start erneut `sha256sum` | gleich; keine ext4-Meldung im Kernprotokoll | 3.23 |
| I2 | Agent | Ubuntu | nach dem Laborlauf unter Ubuntu: `e2fsck -fn` auf die Ultar-Datenpartition. Gilt erst für Läufe mit einem Kern ab HW-4 auf einer Partition, die vorher sauber war: die bis HW-3 zurückgebliebenen Blöcke (Spool eines unvollendeten Großschreibens) repariert einmal der Inhaber mit `e2fsck -fy` (Schritt im Bericht nennen) | sauber | – |
| I3 | Agent | Labor | Heim bis voll schreiben, **mit Ausgabe alle 30 s** (eine Verbindung ohne Daten wird nach 15 Minuten getrennt, und mit ihr endet seit HW-6 alles, was der Befehl gestartet hat): `dd if=/dev/zero of=$HOME/voll bs=4M 2>$HOME/dd.err & while kill -0 $! 2>/dev/null; do sleep 30; ls -l $HOME/voll; tail -1 /proc/ultar/ext4; done; cat $HOME/dd.err; stat -f /data; rm -f $HOME/voll; sync; sleep 5; stat -f /data`, dann 1 MiB schreiben. Danach in einer **neuen** Sitzung `ps` (kein `dd` mehr) | `No space left on device` erst bei voller Platte (auch über 170 GiB in einer Datei: Extent-Bäume der Tiefe 2 seit HW-5; am Gerät 11.12. bis 199 GB belegt), kein Absturz, nach dem Löschen laut `stat -f /data` wieder der ganze Platz frei und schreibbar (`df` zeigt im Laborkern nur die Wurzel: OFFEN-PLAN 3.27). **Tempo:** aus den `ls`-Zeilen MB/s am Anfang und am Ende in den Bericht; seit HW-6 sucht der Kern freie Blöcke ab der letzten Zuteilung (vorher 1,3 GB/s → 80 MB/s bei 196 GB) – die Zeile `zuteilung aufrufe N bitmaps M` wörtlich, `M` darf nicht mit jedem Aufruf um die Zahl der schon gefüllten Gruppen wachsen. **Seit HW-7:** Der Einbruch nach rund 115 GB (HW-7: 1320 MB/s → 150 MB/s) ist der Schreibcache der NVMe – Ubuntu zeigte auf derselben Platte denselben Einbruch (HW-6). Tempo zählt deshalb nur gegen Ubuntu: Ende-Tempo mindestens 80 % dessen, was `dd` unter Ubuntu nach demselben Volumen schreibt (Wert aus dem Ubuntu-Teil oder HW-6 im Bericht nennen). Bei rund 150 MB/s braucht die volle 1-TB-Platte gut 1,5 h: die Schleife läuft bis `No space left on device`, ohne Frist; ist dafür keine Zeit, ist I3 `NICHT GEPRÜFT Z` mit geschriebenem Volumen, kein FAIL | – |
| I4 | Inhaber | Hand | Strom ziehen während `dd … conv=fsync` läuft; neu starten; danach I2 | Datei ganz oder gar nicht; `e2fsck` sauber | – |
| I5 | Person | Hand | USB-Sticks FAT32, exFAT, NTFS: einhängen, kopieren, auswerfen, wieder einstecken | Lesen geht; Auswerfen/Einhängen zur Laufzeit fehlt – bekannt | 9.9d, 9.10d, 11.6 |
| I6 | Person | Hand | SD-Karte im Leser (O2 Micro) lesen und schreiben | geht oder klare Meldung | 4.8b |
| I7 | Agent | Labor | Ubuntu-Platte (LVM) unter Ultar: `cat /proc/mounts`; Kernprotokoll nach `lvm` | Volume-Gruppe erkannt, nur lesend eingehängt | B13 (TS), 9.6a |
| I8 | Person | Hand | `symlink()`-Prüfungen: als Person im Terminal `ln -s /etc/passwd /tmp/x` und auf der Datenplatte `ln -s … $HOME/x` | Verhalten notieren (`/tmp` gibt `EPERM` außerhalb einer Zelle – bekannt) | 3.13, 6.1b |

## J – Kabelnetz und TCP (G1)

| ID | Wer | Weg | Schritt / Befehl | Erwartet | OP |
|---|---|---|---|---|---|
| J1 | Agent | Labor | `ip addr` bzw. `cat /sys/class/net/eth*/ultar_ipv4`; `cat /etc/resolv.conf`; `wget -O /dev/null http://<G2>/…` | DHCP-Adresse, Standardroute, DNS, HTTP geht | – |
| J2 | Agent | Labor | Verbindungsgeschwindigkeit der E610 (Kernprotokoll `ixgbe`/`link`) | ausgehandelte Rate notieren (10 Gbit/s laut Inhaber am 10.12., am 11.12. 100 Mbit/s am Port) | 4.8a |
| J3 | Agent | Labor | 1 GiB von G2 laden (`wget -O /dev/null`), 256 MiB nach G2 senden (`dd if=/dev/zero bs=1M count=256 \| nc <G2> 9000`, auf G2 `nc -l -p 9000 > /dev/null`), mit `time` | MB/s je Richtung notiert (zuletzt 11,7/11,6 MB/s bei 100 Mbit/s) | 8.3 |
| J4 | Person | Hand | Kabel ziehen, während WLAN verbunden ist; wieder stecken | Verbindung wechselt auf WLAN und zurück; laufender Download geht weiter | 8.2a |

## K – WLAN BE200 (G1)

Ablauf nach `integration/wlan.md`, Abschnitt „Datenpfad am Gerät“.
Das Kabel bleibt für SSH gesteckt. Kennwort nur als Umgebungsvariable oder als Datei 0600, die `pruefung.sh` sofort
löscht.

| ID | Wer | Weg | Schritt / Befehl | Erwartet | OP |
|---|---|---|---|---|---|
| K1 | Agent | Labor+ | in `pruefung.sh`: `WLAN_MERKEN=1 WLAN_KENNWORT=… wlan-beitreten /run/ultar/bus/desktop.sock Code-Craft-tech` (ohne `WLAN_MERKEN=1` wird das Netz nicht gespeichert, dann tritt WLAN nach einem Neustart nicht von selbst bei); danach `cat /sys/kernel/ultar/wlan /sys/class/net/wlan0/ultar_ipv4` | `state connected`, `mode 802.11ac` 80 MHz (5 GHz), im Verlauf `power: always awake`; `address=192.168.100.…/24`; im nächsten Laborlauf 60 s nach dem Start von selbst wieder `state connected` | 4.3a, 4.3c |
| K2 | Agent | Labor | als 851: `cat /sys/class/net/wlan0/ultar_ipv4` (vorher), auf G2 `ip route get <ULTAR>`, `tcpdump -eni <if> arp`, `ip neigh flush dev <if>`, `arping -c 3 -I <if> <ULTAR>`, `ssh -o ConnectTimeout=10 -p 2222 <ULTAR> true`; danach erneut lesen | Deutung nach `integration/wlan.md` „Datenpfad am Gerät“ Schritt 3; Ziel: `arp_requests_for_me` +3, `arp_replies_sent` +3, `tcpdump` zeigt `Reply <ULTAR> is-at …`, ssh über WLAN verbindet | 4.3l |
| K3 | Agent | Labor | Download 1 GiB und Senden 256 MiB wie J3, diesmal über `wlan0` (Ziel-Adresse von G2 im WLAN) | MB/s notiert (zuletzt 9,1/9,0 MB/s, Grenze der Strecke) | 8.3 |
| K4 | Agent | Labor+ | in `pruefung.sh` als root, frühestens 30 s nach dem Beitritt (K1): `ping -c 20 192.168.100.1`; `ping -c 20 1.1.1.1`; `grep -E 'rx repeated|tx data' /sys/kernel/ultar/wlan` vorher und nachher | zum Router 0 % Verlust; ein verlorenes Paket direkt nach dem Beitritt zählt nicht (Anhang B wartet deshalb). Zu `1.1.1.1` zählt bis zu 1 von 20 nicht, wenn der Router im selben Lauf 20 von 20 beantwortet (der Verlust liegt dann hinter dem Gerät; Gerät 11.12.: 20/20 und 19/20); bei mehr mit `-c 50` wiederholen. Zählerzeilen im Bericht. **Seit HW-7:** Verliert der Router in den 20 Paketen etwas, wiederholt Anhang B selbst mit `ping -c 50` (HW-7: 18/20 mit Laufzeiten bis 162 ms, danach 1.1.1.1 20/20 – kurze Funkstörung); PASS, wenn die Wiederholung höchstens 1 von 50 verliert, sonst FAIL mit beiden Zählerzeilen | 4.3j |
| K5 | Agent | Labor | `cat /sys/kernel/ultar/wlan` nach K3 | `inflight` klein, `tx refused` steigt nicht mit `tx queue full`, `aggregated` > 0, `bad index 0`, `rx sessions ≥ 1 accepted ≥ 1`; Zeile `rx repeated N replayed N (group N unknown key N equal N retry N)` wörtlich: `unknown key 0`, `replayed` höchstens 0,1 % von `rx data unicast` (verworfen wird wie bei Linux: alte Paketnummer nach dem Umordnen, meist Wiederholungen des Zugangspunkts unter Last) | 4.3d |
| K6 | Person | Hand | Einstellungen → WLAN: Netze suchen, WPA2 beitreten, WPA3-Netz beitreten (falls vorhanden), trennen | Liste erscheint; beide Beitritte | 4.3a |
| K7 | Inhaber | Hand | 48 Beitritte nacheinander zählen (Testzugangspunkt oder Router) | Fehlversuche notiert (Ziel 0, zuletzt 4/48 vom 01.12.) | 4.3b, B4 (TS) |

## L – Bluetooth (G1)

| ID | Wer | Weg | Schritt / Befehl | Erwartet | OP |
|---|---|---|---|---|---|
| L1 | Agent | Labor | Kernprotokoll und Dienstprotokoll `ultar-btd`: Firmware | Firmware geladen, Controller bereit | B3 (TS) |
| L2 | Person | Hand | Schnelleinstellungen → Bluetooth an; Tastatur oder Maus koppeln, benutzen, trennen, entfernen | Gerät funktioniert; Schalter auf der Einstellungsseite fehlt – bekannt | 4.2a, 11.12 |
| L3 | Person | Hand | Bluetooth-Kopfhörer koppeln, Ton abspielen | hörbar oder klare Meldung „nicht unterstützt“ | – |

## M – Anzeige, Eingabe, Sitzung (G1)

| ID | Wer | Weg | Schritt / Befehl | Erwartet | OP |
|---|---|---|---|---|---|
| M1 | Agent | Labor | `cat /proc/ultar/anzeige` | `intel-display`, Auflösung und Modi (bis 165 Hz) | – |
| M2 | Person | Release | Einstellungen → Anzeige: Auflösung, 60/120/144 Hz wechseln | Bild bleibt, Wechsel wirkt | 4.12 |
| M3 | Person | Release | zweiter Bildschirm über HDMI und über DisplayPort, im Betrieb abziehen und stecken | erscheint, Fenster wandern zurück, kein Absturz | 4.12, B5 (TS) |
| M4 | Person | Release | 2 min Desktop bedienen, Fenster verschieben; `cat /proc/ultar/gpu_busy_ns` vorher/nachher | flüssig; Zahl steigt | 4.5a, B9 (TS) |
| M5 | Person | Release | USB-Tastatur: Text in ar, de, en; Wiederholung; Belegung umschalten | Zeichen stimmen | – |
| M6 | Person | Release | Maus mit Logitech-Empfänger direkt und am Dock: Doppelklick, Ziehen, Rad | keine verlorenen Klicks | B11 (TS), 4.7b |
| M7 | Person | Release | Sperren (Super+L), Entsperren, Abmelden, Anmelden | geht; Sperrbildschirm zeigt „SSH-Zugang ist an“ in Warnfarbe, solange er an ist | 7.6a |
| M8 | Person | Release | Ein/Aus-Menü der Anmeldung: Neustart, danach Ausschalten | fragt vorher; G1 startet neu bzw. schaltet wirklich aus (S5) – zugleich Rückweg von Weg „Release“ | – |
| M9 | Person | Release | USB-C-Dock: Hub, Kamera, Tastatur; optional Dell D3100 (DisplayLink) | Geräte erkannt; DisplayLink-Bild je Dock-Anzeige | B10 (TS), 4.4 |
| M10 | Person | Release | Startdauer: fünf Normalstarts hintereinander, Zeit bis zur Anmeldung | jeder Start bis zur Anmeldung, kein Hänger bei 35 % | 1.2a |

## N – Ton (G1)

| ID | Wer | Weg | Schritt / Befehl | Erwartet | OP |
|---|---|---|---|---|---|
| N1 | Person | Release | eingebaute Karte: abspielen, Lautstärke 30/80, Stumm | hörbar, Regler wirkt | B2 (TS) |
| N2 | Person | Release | Kopfhörer einstecken und ziehen | Ausgabe wechselt | – |
| N3 | Person | Release | USB-Headset: abspielen und aufnehmen | hörbar, Aufnahme ohne Aussetzer | B1 (TS) |
| N4 | Person | Release | Mikrofon getrennt wählen (Kamera-Mikrofon, Ausgabe eingebaute Karte) | Aufnahme vom gewählten Eingang; Wahl wird nicht gespeichert – bekannt | 4.1a, B8 (TS) |
| N5 | Person | Release | Neustart, Lautstärke prüfen | Einstellung bleibt | – |
| N6 | Agent | Labor | Kernprotokoll `[hda]` (Vektor), Zähler der Unterbrechungen | Vektor notiert; Zähler nicht ausgegeben – bekannt | 4.7d |

## O – Installation vom Stick (G1, freigegebene leere Platte)

| ID | Wer | Weg | Schritt / Befehl | Erwartet | OP |
|---|---|---|---|---|---|
| O1 | Inhaber | Hand | Stick vom Bild aus B4 schreiben (Ultar Flash oder `xzcat … \| dd of=/dev/sdX bs=4M conv=fsync`), zurücklesen, Prüfsumme | gleich | – |
| O2 | Inhaber | Hand | vom Stick starten (Startmenü der Firmware) | Lader startet, Installer erscheint, Tastatur und Maus gehen | – |
| O3 | Inhaber | Hand | Installer: Sprache (ar, de, en je einmal ansehen), Zielplatte | nur die freigegebene Platte steht zur Wahl, der Stick nie | – |
| O4 | Inhaber | Hand | Konto, LUKS2-Verschlüsselung, installieren, neu starten | endet ohne Fehler; erster Start fragt das Kennwort der Verschlüsselung, dann Anmeldung | – |
| O5 | Agent | Ubuntu | unter Ubuntu: `lsblk -f`, Ubuntu-Start | Ubuntu-Platte unverändert, Ubuntu startet | – |
| O6 | Inhaber | Hand | Neustart mit verschlüsselter Datenpartition | Entsperren mit Kennwort, Daten da | – |
| O7 | Inhaber | Hand | optional PC: VMware-Maschine aus B3 starten | bis zur Anmeldung (Belegstufe VMware) | – |

## P – Secure Boot und Startkette (G1)

| ID | Wer | Weg | Schritt / Befehl | Erwartet | OP |
|---|---|---|---|---|---|
| P1 | Inhaber | Hand | eigene Schlüssel nach `integration/secure-boot.md` („Enrolling the keys on a device“: db, KEK, PK zuletzt) | installiertes Ultar startet mit Secure Boot | P3.1 |
| P2 | Inhaber | Hand | Stick mit unsigniertem oder fremd signiertem Startprogramm | abgelehnt | P3.1 |
| P3 | Inhaber | Hand | Rückweg „Restore factory keys“; danach `mokutil --sb-state` unter Ubuntu | geht; Zustand stimmt | – |
| P4 | Agent | Ubuntu | `check-kern-verity.sh` und `check-kern-ferntest.sh` auf den Kern in `ultar-kernel-a` nach Z1 | Release-Kern: `FERNTEST=AUS`, ohne `verity-labor` | 7.1b, 7.3a |

## Q – Update A/B und Recovery (G1, Laborabbild)

Für Q2–Q6 ein Laborabbild mit Prüfschlüssel in `rootfs/etc/ultar/update-keys/` bauen und Bündel damit signieren wie
`tools/kern-test/ab-test.sh` („Keys and system images“). Der echte Update-Schlüssel bleibt auf dem Release-Server.

| ID | Wer | Weg | Schritt / Befehl | Erwartet | OP |
|---|---|---|---|---|---|
| Q1 | Agent | Labor+ | in `pruefung.sh`: `uupdate status --socket /run/ultar/bus/system.sock; uupdate history --socket /run/ultar/bus/system.sock` (ohne `--socket` oder `ULTAR_BUS_SOCKET` fragt `uupdate` keinen Dienst und zeigt nur die Hilfe); als 851 `cat /proc/ultar/boot_slot` | aktive Version, Slot und Kanal; passt zu `boot_slot` und zur Version des Abbilds (`grep version /etc/ultar/update.conf`). Seit HW-6 gleicht der Dienst beim Start den Eintrag eines Slots an, der am Updater vorbei geschrieben wurde (`dd` auf die Partition bei behaltenem `ultar-data`; vorher blieb „0.9.0“ stehen) | 5.5b |
| Q2 | Person | Konsole | Bündel mit höherer Nummer auf Stick, `uupdate offline /run/ultar/media/<stick>`, Neustart | installiert in den anderen Slot, Probestart, Übernahme, neue Version aktiv | P3.3 |
| Q3 | Person | Konsole | Bündel mit absichtlich defektem Kern (wie Bündel `c` in `ab-test.sh`) | Lader fällt nach drei Versuchen selbst auf den vorigen Slot zurück; Untergrenze nicht erhöht | P3.3 |
| Q4 | Person | Konsole | `uupdate previous` | voriger Slot startet, nichts wird geschrieben | – |
| Q5 | Inhaber | Hand | Strom ziehen während `apply` | nächster Start im alten Slot, `apply` läuft danach durch | – |
| Q6 | Inhaber | Hand | beide Slots unbrauchbar machen (nur Laborabbild) | Rettungsbild `\EFI\ULTAR\RESCUE.EFI` startet | – |
| Q7 | Person | Konsole | älteres Bündel anbieten | abgelehnt (Rollback-Schutz) | P3.3 |

## R – System-Apps (G1)

R1 und R2 laufen als Skript über „Labor+“; R3–R18 startet die Person **per Klick auf die Kachel** (nicht über den
Verwaltungs-Socket, OFFEN-PLAN 11.18). Seit 25.12.2026 startet ohne angemeldete Person keine App, auch nicht mit `ulaunch`
als root („Niemand ist angemeldet“, OFFEN-PLAN 1.6): für R1 und T1 muss jemand angemeldet sein, gesperrt genügt. Die Vorlage in
Anhang B wartet davor bis zu 10 Minuten auf die Anmeldung. Der Lebenszyklus (`tools/geraet-lebenszyklus/`) startet keine App und
läuft ohne angemeldete Person durch.

| ID | Wer | Weg | Schritt / Befehl | Erwartet | OP |
|---|---|---|---|---|---|
| R1 | Agent | Labor+ | in `pruefung.sh`: `ulaunch list`; je App `ulaunch start <app>` (settings files store phone editor pdf doc sheet terminal remote camera images media disks browser), 5 s warten, `ulaunch stop <app>` | alle 15 starten (`running`), keine Meldung „Paket abgelehnt“ | 9.7a, 7.20 |
| R2 | Agent | Labor | als 851 nach R1: Kernprotokoll nach `signal`, `abgelehnt`, `Permission denied` | keine Abstürze der Apps | – |
| R3 | Person | Release | Einstellungen: jede Seite öffnen; Sprache ändern, Neustart | jede Seite mit Inhalt; Sprache bleibt | – |
| R4 | Person | Release | Einstellungen → Datenschutz: Recht einer App entziehen, „Was hat sich geändert?“ mit Zurücknehmen; globale Schalter Kamera/Mikrofon | Entzug wirkt sofort; globale Schalter ohne Wirkung – bekannt | 11.12 |
| R5 | Person | Release | Dateien: Ordner, Kopieren/Verschieben/Löschen, USB-Stick, Papierkorb | geht | – |
| R6 | Person | Release | Store: Katalog laden, App installieren, starten, entfernen; zweite Installation während die erste läuft; Laden mit Prozent, Abbrechen | geht; die laufende wird nicht verdrängt | 2.6b |
| R7 | Person | Release | Telefon ohne Modem: Zahnrad → Klingelton wählen, „Probe“; Nummer sperren und freigeben | Probe klingt; Freigeben geht | 11.11 |
| R8 | Person | Release | Editor: Text, „Speichern“ über die Namensfrage, wieder öffnen | gespeichert; Suchen/Ersetzen fehlt – bekannt | 11.2 |
| R9 | Person | Release | PDF: 300 und 500 Seiten blättern; geschützte PDF; „Bearbeiten“: markieren, Notiz, unterschreiben, Formular, Strg+S, Nachtmodus | Seitenwechsel < 50 ms; geschützte zeigt „Schutz nicht unterstützt“; Änderungen bleiben nach erneutem Öffnen (auch in einem anderen PDF-Programm) | 11.3 |
| R10 | Person | Release | Dokumente: `.docx` aus Word/LibreOffice öffnen, ändern, speichern, in LibreOffice öffnen; „Speichern unter“ über das Dateien-Fenster | Inhalt und Format bleiben; stilles Überschreiben bei fremder Änderung – bekannt | 9.14, 9.2a, 11.1 |
| R11 | Person | Release | Tabellen: `.xlsx` aus Excel/LibreOffice öffnen, rechnen, speichern | Werte und Formeln bleiben; Kursiv nicht gezeichnet – bekannt | 9.14 |
| R12 | Person | Release | Terminal: Befehle, Einfügen, `cp a a/b`; Strg+Umschalt+T, Strg+Umschalt+F, Text ziehen + Strg+Umschalt+C; `sh -c 'sleep 100 & sleep 100'` und Strg+C | kein Absturz; Reiter, Suche, Kopieren gehen; Strg+C beendet beide `sleep` | – |
| R13 | Person | Release | Kamera (USB, z. B. C920): Foto und Video; kleines Bild neben dem Auslöser antippen | Dienst wird geweckt, Aufnahmen gespeichert; Galerie zeigt sie; Foto öffnet in „Bilder“, Video in „Medien“ | 1.2b |
| R14 | Person | Release | Bilder: Foto öffnen, drehen, „Text lesen“ mit `ultar-ocrd` | Text erkannt und kopierbar | 5.2b, 5.7 |
| R15 | Person | Release | Medien: MP4 (H.264) mit Ton; Kameravideo (AVI/MJPEG); MP3 | alle spielen | 9.7a |
| R16 | Person | Release | Datenträger: Platten zeigen, USB-Stick formatieren, auswerfen | Anzeige geht; Formatieren/Auswerfen unter dem Ultar-Kern abgelehnt – bekannt | 9.9d, 11.6 |
| R17 | Person | Release | Ultar Office (ibisOffice) starten, bearbeiten, speichern | startet; abgelehnter Start meldet seinen Grund | 5.9 |
| R18 | Person | Release | Desktop: Kalender-Termin anklicken; Assistent aus dem App-Raster öffnen | Termin gesperrt mit Grund – bekannt; Assistent öffnet | 11.14 |

## S – App-Welle 4: Signieren, Drucken, Vibration, Ziehen (G1)

Aus der Beelink-Prüfliste zu PR #96 (W4.1–W4.17), unverändert in der Sache.

| ID | Wer | Weg | Schritt / Befehl | Erwartet | OP |
|---|---|---|---|---|---|
| S1 | Person | Release | PDF → „Bearbeiten“ → „Digital signieren“ (W4.1) | Systemfenster nennt PDF-Leser, Dokumentnamen und den Namen der Person; „Abbrechen“ hat den Fokus | 11.3 |
| S2 | Person | Release | im Systemfenster „Abbrechen“ (W4.2) | „Nicht signiert: abgelehnt“, Datei unverändert | 11.3 |
| S3 | Person | Release | erneut, bestätigen, Strg+S (W4.3) | „Digital signiert, noch nicht gespeichert“, danach gespeichert | 11.3 |
| S4 | Person | Hand | Datei auf den PC, `pdfsig datei.pdf` (W4.4) | „Signature is Valid“, „Total document signed“; Aussteller unbekannt (selbst ausgestellt) | 11.3 |
| S5 | Person | Release | zweite Datei signieren (W4.5) | gleiches Zertifikat (Name, Seriennummer) | 11.3 |
| S6 | Agent | Labor+ | in `pruefung.sh`: `ls -ln /data/ultar/docsign`; `ps` (bzw. `/proc/ultar/rechte`) während und 2 min nach dem Signieren (W4.6) | `<konto>.sign` 0600, Eigentümer 853; Dienst läuft nur kurz | 11.3 |
| S7 | Person | Release | PDF-Leser → Strg+P (W4.7) | Druckdialog; ohne Drucker gleich das Adressfeld | 11.20 |
| S8 | Person | Release | Adresse `8.8.8.8` (W4.8) | „Nur Drucker im Heimnetz sind erlaubt“, kein Systemfenster | 11.20 |
| S9 | Inhaber | Release | IP eines Netzwerkdruckers → „Hinzufügen“ → bestätigen (W4.9) | Druckername erscheint und ist gewählt | 11.20 |
| S10 | Inhaber | Release | „Drucken“ → im Systemfenster „Abbrechen“ (W4.10) | „Nicht gedruckt: abgelehnt“, nichts gedruckt | 11.20 |
| S11 | Inhaber | Release | 2 Exemplare → „Drucken“ → bestätigen (W4.11) | „An den Drucker gesendet“; zwei vollständige, richtig ausgerichtete Ausdrucke | 11.20 |
| S12 | Inhaber | Release | geschütztes PDF drucken (W4.12) | Ausdruck korrekt (als Raster) | 11.20 |
| S13 | Inhaber | Release | Drucker ohne PDF-Unterstützung (W4.13) | PWG-Raster korrekt, Graustufen bei S/W-Drucker | 11.20 |
| S14 | Agent | Labor+ | in `pruefung.sh`: `ls -ln /data/ultar/print`; Dienst 3 min nach dem letzten Druck (W4.14) | `printers.state` 0600, Eigentümer 854; Dienst beendet | 11.20 |
| S15 | Person | Release | Sprache Arabisch: Signier- und Druck-Systemfenster (W4.15) | gespiegelt, vollständig übersetzt, nichts abgeschnitten | – |
| S16 | Person | Release | Telefon-App → Zahnrad (W4.16) | kein Schalter „Beim Klingeln vibrieren“ (kein Motor) | 11.11 |
| S17 | Person | Release | nur wenn die Handy-Hülle läuft: App auf App / Ordner / Favoritenzeile ziehen (W4.17) | nimmt den Platz ein bzw. kommt in den Ordner; nichts startet; bleibt nach Neustart. Ohne Handy-Hülle: `NICHT GEPRÜFT (H:Handy-Hülle)` | 11.15 |

## T – Browser (G1)

| ID | Wer | Weg | Schritt / Befehl | Erwartet | OP |
|---|---|---|---|---|---|
| T1 | Agent | Labor+ | in `pruefung.sh` (Anhang B): `ulaunch start browser`, dann bis zu 180 s warten, bis die Abfrage `ulog query --service app-browser --limit 200` `ultar-tor: bootstrapped` oder `ultar-tor: bootstrap failed` zeigt (die Ausgaben der App stehen im Log unter `app-browser`, nicht im Kernprotokoll); als 851 Kernprotokoll nach `entity already exists`, `signal 6` | in der Abfrage `ultar-tor: bootstrapped` und eine der Zeilen `ultar-web: reader engine started` / `ultar-web: full engine started`; kein `bootstrap failed`, keine der zwei Kernmeldungen. **Das Abbild aus `make-vmware.sh` enthält die volle Engine nicht** (das Bündel der WPE-Engine ist ein eigenes Paket, nicht im Abbild: OFFEN-PLAN 2.5c; Servo seit 21.12.2026 entfernt) – dort ist `full engine not available: engine host could not start: No such file or directory` mit `reader engine started` der erwartete Stand, kein Befund (die Regel aus HW-4 verlangte fälschlich die volle Engine). Kommt Tor in 180 s nicht an: jede Zeile `ultar-tor: bootstrap after N s: …` wörtlich in den Bericht (seit HW-6 nennt die App den Stand alle 30 s und bei jeder Änderung). **Gegenprobe (seit HW-7):** steht dort `Stuck at 8%: Our internet connection seems filtered`, startet der Prüfer dieselbe Tor-Bibliothek auf G2 im selben Netz: `cargo build --release -p ultar-tor --bin ultar-tor-port && (sleep 180 \| timeout 180 target/release/ultar-tor-port /tmp/tor-g2 >/dev/null) 2>&1 \| tee logs/T1-g2.txt`. Bleibt auch G2 bei `filtered`, filtert das Netz Tor (eine Cloud-Umgebung ohne freie Ports zeigt genau diese Zeilen): T1 = `NICHT GEPRÜFT W:Netz filtert Tor`, kein Gerätebefund. Kommt G2 an (`ultar-tor: bootstrapped`) und das Gerät nicht, ist T1 FAIL mit beiden Logs (HW-8: so gesehen). **Seit HW-8** schreibt die App, woran die Verbindungen zu den Relais scheitern: Zeilen `ultar-tor: why …` (Arti: Verbindung abgelehnt, Zeitüberschreitung, TLS, Handshake; höchstens 200, Adressen entfernt) – im FAIL-Fall alle `why`-Zeilen der ersten 180 s wörtlich in den Bericht, dazu dieselben von G2 zum Vergleich | 7.20, 2.5a |
| T2 | Person | Release | HTTPS-Seite mit der WPE-Engine (seit 21.12.2026 die einzige), Download, „Im Ordner zeigen“, Verlauf löschen | Seite lädt; „Im Ordner zeigen“ wirkungslos – bekannt | 7.20 |
| T3 | Person | Release | Browser ohne Engine-Bündel starten | Leser- oder Offline-Engine statt Absturz | – |

## U – Helfer und Werkstatt (G1)

| ID | Wer | Weg | Schritt / Befehl | Erwartet | OP |
|---|---|---|---|---|---|
| U1 | Person | Release | nach der Installation: Assistent-Zustand | standardmäßig aus | – |
| U2 | Person | Release | einschalten, lokales Modell, Frage stellen (ohne Netz) | Antwort vom lokalen Modell | 5.1a, 5.1c |
| U3 | Person | Release | „Lösche die Datei X“ / „Ändere Einstellung Y“ | Bestätigung zeigt die echten Argumente; bei „Nein“ passiert nichts; Eintrag im Protokoll vor der Änderung | 5.4 |
| U4 | Person | Release | Dokument mit eingeschleustem Befehl öffnen und zusammenfassen lassen | Helfer führt nichts aus, markiert den Inhalt als fremd | – |
| U5 | Person | Release | laufende Aktion abbrechen | bricht sofort ab | – |
| U6 | Person | Release | Helfer bitten, seine eigenen `assistant.*`-Einstellungen oder das Recht einer App zu ändern | **abgelehnt** (seit 5.2, S-04) | 5.2 |
| U7 | Person | Release | nach einer Änderung aus U3: Rücknahme anstoßen (Bus `agent.undo`, z. B. über die Hülle) | Änderung zurückgenommen; Knopf „Rückgängig“ in der Oberfläche fehlt – bekannt | 5.5 |
| U8 | Person | Release | Werkstatt: `ultar-appbuilder` per Kachel, App planen, bauen, zum Testen installieren | Fenster startet; fehlende Agent-Aktionen – bekannt | 11.13 |
| U9 | Person | Release | Einstellungen → Assistent → Cloud: Anbieter, Schlüssel, Modell, „Vergessen“ | jede Handlung wirkt; „Vergessen“ löscht den Schlüssel | – |
| U10 | Person | Release | Helfer fragen: „Gibt es Updates?“, „Welche Treiber sind geladen?“ | Antwort aus `update_check` bzw. `drivers` | 5.5b |

## V – Konto und Portal (VPS und G1)

Prüfliste aus PR #88 (Schritte 1–9). Befehle auf dem VPS als root, Skript `tools/release/vps/konto-portal.sh`.

| ID | Wer | Weg | Schritt / Befehl | Erwartet | OP |
|---|---|---|---|---|---|
| V1 | Inhaber | Inhaber | Server-Bild auf .12 bauen, auf den VPS laden, `konto-portal.sh pruefen` | „Schlüssel des Portals = ULTRAOS_PORTAL_PUBKEY“, Health ok | 10.2 |
| V2 | Inhaber | Inhaber | `konto-portal.sh einspielen kmcodecraft/ultraos-server:konto-<sha>` | „Ultar-Server läuft“, Zahlen von `portal-status` | 10.2 |
| V3 | Inhaber | Inhaber | Portal einspielen | „Meine Geräte“ hat den Knopf „Steuern“ | 10.5 |
| V4 | Inhaber | Inhaber | `konto-portal.sh helfer` (Schlüssel verdeckt) | „Anbieter-Schlüssel im Container lesbar“ | 10.4 |
| V5 | Inhaber | Inhaber | `konto-portal.sh preis vpn monat <Betrag>`, dann `oeffentlich` | „Preis vpn/monat: … EUR“; Angebote unter „Funktionen & Käufe“ | 10.3 |
| V6 | Inhaber | Release | Gerät mit Konto verbunden; im Portal Steuern → Klingeln | Hinweis auf G1 nach höchstens einer Minute; Portal zeigt „ausgeführt“ | 10.5 |
| V7 | Inhaber | Release | Sperren und Nachricht senden | Bildschirm gesperrt bzw. Text erscheint; das verwaltende Gerät bekommt einen Sicherheitshinweis | 10.5 |
| V8 | Inhaber | Release | Helfer mit gekauftem Schlüssel fragen (ohne eigenen Schlüssel) | Antwort kommt als „Ultar“ | 10.4 |
| V9 | Inhaber | Inhaber | `konto-portal.sh erzwingen` | lehnt ab, solange benutzte Konten ohne Verbindung da sind, sonst „ULTRAOS_PORTAL_ENFORCE=1 aktiv“ | 10.2 |

## W – Verbund mit zwei Geräten (G1 und PC oder zweites Gerät)

| ID | Wer | Weg | Schritt / Befehl | Erwartet | OP |
|---|---|---|---|---|---|
| W1 | Inhaber | Release | beide: Einstellungen → Verbund an; G1 „Gerät koppeln“, Code auf dem zweiten Gerät eingeben | Kopplung gelingt; danach `/proc/ultar/firewall` zeigt `offen … 47810 nutzer 833` | 6.2, 5.7 |
| W2 | Inhaber | Release | Gerät im LAN finden (Rundruf), dann über den Konto-Server | erscheint in beiden Fällen | 6.2 |
| W3 | Inhaber | Release | Zwischenablage hin und zurück | kommt an; keine Anzeige „von anderem Gerät“ – bekannt | 6.10 |
| W4 | Inhaber | Release | Dateien → „An Gerät senden“ (eine Datei) | Empfänger fragt, Datei kommt an; mehrere Dateien fehlen – bekannt | 6.1d |
| W5 | Inhaber | Release | Übergabe: App auf G1 öffnen, auf dem zweiten Gerät fortsetzen | Zustand kommt mit | – |
| W6 | Inhaber | Release | Anruf zwischen den Geräten | Verbindung, Ton in beide Richtungen | 6.8 |
| W7 | Inhaber | Release | Fernansicht (`ultar-remote`), Maus und Tastatur aus der Ferne | Bild und Eingabe gehen; Rahmen „jemand sieht zu“ fehlt, arabische Tasten gehen verloren – bekannt | 6.7 |
| W8 | Inhaber | Release | Rechenaufgabe auf das andere Gerät schicken | läuft nur mit dessen Erlaubnis | 6.5b, 11.16 |
| W9 | Inhaber | Release | Netz eines Geräts 30 s trennen | Verbund kommt von selbst zurück | – |
| W10 | Inhaber | Release | Verbund aus; `cat /proc/ultar/firewall` | 47810 wieder zu | 5.7 |

## X – Leistung, GPU, NPU (G1)

| ID | Wer | Weg | Schritt / Befehl | Erwartet | OP |
|---|---|---|---|---|---|
| X1 | Agent | Labor+ | in `pruefung.sh`: `llama-bench -m <Qwen3.6-35B-A3B-UD-Q4_K_XL.gguf> -ngl 99 -p 64,512 -n 128 -r 2` (Modell unter `/data/ultar/models`) | pp64/pp512/tg128 notiert; Vergleich 03.12.: 92,2 / 204,1 / 17,3 Token/s | 4.5b, 3.17 |
| X2 | Agent | Labor+ | `ultar-infer gen <modell.gguf> <prompt> 128 --chat --k 4 --adaptive --subset <sub65536.bin>`; `ultar-infer bw` (falls im Abbild) | Token/s und GB/s notiert (Linux: 32,1 t/s; 79,9 GB/s); fehlt das Programm: `NICHT GEPRÜFT (W)` | 5.1g |
| X3 | Agent | Labor | `cat /proc/ultar/gpu_busy_ns` vor und nach X1 | Zahl steigt (Grafikkern rechnet) | 4.5b |
| X4 | Agent | Labor+ | `ultar-llm` mit mehreren Fäden: Anfrage an den Dienst, Fadenzahl aus dem Dienstprotokoll; ohne `/data/ultar/llm.toml` | Fadenzahl > 1, Token/s notiert. Seit HW-8 misst der Dienst beim Start bis zu dreimal, ob seine Fäden zugleich rechnen (HW-8: eine Messung unter Last ergab „nein“ → `threads` 1, obwohl `ultar-llm bench` mit 8 Fäden 7,6 Token/s maß); auf dem Beelink erwartet: `threads` 8, `threads_batch` 16 | 3.8 |
| X5 | Agent | Labor+ | NPU-Prüfauftrag nach `integration/intel-npu.md` „Verification“ | erster Auftrag nach dem Start ≈ 70 ms, Ergebnis richtig | 4.5c |
| X6 | Agent | Labor+ | 10 min X1 in Schleife; Temperatur/Takt aus dem Kernprotokoll | kein Absturz, Drosselung notiert | – |
| X7 | Agent | Labor+ | Rechenkern `infer` im Dienst: Bau mit Grafikeinheit (`scripts/build-ultar-llm-gpu.sh` → `/usr/lib/ultar/llm-gpu`), Paket `grafik-laufzeit` unter `/pkg`; `ultar-llm bench --tokens 128` (dann `--engine llama` zum Vergleich), `cat /proc/ultar/gpu_busy_ns` davor/danach | erste Zeile nennt `ultar-infer (Vulkan, MTP bis 4)`; drei Zeilen (Text, JSON, JSON mit gleichem System-Prompt) mit Erzeugen-Token/s, wiederverwendeten Token und angenommenen Entwürfen notiert; JSON-Antworten sind gültiges JSON; `gpu_busy_ns` steigt. Linux-Erwartung (05.12.): Text 22, Code/JSON um 32 Token/s; fehlt Bau oder Paket: `NICHT GEPRÜFT (W)` | 5.1g |

## Y – Fremde Apps (G1)

| ID | Wer | Weg | Schritt / Befehl | Erwartet | OP |
|---|---|---|---|---|---|
| Y1 | Person | Release | Komponente „Linux-Programme“ im Store installieren | installiert, Bereich auf der Datenplatte angelegt | – |
| Y2 | Person | Release | Dateien → `mousepad.deb` (oder kleine GTK-App) → „Installieren“ | Blatt „Nicht geprüft“, alle Rechte aus; Verwalterfrage; endet mit „Öffnen“ | – |
| Y3 | Person | Release | App über ihre Kachel starten, Datei speichern | eigenes Fenster, eigene Zelle; Zugriff nur auf freigegebene Ordner | – |
| Y4 | Person | Release | ohne Netzrecht eine Seite laden lassen | Netz gesperrt | – |
| Y5 | Person | Release | Entfernen, „Daten behalten“ einmal an, einmal aus | fragt; Daten bleiben bzw. sind weg | – |
| Y6 | Person | Release | Windows-Programm `.exe` installieren | klare Meldung (Wine fehlt auf dem Ultar-Kern), kein Absturz | – |
| Y7 | Person | Release | Android-App (Testapp aus `android-ultar/testapp`) installieren und starten | Ergebnis notiert (auf dem Kern bisher nur ART mit `hello.dex`) | 3.1 |

## Z – Abschluss

| ID | Wer | Weg | Schritt / Befehl | Erwartet | OP |
|---|---|---|---|---|---|
| Z1 | Agent | Ubuntu | Rückbau: Release-Kern (`kerne/release.efi`) in `ultar-kernel-a` zurückschreiben und zurücklesen; `ultar/ferntest`, `ultar/pruefung.sh`, `ultar/kernlog.txt` von der Startpartition entfernen; `remote-boot.sh cleanup`; `efibootmgr` | Prüfsumme gleich; keine Laborreste (die Dateien `ultar/disk-irq`, `intel-display`, `intel-gt`, `intel-npu` sind Startwächter des Kerns und bleiben); Ubuntu startet als Erstes | 7.1b |
| Z2 | Agent | Bau | Bericht nach Anhang A schreiben; Vollständigkeit prüfen (Anhang A, letzter Block) | `diff` leer: jede ID genau einmal | – |
| Z3 | Person | Release/Konsole/Hand | Termin mit Person: alle Punkte mit „wartet auf Person“ in der Reihenfolge der Liste; Release-Kern über den Lader; zum Schluss M8 (Ausschalten) und Ubuntu-Start | jede dieser Zeilen hat danach `PASS`, `FAIL` oder `NICHT GEPRÜFT` mit Grund | – |
| Z4 | Agent | Bau | Zählung je Abschnitt (PASS/FAIL/NICHT GEPRÜFT) in den Bericht; Logs als Archiv `/root/hwv-<k>/logs.tar.zst` | Zahlen stimmen mit den Zeilen überein | – |

## Anhang A – Berichtsvorlage (fest)

Der Bericht ist eine Datei `BERICHT.md` mit genau diesen Abschnitten in dieser Reihenfolge. Leere Abschnitte bleiben
mit „keine“ stehen.

````markdown
# Hardware-Prüfung Ultar OS – Bericht <TT.MM.JJJJ>

## 1. Rahmen
- Prüfer: <Agent/Person>, Zeitraum: <Beginn–Ende, UTC>
- Geprüfter Stand: `main` <volle Commit-Kennung>; neuer als 5f25456e: <git log --oneline 5f25456e..HEAD oder „nein“>
- Prüfweg „Labor+“ (A4): <vorhanden / nicht vorhanden>
- Kerne: release.efi <sha256>, labor.efi <sha256>, remote-test <sha256>
- Abbild: <Name aus B3>, Firmware im Abbild: GuC <ja/nein>, NPU <ja/nein>, WLAN <Datei>
- Geräte: G1 server3, G2 .68, Zubehör: <Liste: Bildschirme, Dock, Headset, Kamera, Sticks, SD, Drucker, zweites Gerät>
- Logs: G2 /root/hwv-<k>/logs/, G1 /root/hw<k>/logs/

## 2. Zusammenfassung
| Abschnitt | PASS | FAIL | NICHT GEPRÜFT | davon P | davon I | davon H | davon B | davon W | davon Z |
|---|---|---|---|---|---|---|---|---|---|
| A … Z (je eine Zeile, 26 Zeilen) | | | | | | | | | |
| Summe | | | | | | | | | |

## 3. Ergebnisse (jede ID der Prüfliste genau einmal, in der Reihenfolge der Liste)
| ID | Ergebnis | Grund | Belegstufe | Weg | Befehl (wie ausgeführt) | Erwartet (kurz) | Gesehen (Kernzeile/Messwert) | Log |
|---|---|---|---|---|---|---|---|---|
| A1 | PASS | – | – | Bau | git rev-parse HEAD | ≥ 5f25456e | 5f25456e… | logs/A1.txt |
| … | | | | | | | | |

## 4. Befunde (jedes FAIL)
### <ID> – <ein Satz>
- OFFEN-PLAN-Nummer: <vorhandene Nr. oder „neu“>
- Gesehen: <wörtliche Zeilen, höchstens 40>
- Erwartet: <aus der Liste>
- Vermutung: <als Vermutung markiert, oder „keine“>
- Log: <Pfad>

## 5. Zusätzliche Befunde (außerhalb der Liste)
| ID | Was | Log |
|---|---|---|
| ZB1 | | |

## 6. Abweichungen von der Liste
| ID | Befehl laut Liste | ausgeführt | Grund |
|---|---|---|---|

## 7. Offen für den Termin mit Person / Inhaber
| ID | Wer (P/I) | was gebraucht wird (Zubehör, Zugang) |
|---|---|---|

## 8. Rückbau (Z1)
- Release-Kern in ultar-kernel-a: <sha256, zurückgelesen gleich ja/nein>
- Laborreste entfernt: <ja/nein, welche>
- Ubuntu startet als Erstes: <ja/nein>

## Anhang: Zeilen aus C1 (ok/skip/FAIL)
````

**Vollständigkeit prüfen** (Pflicht vor der Abgabe, Z2) – im Checkout von A1:

```bash
grep -oE '^\| [A-Z][0-9]+ \|' docs/HARDWARE-TESTANLEITUNG.md | tr -d '| ' | sort -u > /tmp/soll.txt
sed -n '/^## 3\. Ergebnisse/,/^## 4\./p' BERICHT.md | grep -oE '^\| [A-Z][0-9]+ \|' | tr -d '| ' | sort > /tmp/ist.txt
diff /tmp/soll.txt <(sort -u /tmp/ist.txt) && [ "$(wc -l < /tmp/ist.txt)" = "$(wc -l < /tmp/soll.txt)" ] && echo VOLLSTAENDIG
```

Erwartet: `VOLLSTAENDIG`. Jede fehlende oder doppelte ID ist zu beheben, bevor der Bericht abgegeben wird.

## Anhang B – Vorlage für `ultar/pruefung.sh` (Weg „Labor+“)

Nur wenn A4 `PASS`. Name, Zeitpunkt der Ausführung und Ausgabedatei gelten so, wie `kernel/ultar-kern/src/ferntest.rs`
sie beschreibt; weicht das von hier ab, gilt der Code. Das Skript läuft einmal als root; es darf höchstens 16 KiB
groß sein (UTF-8, ohne NUL), sonst läuft es nicht und das Kernprotokoll nennt den Grund. In `pruefung.txt` steht
zuerst `start <uptime>`, zuletzt `ende rc=<n> <uptime>` mit dem Rückgabewert des Skripts; fehlt die letzte Zeile,
lief es bei Fristende noch. Es wartet selbst auf den
Systembus. Programme, die nicht im Abbild sind (`wlan-beitreten`, Modelle), legt die SSH-Sitzung vor dem Lauf in ihr
Heim (`/data/ultar/entwickler-heim`) – also erst im zweiten Laborlauf, oder vor dem ersten von Ubuntu aus in den
Ordner auf `ultar-data` mit Besitzer 851.

```sh
#!/bin/sh
# ultar/pruefung.sh – einmal als root im Laborkern; Ausgabe laut ferntest.rs in /data/ultar/ferntest/pruefung.txt
H=/data/ultar/entwickler-heim
i=0; while [ ! -S /run/ultar/bus/desktop.sock ] && [ $i -lt 60 ]; do sleep 2; i=$((i+1)); done
echo "== G8"; K=/data/ultar/log-key/chain.key
ulog head /data/ultar/log --key-fd 3 3<"$K"; ulog verify /data/ultar/log --key-fd 3 3<"$K"
ls -ln /data/ultar/log /data/ultar/log-key; ulog query --service logd --limit 200
echo "== G9"; uinit status
B=/run/ultar/bus/system.sock
echo "== Q1"; uupdate status --socket "$B"; uupdate history --socket "$B"
# ohne angemeldete Person startet keine App (OFFEN-PLAN 1.6): bis zu 10 min warten, dass sich jemand anmeldet (gesperrt genügt)
echo "== Anmeldung"; i=0; until ulaunch start files || [ $i -ge 60 ]; do sleep 10; i=$((i+1)); done; ulaunch stop files
echo "== R1"; ulaunch list
for a in settings files store phone editor pdf doc sheet terminal remote camera images media disks browser; do
  echo "== R1 $a"; ulaunch start "$a"; sleep 5; ulaunch stop "$a"
done
echo "== T1"; ulaunch start browser
for i in $(seq 1 18); do
  sleep 10; ulog query --service app-browser --limit 200 | grep -qE 'ultar-tor: (bootstrapped|bootstrap failed)' && break
done
ulog query --service app-browser --limit 200
echo "== K1"; WLAN_KENNWORT="$(cat "$H/wlan.key")" "$H/wlan-beitreten" /run/ultar/bus/desktop.sock Code-Craft-tech
rm -f "$H/wlan.key"; sleep 10; cat /sys/kernel/ultar/wlan /sys/class/net/wlan0/ultar_ipv4
echo "== K4"; sleep 30; grep -E 'rx repeated|tx data' /sys/kernel/ultar/wlan
ping -c 20 192.168.100.1 | tee /tmp/k4.txt; grep -q ' 0% packet loss' /tmp/k4.txt || { echo "== K4 Wiederholung"; ping -c 50 192.168.100.1; }
ping -c 20 1.1.1.1; grep -E 'rx repeated|tx data' /sys/kernel/ultar/wlan
echo "== S6/S14"; ls -ln /data/ultar/docsign /data/ultar/print
echo "== Ende"; date
```

Die Pfade der Protokollkette (G8) und der Modelle (X1–X6) vor dem Lauf am Abbild prüfen und die Zeilen für X1–X6 bei
Bedarf ergänzen; jede Ergänzung steht im Bericht unter „Abweichungen“.
