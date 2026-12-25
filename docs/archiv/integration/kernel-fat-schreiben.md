# Ultar-Kern – FAT und exFAT schreiben (Wechseldatenträger)

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 25.12.2026 (Verwerfen, Zweig `offen/w4-kernb`) / 24.12.2026 (Formatieren, Abziehen hinter einem Treiberprozess, Zweig `offen/w3-kern`) / 23.12.2026 · geprüft gegen Zweig `offen/prod-kernfs` (große Dateien, Aushängen, Abziehen: Linux und QEMU/KVM 23.12.2026) · davor 21.12.2026 · Zweig `offen/ui9-dateien-tafeln` (UI-9, Auftrag des Inhabers 21.12.2026, auf `offen/fn3-kern`) · Beleg: Linux (Builder 192.168.10.163, `drivers/kernel/fatw` Tests mit dosfstools 4.2 und exfatprogs 1.4.3, 21.12.2026); QEMU/TCG 21.12.2026 (`stick-schreiben.sh`); Gerät offen

## Zweck

Ein USB-Stick oder eine Speicherkarte mit FAT16, FAT32 oder exFAT (Kamera, Telefon, Windows) wird unter dem
Ultar-Kern beschrieben: Dateien, Ordner, Löschen, Umbenennen. Bisher landete Geschriebenes in der
Arbeitsspeicher-Schicht und ging beim Ausschalten verloren (OFFEN-PLAN 9.10c). Das ext4 eines Wechseldatenträgers
schreibt der vorhandene ext4-Schreiber des Kerns (`kernel-ext4.md`); Platten anderer Systeme und die eigene
Startpartition bleiben nur lesbar.

## Aufbau

- `drivers/kernel/fatw` (`ultar-fatw`, `no_std`, ohne Hardwarezugriff): `Fat` (FAT16/FAT32, lange Namen,
  8.3-Aliase `NAME~N`) und `ExFat` (Eintragssätze mit Prüfsumme, Namens-Hash über die Großschreib-Tabelle des
  Datenträgers, Belegungs-Bitmap). Die Clustertabelle liegt während des Einhängens im Speicher (höchstens
  `MAX_TABLE` = 64 MiB; ein größerer Datenträger wird nur lesend eingehängt) und wird geänderter Sektor für
  geänderter Sektor in alle Kopien geschrieben.
- `kernel/ultar-kern/src/fs_rw.rs`: das Gerät (`Part`: ganze Sektoren über `driver::read_dev/write_dev`,
  `flush_dev`), `Rw` als Einhängung `Mnt::Rw` unter `/media/<platte>-<sektor>`; `fs.rs` leitet `store_file`,
  `mkdir`, `unlink`, das Umbenennen von Ordnern (`disk_dir_movable`, `rename_disk_dir`) dorthin.
  `/proc/mounts` nennt `vfat`/`exfat` mit `rw`.
- Wechseldatenträger (`fs_rw::removable`): Platten `usb<n>`, `sd<n>` der kerneigenen Treiber und Platten eines
  Treiberprozesses hinter einem USB- oder SD-Host-Controller (`svcdev/pci/block.rs` `removable`, nach der
  PCI-Klasse 0C/03 bzw. 08/05). Nur sie werden beschreibbar eingehängt, beim Start (`fs::mount`) und später
  (`fs_late.rs`; Zeile „(writable, nachtraeglich)“).
- `ultar-volumed` zeigt eine beschreibbare Einhängung des Kerns als Laufwerk der Person (`internal: false`, eine
  hinter einem Treiberprozess als USB), `ultar-hal-linux` `Block::kernel_mount_modes`; der Starter bindet
  `/media` für eine System-App mit `removable:rw` beschreibbar (`areas::drives_writable`), sonst nur lesend.
