# Agenten-Plan: offene Punkte, priorisiert, autonom abarbeitbar

Stand 01.12.2026 · Quelle: `docs/OFFEN-PLAN.md`, `docs/STATUS.md` (Abgleich 01.12.2026), `docs/LIVE-VOLLENDUNG.md`,
`docs/ROADMAP-SECURITY.md`, `docs/OFFEN-VERBUND-HELFER.md`. Dieses Dokument ist die Arbeitsanweisung für mehrere Agenten.

## 1. Betriebsvertrag (gilt für jeden Auftrag)

Du arbeitest allein und ohne Rückfrage. Du bist fertig, wenn die **Abnahme** deines Pakets selbst grün gelaufen ist
und der PR steht. „Sollte gehen“ zählt nicht, nur Ausgaben, die du gesehen hast.

**Ablauf je Paket**
1. `tools/agent/setup.sh` (einmal je Container, installiert QEMU, Rust-Ziele, Werkzeuge; ohne `/dev/kvm` laufen die QEMU-Tests im Emulator, langsamer, aber gültig).
2. Neuer Zweig `claude/<paket-id>-<thema>` von `origin/main`. Nie auf `main`, nie force-push, kein History-Umbau.
3. **Zuerst die Abnahme rot sehen** (Ausgangslage), dann ändern. Fehlt ein Test, schreibst du ihn zuerst und siehst ihn fehlschlagen.
4. Kleine Commits, ein Thema je Commit. Nur die geänderten Pfade mit `git add <pfad>` (nie `git add -A`).
5. Nach jedem Commit: `tools/agent/verify.sh quick <betroffene Crates>`. Vor dem PR zusätzlich die Kern-Prüfungen deines Pakets: `tools/agent/verify.sh kern <namen>`.
6. Push, Draft-PR gegen `main`, PR-Text: Ziel, Abnahme-Ausgabe (Zeilen kopieren), was **nicht** geprüft wurde. Danach `subscribe_pr_activity`; CI-Fehler, die dein Diff verursacht, behebst du, fremde meldest du in einem Kommentar.
7. Übergabe am Ende (im PR): Stand, geänderte Dateien, ausgeführte Prüfungen mit Ergebnis, Rest, nächster Schritt.

**Selbsttest-Werkzeuge**

| Befehl | Prüft | Dauer |
|---|---|---|
| `tools/agent/verify.sh quick [crate …]` | `cargo fmt --check`, `ultar-check all`, Clippy (streng für die Crates aus `STRICT_PACKAGES` in `ci.yml`), `cargo test` je Crate. Manifest-Pfade wie `drivers/kernel/iwl/Cargo.toml` sind erlaubt. | Minuten |
| `tools/agent/verify.sh kern <name …>` | baut den Kern (≈1,5 min) und fährt die genannten QEMU-Ende-zu-Ende-Prüfungen, jede mit Urteilszeile | je 1 bis 60 min |
| `tools/agent/verify.sh kern smoke` | `ausschalten` + `ssh` als schneller Kern-Test | ≈ 5 min |
| `tools/agent/verify.sh list` | alle Namen und ihre Urteilszeilen | – |
| `tools/kern-test/ci.sh` | die ganze Kern-Prüfung (`INSTALLER_E2E=0` lässt die 15 min lange Installation weg) | über 1 h, nur einmal vor dem letzten Merge, im Hintergrund |

Alles endet mit `VERIFY: ALLES OK` oder `VERIFY: FEHLER`. Gemessen in der Cloud-Umgebung: `ausschalten` ≈ 40 s, `desktop` ≈ 3 min (Emulator, 4 Kerne).

