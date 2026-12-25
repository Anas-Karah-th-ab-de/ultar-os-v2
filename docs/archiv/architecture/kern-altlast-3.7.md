# Kern-Altlast 3.7: Installer, Startseite und Konsole aus dem Kern

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 24.12.2026 (Abschluss, Abschnitt 8, Zweig `offen/w4-kette`) / 23.12.2026 (S5–S7, Zweig `offen/prod-konsole`) / 05.12.2026 · geprüft gegen `main` 4eee87dd · Beleg: QEMU (S0–S4: `konsole-zu.sh` 17/17, AB-TEST 44/44, INSTALLER-E2E, `vmware-input-e2e.sh`; ganze `ci.sh` nach S4 nicht gelaufen)

Status: **S0–S4 umgesetzt und auf `main`** (Zweige `offen/kern-raus2`, `offen/s4-kern-installer`, Merge 5f80fbb1; am Code geprüft: `install.rs` 50 Zeilen, `install_ab.rs` und der Befehl `installieren` gibt es nicht mehr). **S5 umgesetzt, S6/S7 über ein Bau-Feature gelöst** (23.12.2026, Abschnitt 7): der ausgelieferte Kern enthält keine Konsole und keine Startseite

## 1. Bestandsaufnahme

| Datei | Zeilen | Was sie tut | Wer ruft sie | Vorrechte | Gibt es schon als Programm |
|---|---|---|---|---|---|
| `shell.rs` | 733 | (a) Kern-Konsole `run`/`exec`: rund 45 Befehle (auch arabisch) über serielle Leitung und PS/2-Tastatur. (b) Starthelfer, die `main.rs` braucht: `info`, `dhcp`, `partitions`, `entwickler_starten`, `init_starten`, `desktop_starten`, `leerlauf` | `main.rs` (Ende von `efi_main`: immer die Endstation), `startseite.rs` (Kachel „Terminal“), `selftest.rs` | Jeder Befehl läuft mit Kern-Rechten und **ohne Anmeldung**: Programme als root, `firewall offen`, `lesen` (rohe Sektoren), `installieren`, `init`, `ipfest`, `spur` | `ultar-terminal`, `ultar-sshd` (Entwicklerzugang), `/proc/ultar/{geraet,anzeige,firewall,gruppen,sicherheit,verbund,protokoll,boot_slot,rechenzeit,wlan,zeitplan}`, `ultar-devd`, rtnetlink |
| `startseite.rs` | 494 | `startbild` (Startbild mit Fortschritt, vor dem ersten Prozess) und `run` (Startseite: Kacheln Terminal, Geräte, Netz, Sprache, Neustart, Aus) | `main.rs`: `startbild` viermal; `run` nur als Rückfall, wenn die Sitzung (`ultar-init` / `ultar-shell`) fehlt oder endet; Konsolenbefehl `oberflaeche` | Sprache speichern, DHCP, Neustart/Aus – ohne Anmeldung | `ultar-shell`/Desktop, Einstellungen |
| `install.rs` + `install_ab.rs` | 1579 + 218 | Drei Dinge in einer Datei: **Zeichenwerkzeug** (Z. 1–540: `Canvas`, Schrift über `ab_glyph` mit drei eingebetteten TTF, rund 1 MB im Kern-Abbild; auch von `startseite.rs` benutzt), **Platten/GPT** (Z. 540–800: lesen, planen, `gpt_bauen`, eigenes `crc32` – doppelt zu `ultar_slots`), **Assistent** (Z. 800–1579: Eingabe, Seiten, `installieren`, `run`); `install_ab.rs` schreibt das A/B-Layout. Dazu die Sitzungsweiche `startmedium_ist_installer`, `sitzung_starten`, `sitzung_aktiv` | `main.rs` (Medium ohne `session=`-Zeile), Konsolenbefehl `installieren`; Prüfungen: `ab-test.sh` (installiert mit dem Kern-Installer über die serielle Leitung), `qinstall.py` (alt, nicht in `ci.sh`) | Schreibt rohe Platten direkt über `driver::BLOCK` (GPT, Partitionen kopieren, löschen) | `platform/ultar-installer-ui` (Assistent, `engine`: A/B-Layout über `ultar_slots::install`, LUKS, ext4 vergrößern), `ultar-firstboot`. INSTALLER-E2E (`ci.sh` 7f) installiert von A bis Z **ohne** den Kern-Installer |
| `sprache.rs` | 163 | Systemsprache lesen/speichern, Kerntexte | überall | – | bleibt im Kern (Startmeldungen), klein |

