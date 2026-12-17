# Ultar-Kern – ext4 (Lesen, Schreiben, Zwischenspeicher für Metadaten)

Stand: 11.12.2026 · geprüft gegen `main` eaf94e2a (Indizes aus der Platte, K-07: Zweig `offen/produktionsreife` auf `main` 871a2c57e; Extent-Baum Tiefe 2, HW-5: Zweig `claude/project-thread-masay7`; Spool-Reservierung: `main` 8d7b36cb) · Beleg: QEMU (Zwischenspeicher: `zell-ext4.sh`, `rechte-ext4.sh`, `ext4-durable.sh` mit 1 und 4 KiB, `ext4-gross.sh`, `ext4-grow.sh`, 05.12.2026; Spool-Reservierung: `ext4-gross.sh` 11.12.2026); Gerät: Messung offen (3.12), Spool-Reservierung offen (HW-3 I2)

## Zweck

Der Kern liest und schreibt ext4 selbst (`ultar-compat` als `/`, `ultar-data` als `/data`, weitere Platten unter
`/media`). Dieses Dokument beschreibt den Aufbau und den Zwischenspeicher für Metadaten, der eine Pfadauflösung
ohne Plattenzugriff je Pfadteil erlaubt (`OFFEN-PLAN.md` 3.12: am Gerät 33 NVMe-Unterbrechungen je `stat`).

## Aufbau

| Datei | Inhalt |
|---|---|
| `kernel/ultar-kern/src/ext4.rs` | Superblock, Gruppendeskriptoren, Inodes, Extent-Bäume und Blockzeiger, Verzeichnisse, Verknüpfungen; Schreiben ohne Journal mit allen Prüfsummen; der Zwischenspeicher `CACHE` und seine Anbindung (`meta_blocks`, `disk_written`, `cache_clear`, `cache_text`) |
| `kernel/ultar-kern/src/ext4/spool.rs` | große Dateien stückweise (siehe 3.9) |
| `drivers/kernel/ext4` (Crate `ultar-ext4`, `no_std`) | reine Logik mit Host-Tests: Blockläufe großer Dateien, `cache::BlockCache` (begrenzter LRU-Speicher, Ungültigmachen beim Schreiben) und `dirent` (Platz für einen neuen Eintrag und Suche eines Namens in einem Verzeichnisblock) |
| `kernel/ultar-kern/src/driver.rs` | `write_dev` meldet jeden Schreibvorgang an `ext4::disk_written` |
| `kernel/ultar-kern/src/rawpart.rs` | Schreiben über einen Geräteknoten leert den Zwischenspeicher ganz (`ext4::cache_clear`) |
| `/proc/ultar/ext4` | Zähler des Zwischenspeichers; zweite Zeile: Aufrufe der Blockzuteilung und dabei angesehene Bitmaps |

Zwei Zwischenspeicher:

- **Gruppendeskriptoren** (`gd_cache`, je Dateisystem, höchstens 256 Blöcke): beim Schreiben über `put_block`
  durchgeschrieben.
- **Metadaten-Blöcke** (`CACHE`, einer für alle eingehängten ext4, höchstens 4 MiB, LRU): Blöcke der Inode-Tabellen,
  Verzeichnisblöcke, Extent-Baum- und Indirekt-Blöcke und das Ziel langer Verknüpfungen. Dateidaten gehen daran
  vorbei. Ein Lesevorgang über mehr als 512 KiB (ein sehr großes Verzeichnis) wird nicht aufgenommen.
  Schlüssel: Gerät, erster Sektor (512 Byte), Nummer des Dateisystems (je `Ext4::probe` neu; `Drop` entfernt seine
  Einträge, damit ein später an derselben Geräte-Nummer erkanntes Dateisystem nichts Fremdes sieht).

## Verhalten und Grenzen

**Gleichheit mit der Platte.** Der Zwischenspeicher macht ungültig statt durchzuschreiben:

1. Jeder Schreibvorgang auf ein Blockgerät über `driver::write_dev` entfernt **vor** dem Schreiben alle Einträge,
   die die geschriebenen Sektoren überlappen – gleich welches Dateisystem sie gelesen hat und auf welchem Weg der
   Schreiber kam (Inode-Update `put_inode`, Verzeichniseintrag `dir_add`/`dir_remove`, `rename`, `unlink`, `mkdir`,
   `link`, `symlink`, `set_attr`, Kürzen und Neuschreiben über `set_data`, Bitmaps, Extent-Bäume, `spool.rs`).
   Alle diese Wege enden in `ext4::wr` → `write_dev`.