**Harte Grenzen**
- Nie einen Test überspringen, löschen oder abschwächen, um grün zu werden. Eine rote Prüfung, deren Ursache die Umgebung ist, wird im PR gemeldet, nicht versteckt.
- Nie behaupten, etwas laufe auf echter Hardware, wenn es nur im Emulator oder als Unit-Test lief. Schreibe „QEMU“ bzw. „Unit-Test“ dazu.
- **Hardware-Pakete** (Beelink, ThinkPad, echter Dongle) schließt nur ein Mensch am Gerät ab. Du lieferst Code, Emulator-/Unit-Nachweis und eine Prüfliste in `docs/LIVE-VOLLENDUNG.md` und markierst das Paket im PR als „wartet auf Hardware“. Das ist ein gültiges Ende.
- Kein Zugriff auf andere Repositories, keine Secrets, kein Löschen oder Umbenennen außerhalb deines Bereichs.
- Dateien im Kern (`kernel/ultar-kern/src/{syscall,proc,main,mm…}.rs`) gehören immer nur dem Paket, das gerade in seiner Welle dran ist (siehe „Konflikte“).
- Der Inhaber entscheidet: Umbenennungen, neue Abhängigkeiten, Schnittstellenänderungen am Bus. Bei Bedarf: im PR vorschlagen, nicht umsetzen.

**Konflikte.** Pakete mit Kern-Dateien laufen **nacheinander**: A2 → B-Kette → C1 → C4. Alle anderen Pakete arbeiten in eigenen Verzeichnissen und dürfen parallel laufen. Wer in die Datei eines anderen Pakets muss, wartet, bis dessen PR gemergt ist, und merged `main` ein (kein Rebase).

## 2. Reihenfolge und Prioritäten

| Welle | Prio | Pakete | Startbedingung |
|---|---|---|---|
| 0 | P0 | **A0** | sofort |
| 1 | P0 | **A1, A2, A3, A4** (A2 allein im Kern) | A0 gemergt (CI grün) |
| 2 | P1 | **B1→B2→B3→B4** (eine Kette), **B5**, **B6**; Termine für Menschen: **B7, B8, B9** | A0 gemergt; B1 nach A2 |
| 3 | P2 | **C1** (nach der B-Kette), **C2, C3, C5, C6, C7, C8**, **C4** (nach C1) | je nach Paket |
| 4 | später | **D1** zuletzt, **D2 bis D5** | D1 erst, wenn keine anderen Zweige offen sind |

---

## 3. Aufträge

Jeder Block ist ein fertiger Auftragstext. **Ausgangslage** ist, was heute schon rot ist oder fehlt. **Abnahme** sind die Befehle, die du selbst ausführst und deren Ausgabe du im PR zeigst.

### A0 · CI auf `main` grün (P0, klein)
- **Ziel:** `main` besteht `cargo fmt --all --check`; vorbestehend rote Tests geklärt.
- **Ausgangslage (gemessen 01.12.):** Format-Diffs in `system/services/ultar-netd/{src/wifi/driver.rs,src/calls.rs,examples/wlan-beitreten.rs}`; `cargo test -p ultar-launcher --test cell` schlägt bei `a_malicious_app_cannot_leave_its_cell` fehl (`cgroup.procs` leer).
- **Aufgaben:** `cargo fmt -p ultar-netd` (nur Formatierung, eigener Commit). Ursache des `cell`-Tests finden: Code-Fehler oder fehlende cgroup-Rechte der Umgebung? Code-Fehler beheben; bei Umgebungsursache nur melden, nicht überspringen.
- **Abnahme:** `tools/agent/verify.sh quick ultar-netd ultar-launcher` → `VERIFY: ALLES OK`; `cargo test -p ultar-launcher --test cell` grün oder die Umgebungsursache belegt im PR; `tools/agent/verify.sh kern launcher desktop` grün.

