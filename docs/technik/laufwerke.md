# Laufwerke und Datenträger

Stand: 26.12.2026 · Grundlage: `main` bca20d3b8 und PR #238 · Für: Entwickler, Sicherheitsprüfer

## Zweck

Sticks, Karten und Platten lassen sich benutzen, verschlüsseln, einteilen und löschen. Keine App sieht dabei ein Kennwort, und keine kann
die Platte beschädigen, von der das System läuft.

## Aufbau

| Teil | Ort | Aufgabe |
|---|---|---|
| Laufwerksdienst | `system/services/ultar-volumed` | hängt ein und aus, formatiert, öffnet Verschlüsseltes, ändert Platten |
| Verträge | `system/core/ultar-bus/src/messages/volumes*.rs` | was eine App wünschen darf |
| Format der Verschlüsselung | `system/core/ultar-luks` | LUKS1 und LUKS2 lesen, LUKS2 anlegen |
| Kern | `crypt_laufwerk.rs`, `rawpart/` | entschlüsselte Sicht auf das Laufwerk, Zugriff auf Partitionen |
| App „Datenträger“ | `apps/ultar-disks` | Seiten „Laufwerke“ und „Partitionen“ |

Der Dienst läuft nur, solange ein Wechsellaufwerk steckt oder jemand fragt. Er hat das eine Kernrecht `mount` und kein Netz.

## Wie ein Laufwerk heißt

Der Kern benennt den Ordner eines Laufwerks und die Platten selbst (`usb0-2048`, `nvme0n1`). Das sagt niemandem etwas. Angezeigt wird
überall derselbe Name; er entsteht an zwei Stellen (seit 25.12.2026):

| Bekannt ist | Name | Stelle |
|---|---|---|
| Art, Name, Größe | der Name vom Formatieren, sonst Art und Größe: „USB-Speicher 32,0 GB“ | `ultar-i18n`, `units::drive_name` |
| nur Ordner, Adresse oder Kennung | nachgeschlagen in `volumes.state`; ein unbekanntes heißt nach seiner Art, meist „USB-Speicher“ | `ultar-bus`, `messages/volumes_names.rs` |
| nur der Name der ganzen Platte (Aufgaben, Einrichtung) | die Art, bei mehreren mit Nummer: „Festplatte 2“ | ebenda, `disks_called` |

- **Systemdialog:** Er hört `volumes.state` mit (nur lesen) und wartet nie auf den Dienst. Kommt der Name erst nach der Frage, wird sie neu
  geschrieben. Die Zustimmung gilt der Adresse, nicht dem Namen. Die Schritte eines Ablaufs nennen das Laufwerk ebenso, in der Frage und in
  „Einstellungen › Abläufe“ (`ultar-dialog-core`, `named`).
- **Store, Offline-Quellen:** Er liest `volumes.state`, wenn er Quellen findet, und wartet höchstens eine Sekunde. Partitionen, von denen ein
  Rechner nur startet, bietet er nicht an.
- **Rechte:** Nur zum Hören von `volumes.state` kamen dafür `system.sysdialog`, `app.store` und `app.office-suite` dazu (dessen eigenes
  Dateifenster für mehrere Dateien und Ordner). Rufen dürfen sie beim Laufwerksdienst nichts (`policy_drives_tests.rs`).
- Wer einen Ordner unter `removable` oder `/media` anzeigt, nimmt eine dieser Stellen, nie den Ordnernamen.

## Verschlüsselte Laufwerke

- **Anlegen:** beim Formatieren „Mit Kennwort verschlüsseln“, mindestens acht Zeichen. Es entsteht ein LUKS2-Laufwerk (AES-XTS, Argon2id), das
  auch `cryptsetup` unter Linux öffnet. Windows und macOS öffnen es nicht.
- **Öffnen:** Beim Einstecken fragt der Systemdialog einmal nach dem Kennwort, später geht es über „Entsperren“. Das Kennwort geht vom Dialog
  zum Laufwerksdienst und sonst nirgendwohin. Der Kern bekommt nur den Schlüssel. Wird der Stick während einer Kennwortfrage gegen einen
  anderen getauscht, bleibt der andere unberührt (N-83).
- **Name:** Er steht im Dateisystem und ist damit selbst verschlüsselt. Der Dienst liest ihn mit dem Schlüssel, bevor der Kern diesen bekommt
  (`crypt.rs`), behält ihn, solange das Laufwerk da ist, und vergisst ihn beim Schließen. Ein geschlossenes Laufwerk heißt nach Art und Größe.
- **Schließen:** Meldet sich die Person ab oder wechselt sie, wird das Laufwerk geschlossen und der Schlüssel im Kern überschrieben.
- **Vernichten:** Jedes Formatieren überschreibt zuerst die alten Schlüsselplätze. Den früheren Inhalt liest danach niemand mehr.
- **Partitionen anderer Systeme** auf eingebauten Platten (LUKS1, LUKS2) öffnen sich nur auf Wunsch und nur lesend. BitLocker wird erkannt,
  aber nicht geöffnet.

## Ganze Platten

Die Seite „Partitionen“ zeigt jeden Datenträger mit Einteilung, Inhalt und Zustand (NVMe-Protokoll, SMART). Partitionen lassen sich
anlegen, umbenennen, löschen und mit ihren Dateien vergrößern.