**Die CI hängt an der Konsole.** 36 Skripte unter `tools/kern-test` und `tools/vm` fahren über `qtest.py`
(tippt in die Konsole, wartet auf `ultar-kern:/> `), dazu `abtest.py` und `qinstall.py` mit eigener
Erkennung. Fast immer ist der „Befehl“ nur ein Programmstart (`/bin/kerntest` …). Echte Kern-Befehle in
Prüfungen: `geraete`, `anzeige`, `sicherheit`, `partitionen`, `kerne`, `zeige`, `dateien`, `firewall`, `spur`,
`ipfest`, `start`, `installieren`.

**Was ein Installer-Programm vom Kern braucht, gibt es:** Installer-Modus mit `/dev/ultar/disk/<gerät>`
und `/dev/ultar/medium` (`rawpart.rs`: nur Roh-Recht **und** Installer-Identität), `/dev/ultar/part/*` für
die A/B-Slots und `ULTAR-BOOTCTL`, `/proc/cmdline` mit `ultar.profile=installer`. Nach INSTALLER-E2E fehlt
dafür kein Systemaufruf (in dieser Runde nicht neu gelaufen).

**Was fehlt, bevor Code aus dem Kern kann:**
1. ein Installer ohne Bildschirm für AB-TEST (kleines Programm über die `engine` von `ultar-installer-ui`);
2. ein Prüf-Einstieg ohne Kern-Konsole (der Kern startet auf dem Testabbild ein Programm an der seriellen Leitung);
3. die Schreibseite der Kern-Befehle, die Prüfungen benutzen (`anzeige BxH`, `spur`, `ipfest`, `firewall`), als Datei oder Werkzeug (ob `/proc/ultar/*` davon schon etwas schreibbar anbietet, ist je Befehl zu prüfen);
4. ein Rückfall, wenn die Sitzung endet (heute: Startseite des Kerns).

## 2. Zielbild

Der Kern zeigt das Startbild, startet die Sitzung (PID 1) und hält die Maschine. Er enthält keinen
Assistenten, keine Startseite und keine Befehlszeile.

- **Installer:** nur `ultar-installer-ui` in der Sitzung `installer` (Kern-Schnittstelle: `rawpart.rs`).
- **Startseite:** entfällt. Endet PID 1, startet der Kern die Sitzung neu (begrenzt); danach ein Bild mit
  zwei Tasten (Neustart, Aus), kein Menü.
- **Konsole:** `sh`/`ultar-terminal` als Programm hinter Anmeldung oder Entwicklerzugang. Prüfungen sprechen
  mit einem Programm auf dem Testabbild, nicht mit dem Kern.
- **Im Kern bleibt:** Startbild (`startbild` + Zeichenwerkzeug), Sitzungsstart, Sprache.

## 3. Schritte