### A1 · R1: Root-Dienste aufteilen (P0, Sicherheit)
- **Ziel:** Weniger Dienste mit uid 0. Reihenfolge: `net` (Adressen/Routen als Helfer hinter dem Bus, DHCP/WLAN als eigener Benutzer), `netzregeln`, `drivers`, `seat`, `ril`, `llm-compat`. By design Root bleiben `shell`, `entwickler`; Test-/Hersteller-HAL-Dienste nicht anfassen.
- **Bereich:** `rootfs/etc/ultar/services/*.toml`, `system/services/*`, `system/core/ultar-init/tests/shipped_services.rs`. Kein Kern-Code.
- **Ausgangslage:** 25 Dienstdateien ohne `user` (20 in `rootfs`, 5 in `editions`); `ROOT_ALLOWED` im Test hat 20 Einträge und darf nur schrumpfen.
- **Vorgehen:** je Dienst ein Commit: eigenen Benutzer vergeben (Kennung im freien Bereich, nicht doppelt), nur die nötigen Kern-Rechte laut Dienstdatei, Root-Teil als kleiner Helfer. Eintrag aus `ROOT_ALLOWED` entfernen.
- **Abnahme:** `cargo test -p ultar-init --test shipped_services`; `tools/agent/verify.sh quick ultar-init ultar-service`; `tools/agent/verify.sh kern init svc dienste netz launcher desktop` (für `ril` zusätzlich `telefon`). Im PR: Zahl vorher/nachher in `ROOT_ALLOWED`; `docs/STATUS.md` (Abgleich) und `docs/review/OFFENE-BEFUNDE.md` (R1) aktualisieren.

### A2 · TLB-Shootdown für `mprotect`/`munmap` – erledigt in `main`
- **Stand 01.12.2026:** bereits in `main` (`91571797`, `386b4287`, `1d038da2`; `SCHUTZTEST: ALLES OK` in `ci.sh`). Kein Auftrag mehr; der Rest dieses Blocks ist Verlauf. Die Kern-Kette beginnt mit B1.
- **Ziel:** Nach `mprotect`/`munmap` sehen andere Prozessorkerne keine alte Abbildung mehr.
- **Ausgangslage:** `docs/STATUS.md` erwähnt einen Entwurf auf `wip/tlb-shootdown`; dieser Zweig existiert im Repository **nicht** (geprüft 01.12.: nur `main` und `feat/fa-p5-android`). Also von Grund auf entwerfen. Lies zuerst `docs/integration/kernel-isolation.md`, `kernel-memory-groups.md` und `kernel/ultar-kern/src/apic.rs` (IPIs) und `mem.rs`.
- **Vorgehen:** zuerst ein Ring-3-Test `kernel/ultar-kern/user/tlbtest.c` schreiben (ein Faden hält eine Seite im TLB, ein anderer Kern ändert Rechte/hebt auf, der erste muss danach `SIGSEGV` bekommen, nie alte Daten lesen), in `user/Makefile`, `scripts/build-kern.sh` und `tools/kern-test/ci.sh` eintragen wie `schutztest`. Test muss vor der Änderung **rot** sein (mit `SMP=4`). Dann IPI-Shootdown umsetzen.
- **Abnahme:** `SMP=4 tools/agent/verify.sh kern ausschalten` plus das neue `tlbtest` in `ci.sh` mit Urteilszeile `TLBTEST: ALLES OK`; `SCHUTZTEST`, `GRENZTEST`, `ZELLTEST`, `SPAWNTEST`, `WECKERTEST` bleiben grün (über `ci.sh`, im Hintergrund). Ein Lauf mit 1 Kern und einer mit 4. Kein Leistungsverlust größer als 5 % bei `tools/ultar-check`-Budgets, falls messbar.