2. Ein Schreiben über einen Geräteknoten (`rawpart::write_at`, z. B. Werkzeuge auf `/dev/…`) kann unter einer
   verschlüsselten oder logischen Platte liegen, deren Sektor-Nummern anders zählen: es leert den Zwischenspeicher
   ganz. Der FAT-Schreibweg (`fs.rs`, Überschreiben an Ort und Stelle) meldet seine Sektoren ebenfalls.
3. Ein Leser, der Blöcke nicht im Zwischenspeicher fand, liest sie unter der Sperre der Blockgeräte
   (`driver::BLOCK`) und nimmt sie auf, **bevor** er diese Sperre freigibt. Schreiber halten dieselbe Sperre vom
   Ungültigmachen bis zum Ende des Schreibens. Darum kann kein Schreiben zwischen Lesen und Aufnehmen liegen, und
   kein veralteter Inhalt kommt nach dem Ungültigmachen zurück. Reihenfolge der Sperren: `BLOCK`, dann `CACHE`.
4. Ein Treffer liest ohne `BLOCK`: läuft gleichzeitig ein Schreiben derselben Blöcke, sieht der Leser den Stand
   davor – wie ein Lesen, das vor dem Schreiben kam. Nach dem Ende von `write_dev` sieht jeder Leser den neuen
   Stand.

**Extent-Baum bis Tiefe 2.** `extent_tree` legt bis 4 Läufe in die Inode (Tiefe 0), darüber Blätter zu je 340 Läufen (4-KiB-Blöcke) unter der Wurzel (Tiefe 1, bis 4 Blätter) und darüber Indexblöcke zu je 340 Blättern dazwischen (Tiefe 2, bis 4 Indexblöcke). Ein Lauf fasst höchstens 32768 Blöcke (128 MiB); Tiefe 1 allein endete damit bei etwa 170 GiB je Datei – die 193-GiB-Datei des Geräteberichts HW-8d7b36cb (I3) ließ sich nicht abschließen (`Datei zu zerstückelt`). Tiefe 2 reicht für rund 462 000 Läufe; die Grenze ist danach die 32-Bit-Blocknummer der Datei (16 TiB). Lesen, Löschen und Anhängen gingen schon vorher durch Bäume beliebiger Tiefe (`extent_walk`, `data_and_tree`). Beleg: `ext4-gross.sh` schreibt die 300-MiB-Datei in einen Platz mit 2000 einzelnen freien Blöcken (über 2000 Läufe, `debugfs ex` zeigt Tiefe 2), liest sie nach hartem Stopp zurück, `e2fsck -fn` sauber (QEMU/TCG 11.12.2026).

**Die Suche nach freien Blöcken beginnt, wo zuletzt belegt wurde.** `alloc_blocks_mode` ging bei jedem Aufruf alle
Blockgruppen von vorn durch. Für reservierte Blöcke (große Dateien, siehe unten) ändern sich die Zähler der
Gruppendeskriptoren erst beim Abschluss – eine Gruppe, die die Datei schon ganz reserviert hat, sah weiter frei aus,
ihre Bitmap wurde für jedes 32-MiB-Stück neu geladen und Bit für Bit abgesucht (bei einer Gruppe ohne initialisierte
Bitmap samt `init_block_bitmap` über alle Gruppendeskriptoren). Am Gerät fiel das Schreiben einer Datei von 1,3 GB/s
auf etwa 80 MB/s bei 196 GB und weiter (HW-5f70e717 I3, 7442 Gruppen). Jetzt merkt sich das Dateisystem die Stelle
(`Ext4::alloc_from`): die Suche beginnt in der Gruppe der letzten Zuteilung und läuft einmal im Kreis; eine Gruppe,
deren freie Blöcke laut Deskriptor alle reserviert sind, wird ohne Bitmap übersprungen (`reserved_count`). Wird etwas
frei (`set_runs` mit „frei“, zurückgegebene Reservierung über `give_back`), rückt die Stelle dorthin zurück –
erreichbar bleibt jeder freie Block, weil die Suche im Kreis läuft. `init_block_bitmap` liest die Deskriptoren
blockweise statt einzeln. `/proc/ultar/ext4` nennt in einer zweiten Zeile `zuteilung aufrufe N bitmaps M`: wie viele
Bitmaps die Suchen angesehen haben.