| # | Schritt | Prüfung | Stand |
|---|---|---|---|
| S0 | Konsole auf installiertem System nur mit Entwicklerzugang (`shell::console_open`: `fs::developer`, wie `kern-schreiben`); Kachel „Terminal“ nur dann; sonst bleiben `neustart`, `aus`, `oberflaeche`. Testabbild und Installationsmedium behalten die Konsole | `konsole-zu.sh` (in `ci.sh`), Grundprüfung, AB-TEST | **umgesetzt 04.12.** |
| S1 | Zeichenwerkzeug aus `install.rs` in ein eigenes Modul (`bild.rs`), rein mechanisch; `startseite.rs` nimmt Zeichnen von dort (Texte, Eingabe und Geräteliste noch aus `install.rs`) | `.text` und Abbildgröße bytegleich (0x285a89 / 4 567 040), Bildschirmfotos erste Installer-Seite und Startseite vorher/nachher bytegleich, Grundprüfung 13/13, VIRTIO-GPU | **umgesetzt 05.12.** (`eb5a78b`) |
| S2 | Doppelte Logik weg: `crc32` und Kopf-/Tabellenbau in `install.rs`, dazu die Kopie von Layout, Startsteuerungs-Abbild und GPT in `install_ab.rs` → `ultar_slots::install` (`tables` dort öffentlich) | AB-TEST 40/40 (fährt `install_ab.rs`); `gpt_bauen` (Medium ohne `ultar-kernel`) fährt kein Lauf – deshalb Host-Vergleich alter gegen neuer Code vor dem Löschen: 200 Fälle bytegleich; `ultar-slots` 28 Tests | **umgesetzt 05.12.** (`1f60c67`) |
| S3 | `ultar-install-headless` (Prüfwerkzeug ohne Bildschirm: derselbe `Wizard`, dieselbe `engine`, Vorgaben aus einer Datei); `ab-test.sh` installiert damit – Medium mit `session=init`, der Dienstverwalter startet es als Nutzer 840 mit dem Recht `raw_device` | AB-TEST 40/40, INSTALLER-DISK, Host-Tests `tests/headless.rs` | **umgesetzt 05.12.** |
| S4 | Kern-Installer löschen: Assistent in `install.rs`, `install_ab.rs`, Befehl `installieren`, `qinstall.py`; Medium ohne `session=`-Zeile meldet das. Etwa 1000 Zeilen und Schreiben auf rohe Platten weniger im Kern | INSTALLER-E2E, AB-TEST, INSTALLER-DISK, Grundprüfung | **umgesetzt 05.12.** (siehe 6) |
| S5 | Sitzung endet → Neustart der Sitzung, dann Zwei-Tasten-Bild; `startseite::run` löschen | neue Prüfung „Sitzung endet“, `desktop-e2e.sh`, `vmware-input-e2e.sh` | **umgesetzt 23.12.** (Abschnitt 7) |
| S6 | Prüf-Einstieg: Testabbild startet `sh` an der seriellen Leitung (Marke auf der Startpartition wie `ultar/testprogramm`); `qtest.py` wartet auf dessen Eingabezeichen; Kern-Befehle der Prüfungen durch `/proc/ultar/*` und Werkzeuge ersetzen. Skript für Skript, beide Wege parallel, bis alle grün sind | jede umgestellte Prüfung einzeln, am Ende ganze `ci.sh` | **ersetzt 23.12.**: die Prüfungen fahren einen Testkern (Abschnitt 7); umgestellt wird nichts mehr (Abschnitt 8) |
| S7 | `shell::run`/`exec` löschen; Starthelfer nach `start.rs` | ganze `ci.sh` | **umgesetzt 23.12.** für den ausgelieferten Kern: `shell.rs` nur mit dem Feature `konsole` |

## 4. Risiken

(Stand vor S5–S7; was heute gilt, steht in den Abschnitten 7 und 8.)

- **CI:** S6 berührt 36 Skripte. Deshalb zuletzt und skriptweise; bis dahin bleibt die Konsole auf Testabbildern.
- **Rettung am Gerät:** Seit S0 gibt es auf einem installierten System ohne Entwicklerzugang keine Befehlszeile
  mehr, wenn die Sitzung nicht startet (z. B. Anzeige-Treiber); seit 23.12.2026 auch mit Entwicklerzugang nicht. Es bleiben
  zwei Tasten (neu starten, ausschalten), SSH mit Entwicklerzugang (`/data/ultar/entwickler/an` oder `/etc/ultar/entwickler`),
  das Installationsmedium und das serielle Protokoll.
- **„Installiert“ erkennt der Kern** an ruhigem Start (`\ultar\sprache` auf der Startpartition), am A/B-Lader
  oder an `/etc/ultar/sprache`. Fehlt alles drei, gilt das System als Testabbild und die Konsole ist offen.
- **Prüfungen mit installiertem System**, die die Konsole brauchen, müssen den Entwicklerzugang im Testsystem
  setzen (`ab-test.sh` tut es; `qinstall.py` und `make-install-medium.sh` nicht – nicht in `ci.sh`).
- **AB-TEST** hängt bis S3 am Kern-Installer; S4 nie vor S3.
- **Abbildgröße:** kleine Änderungen verschieben die Einbettung des Optimierers (LTO, eine Einheit) spürbar
  (S0 und 7.1 zusammen: `.text` +170 KB ohne neuen Code); nach S4 neu messen.

## 5. Stand nach S1–S3 (05.12.2026) und was vor S4 zu entscheiden war (entschieden, siehe 6)

**Gegenüber dem Plan anders:**
- S2: Die eigentliche Doppelung lag in `install_ab.rs` (eigene Kopie von `plan`, `needed`, `bootctl_image`, `gpt`,
  Typ-GUIDs) – die fährt AB-TEST. `gpt_bauen`/`crc32` in `install.rs` gehören zum alten Ein-Wurzel-Layout, das kein
  Lauf fährt (Vermutung des Plans bestätigt); dafür der Host-Vergleich.