- Auswerfen (seit 23.12.2026, `ultar-volumed/src/kernel_drives.rs`): `volumes.eject` hängt `/media/<name>` aus
  (`umount2`; `Busy`, solange eine Datei offen ist), `volumes.mount` lässt den Kern es wieder einhängen, solange es
  steckt. Nur beschreibbare Laufwerke und nur für die Person, die es ausgeworfen hat. Ein Kern, der das Aushängen nur
  bestätigt und nicht tut, ergibt „fehlgeschlagen“, nie „kann abgezogen werden“. Ein ausgeworfenes und dann
  abgezogenes Laufwerk bleibt in der Liste, bis „Einhängen“ gedrückt wird.

## Verhalten und Grenzen

**Harter Stopp.** Jede Änderung setzt zuerst das Schmutz-Bit (FAT: Bit 0 im Bootsektor, Byte 0x41 bzw. 0x25; exFAT:
`VolumeDirty`) und leert den Schreibcache. Dann in dieser Reihenfolge: Daten, Clusterkette (alle Tabellen;
exFAT auch Bitmap), der eine Verzeichniseintrag, der sie nennt (bei einer ersetzten Datei derselbe Eintrag an
derselben Stelle), danach wird die alte Kette frei; am Ende Freizähler (FSInfo, `PercentInUse`), Bit zurück,
Cache leeren. Nach jedem Schritt ist der Datenträger heil, höchstens mit Clustern, die niemand nennt. Wer beim
Einhängen ein gesetztes Schmutz-Bit findet (harter Stopp, ein Stick aus einem anderen System gezogen), repariert
vorher (`Fat::repair`, `ExFat::repair`): lange Namen ohne Kurzeintrag und Eintragssätze mit falscher Prüfsumme
fallen weg, belegte Einträge hinter dem Endemarker werden geleert, Ketten werden auf die Länge ihres Eintrags
gekürzt (fehlt Kette, wird die Größe kleiner; teilen sich zwei Einträge Cluster, fällt der zweite weg), `.`/`..`
zeigen auf ihre Ordner, alle Cluster ohne Eintrag werden frei, Tabellen bzw. Bitmap werden neu geschrieben. Eine
Datei, die gerade ersetzt wurde, hat danach ihren alten oder ihren neuen Inhalt – nie einen gemischten.

**Große Dateien (9.10a).** Ab 64 MiB wird eine Datei auf FAT, exFAT, NTFS und ext4 beim Öffnen zum Lesen nicht mehr ganz
geholt, sondern seitenweise (`bigfile.rs`, `fs::foreign_read`, `read_at` der Kisten), ohne Größengrenze; wird sie nur
gelesen und nicht abgebildet, bleibt davon höchstens ein Viertel des freien Speichers liegen, und nie mehr, als der Gruppe des Lesers bis zu ihrem `memory.max`
bleibt (`MemObj::make_room`; am G1 mit 96 GiB brach der Update-Dienst mit seinen 96 MiB sonst nach 84 MiB eines Bündels
vom Stick ab, 23.12.2026: zuerst fehlte die Grenze der Gruppe, dann griff sie nicht, wenn die erste Seite eines
Lesezugriffs vom vorigen schon da war; Prüfung: `fremd-platten.sh`, Leser mit 64 MiB ab Byte 547).
Geschrieben wird eine Datei, die nicht in den Speicher darf, stückweise (`fs_piece.rs`, `grow.rs` der Kiste): Cluster
belegen und beschreiben, erst am Ende zeigt der Name darauf – eine ersetzte Datei behält bis dahin ihren Inhalt, der
Datenträger bleibt schmutzig vermerkt, die Reparatur gibt die Cluster nach einem harten Stopp frei. Auch eine vorhandene
große Datei wächst so am Ende, wird überschrieben und gekürzt. Vorher endete das Kopieren eines Films auf einen
Stick mit `EFBIG` und das Lesen über 2 GiB mit einem Fehler.

Wer eine große Datei auf einem beschriebenen FAT oder exFAT offen hat, liest sie nach ihren Clustern (`reading.rs`,
`Reading`): wird sie gelöscht, ersetzt oder gekürzt, sieht er weiter die geöffnete Fassung, und ihre Cluster bekommt bis zum
Schließen niemand sonst. Eine Datei, die gelöscht wird, während sie wächst, gibt nur ihre eigenen Cluster frei (vorher auch
solche, die inzwischen einer anderen gehörten).