| Regel | Stelle |
|---|---|
| Die Platte, von der das System läuft, und die mit `/data` öffnet der Kern niemandem | `rawpart/` |
| Ein Verwalter bestätigt genau diese Änderung mit seinem Kennwort; danach prüft der Dienst die Platte noch einmal | `disk_job.rs` |
| Erst alles aushängen; eine offene Datei beendet den Vorgang, bevor etwas geändert ist | `disk_job.rs` |
| Zuerst die Ersatztabelle schreiben, dann die Haupttabelle: Nach einem Stromausfall ist eine von beiden ganz | `table.rs` |
| Beim Vergrößern hält ein Protokoll fest, was zu ändern ist | `growth.rs` |

„Sicher löschen“ bietet an, was die Platte kann, den gründlichsten Weg zuerst: Sie löscht alle Blöcke selbst, sie vernichtet ihren eigenen
Schlüssel, oder jeder Block wird einmal überschrieben. Beim Überschreiben können auf SSDs und Sticks Reste in Reserveblöcken bleiben;
das sagt der Dialog.

## Präparierte Datenträger

Was auf einem Stick steht, kann jemand gebaut haben. Der Kern liest es deshalb mit Grenzen (seit 25.12.2026):

| Auf dem Datenträger steht | Was der Kern tut | Befund |
|---|---|---|
| eine Blockgröße, die es nicht gibt (erlaubt sind 512 bis 4096 Byte) | nimmt ihn nicht an | N-66 |
| FAT: ein Ordner, dessen Kette im Kreis läuft | hört nach 2 MiB auf zu lesen; davor kostete jeder Zugriff bis zu 1 GiB | N-68 |
| FAT, exFAT: eine Tabelle, für die kein Speicher mehr frei ist, oder eine, die mehr belegt, als sie braucht | meldet einen Fehler; davor hielt der Rechner an | N-69 |
| NTFS: Dateieinträge über 64 KiB | nimmt den Datenträger nicht an | N-70 |
| NTFS: eine gepackte Datei mit Einheiten von 0 Byte | lehnt die Datei ab | N-114 |

Beleg: Tests der Kisten und die Fuzz-Ziele der Dateisysteme (`tools/fuzz`), Linux; am Gerät offen.

## Belegt und offen

| Aussage | Beleg |
|---|---|
| Stick auswerfen | Gerät, 24.12.2026 |
| Name statt Kernel-Name in Dialog, Store, Dateien, Einstellungen, Aufgaben, Einrichtung | Tests der Kisten, Linux, 25.12.2026; Gerät offen |
| Formatieren mit FAT32, exFAT und ext4; Stick im Betrieb wechseln | QEMU/KVM, 25.12.2026, Formatieren mit der Oberfläche 26.12.2026; Gerät offen (OFFEN-PLAN 9.9d, 9.10d) |
| Verschlüsselter Stick, gegengelesen mit `cryptsetup` | QEMU/KVM, 25.12.2026, mit der Oberfläche 26.12.2026; Gerät offen (OFFEN-PLAN 9.9b) |
| Ein verschlüsseltes Laufwerk heißt offen so, wie es formatiert wurde, auch eines von `cryptsetup` | Linux und QEMU/KVM mit der Oberfläche, 26.12.2026 |
| Verschlüsselte Partition eines anderen Systems, nur lesend | QEMU/KVM, 24.12.2026, mit der Oberfläche 26.12.2026; Gerät offen (OFFEN-PLAN 9.6a) |
| Partitionen ändern, geprüft mit `sgdisk`, `e2fsck`, `fsck.exfat` | QEMU/KVM, 25.12.2026; Gerät offen (OFFEN-PLAN 9.13) |
| Eine Partition anlegen (auch verschlüsselt), mit ihren Dateien vergrößern, umbenennen und löschen, alle anderen unverändert | QEMU/KVM mit der Oberfläche, 26.12.2026; Gerät offen (OFFEN-PLAN 9.13) |
| Löschen durch die Platte (NVMe Format) und Überschreiben | QEMU/KVM, 25.12.2026; NVMe Sanitize und ATA Secure Erase brauchen eine echte Platte, die dabei leer wird (OFFEN-PLAN 9.9a) |
| Eingebaute Platten mit Zustand und Partitionen ansehen, ohne etwas zu ändern | Gerät, 26.12.2026 (vier Platten, vorher und nachher gleich) |

Netzlaufwerke kommen nach 1.0, zuerst über SFTP.

## Prüfen

```bash
cargo test -p ultar-volumed -p ultar-luks -p ultar-disks
tools/kern-test/platten.sh            # ganze Platten und verschlüsselter Stick
tools/kern-test/luks-laufwerke.sh     # gegen cryptsetup, ohne root
tools/kern-test/stick-formatieren.sh  # Formatieren
tools/kern-test/stick-wechsel.sh      # einstecken und abziehen
tools/kern-test/geraet-laufwerke.sh   # am Gerät, ohne Handgriff; löscht den ganzen Prüfstick
```

Am Gerät im Fenster „Datenträger“ fährt `tools/geraet-oberflaeche/ablaeufe/dateien.txt` drei Abschnitte: `9.9c` sieht die eingebauten Platten nur
an; `stick` und `stick-teile` laufen nur, wenn man sie nennt, und löschen die eine Partition des Prüfsticks, auf der `ultar-probestick` liegt.
Dass alle anderen bleiben, wie sie waren, vergleicht `tools/kern-test/geraet-dateien.sh stick`.

## Vertiefung im Archiv

[Formatieren und Löschen](../archiv/integration/volumes-format.md) · [App Datenträger](../archiv/integration/ultar-disks.md) ·
[Systemdienste](../archiv/integration/system-services.md) · [Schreiben auf FAT im Kern](../archiv/integration/kernel-fat-schreiben.md)
