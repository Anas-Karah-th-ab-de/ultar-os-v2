# SSH auf den Ultar-Kern – `system/services/ultar-sshd`

Stand: 05.12.2026 · geprüft gegen `main` 4eee87dd, Schalter am Bus gegen `offen/7.10-7.11-7.6-rechte` · Beleg: Linux (05.12.2026: Schalter `ultar-sshd schalter`, `cargo test -p ultar-sshd`, `-p ultar-init`, `-p ultar-busd`, Sperrbildschirm `-p ultar-desktop`, `-p ultar-mobile`); Gerät (05.12.2026: Entwicklerzugang am Beelink an, SSH auf Port 2222 nur mit Schlüssel); QEMU (`ssh-e2e.sh` in `ci.sh`)

## Zweck

Vom PC per SSH auf einen Rechner mit Ultar OS (eigener Kern): Befehle, Dateien kopieren, Weiterleitungen – über
Ethernet oder USB-C (`docs/integration/usb-net.md`). Der Zugang ist der Entwicklerzugang: nur mit eingetragenem
Schlüssel, nur wenn er eingeschaltet ist.

## Aufbau

- `ultar-sshd` ist reines Rust (russh, russh-sftp, tokio), statisch gebaut und läuft direkt auf dem
  Ultar-Kern (Linux-ABI) – **kein Ubuntu-Bereich, kein OpenSSH**.
- Den Start macht der Ultar-Kern selbst (`kernel/ultar-kern/src/shell.rs`, Port **2222**), wenn der Zugang
  eingeschaltet ist; die Dienstdatei `entwickler.toml` ist seit 04.12.2026 gestrichen (kein Abbild nahm sie auf). Die früheren
  `sshd.toml` der Server-/Desktop-Ausgabe (OpenSSH aus dem Ubuntu-Bereich) sind entfernt – zwei
  Dienste hätten um denselben Port gestritten.
- Ein/Aus: `ultar-sshd an|aus`, `/data/ultar/entwickler/an` bzw. `aus`, `/etc/ultar/entwickler` im Abbild
  oder Startparameter `ultar.entwickler=1`. „aus" gewinnt. Der Schalter in den Einstellungen
  (`sharing.ssh`) ist über den Systembus angeschlossen (siehe „Schalter am Bus“).
- **Ohne Neustart**: der Dienst bleibt ohne offenen Port im Leerlauf, bis er eingeschaltet ist **und** ein
  Schlüssel erlaubt ist (Blick auf die Dateien alle 2 s), und öffnet dann den Port – etwa wenn der erste
  Start den Schlüssel aus dem Installer gerade erst einträgt, nach `ultar-sshd an` oder einem Schlüssel aus
  der Web-Verwaltung. Wird er zugeschaltet (`aus`, letzter Schlüssel weg), endet der Prozess (Code 75):
  Port und alle Sitzungen sind zu, `ultar-init` startet ihn neu und er wartet wieder.
- **Server-Ausgabe**: liefert `/etc/ultar/entwickler` mit – der Zugang ist dort standardmäßig an, nimmt
  aber nur eingetragene Schlüssel an. Ohne Schlüssel kommt niemand hinein.
- Schlüssel: `/data/ultar/entwickler/authorized_keys` und `/etc/ultar/entwickler.keys` (Abbild). Hinein
  kommen sie über
  - den **Installer**: Schritt „Konto", Feld „SSH-Schlüssel des PCs (freiwillig)" – eine Zeile
    `ssh-ed25519 …` oder `ecdsa-sha2-nistp256 …` (geprüft: Typ, Base64, Schlüsselblock passt zum Typ).
    Der erste Start (`ultar-firstboot --developer-dir`) trägt ihn ein (Ordner 0700, Datei 0600, keine
    Verknüpfung folgen, nie doppelt). Auf dem Server ist SSH damit direkt nach der Installation nutzbar;
  - die Web-Verwaltung → SSH-Schlüssel (`system/services/ultar-admin`);
  - `ultar-sshd schluessel "<öffentlicher Schlüssel>"` (auch RSA).
- Nur Schlüssel, kein Kennwort, keine Tastatur-Abfrage; Weiterleitung nur zu 127.0.0.1.
- **Als wer er läuft (04.12.2026):** Dienst und Sitzungen sind uid 0 mit allen Kern-Rechten, Ressourcen-Gruppe
  `SYSTEM` – die root-Shell des Entwicklers, mit Absicht. Er steht mit Bedingung und Grund in der Liste der vom
  Kern gestarteten Programme (`system/core/ultar-init/tests/kernel_started.rs`); der Test schlägt fehl, wenn der
  Start nicht mehr hinter dem Schalter steht oder der Kern ein weiteres Programm startet. Ansehen am Gerät:
  `cat /proc/ultar/rechte` (alle Prozesse mit uid, gid, Rechten) und `cat /proc/self/status` (`UltarRights`).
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
- **Ausschalten** ohne Frage (die sichere Richtung): `aus`; der laufende SSH-Dienst schließt Port und Sitzungen
  binnen 4 s (zwei Prüftakte von 2 s hintereinander zu, damit die Sitzung, die `ultar-sshd aus` ausführt,
  ihre Antwort noch erhält).