**Kommen und Gehen (9.10d, `fs_late.rs`).** Ein Stick, der im Betrieb eingesteckt wird, wird beim nächsten Umlauf der
Netz- und Geräteabfrage eingehängt. Die Partitionen nennt eine GPT oder ein MBR (so verkauft der Handel Sticks und
Karten); steckte ein Datenträger mit MBR schon beim Start, fehlte er bis 25.12.2026 (`fs::mount` las nur die GPT, `fs_late::mbr`
gilt jetzt an beiden Stellen; das System selbst startet nie von einer solchen Partition). Erweiterte Partitionen
eines MBR werden nicht gelesen. `umount /media/<name>` (Recht MOUNT) schreibt alles fest und nimmt ihn weg – `EBUSY`,
solange eine Datei darauf offen oder abgebildet ist –, `mount` mit demselben Ort bringt ihn wieder; bis dahin nennt ihn `/proc/ultar/ausgeworfen`, solange er steckt. Wird er gezogen (kerneigener
xHCI-Treiber, `BlockDev::gone`), verschwinden seine Einhängungen; Schreiben an den alten Ort ist `EIO` statt einer Datei
im Arbeitsspeicher. Hinter einem Treiberprozess (`ultar-usbtreiber`) gilt seit 24.12.2026 dasselbe: der Prozess
meldet das Abziehen (`UPCI_BLK_DETACH`, [block-bruecke.md](block-bruecke.md)); vorher blieb die Einhängung stehen.

**Neues Dateisystem (9.9d, `rawpart/wechsel.rs`).** Ein ausgeworfener, noch steckender Datenträger ist als
`/dev/ultar/wechsel/<name>` da (`<name>` wie unter `/media`): genau seine Partition, lesen und schreiben. Öffnen darf ihn nur der
Nutzer des Laufwerksdienstes (828 `volumed`) mit dem Recht MOUNT – root nicht –, einmal zugleich (`EBUSY`); solange er offen
ist, lehnt `mount` den Ort ab (`EBUSY`). Eingebaute Platten, die Startplatte und Platten des Installers haben keinen solchen Knoten.
`volumed` hängt für `volumes.format` aus, schreibt FAT32, exFAT oder ext4 und lässt den Kern wieder einhängen
([volumes-format.md](volumes-format.md)). Die Kennung in der Partitionstabelle bleibt, wie sie war.

Der Knoten nimmt `ioctl(BLKDISCARD, {Anfang, Länge})` (seit 25.12.2026, `rawpart/discard.rs`): der Datenträger erfährt, dass
dort nichts mehr steht, und räumt auch seine Reserveblöcke. Regeln wie unter Linux: zum Schreiben geöffnet (`EBADF`), ganze
Sektoren innerhalb der Partition (`EINVAL`), kein solcher Befehl `EOPNOTSUPP`; `BLKSECDISCARD` immer `EOPNOTSUPP`. In der
Blockschicht sind das `BlockDev::discards` (wie viel auf einmal, 0: gar nicht) und `discard`; es gibt sie für USB-Sticks (UNMAP, wenn
der Stick ihn laut seinen Seiten B0/B2 kennt; gefragt wird erst hier, nie beim Einstecken) und für SDHC/SDXC-Karten
(CMD32/33/38). Platten hinter einem Treiberprozess, eingebaute und verschlüsselte Platten haben ihn nicht.

**Rechte.** FAT und exFAT kennen keine Besitzer: auf einem beschreibbaren Wechseldatenträger gehört alles root und der
Dateigruppe 836, die dort schreibt (`fs::persons_drive`, `perm::of`; seit 23.12.2026, vorher nur root). ext4 behält seine Besitzer.
`umount` eines Datenträgers, den der Aufrufer nicht erreicht, ist ein Fehler, nicht mehr „erledigt“.

Grenzen: FAT höchstens 4 GiB − 1 je Datei;
FAT12 wird nicht geschrieben; Umbenennen auf einen vorhandenen Namen lehnt der Treiber ab (der Kern entfernt das
Ziel vorher, wie bei ext4); Groß-/Kleinschreibung zählt bei Namen nicht.

