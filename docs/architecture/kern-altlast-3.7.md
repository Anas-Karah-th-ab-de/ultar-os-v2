# Kern-Altlast 3.7: Installer, Startseite und Konsole aus dem Kern

Stand 05.12.2026 · Zweig `offen/kern-raus2` · gehört zu `docs/OFFEN-PLAN.md` 3.7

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
| S4 | Kern-Installer löschen: Assistent in `install.rs`, `install_ab.rs`, Befehl `installieren`, `qinstall.py`; Medium ohne `session=`-Zeile meldet das. Etwa 1000 Zeilen und Schreiben auf rohe Platten weniger im Kern | INSTALLER-E2E, AB-TEST, INSTALLER-DISK, Grundprüfung | **offen – hängt an `make-vmware.sh`** (siehe 5) |
| S5 | Sitzung endet → Neustart der Sitzung, dann Zwei-Tasten-Bild; `startseite::run` löschen | neue Prüfung „Sitzung endet“, `desktop-e2e.sh`, `vmware-input-e2e.sh` | offen |
| S6 | Prüf-Einstieg: Testabbild startet `sh` an der seriellen Leitung (Marke auf der Startpartition wie `ultar/testprogramm`); `qtest.py` wartet auf dessen Eingabezeichen; Kern-Befehle der Prüfungen durch `/proc/ultar/*` und Werkzeuge ersetzen. Skript für Skript, beide Wege parallel, bis alle grün sind | jede umgestellte Prüfung einzeln, am Ende ganze `ci.sh` | offen, der große Brocken |
| S7 | `shell::run`/`exec` löschen; Starthelfer nach `start.rs` | ganze `ci.sh` | offen, braucht S4–S6 |

## 4. Risiken

- **CI:** S6 berührt 36 Skripte. Deshalb zuletzt und skriptweise; bis dahin bleibt die Konsole auf Testabbildern.
- **Rettung am Gerät:** Seit S0 gibt es auf einem installierten System ohne Entwicklerzugang keine Befehlszeile
  mehr, wenn die Sitzung nicht startet (z. B. Anzeige-Treiber). Es bleiben Startseite (Geräte, Netz, Sprache,
  Neustart, Aus) und das serielle Protokoll. Der Entwicklerzugang kommt aus den Einstellungen
  (`/data/ultar/entwickler/an`) oder aus dem Systemabbild (`/etc/ultar/entwickler`).
- **„Installiert“ erkennt der Kern** an ruhigem Start (`\ultar\sprache` auf der Startpartition), am A/B-Lader
  oder an `/etc/ultar/sprache`. Fehlt alles drei, gilt das System als Testabbild und die Konsole ist offen.
- **Prüfungen mit installiertem System**, die die Konsole brauchen, müssen den Entwicklerzugang im Testsystem
  setzen (`ab-test.sh` tut es; `qinstall.py` und `make-install-medium.sh` nicht – nicht in `ci.sh`).
- **AB-TEST** hängt bis S3 am Kern-Installer; S4 nie vor S3.
- **Abbildgröße:** kleine Änderungen verschieben die Einbettung des Optimierers (LTO, eine Einheit) spürbar
  (S0 und 7.1 zusammen: `.text` +170 KB ohne neuen Code); nach S4 neu messen.

## 5. Stand nach S1–S3 (05.12.2026) und was S4 aufhält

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