### A3 · USB-C-Netz am echten Dongle vorbereiten (P0, Hardware am Ende)
- **Ziel:** CDC-ECM/NCM gehärtet, Vendor-Treiber (AX88179, RTL8153) ergänzt, `ultar-sshd`-Empfangstempo verbessert.
- **Bereich:** `kernel/ultar-kern/src/drivers/gen_xhci/{rndis,cdc_ecm,net_common}.rs`, `system/services/ultar-sshd`. Reine Logik (Deskriptor-Parser, Rahmenformate) in ein eigenes Crate nach dem Muster `drivers/kernel/usb4` mit Unit-Tests.
- **Ausgangslage:** RNDIS läuft in QEMU (`usb-net-e2e.sh` meldet `RNDIS: bind, MAC/DHCP/TCP …` und am Ende `USBNET: TEILWEISE cdc-ecm`, weil QEMU keinen echten ECM-Dongle nachbildet; `SSH: ALLES OK`), Empfangstempo ≈ 0,3 MB/s (`docs/integration/ssh.md`), CDC-ECM-Treiber vorhanden, nie mit echtem Gerät geprüft.
- **Vorgehen:** Tempo messen (vorher, in `ssh-e2e.sh` die scp-Zeit ausgeben), Engpass belegen, beheben, nachher messen. Für ECM/NCM Unit-Tests gegen Deskriptoren echter Dongles (aus `docs/`/Linux-Doku nachbauen). QEMU kennt nur RNDIS und ECM; NCM bleibt Unit-Test.
- **Abnahme:** `tools/agent/verify.sh quick <neues Crate>`; `tools/agent/verify.sh kern usbnet ssh`; im PR die Tempo-Zahlen vorher/nachher. **Wartet auf Hardware:** Prüfliste „echter Dongle“ (Anstecken, `usb0`, DHCP, `ssh`, scp 100 MiB) in `docs/LIVE-VOLLENDUNG.md` §4 ergänzen.

### A4 · Leichte Sicherheitsrestpunkte (P0/P1)
- **Ziel:** `SCM_CREDENTIALS`, devd-Index ohne Seriennummer, Bus-Grenzen je Kennung, Einstellungsdienst-Reste, Server-Härtung (Namen normalisieren, Geräte je Konto, Signal-Ratenbegrenzung), S-14, `getpeername` für lokale Sockets (siehe `docs/OFFEN-WARNUNGEN.md`).
- **Vorgehen:** je Punkt ein roter Test zuerst (Quelle: `docs/review/OFFENE-BEFUNDE.md`), dann Fix. Kern-Punkte (`SCM_CREDENTIALS`, `getpeername`) erst nach A2 anfassen.
- **Abnahme:** `tools/agent/verify.sh quick <betroffene Crates>`; `tools/agent/verify.sh kern rechte devd` und für Kern-Punkte `ci.sh`-Ausschnitt `RECHTETEST`.

### B1→B4 · Plattform: ACPI-AML, Energie, Sensoren, Wachhund + TPM (P1, Kern, eine Kette)
Ein Agent nacheinander, ein PR je Schritt. Start erst nach A2.
- **B1 ACPI-AML-Interpreter (S5):** Interpreter als reines Crate `drivers/kernel/acpi-aml` (nach dem Muster `drivers/kernel/usb4`), Test-Tabellen aus ASL mit `iasl` (`acpica-tools`, von `setup.sh` installiert) und aus QEMU-DSDT. Schnittstellen: `_STA`, `_CRS`, Embedded Controller, Akku (`_BST`), Deckel, Thermik. Abnahme: `cargo test --manifest-path drivers/kernel/acpi-aml/Cargo.toml`; `verify.sh kern ausschalten devd`. Vor Hardware: eine echte Beelink-DSDT (`/sys/firmware/acpi/tables/DSDT` unter Linux, vom Inhaber) als Golden-Test ablegen.
- **B2 Energie (S6):** HWP, C-Zustände, RAPL, S3/s2idle. Abnahme: Unit-Tests der Register-Logik, `verify.sh kern ausschalten desktop`; Messung nur am Gerät.
- **B3 SMBus/SPD + Sensoren (S8).**
- **B4 Hardware-Wachhund + TPM 2.0 (S7)** mit TPM-Bindung für LUKS (`system/core/ultar-luks`, `ultar-unlock`). Abnahme: TPM-Emulator (`swtpm`, per `apt`) in QEMU; `verify.sh kern crypt installer`.
- **Wartet auf Hardware:** Prüfliste je Schritt in `docs/LIVE-VOLLENDUNG.md`.