**Große Dateien (`spool.rs`) reservieren nur.** Ein stückweise geschriebener Block ist bis zum Abschluss
(`spool_finish`) nur im Speicher belegt (`Ext4::reserved`, Liste von Läufen): `alloc_blocks_mode(n, false)` sucht
freie Bits an der Bitmap vorbei an diesen Läufen und schreibt nichts auf die Platte; `space()` zieht die Reservierung
vom freien Platz ab. Erst `spool_inode` markiert die Läufe (`commit_runs`) und schreibt danach den Extent-Baum; ein
Abbruch (`spool_abort`) gibt nur die Reservierung zurück. Vorher markierte jedes Stück seine Blöcke sofort: ein
Neustart mitten im Schreiben ließ sie belegt ohne Besitzer (Gerät 11.12., HW-3 I2: 193 GiB, `e2fsck`
„Block bitmap differences“, danach `ENOSPC`). Ein Stopp vor dem Abschluss lässt jetzt nichts auf der Platte zurück;
eine Partition mit altem Rest braucht einmal `e2fsck -fy`.

**Was von der Platte kommt, hält den Kern nicht an (SECURITY-AUDIT K-07).** Satzlängen, Namenslängen, Extents und
Gruppendeskriptoren sind Fremddaten (ein Stick, eine Karte). Beim Schreiben eines Verzeichnisses sucht
`ultar_ext4::dirent::slot` den Platz für den neuen Eintrag und `dirent::find` den zu entfernenden Namen; beide
greifen nie hinter den Block: ein Satz, der hinter das Blockende reicht, beendet die Suche (vorher schrieb `dir_add`
in einem Block ohne Prüfsummen-Ende bis zu 12 Bytes dahinter), ein Name, der hinter das Blockende reicht, passt
nicht (vorher ein Ausschnitt hinter den Block in `dir_remove`) – beides war ein Kernstopp. `dir_blocks` nimmt nur
Blöcke innerhalb der Verzeichnisgröße und holt den Speicher der Liste ablehnbar (`Lesefehler` statt Kernstopp; ein
Baum aus 1024 Blättern mit Extents zu 32768 Blöcken nannte bis 10^10 Blöcke). `init_block_bitmap` markiert nur den
Teil einer Inode-Tabelle, der in der Gruppe liegt (vorher ein Gang über bis 2^38 Blöcke bei einem kaputten
Deskriptor). Namen über 255 Bytes (oder leer) weist auch `mkdir` ab, bevor eine Inode genommen ist (`ENAMETOOLONG`;
ab 4089 Bytes wurde der Name hinter den neuen Verzeichnisblock kopiert, ab 256 Bytes eine falsche Namenslänge
geschrieben). Für gültige Dateisysteme ändert sich nichts.

Grenzen: Schreibwege, die an `write_dev` und `rawpart` vorbei direkt `BlockDev::write` rufen, gibt es außer dem
FAT-Weg und der Verschlüsselung (sie schreibt die Sektoren unter einer Abbildung, deren eigene Einträge `write_dev`
schon entfernt hat) nicht; ein neuer solcher Weg muss `ext4::disk_written` rufen. Die Rechnung nimmt
512-Byte-Sektoren an wie der Rest von `ext4.rs`; bei anderer Sektorgröße wird hochgerechnet.

Zeiten und Satzsperren (16.12.2026, `ftime.rs`, `syscall.rs`): `stat` meldet als Änderungszeit die des letzten
Schreibens (Tabelle je Pfad, Kernspeicher, höchstens 65536 Einträge, dann geleert), sonst die mtime der ext4-Inode,
sonst die Startzeit – vorher die aktuelle Uhrzeit, worauf `logd` seine Regeln alle 2 s neu lud; `utimensat` ohne
Zeiten setzt sie auf jetzt. Satzsperren (`fcntl` F_SETLK/F_SETLKW) sind weiterhin ohne Wirkung; `F_GETLK` meldet
`F_UNLCK` (niemand sperrt) statt die Anfrage unverändert zurückzugeben: SQLite im WAL-Modus hielt die Anfrage für einen
fremden Sperrhalter und wartete ewig – das Browserprofil auf ext4 blieb bei YouTube beim Gerüst stehen. `kerntest`
prüft beides; G1 17.12.2026: mit dem Profil auf ext4 lädt YouTube (ohne Zelle, `shot`).

## Prüfung