## Prüfung

- Linux (`cargo test --manifest-path drivers/kernel/fatw/Cargo.toml`, im CI-Schritt der Kern-Kisten von
  `tools/kern-test/ci.sh`): Datenträger aus `mkfs.fat -F 32`/`-F 16` und `mkfs.exfat`; Dateien (auch 70 000 Byte,
  lange und arabisch/deutsche Namen), 200 bzw. 300 Dateien in einem Ordner (er wächst), Ersetzen, Umbenennen,
  Verschieben eines Ordners, Löschen; `fsck.fat -n`/`fsck.exfat -n` ohne Befund, Rücklesen mit `mtype` bzw. dem
  exFAT-Leser des Kerns. Harter Stopp nach jeder 1/120 der geschriebenen Sektoren (ein Schreibvorgang wird an
  einer Sektorgrenze abgeschnitten): danach Einhängen mit Reparatur, `fsck` ohne Befund, die vorher vorhandene
  Datei alt oder neu; Gegenprobe: ohne Reparatur findet `fsck` an manchen Stellen Schäden. Ein schmutziger Stick
  mit verlorener Kette wird beim Einhängen repariert (Gegenprobe: `fsck` sah den Schaden). Zerstörte Datenträger
  (60 Runden mit 200 zufälligen Bytes in den ersten 2 MiB) enden mit einer Antwort, nie einem Abbruch.
- QEMU: `tools/kern-test/stick-schreiben.sh` (Tor STICK-SCHREIBEN in `ci.sh`, braucht root, `mkfs.fat`, `mkfs.exfat`,
  `fsck.exfat`): drei USB-Sticks (FAT32, exFAT, ext4) hinter `qemu-xhci`, Schreiben in der Maschine,
  `fsck` und Rücklesen auf dem Wirt, harter Stopp mitten im Schreiben, Reparatur beim nächsten Start.
  Lauf 21.12.2026 (Builder, Ultar-Kern aus `scripts/build-kern.sh`): „STICK-SCHREIBEN: ALLES OK“ – alle drei
  `rw` in `/proc/mounts`, `fsck.fat -n`, `fsck.exfat -n` (exfatprogs 1.4.3), `e2fsck -fn` ohne Befund nach dem
  Schreiben und nach dem harten Stopp, Dateien und MD5 auf dem Wirt gleich. Beim harten Stopp dieses Laufs war
  keiner der Sticks als schmutzig markiert (der Stopp traf die Pause zwischen zwei Dateien); die Reparatur selbst
  ist nur in den Linux-Tests belegt. `fremd-platten.sh` (Platten anderer Systeme nur lesend) am selben Tag „ALLES OK“.

- Linux 23.12.2026: 8 Tests, neu `a_file_is_read_from_any_byte`, `a_file_grows_piece_by_piece` (während andere Dateien
  entstehen und eine Änderung scheitert), `a_hard_stop_while_a_file_grows_is_put_right` (40 Abbrüche je Art, `fsck`
  ohne Befund, alter oder neuer Inhalt); dazu `tests/held.rs` (lesen, während die Datei verschwindet; löschen, während sie
  wächst; Gegenprobe ohne `Held::has` rot).
- QEMU/KVM 23.12.2026: `stick-schreiben.sh` (drei Sticks, dabei je eine Datei von 150 MiB und
  eine von 72 MiB, die beim Lesen gelöscht und ersetzt wird, harter Stopp), `stick-wechsel.sh`
  (einstecken, `umount`, `mount`, abziehen, wieder einstecken; FAT und ext4) und `fremd-platten.sh` (je eine Datei von 2,2 GiB
  auf exFAT und zerstückelt auf NTFS, MD5 gleich) ALLES OK; Auswerfen in der App siehe `ultar-disks.md`. Gerät: offen.

## Offen

- siehe OFFEN-PLAN 9.9d – Formatieren am Gerät.
- siehe OFFEN-PLAN 9.10d – Abziehen am Gerät.