### B5 · WLAN-Nacharbeit (P1)
- **Ziel:** Wiederverbinden nach Trennen am Gerät, WPA3, HT/VHT/HE (heute 20 MHz, bis 54 Mbit/s).
- **Bereich:** `drivers/kernel/iwl` (reines Crate, Tests gegen Linux-Mitschnitt), Kern `iwl_*.rs`/`genl.rs`, `system/services/ultar-netd`.
- **Abnahme:** `tools/agent/verify.sh quick drivers/kernel/iwl/Cargo.toml ultar-netd ultar-netproto`; WPA3-SAE als Unit-Test mit Testvektoren aus der Norm. **Wartet auf Hardware** (Beelink, echter Zugangspunkt, `docs/integration/wlan.md` §Offen).

### B6 · Bluetooth-Firmware-Ladung (P1)
- **Ziel:** `download_intel_fw` in `bt.rs` (Secure Send 0xFC09, Intel Reset 0xFC01, DDC 0xFC8B), Gerüst laut `docs/LIVE-VOLLENDUNG.md` §1.
- **Abnahme:** Parser/Fragmentierung als Unit-Test gegen echte `.sfi` (Datei in `/lib/firmware/intel`, nicht ins Repo); `tools/agent/verify.sh kern bt`. **Wartet auf Hardware** (Bootloader-Modus nach Kaltstart).

### B7 · Live-Sitzung am Beelink (Mensch, P1)
Ein Mensch am Gerät: NVMe-Schreibtest, VT-d (2 Einheiten), SD mit eingelegter Karte, E610-Durchsatz mit Gegenstelle. Ein Agent bereitet die Checkliste samt Befehlen und Erwartungswerten vor (`docs/LIVE-VOLLENDUNG.md` §4) und wertet die Ausgaben aus, die der Mensch einfügt.

### B8 · VMware-Installationstest I1 (Inhaber)
`UltarOS-v2-installer.zip` (Actions → „Installer image“) testen; Befunde (`serial.log`) als Einzelaufträge an Agenten.

### B9 · Laptop: Touchpad, Ton, Akku (P1, Hardware ThinkPad)
I2C-HID (LPSS), HDA-Codec-Wege, Akku über B1. Abnahme im Emulator nur Unit-Tests der Parser; Rest **wartet auf ThinkPad**.

### C1 · P2b + Installer-Rest (P2, Kern, nach der B-Kette)
`install.rs`, `startseite.rs`, `shell.rs` aus `kernel/ultar-kern/src/main.rs` in `apps/ultar-installer-ui`/Dienste verlagern; I3 (Netz im Installer), I4 (Startreihenfolge nach „Neu starten“). **Abnahme:** `tools/agent/verify.sh kern installerdisk installer crypt ab` (`installer` ≈ 15 min im Emulator).

### C2 · Fremd-Apps auf dem Ultar-Kern (P2)
Android-ART (`/proc/<pid>/maps`, `MAP_32BIT`, Absturz beendet ART nicht), Wine-WoW64 (`int 0x80`, `set_thread_area`, 0x23-Selektor), Store lädt Komponenten, Freigabeschlüssel im Abbild. **Abnahme:** `verify.sh kern fremd wine foreignapp wayland`; Doku `docs/integration/{kern-wine,ultar-foreign}.md` aktualisieren. Kern-Dateien nur in Absprache mit dem Kern-Paket der laufenden Welle.

