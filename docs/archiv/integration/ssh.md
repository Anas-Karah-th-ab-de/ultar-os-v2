# SSH auf den Ultar-Kern – `system/services/ultar-sshd`

> **Archiv (Stand 24.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 14.12.2026 (Lauscher als 850, SA-5; Kennungsfenster 13.12.; Rest 10.12.2026) · geprüft gegen Zweig `fix/sa5-rest` auf `main` e1b170de0 (Lauscher), sonst wie zuvor: geprüft gegen Zweig `claude/project-thread-xyrk2o` (Behebungsplan 5.1, SECURITY-AUDIT S-03; übriger Aufbau gegen `main` 4eee87dd) · Beleg: Linux (10.12.2026: `cargo test -p ultar-sshd` als root und als nobody, Rauchtest gegen den echten Dienst – Sitzung als 851, Schlüsselliste aus der Sitzung unerreichbar, SFTP, pty, Weiterleitung, Fristen); QEMU (`ssh-e2e.sh` in `ci.sh`, erweitert 10.12.; 10.12.2026 lokal unter TCG gegen `main` e65fb01f + `/tmp`-Fix: `SSH: ALLES OK`; in der CI `SSH: ALLES OK` im CI-Lauf 48799485919, `main` 8d7b36cb, 11.12.2026); Gerät (05.12.2026, Stand vor 5.1); QEMU 13.12.2026 lokal unter TCG, Zweig `claude/project-thread-5tco68`: `SSH: ALLES OK` mit Prüfung `Kennungsfenster 850-851`

## Zweck

Vom PC per SSH auf einen Rechner mit Ultar OS (eigener Kern): Befehle, Dateien kopieren, Weiterleitungen – über
Ethernet oder USB-C (`docs/integration/usb-net.md`). Der Zugang ist der Entwicklerzugang: nur mit eingetragenem
Schlüssel, nur wenn er eingeschaltet ist.

## Aufbau

- `ultar-sshd` ist reines Rust (russh, russh-sftp, tokio), statisch gebaut und läuft direkt auf dem
  Ultar-Kern (Linux-ABI) – **kein Ubuntu-Bereich, kein OpenSSH**.
- Den Start macht der Ultar-Kern selbst (`kernel/ultar-kern/src/start.rs`, Port **2222**), wenn der Zugang
  eingeschaltet ist; die Dienstdatei `entwickler.toml` ist seit 04.12.2026 gestrichen (kein Abbild nahm sie auf). Die früheren
  `sshd.toml` der Server-/Desktop-Ausgabe (OpenSSH aus dem Ubuntu-Bereich) sind entfernt – zwei
  Dienste hätten um denselben Port gestritten.
- Ein/Aus: `ultar-sshd an|aus`, `/data/ultar/entwickler/an` bzw. `aus`, `/etc/ultar/entwickler` im Abbild
  (nur Entwicklungs- und Testabbilder; seit 10.12.2026 schreibt es kein Auslieferungs-Bauskript, Test
  `kein_auslieferungsabbild_schaltet_ein`; der Startparameter `ultar.entwickler=1` gilt nicht mehr). „aus" gewinnt. Der Schalter in den Einstellungen
  (`sharing.ssh`) ist über den Systembus angeschlossen (siehe „Schalter am Bus“).
- **Ohne Neustart**: der Dienst bleibt ohne offenen Port im Leerlauf, bis er eingeschaltet ist **und** ein
  Schlüssel erlaubt ist (Blick auf die Dateien alle 2 s), und öffnet dann den Port – etwa wenn der erste
  Start den Schlüssel aus dem Installer gerade erst einträgt, nach `ultar-sshd an` oder einem Schlüssel aus
  der Web-Verwaltung. Wird er zugeschaltet (`aus`, letzter Schlüssel weg), endet der Prozess (Code 75):
  Port und alle Sitzungen sind zu, `ultar-init` startet ihn neu und er wartet wieder.
- **Server-Ausgabe** (seit 10.12.2026): wie jede Ausgabe standardmäßig **aus**. Der Installer trägt einen eingegebenen
  Schlüssel ein; nur bei der Server-Ausgabe schreibt `ultar-firstboot` mit einem gültigen Schlüssel zusätzlich `an` (die
  Schlüsseleingabe ist dort die eine bewusste Handlung, einen bestätigten Schalter in den Einstellungen gibt es auf dem
  Server nicht). Wirksam schon im ersten Start (seit 15.12.2026 sieht der Kern alle 2 s nach dem Schalter, „Offen“).
- Schlüssel: `/data/ultar/entwickler/authorized_keys` und `/etc/ultar/entwickler.keys` (Abbild). Hinein
  kommen sie über
  - den **Installer**: Schritt „Konto", Feld „SSH-Schlüssel des PCs (freiwillig)" – eine Zeile
    `ssh-ed25519 …` oder `ecdsa-sha2-nistp256 …` (geprüft: Typ, Base64, Schlüsselblock passt zum Typ).
    Der erste Start (`ultar-firstboot --developer-dir`) trägt ihn ein (Ordner 0700, Datei 0600, keine
    Verknüpfung folgen, nie doppelt; Besitzer 850). Auf dem Server ist SSH damit ab dem zweiten Start nutzbar;
  - die Web-Verwaltung → SSH-Schlüssel (`system/services/ultar-admin`; schreibt als root – solche Schlüssel werden seit
    10.12.2026 nicht mehr angenommen, die Web-Verwaltung wird zurzeit nicht ausgeliefert);
  - `ultar-sshd schluessel "<öffentlicher Schlüssel>"` (auch RSA).
- Nur Schlüssel, kein Kennwort, keine Tastatur-Abfrage; Weiterleitung nur zu 127.0.0.1.
- **Als wer er läuft (ab 10.12.2026, SECURITY-AUDIT S-03, Behebungsplan 5.1):** Der Kern startet `ultar-sshd` als root
  nur mit `Rights::DEVELOPER` (`kill_any`, `set_id`, `file_admin` = `308`) und – seit 13.12.2026 (SA-2, V-15) – mit dem
  Kennungsfenster **850–851** (`proc::spawn_hintergrund`, `cred::IdWindow`): `set_id`, `kill_any` und `chown` reichen nur
  bis 850/851 und die eigenen Kennungen, nicht zu root-Prozessen anderer Dienste oder zu Nutzern ab 1000; der Kern meldet
  `Kennungsfenster 850-851`. Er öffnet Port 2222 nur für Sockets dieses
  Benutzers (`offen tcp 2222 nutzer 0`); endet der Dienst, bleibt der Port zu. Jede Sitzung – Shell, Befehl, SFTP (eigener
  Prozess `ultar-sshd sftp-server`) – läuft als Benutzer **851** (`entwickler`) ohne Zusatzgruppen, ohne Kern-Rechte
  (`UltarRights 00000`), mit `no_new_privs`, im Heim `/data/ultar/entwickler-heim`; die eingebauten Befehle (`kernlog`,
  `info`, Fernsteuerung) laufen im Dienst. Warum nicht uid 0 ohne Rechte: root ohne `file_admin` schreibt trotzdem
  root-eigene Dateien (z. B. Dienstdateien, über die init einen Dienst mit vollen Rechten starten würde).
  `/data/ultar/entwickler` hat genau einen Besitzer: **850, Ordner 0700, Dateien 0600** (firstboot, `sshd.toml`,
  `ultar-sshd`, Kern `fs::developer_dir_sealed`). Nur dann zählen `an`, `port`, `authorized_keys` und der Wirtsschlüssel;
  sonst bleibt der Zugang zu (`Ordner gilt nicht: …` im Protokoll); `aus` gilt immer, geschrieben wird nie über eine
  Verknüpfung. Eine Sitzung erreicht den Ordner nicht; `ultar-sshd aus` aus einer Sitzung legt eine Anfrage im Heim ab,
  die der Dienst binnen 2 s umsetzt. Beim Zumachen und beim Start beendet der Dienst alle Prozesse von 851.
  **Fristen:** Anmeldung 30 s, Leerlauf 15 min ohne Kanaldaten (gemessen an der Verbindung, weil in russh jede
  Keepalive-Antwort den eigenen Leerlauf-Zähler zurücksetzt), Keepalive 60 s × 3, höchstens 6 Schlüsselversuche (2 s je
  Ablehnung), höchstens 16 Verbindungen. Folge: ein Befehl ohne Ausgabe für 15 min wird abgebrochen.
  **Was ein Entwickler über SSH nicht mehr kann:** Treiber laden, die Kernpartition schreiben (`kern-schreiben`;
  `s3dev.sh` geht deshalb nicht mehr), neu starten, die Brandmauer ändern, Dienst- oder root-Dateien schreiben, die
  Schlüsselliste ändern, fremde Prozesse signalisieren. Eine root-Befehlszeile hat ein installiertes
  Gerät nirgends mehr (die Kern-Konsole gibt es seit 23.12.2026 nur in Testkernen, `architecture/kern-altlast-3.7.md`). Die
  Hardware-Testanleitung liest über SSH nur (Sitzung 851) und führt Root-Schritte über einen Laborkern aus (Prüfweg „Labor+“).
  Der Dienst steht weiter mit Bedingung und Grund in der Liste der vom Kern gestarteten Programme
  (`system/core/ultar-init/tests/kernel_started.rs`).
- **Eine Verbindung, ein Prozess ohne Rechte (ab 24.12.2026, V-15):** der Dienst nimmt nur noch an. Für jede Verbindung
  startet er `ultar-sshd verbindung` als Sitzungsnutzer 851 ohne Kern-Rechte (`dienst.rs`, `verbindung.rs`); dort laufen
  Schlüsseltausch, Anmeldung, Kanäle, SFTP und Weiterleitungen. Standardeingabe ist ein Steuer-Sockel zum Dienst,
  Standardausgabe die Verbindung. Darüber fragt der Prozess viererlei: ob ein Schlüssel erlaubt ist, die Ausgabe eines
  eingebauten Befehls (`kernlog`, `info`, Fernsteuerung), eine Seite des Fernbilds und das Ende dessen, was das Programm eines
  Kanals zurückließ (ohne Recht erreicht er nur seine Nachfahren); die letzten drei beantwortet der Dienst erst nach einer
  Anmeldung mit einem erlaubten Schlüssel. Ein Fehler im Protokollteil gibt damit höchstens, was eine
  Sitzung hat. **Rest:** der Prozess hält den Wirtsschlüssel (russh unterschreibt damit), und der Dienst sieht die Unterschrift der
  Anmeldung nicht selbst – wer den Prozess vor der Anmeldung übernimmt und einen erlaubten öffentlichen Schlüssel kennt,
  erreicht die eingebauten Befehle (die Fernsteuerung nur bei eingeschaltetem Schalter), nie die Schlüsselliste.
- **Installationsabbild** (`tools/vm/make-vmware.sh`, Desktop): enthält `ultar-sshd` seit 0.9. Der Kern startet es
  beim Hochfahren nur, wenn `/data/ultar/entwickler/an` (bzw. `/etc/ultar/entwickler`) da ist, und öffnet dann den
  Port in der Brandmauer; ohne Schalter bleibt alles zu. Vorher fehlte das Programm im Abbild: der Schlüssel aus
  dem Installer wurde eingetragen, aber es gab keinen Dienst.

### Schalter am Bus (`ultar-sshd schalter`, OFFEN-PLAN 7.6)

- Eigener Dienst unter ultar-init (`rootfs/etc/ultar/services/sshd.toml`): Benutzer **850**, keine Kern-Rechte,
  Bus-Kennung **`system.sshd`** über den eigenen Sockel `/run/ultar/bus/sshd.sock` (`bus.toml`, Gruppe 850),
  besitzt `/data/ultar/entwickler`. Nicht der root-Prozess, der die Sitzungen bedient.
- **Einschalten** nur nach Bestätigung: der Dienst folgt `sharing.ssh` (`settings.changed`); `true` löst
  `sysdialog.authenticate` (Version 2) mit dem Aktionssubjekt `ssh.confirm.on(port)` aus – Kennwort eines
  Verwalters, der Text kommt aus dem Subjekt (`ultar-bus/locales/ssh`). Erst wenn der Grant genau diese Aktion
  bestätigt, nach der Frage ausgestellt, höchstens 60 s alt und seine Nonce unverbraucht ist
  (`sysdialog::grant::Ledger`), schreibt er `an`. Sonst setzt er `sharing.ssh` zurück auf `false`.
- **Wer `sharing.ssh` setzen darf:** die Einstellung ist `AdminOnly`; die Einstellungen-App (`app.settings`) hat
  kein `settings.admin`, darf diese eine Einstellung aber setzen (`ultar-settingsd` `access.rs`
  `CONFIRMED_BY_SERVICE`), weil der Schalter selbst das Kennwort eines Verwalters verlangt und sonst zurücksetzt.
  Jede andere `AdminOnly`-Einstellung, die die App ändert, hält `ultar-settingsd` an und fragt selbst im
  Systemdialog nach dem Kennwort eines Verwalters (`server/confirm.rs`, Subjekt `settings.confirm.set` mit Schlüssel
  und Wert, Grant einmal, höchstens 60 s); ohne Bestätigung bleibt alles, wie es war (settings-e2e `app_cannot_switch_parental`, seit 15.12.2026: der Klick in der App lässt `users.parental` ohne Dialog unverändert – QEMU/TCG; der Weg mit richtigem Kennwort ist dort nicht geprüft). Andere Apps und der Helfer
  nie. Bis 14.12.2026 zeigte die App solche Schalter mit Schloss, und das Abbild enthielt den Dienst `sshd` gar nicht.
- **Ausschalten** ohne Frage (die sichere Richtung): `aus`; der laufende SSH-Dienst schließt Port und Sitzungen
  binnen 4 s (zwei Prüftakte von 2 s hintereinander zu, damit die Sitzung, die `ultar-sshd aus` ausführt,
  ihre Antwort noch erhält).
- **Schlüsselliste** über den Bus: `ssh.keys` (Fingerabdruck, Kommentar, „aus dem Abbild“), `ssh.add_key`,
  `ssh.remove_key` – jede Änderung erst nach einem Grant für genau diesen Schlüssel (Fingerabdruck im Subjekt;
  der Dialog nennt den Aufrufer nach seiner Bus-Kennung). Schlüssel des Abbilds lassen sich hier nicht
  zurücknehmen. Die Liste wird über eine Nebendatei ersetzt (0600). Aufrufen darf nur `app.settings`
  (`bus-policy.toml`).
- **Seite „Entwicklerzugang“** (seit 24.12.2026, OFFEN-PLAN 7.6a): Einstellungen › Teilen › Entwicklerzugang, Adresse
  `settings://sharing/developer` (`apps/ultar-settings/src/{service/ssh.rs,update/developer.rs,view/developer.rs}`): Schalter
  (`sharing.ssh`), Zustand mit Port und Adresse, Liste der Schlüssel (Kommentar, Fingerabdruck, Herkunft), „Schlüssel
  hinzufügen“ (eine Zeile, vorgeprüft: Typ und Base64) und „Entfernen“. Die Frage im Systemdialog läuft auf einem Hilfsfaden
  (`service/asking.rs`): die Seite bleibt bedienbar und liest die Liste neu, wenn entschieden ist. Test
  `ultar-settings --test developer` (5, ar/de/en, RTL, Handybreite).
- **Anzeige:** der Dienst meldet `ssh.state` (gehalten: an/aus, Zahl der Schlüssel); ultar-init nimmt es in
  `security.state` auf (`SecurityFacts.ssh`, Version 3), der Sperrbildschirm (Desktop und Telefon) zeigt dann
  „SSH-Zugang ist an“ in Warnfarbe.
- Die Dateien bleiben die Wahrheit: `ultar-sshd an|aus` an der Konsole wirkt weiter, der Dienst gleicht
  `sharing.ssh` dem Stand der Dateien an (alle 2 s).

### Vom PC verbinden

```bash
ssh -p 2222 root@<adresse>                      # Befehle / Shell
scp -P 2222 datei root@<adresse>:/data/          # Dateien
sftp -P 2222 root@<adresse>
ssh -p 2222 -L 8080:127.0.0.1:8080 root@<adresse> # Gerätedienst auf den PC holen
```

## Verhalten und Grenzen

### TCP-Empfang und Messwerte (QEMU, slirp-Netz, 16 MiB per scp)

| Rechner | hoch (PC → Gerät) | herunter | hoch ohne Platte (`cat > /dev/null`) |
|---|---|---|---|
| .12, vorher | 52,8–58,9 s | 3,4–5,0 s | 43,7–55,7 s |
| .12, jetzt | 5,8–6,0 s | 4,6–5,0 s | 8,8–9,1 s |
| .8, jetzt | 2,3 s | 1,6 s | 7,2 s |

**Ursache des langsamen Empfangs (gemessen mit einem Mitschnitt des Gast-Netzes):** von 28 412 Datensegmenten
zum Gerät waren 10 921 Wiederholungen, dazu Pausen von 1,4–3 s (Zeitablauf des Senders). Der eigene TCP-Stapel
verwarf jedes Segment, das nach einem Verlust vorauseilte – ein Verlust kostete so das ganze Fenster und einen
Zeitablauf. Jetzt (`kernel/ultar-kern/src/socket.rs`):
- vorauseilende Segmente werden begrenzt aufbewahrt (`ooo`, höchstens 64 je Verbindung, innerhalb des Fensters)
  und beim Schließen der Lücke in den Strom übernommen; Überlappungen von Wiederholungen werden richtig zugeschnitten;
- das angekündigte Fenster ist der freie Empfangspuffer (statt fest 65535) – der Sender schickt nie mehr, als Platz ist;
- öffnet sich ein geschrumpftes Fenster wieder, geht sofort eine Fenster-Meldung hinaus.
`ssh-e2e.sh` prüft das: Hochladen darf nicht weit hinter dem Herunterladen liegen (≤ 3 × herunter + 5 s).

### Grenzen

* **Nichts überlebt seinen Kanal (seit 11.12.2026, Gerätebericht HW-5f70e717 I3).** Endet ein Kanal – der Befehl ist
  fertig, die Gegenseite ist weg, oder die Verbindung wurde nach 15 Minuten ohne Daten getrennt (`LEERLAUF`) –,
  beendet der Dienst das Programm des Kanals **mit allem, was es gestartet hat**: seine Prozessgruppe (der Befehl
  führt eine eigene; am Terminal durch `setsid`) und seine Nachfahren, auch wenn sie die Gruppe verlassen haben
  (`sitzung::baum_beenden`, `process::family_of`; SIGHUP, dann SIGKILL; als root nur Prozesse von 851). Ist die letzte
  Verbindung weg, endet zusätzlich jeder Prozess von 851 (`alle_beenden`) – das fängt, was sich von Gruppe **und**
  Elternprozess gelöst hat. Grund: der Kern erlaubt Signale nur an eigene Nachfahren; was eine Sitzung zurücklässt,
  kann keine spätere beenden. Vorher bekam nur das oberste Programm das Signal: am Gerät schrieb `dd` nach dem
  Trennen der Verbindung weiter die Platte voll, und `kill` aus einer neuen Sitzung wurde abgelehnt. Folge: ein
  Auftrag, der länger laufen soll als die Sitzung (`nohup … &`), geht über SSH nicht – dafür ist der Prüfweg am
  Gerät da (`ultar/pruefung.sh`). Ein Befehl, der länger als 15 Minuten nichts ausgibt, wird getrennt und beendet:
  lange Läufe müssen etwas ausgeben.
* **Einschalten zur Laufzeit** öffnet den Port innerhalb von 2 s: der Kern sieht alle 2 s nach dem Schalter
  (`start.rs` `entwickler_nachsehen`, seit 15.12.2026). Ausschalten wirkt sofort und beendet den Dienst; seit 23.12.2026
  startet ihn der Kern nach dem Wiedereinschalten neu, ebenso nach einem Absturz (frühestens 10 s nach dem letzten Start).
* Die Schlüsselliste schreiben der Schalter (Benutzer 850) und der Installer (Besitzer 850); der SSH-Dienst nimmt
  seit 10.12.2026 nur Dateien dieses Besitzers mit 0600 an.
* **Seit SA-5 (14.12.2026, SECURITY-AUDIT V-15) nicht mehr root:** der Kern startet den Lauscher als Nutzer 850 (Besitzer
  des Entwicklerordners, `start.rs` `spawn_hintergrund_als`), Port nur für 850 (`offen 2222 nutzer 850`); Sitzungen laufen
  weiter als 851 (`sitzung.rs` `als()`: Server root oder 850). Ssh-e2e prüft `850 850 308 … ultar-sshd`.
* **Seit SA-6 (14.12.2026, V-15) begrenzt das Kennungsfenster auch `file_admin`** (`cred::IdWindow::files`, `perm.rs`
  `admin_reaches`): der Lauscher liest und schreibt Einträge von 850 und 851, Geräteknoten (Bildschirm, Eingabe) und
  `/run/ultar`; nur lesend die eigenen Dateien des Abbilds (`/etc/ultar/entwickler*`) und was die Fernsteuerung liest
  (`/data/ultar/screen.png`, `tastatur`, `settings.toml`, `settings/system.toml`) – keine andere Datei von root, einer
  Person, einer App oder eines anderen Dienstes, auch nicht über `chown` an 851. Das Sitzungsheim `/data/ultar/entwickler-heim` legt deshalb der Kern an (`start.rs`), bevor er den Lauscher
  startet. Beleg: `rechtetest` „Dateifenster“ (14 Prüfungen) und `ssh-e2e.sh` 24/24 (QEMU/TCG, 14.12.2026); die
  Fernsteuerung (Bildschirmfoto, Eingabe) ist mit der Grenze **nicht** gelaufen – am Gerät prüfen.
* **Restrisiko:** der lauschende Prozess verarbeitet Daten vor der Anmeldung mit `kill_any`,
  `set_id` und `file_admin` – begrenzt auf die Kennungen 850–851; eine Lücke in russh gäbe diese Rechte. Die Trennung des Vor-Anmelde-Teils in einen
  Prozess ohne Rechte ist offen. Ob der Ultar-Kern `no_new_privs` und PDEATHSIG umsetzt, ist nicht belegt (das Beenden
  aller 851-Prozesse beim Zumachen fängt es ab); `/dev/pts/N` gehören weiter root.
* Im Mitschnitt gibt es weiter Wiederholungen (der erste Verlust selbst – Empfangsring/Abfragetakt ~100 Hz); sie
  sind billig (Stand der Messung 28.11.2026). Seit 10.12.2026 skaliert TCP das Fenster bis 1 MiB und wiederholt
  nach drei doppelten Bestätigungen sofort (`integration/kernel-tcp.md`); scp über SSH ist damit nicht neu gemessen.
* Durchsatz und Zugang über das 10G- und das USB-C-Netz an echter Hardware sind nicht gemessen.

## Prüfung

### QEMU: `tools/kern-test/ssh-e2e.sh` (Schlusszeile `SSH: ALLES OK`, in `ci.sh`)

QEMU mit dem Ultar-Kern, frischer Test-Schlüssel: erreichbar; Befehl + `uname` (Ultar-Kern); Exit-Code 7
kommt an; scp 1 MiB hin und zurück (sha256 gleich); sftp `ls`; fremder Schlüssel abgewiesen;
Kennwort abgewiesen; 3 Sitzungen nacheinander und 2 gleichzeitig; Hochladen hält mit dem Herunterladen
Schritt; `ultar-sshd aus` schließt den Zugang zur Laufzeit; Einschalten im laufenden System, aus und wieder an (23.12.2026). Grün auf .12 und .8.
Seit 10.12.2026 (Behebungsplan 5.1) dazu: eine Sitzung ist 851 ohne Kern-Rechte (`UltarRights 00000`, `id -u` 851),
der Dienst root nur mit `308` und Kennungsfenster 850–851 (seit 13.12.2026), Port 2222 nur für uid 0; die Schlüsselliste ist aus einer Sitzung weder lesbar noch
änderbar (Ordner, Abbild-Liste, `ultar-sshd schluessel`, sftp put). scp schreibt als 851 nach `/tmp`: der Kern
führt `/tmp` immer mit `1777` (`perm::standard_dirs`), auch wenn die Platte ein mit `mkdir` angelegtes `0755`-`/tmp`
hat – vorher übernahm er dessen Modus, und scp bekam „Permission denied“ (Kern-Job nach dem Merge von 5.1).
Ein Abbild mit Programm und Schlüssel, aber **ohne Schalter** (`ENTWICKLER_SCHALTER=ohne`) startet den Dienst
nicht und antwortet auf Port 2222 nicht; ein Abbild, das wie ein Gerät eingeschaltet ist
(`ENTWICKLER_SCHALTER=daten`: `/data/ultar/entwickler/an`, Schlüssel in `authorized_keys`), ist erreichbar.
`installer-e2e.sh`: der Schlüssel wird im Installer getippt, der erste Start der installierten Platte meldet
`ssh_key=Added`.
Seit 11.12.2026 dazu (Abschnitt l, eine zweite Verbindung bleibt dabei offen, damit das Ende des **Kanals** die
Programme beendet und nicht das Aufräumen nach der letzten Verbindung): ein Befehl mit Kette und Hintergrundauftrag
(`sleep 300 | sleep 301 & sleep 302 … & wait`) läuft, die PC-Seite wird getrennt, eine neue Sitzung findet keinen der
Prozesse mehr; ein Befehl, der endet, nimmt seinen Hintergrundauftrag mit; ein Auftrag mit eigener Gruppe, dessen
Schale geendet hat (`set -m; sleep 309 &`), läuft weiter, bis die letzte Verbindung weg ist, und endet dann.
QEMU/TCG 11.12.: `SSH: ALLES OK` mit den drei Zeilen („6 matches while it ran, 0 left; another connection open“,
„0 left“, „1 before, 0 after“). Gegenprobe mit einem Dienst, der wie vorher nur das oberste Programm beendet: die
ersten beiden Zeilen `FAIL` (3 und 4 Prozesse übrig), `SSH: FEHLER`.

### Gerät

Am Beelink ist der Entwicklerzugang eingeschaltet (`/data/ultar/entwickler/an`), SSH auf Port 2222 nur mit
Schlüssel; die Prüfläufe vom 05.12.2026 liefen darüber (`docs/STAND.md`, `docs/OFFEN-PLAN.md` 7.1a).

## Offen

* siehe OFFEN-PLAN 7.1a – Konsolen-Sperre am Gerät; der Entwicklerzugang (und damit SSH) ist dort gewollt an.
* siehe OFFEN-PLAN 7.6a – Lauf der Seite in QEMU/am Gerät. Einschalten zur Laufzeit startet den
  Dienst seit 15.12.2026: der Kern sieht alle 2 s nach dem Schalter (`start.rs` `entwickler_nachsehen`, aus der Prozess- und der
  Leerlaufschleife) – gleicher Schalter, gleicher versiegelter Ordner, gleiche Rechte wie beim
  Hochfahren; aus und wieder an ohne Neustart seit 23.12.2026. Anlass: G1, nach jeder
  Installation blieb Port 2222 bis zum zweiten Start zu (der erste Start schreibt `an` erst nach dem Blick des Kerns).
* siehe OFFEN-PLAN 8.3 – TCP-Durchsatz am Gerät nicht gemessen (Fensterskalierung seit 10.12. gebaut).