- S3: nicht `session=console`, sondern `session=init`. Die Kern-Konsole startet Programme als root mit allen
  Rechten, und die Plattenknoten verlangen die Installer-Kennung (840) – das Programm hätte sich selbst umstellen
  müssen (unsicherer Code, mehr Rechte als die Oberfläche). Über den Dienstverwalter läuft es mit genau den Rechten
  von `ultar-installer-ui` (Nutzer 840, `raw_device`), ohne Compositor und Bus.
- S3: An der `engine` fehlte nichts (sie schreibt das A/B-Layout schon über `ultar_slots::install`); `Wizard`,
  `engine` und `ultar-installer-ui` sind unverändert. Das Programm treibt den `Wizard` Seite für Seite und holt die
  Lösch-Bestätigung dort – nur wenn die Vorgabedatei das Ziel zweimal nennt (`disk`, `erase`).
- `ultar-install-headless` ist ein **Prüfwerkzeug** (Vorgabe des Inhabers: Menschen installieren mit der
  Oberfläche). Es liegt in keinem Produktabbild; die Vorgabedatei enthält ein Kennwort im Klartext.
- Unterschied zum Kern-Installer: die `engine` gibt `ultar-data` den Rest der Platte (ext4 wächst mit) und legt
  die Antworten für den ersten Start in `ULTAR-BOOTCTL` ab; der Kern-Installer kopierte `ultar-data` in
  Mediumgröße. Das Programm startet die Maschine nicht neu (die Prüfung beendet die VM).

**S4 ist nicht umgesetzt – den Kern-Installer braucht noch jemand:**
1. `tools/vm/make-vmware.sh` (ohne `INSTALLER_IMG`): Schritt 3 baut das ausgelieferte VMware-Abbild mit dem
   Kern-Installer (`vmware-vm.py install`, Medium ohne `session=`-Zeile). Daran hängen `vmware-input-e2e.sh`
   (`ci.sh`) und das Abbild für den Inhaber. Der Plan kannte diesen Nutzer nicht.
2. `tools/kern-test/make-install-medium.sh` + `scripts/wsl-x11.py installieren` (Altbestand, `docs/legacy`),
   `tools/kern-test/qinstall.py` (alt, nicht in `ci.sh`).

Für 1 gibt es zwei Wege, beide brauchen eine Entscheidung: (a) `make-vmware.sh` installiert auf dem Bau-Rechner
direkt in die Abbilddatei (die `engine` schreibt auch in Dateien; schnell, kein QEMU) – das wäre aber das
Prüfwerkzeug im Produktbau und hinterließe den Antwortsatz in `ULTAR-BOOTCTL`; (b) `make-vmware.sh` fährt die
Oberfläche wie `installer-e2e.py` (rund 9 Minuten, Konto über den Installer statt vorab angelegt). Erst danach:
Assistent in `install.rs`, `install_ab.rs`, Befehl `installieren`, `qinstall.py` löschen; `startseite.rs` braucht
aus `install.rs` weiter `Lang`, `t`, `Eingabe`, `Taste`, `kategorie`, `geraete_gruppen`, `ip_text`, `platten`
(dorthin umziehen); in `install.rs` bleibt die Sitzungsweiche (`startmedium_ist_installer`, `sitzung_*`).

## 6. S4 umgesetzt (05.12.2026, auf `main` seit Merge 5f80fbb1)

Freigabe des Inhabers: der Kern-Installer wird gelöscht, die Installation mit Oberfläche bleibt.