### C3 · Sicherheits-Fahrplan S2 bis S8 (P2, in Teilpakete zerlegen)
Je Phase aus `docs/ROADMAP-SECURITY.md` (Namen dort ≠ Treiber-S-Nummern!) ein eigener Auftrag: S2 Objekt-Capabilities, S3 DMA V2 (IOMMU je Gerät), S4 KPTI/Syscall-Filter, S5 Helfer/Fernsteuerung, S6 Schlüssel, S7 Integrität, S8 Secure Boot. Die Abnahme steht je Phase in der Tabelle der Datei (z. B. S3: Gerät greift außerhalb seiner Puffer → Fehler protokolliert, Kern läuft). Erster Schritt für den Agenten: die Phase in 3 bis 6 PR-große Aufgaben zerlegen und ablegen.

### C4 · Ladbare Kern-Module `.uko` (P2, Kern, nach C1)
**Abnahme:** `verify.sh kern devd`; ein Treiber wird als `.uko` geladen, entladen, neu geladen.

### C5 · Verbund und Helfer (P2)
Punkte aus `docs/OFFEN-VERBUND-HELFER.md` und `docs/HELFER-AYO-PLAN.md`. B3 und C5 brauchen zuerst eine Entscheidung des Inhabers. **Abnahme:** `verify.sh quick ultar-mesh ultar-verbund`; `tools/verbund-chaos/chaos.sh` wie in `tools/verbund-chaos/ERGEBNIS.md`.

### C6 · Kleine Oberflächen- und Sprachpunkte (P2)
`ultar-sprache` entfernen (alle Aufrufer auf `ultar-i18n`), Anruf-Bildschirm an `calld` binden, BT-Tastaturen über feste Erzeuger-Kennung, `settings://apps/<id>`, `ultar-files --select` („Im Ordner zeigen“). **Abnahme:** `verify.sh quick ultar-i18n ultar-files ultar-settings ultar-desktop`; `verify.sh kern settings desktop telefon`.

### C7 · NPU bis zur ersten Inferenz (P2, Hardware)
`drivers/kernel/intel-npu` von WIP zur belegten Inferenz. **Abnahme:** `verify.sh quick drivers/kernel/intel-npu/Cargo.toml`; Hardware-Beleg nur am Beelink.

### C8 · Intel-Anzeige: Helligkeit, Schlafmodus, ThinkPad (P2, Hardware)
`drivers/kernel/intel-display`. **Abnahme:** `verify.sh quick drivers/kernel/intel-display/Cargo.toml`; Gerät: Beelink bzw. ThinkPad.

### D1 · Umbenennung der deutschen Bezeichner (zuletzt)
Erst starten, wenn **keine anderen Zweige offen** sind. Mechanisch, je Crate ein PR, mit Alias-Brücke wo Bus-Namen betroffen sind (Entscheidung 2 in `docs/PLAN.md`). **Abnahme:** `ci.sh` komplett.

### D2 bis D5 (später)
D2 ARM64 / P11 · D3 Stufe 4 (NVIDIA, DisplayLink, Fingerabdruck) · D4 arabische Texte gegenlesen (Mensch) · D5 toter Code laut `docs/OFFEN-WARNUNGEN.md` anschließen oder streichen.

## 4. Fallstricke, die du kennen musst
- `ultar-check` bewertet vorhandene Release-Binärdateien in `target/` gegen Größenbudgets. `verify.sh` übergibt deshalb ein leeres Ziel; rufst du `ultar-check` selbst auf, nimm `--target-dir target/aarch64-unknown-linux-gnu`.
- Die Kern-Prüfungen schreiben Binärdateien nach `kernel/ultar-kern/user/` und `out/`; sie gehören nicht in Commits (`git status` vor jedem Commit lesen).
- Unter dem Emulator sind Zeitmessungen unzuverlässig; Leistungsaussagen nur mit KVM oder am Gerät.
- Namen `S1…S12` (Treiber), `S1…S8` (Sicherheits-Fahrplan) und `S-4…S-15` (Befunde) sind verschieden; immer mit Dokument nennen.
- Alle Texte der Oberfläche über `ultar-i18n`-Schlüssel (ar/en/de), Bezeichner im Code englisch.