- **Schlüsselliste** über den Bus: `ssh.keys` (Fingerabdruck, Kommentar, „aus dem Abbild“), `ssh.add_key`,
  `ssh.remove_key` – jede Änderung erst nach einem Grant für genau diesen Schlüssel (Fingerabdruck im Subjekt;
  der Dialog nennt den Aufrufer nach seiner Bus-Kennung). Schlüssel des Abbilds lassen sich hier nicht
  zurücknehmen. Die Liste wird über eine Nebendatei ersetzt (0600). Aufrufen darf nur `app.settings`
  (`bus-policy.toml`); eine Seite dafür hat die Einstellungen-App noch nicht.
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

* **Einschalten zur Laufzeit** öffnet den Port nur, wenn der SSH-Dienst schon wartet (er war beim Start des Kerns
  eingeschaltet); sonst erst nach dem nächsten Start – der Kern startet `ultar-sshd` nur beim Hochfahren
  (OFFEN-PLAN 7.6a). Ausschalten wirkt sofort.
* Die Schlüsselliste schreibt jetzt auch der Schalter (Benutzer 850); eine strenge Prüfung der Schlüsseldateien
  im SSH-Dienst (`ROADMAP-SECURITY.md`) muss diesen Besitzer zulassen. Installer und Web-Verwaltung schreiben
  weiter ohne Systemdialog (root).
* Im Mitschnitt gibt es weiter Wiederholungen (der erste Verlust selbst – Empfangsring/Abfragetakt ~100 Hz); sie
  sind billig (Stand der Messung 28.11.2026). Seit 10.12.2026 skaliert TCP das Fenster bis 1 MiB und wiederholt
  nach drei doppelten Bestätigungen sofort (`integration/kernel-tcp.md`); scp über SSH ist damit nicht neu gemessen.
* Durchsatz und Zugang über das 10G- und das USB-C-Netz an echter Hardware sind nicht gemessen.

## Prüfung

### QEMU: `tools/kern-test/ssh-e2e.sh` (Schlusszeile `SSH: ALLES OK`, in `ci.sh`)

QEMU mit dem Ultar-Kern, frischer Test-Schlüssel: erreichbar; Befehl + `uname` (Ultar-Kern); Exit-Code 7
kommt an; scp 1 MiB hin und zurück (sha256 gleich); sftp `ls`; fremder Schlüssel abgewiesen;
Kennwort abgewiesen; 3 Sitzungen nacheinander und 2 gleichzeitig; Hochladen hält mit dem Herunterladen
Schritt; `ultar-sshd aus` schließt den Zugang zur Laufzeit. Grün auf .12 und .8.
Seit 04.12.2026 dazu: Sitzung und Dienst sind root mit allen Rechten (`UltarRights: 1ffff`, `/proc/ultar/rechte`);
ein Abbild mit Programm und Schlüssel, aber **ohne Schalter** (`ENTWICKLER_SCHALTER=ohne`) startet den Dienst
nicht und antwortet auf Port 2222 nicht; ein Abbild, das wie ein Gerät eingeschaltet ist
(`ENTWICKLER_SCHALTER=daten`: `/data/ultar/entwickler/an`, Schlüssel in `authorized_keys`), ist erreichbar.
`installer-e2e.sh`: der Schlüssel wird im Installer getippt, der erste Start der installierten Platte meldet
`ssh_key=Added`.

### Gerät

Am Beelink ist der Entwicklerzugang eingeschaltet (`/data/ultar/entwickler/an`), SSH auf Port 2222 nur mit
Schlüssel; die Prüfläufe vom 05.12.2026 liefen darüber (`docs/STAND.md`, `docs/OFFEN-PLAN.md` 7.1a).

## Offen

* siehe OFFEN-PLAN 7.1a – Konsolen-Sperre am Gerät; der Entwicklerzugang (und damit SSH) ist dort gewollt an.
* siehe OFFEN-PLAN 7.6a – Einschalten zur Laufzeit startet den SSH-Dienst nicht; Seite für die Schlüssel in den Einstellungen; Lauf in QEMU/am Gerät.
* siehe OFFEN-PLAN 8.3 – TCP-Durchsatz am Gerät nicht gemessen (Fensterskalierung seit 10.12. gebaut).