**Entscheidung zu Abschnitt 5, Punkt 1: Weg (a).** `make-vmware.sh` (ohne `INSTALLER_IMG`) ruft `ultar-install-headless`
auf dem Bau-Rechner auf (`--source medium.img --disk disk.raw=target`, Vorgabe mit Sprache, Konto und Kennwort des
Abbilds, nach dem Lauf gelöscht) – derselbe `Wizard`, dieselbe `engine` wie die Oberfläche, ohne QEMU. Das Programm
bleibt ein Bau- und Prüfwerkzeug: es liegt in keinem Abbild. Das Konto des Abbilds ist weiter das vorab angelegte
(`ultar-authd passwd`); den Antwortsatz, den die `engine` in `ULTAR-BOOTCTL` hinterlässt, wendet `ultar-firstboot`
(auf dem Bau-Rechner, auf die herausgeschnittene Partition und ein Wegwerf-Verzeichnis) an und löscht ihn damit –
das Abbild hat keinen Dienst `firstboot`, ein liegengebliebener Satz würde sonst von einer späteren Fassung
angewandt. Weg (b) (Oberfläche bedienen wie `installer-e2e.py`) bleibt die Prüfung INSTALLER-E2E.
Folge: `ultar-data` füllt im VMware-Abbild jetzt den Rest der Platte (vorher Mediumgröße), und die Installation des
Abbilds läuft nicht mehr auf VMware-ähnlicher Hardware in QEMU – der Start der installierten Platte dort schon
(Schritte 4 und 5, unverändert).

**Aus dem Kern gelöscht:** Assistent (`Ui`, Seiten, `installieren`, `run`), Platten-/GPT-Teil (`gpt_bauen`, `plan`,
`quelle`, `zufall16` …) und `install_ab.rs`; Befehl `installieren` samt Hilfezeilen; `ps2maus::aktiv` (nur der
Assistent rief es). `install.rs` hat noch 50 Zeilen: `startmedium_ist_installer`, `sitzung_starten`,
`sitzung_aktiv`. `Lang`, `t` (nur die Schlüssel der Startseite), `Taste`, `Eingabe`, `kategorie`, `geraete_gruppen`,
`ip_text` und eine `platten`-Liste ohne GPT-Lesen stehen in `startseite.rs` (gehen mit S5). Ein Medium, dessen Marke
weder `session=init` noch `session=console` hat, bekommt eine Zeile `[installer] no installer session …` und die
Kern-Konsole. Kern: 1313 Zeilen weg, 185 dazu; Abbild 4 512 256 Bytes (Bau von main in `/root/w-main`: 4 579 328;
`.text` nicht einzeln gemessen).

**Aufrufer:** `vmware-vm.py install` entfernt (neu `part`: Lage einer GPT-Partition in einer Abbilddatei);
`tools/kern-test/qinstall.py` und `tools/kern-test/make-install-medium.sh` gelöscht (Altbestand, in keiner Prüfung);
`scripts/wsl-x11.py`: `bauen` nimmt `make-vmware.sh` mit `INSTALLER_IMG=1`, `installieren` startet das Medium zum
Bedienen im Fenster, `--auto` gibt es nicht mehr (nicht gelaufen: kein X11 auf dem Bau-Rechner); `konsole-zu.sh`
prüft die geschlossene Konsole mit `partitionen` statt `installieren`. `ab-test.sh` (seit S3), `installer-e2e.sh` und
INSTALLER-CHECK (`build-release.sh` → `make-vmware.sh` mit `INSTALLER_IMG=1`) benutzten den Kern-Installer nicht.

**Gelaufen mit diesem Stand (QEMU auf .8):** Kern-Bau ohne neue Warnung; `konsole-zu.sh` 17/17; AB-TEST 44/44;
INSTALLER-E2E (Installation mit der Oberfläche 500 s, Start von der installierten Platte mit dem Konto);
`make-vmware.sh` über `vmware-input-e2e.sh` (VMWARE-CHECK: 25 Dienste, 5 Apps, Bereich a, Sperrbildschirm);
`vmware-input-e2e.sh` ALLES OK (usb, ps2, usb-hd, usb-xga, bt, je ein Lauf; der bekannte Befund „usb-xga high contrast did not survive a restart“ trat in diesem Lauf nicht auf).
**Nicht gelaufen:** ganze `ci.sh`, INSTALLER-DISK, Grundprüfung, `build-release.sh` (INSTALLER-CHECK),
`scripts/wsl-x11.py`, das VMware-Abbild in VMware Workstation selbst.

## 7. S5 bis S7 (23.12.2026)

**S5, Sitzungsende (`src/start.rs` `sitzung`):** Endet PID 1, beendet der Kern den Rest der Sitzung und startet sie neu,
höchstens dreimal hintereinander (Pausen 1, 2, 3 s; nach zehn Minuten Laufzeit zählt es von vorn). Vorher startete nichts neu,
und nach einem Absturz von PID 1 liefen seine Dienste ohne Verwalter weiter. Danach kommt das Bild mit zwei Tasten
(`startseite::ende`: neu starten, ausschalten) für Tastatur, Maus und serielle Leitung (1, 2, Tab, Pfeile, Enter), Deutsch,
Englisch, Arabisch. Startseite mit Kacheln: gelöscht. Auf der Ersatzanzeige (3.26, kein Bildschirm) wird nichts gemalt; die
Tasten der seriellen Leitung gelten trotzdem, und ein später angesteckter Bildschirm bekommt das Bild.