- Host: `cargo test --manifest-path drivers/kernel/ext4/Cargo.toml` – 18 Tests, davon 8 für den Zwischenspeicher
  (Treffer, Ersetzen, Obergrenze und LRU, zu große Blöcke, genaues Überlappen beim Schreiben, alle Besitzer und
  gemischte Blockgrößen, `drop_owner`/`clear`, Rand bei `u64::MAX`). 05.12.2026: alle bestanden.
- QEMU (TCG, SMP=2, 05.12.2026, Zweig `offen/3.12-ext4-cache`): `zell-ext4.sh`, `rechte-ext4.sh`,
  `EXT4_BLOCK=1024 ext4-durable.sh`, `EXT4_BLOCK=4096 ext4-durable.sh`, `ext4-gross.sh`, `ext4-grow.sh` – alle
  „ALLES OK“, e2fsck sauber.
- Zähler in QEMU nach `ext4test write` auf einer 700-MiB-Platte: 2694 Treffer, 684 Fehlgriffe, 678 durch Schreiben
  verworfene Einträge (`/proc/ultar/ext4`).
- QEMU (TCG, 11.12.2026, Zweig `claude/project-thread-masay7`): `ext4-gross.sh` – „GROSSDATEI: ALLES OK“; Schritt 6
  (Anhängen offen gelassen, harter Stopp) prüft jetzt `e2fsck -fn` sauber statt zu reparieren.
- QEMU (TCG, 11.12.2026 abends, Zweig `claude/project-thread-masay7`): `ext4-gross.sh` mit neuem Schritt 7 – eine
  Datei von 300 MiB auf einem Dateisystem mit 76 Gruppen zu 8 MiB (`mke2fs -g 2048`): „GROSSDATEI: ALLES OK“, die
  Suchen sahen 52 Bitmaps an (Grenze im Test: 100), `e2fsck -fn` sauber. Gegenprobe mit der alten Reihenfolge der
  Suche, sonst gleicher Kern: 256 Bitmaps bei gleicher Blockbelegung (92696). Mit der üblichen Geometrie
  (32768 Blöcke je Gruppe): 9 Aufrufe, 11 Bitmaps.
- Host und QEMU (TCG, 11.12.2026, Zweig `offen/produktionsreife`): `cargo test` in `drivers/kernel/ext4` – 25 Tests
  bestanden, davon 7 für `dirent` (gültige Blöcke wie bisher, Satz hinter dem Blockende, zu kurze Sätze, Name hinter
  dem Blockende); `ext4-durable.sh` mit 1 KiB und `EXT4_BLOCK=4096` – beide „ALLES OK“, `e2fsck` sauber. Ein
  präparierter Verzeichnisblock in QEMU wurde nicht gefahren.
- Am Gerät nicht gemessen: Unterbrechungen je `stat`, Rechenzeit von `ultar-voiced` (3.12); Spool-Reservierung (HW-3 I2). Eine Datei über 170 GiB: am Gerät 11.12. bis 199 GB ohne `ENOSPC` geschrieben (Tiefe 2, HW-5f70e717 I3); das Tempo mit der neuen Suche und das Vollschreiben bis `ENOSPC` sind am Gerät offen.

## Offen

- `OFFEN-PLAN.md` 3.12 (Messung am Gerät), 3.9, 3.11.

## Verlauf

- 05.12.2026: Zwischenspeicher für Metadaten-Blöcke (`CACHE`) und Zähler `/proc/ultar/ext4`; Dokument angelegt.
- 11.12.2026: Spool-Blöcke nur reserviert, erst beim Abschluss markiert (HW-3 I2).
- 11.12.2026: Extent-Bäume der Tiefe 2 beim Schreiben (HW-8d7b36cb I3); `/proc/mounts` nennt `rw`/`ro` je Einhängepunkt (ZB6).
- 16.12.2026: Änderungszeit des letzten Schreibens in `stat`, `utimensat`, `F_GETLK` meldet `F_UNLCK`.
- 11.12.2026: Suche nach freien Blöcken beginnt an der Stelle der letzten Zuteilung (HW-5f70e717 I3); zweite Zeile in `/proc/ultar/ext4`.
- 11.12.2026: Verzeichnisblöcke, Verzeichnisgröße und Inode-Tabellen aus der Platte ohne Index hinter den Block (`ultar_ext4::dirent`, K-07); `mkdir` weist Namen über 255 Bytes ab.