**S6/S7, Konsole:** Die Prüfskripte fahren weiter über `qtest.py` an der Kern-Konsole; umgestellt ist keins. Die Konsole
(`src/shell.rs`) liegt dafür hinter dem cargo-Feature `konsole`, das nur Testkerne haben. Ohne Feature tritt `konsole_aus.rs`
an ihre Stelle: keine Eingabezeile, kein Befehl, nur die zwei Tasten, auch mit Entwicklerzugang.

| Datei | Kern |
|---|---|
| `kernel/ultar-kern/target/x86_64-unknown-uefi/release/ultar-kern.efi` | ausgeliefert, ohne Konsole (jeder Bau von `build-kern.sh`) |
| `kernel/ultar-kern/target/konsole/ultar-kern.efi` | Testkern (`IMG=1`, `RUN=1`, `KERN_KONSOLE=1`), kommt nur in `out/ultar-kern-esp.img` |

Tor: `tools/release/check-kern-konsole.sh` liest die Kerndatei (Kennung `ULTAR-KENNUNG:KONSOLE=AN/AUS` und Texte der Konsole;
`KONSOLE_TEST=1` ist die Gegenprobe am Testkern). Es läuft in `build-kern.sh`, `make-vmware.sh` und `ci.sh`;
`release-guard.sh` lehnt jede Veröffentlichung mit einem Testkern ab. Verhalten: `konsole-zu.sh` startet beide Kerne
(QEMU 23.12.2026: 50 Prüfungen, ALLES OK; ohne das Merken von PID 1 im Kern sind alle Prüfungen „session ends“ rot).

**Folge am Gerät:** Auch mit Entwicklerzugang gibt es keine Kern-Konsole mehr. Rettung: SSH, die zwei Tasten, das
Installationsmedium. Kern-Befehle in Testanleitungen brauchen einen Testkern.

## 8. Abschluss (24.12.2026)

**Entscheidung der Sitzung vom 24.12.2026, vom Inhaber änderbar:** Die Prüfskripte bleiben an der Konsole des Testkerns; keines wird auf eine
`sh` an der seriellen Leitung umgestellt. Der Zweck von S6 war, die Konsole aus dem ausgelieferten Kern zu bekommen, und das ist erreicht. Die 74
Dateien unter `tools/`, die `qtest.py` benutzen, umzuschreiben brächte an der Sicherheit nichts und nähme den Toren die Vergleichbarkeit mit ihren bisherigen Läufen.
Damit sind OFFEN-PLAN 3.7b (Prüfungen von der Konsole lösen) und 7.1a (Konsolen-Sperre am Gerät) ohne Rest: am Gerät gibt es nichts mehr zu sperren.

| Behauptung | Wodurch sie nicht unbemerkt falsch wird |
|---|---|
| der ausgelieferte Kern enthält keine Konsole | `check-kern-konsole.sh` in `build-kern.sh`, `vorbau.sh`, `make-vmware.sh`: Kennung und drei Texte der Konsole in der Kerndatei; die Gegenrichtung (`KONSOLE_TEST=1`) am Testkern, damit die Suche nicht ins Leere geht |
| … und verhält sich so | Tor `KONSOLE-ZU` in jedem vollen CI-Lauf: Testabbild, installiert, installiert mit Entwicklerzugang, ohne Bildschirm – getippte Befehle tun nichts, nur die zwei Tasten |
| ein Testkern wird nicht veröffentlicht | `release-guard.sh` lehnt `KONSOLE=AN` ab, auch in `.xz`, `.gz`, `.zip` (`test-release-guard.sh` im Job `gate`) |
| das Tor würde es merken | Gegenprobe `KONSOLE-ZU` in `tools/kern-test/gegenproben.toml` (wöchentlich gebaut und gelaufen) |
| am Gerät ablesbar | `/proc/ultar/sicherheit`, Zeile `konsole nicht im kern` (Testkern: `konsole im kern (Testkern)`); `tools/kern-test/geraet-ablesen.sh` wertet sie aus |
