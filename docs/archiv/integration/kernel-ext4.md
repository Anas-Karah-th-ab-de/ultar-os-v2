# Ultar-Kern – ext4 (Lesen, Schreiben, Zwischenspeicher für Metadaten)

> **Archiv (Stand 25.12.2026) – wird nicht gepflegt.** Geltende Dokumente: [docs/README.md](../../README.md)

Stand: 24.12.2026 (ext2/ext3 schreiben, Inhalt im Inode, Merkmalssperre, Deskriptoren nach der Datei: Zweig `offen/w4-kernb`; große Dateien mit Lücken: Zweig `offen/w3-kern`) / 23.12.2026 · geprüft gegen Zweig `offen/prod-kernfs` (Journal, Umbenennen ohne Kopie, Schreiben in die Mitte, Kürzen: Beleg Linux und QEMU/KVM 23.12.2026, Gerät offen) · davor gegen `main` 93c369e (HTree-Einträge, Extent-Bäume jeder Tiefe, `meta_bg`/`sparse_super2`, `fsync` großer Dateien: Zweig `offen/fn3-kern`, Beleg Linux 21.12.2026, QEMU/Gerät offen) · davor gegen `main` eaf94e2a (Indizes aus der Platte, K-07: Zweig `offen/produktionsreife` auf `main` 871a2c57e; Extent-Baum Tiefe 2, HW-5: Zweig `claude/project-thread-masay7`; Spool-Reservierung: `main` 8d7b36cb) · Beleg: QEMU (Zwischenspeicher: `zell-ext4.sh`, `rechte-ext4.sh`, `ext4-durable.sh` mit 1 und 4 KiB, `ext4-gross.sh`, `ext4-grow.sh`, 05.12.2026; Spool-Reservierung: `ext4-gross.sh` 11.12.2026); Gerät: Messung offen (3.12), Spool-Reservierung offen (HW-3 I2)

## Zweck

Der Kern liest und schreibt ext4 selbst (`ultar-compat` als `/`, `ultar-data` als `/data`, weitere Platten unter
`/media`). Dieses Dokument beschreibt den Aufbau und den Zwischenspeicher für Metadaten, der eine Pfadauflösung
ohne Plattenzugriff je Pfadteil erlaubt (`OFFEN-PLAN.md` 3.12: am Gerät 33 NVMe-Unterbrechungen je `stat`).

## Aufbau

| Datei | Inhalt |
|---|---|
| `kernel/ultar-kern/src/ext4.rs` | Superblock, Gruppendeskriptoren, Inodes, Extent-Bäume und Blockzeiger, Verzeichnisse, Verknüpfungen; Schreiben mit allen Prüfsummen; der Zwischenspeicher `CACHE` und seine Anbindung (`meta_blocks`, `disk_written`, `cache_clear`, `cache_text`) |
| `kernel/ultar-kern/src/ext4/map.rs`, `ext4/tree.rs` | wo die Blöcke einer Inode liegen: Extents oder Blocknummern (ext2, ext3); beides lesen, freigeben und neu schreiben |
| `kernel/ultar-kern/src/ext4/inline.rs` | Dateien und Ordner, deren Bytes in der Inode liegen (`inline_data`) |
| `kernel/ultar-kern/src/ext4/gate.rs` | welche Merkmale eines Dateisystems der Schreiber kennt; mit anderen bleibt es nur lesbar |
| `kernel/ultar-kern/src/ext4/spool.rs` | große Dateien stückweise (siehe 3.9) |
| `kernel/ultar-kern/src/ext4/hold.rs` | Blöcke, die gerade jemand liest, bekommt niemand sonst |
| `kernel/ultar-kern/src/ext4/journal.rs` | jede Änderung als Transaktion im Journal, Nachholen beim Einhängen, Leeren nach Ruhe (7.35 (a)) |
| `kernel/ultar-kern/src/ofile/node.rs`, `ofile/again.rs`, `ofile/dir.rs`, `filemap.rs`, `flock.rs` | Deskriptoren, Abbildungen und Sperren stehen für die Datei, nicht für ihren Pfad |
| `kernel/ultar-kern/src/fs_sync.rs` | `sync`, `fsync` eines Verzeichnisses, Leeren der Journale nach Ruhe und vor dem Ausschalten |
| `kernel/ultar-kern/src/fs_turns.rs`, `fs_long.rs`, `proc/between.rs` | die Sperre aller Dateisysteme mit Vortritt, große Zugriffe in Stücken, was zwischen zwei Stücken fällig ist (3.12, 7.35) |
| `kernel/ultar-kern/src/ext4/dx.rs` | neue Namen in indizierten (HTree-)Verzeichnissen: Weg durch den Index, Blatt teilen, Indexblöcke, Index entfernen (3.15) |
| `drivers/kernel/ext4` (Crate `ultar-ext4`, `no_std`) | reine Logik mit Host-Tests: Blockläufe großer Dateien, `cache::BlockCache` (begrenzter LRU-Speicher, Ungültigmachen beim Schreiben), `blockmap` (Blocknummern bis drei Ebenen tief lesen und schreiben), `inline` (Inhalt im Inode finden und herausnehmen), `dirent` (Platz für einen neuen Eintrag und Suche eines Namens in einem Verzeichnisblock), `htree` (Namens-Hash `legacy`/`half_md4`/`tea`, Indexblöcke lesen, einfügen, teilen), `extent_levels` (Tiefe eines Extent-Baums), `Geometry` (Superblock-Kopien und Deskriptorblöcke mit `meta_bg`/`sparse_super2`), `journal` (Aufbau des Journals, JBD2: Transaktion schreiben, nachholen) |
| `tools/fuzz/kern` (`writer_tests.rs`, `old_tests.rs`, `inline_tests.rs`, `sparse_tests.rs`, `journal_tests.rs`, `hold_tests.rs`) | `ext4.rs` unverändert auf dem Host gegen Abbilder von `mke2fs`, geprüft mit `e2fsck -fn` und `debugfs`; Stromausfälle als Modell |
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

**Journal (OFFEN-PLAN 7.35 (a), `ext4/journal.rs`).** Vorher schrieb eine Änderung ihre Blöcke einzeln an ihren Ort;
ein Stromausfall dazwischen ließ Blöcke belegt ohne Besitzer, die auf dem Gerät niemand freigab (47 von 60 Zuständen in
`stromausfall.sh`). Jetzt ist jede Änderung (Datei speichern, `mkdir`, `unlink`, `link`, Umbenennen, Attribute, Abschluss
einer großen Datei) eine Transaktion im Journal des Dateisystems (Format JBD2 von Linux, Prüfsummen v3; Linux und e2fsck
holen es nach, dieser Kern holt ihres nach):

1. `op` sammelt die Metadaten-Blöcke der Änderung im Speicher; Daten gehen sofort in Blöcke, die noch niemand nennt. Ein
   Fehler verwirft die ganze Änderung (auch einen neuen Namen: vorher blieb eine leere Datei).
2. Fertige Änderungen warten zusammen (`Log::open`), bis etwas sie auf dem Medium verlangt (`fsync`, `sync`, `fsync` eines
   Verzeichnisses, das Schließen einer beschriebenen Datei), höchstens etwa eine Sekunde oder 1 MiB. Dann sind sie **eine**
   Transaktion: Blöcke ins Journal, Flush, Commit-Block. Er belegt einen einzigen Sektor (sein Platz wird vorher geleert),
   ist also da oder nicht. Nach einem Stromausfall gilt alles bis zu einem Zeitpunkt – nie eine spätere Änderung ohne die
   frühere. Was ohne `fsync` und Schließen in der letzten Sekunde geschah (`mkdir`, ein leerer Name), kann fehlen, wie unter Linux.
3. An ihren Ort kommen die Blöcke später, viele Änderungen auf einmal (`checkpoint`: Journal zu drei Vierteln voll, 4 MiB im
   Speicher oder Ruhe). Bis dahin liest jeder Leser sie zuerst aus dem Speicher (`overlay`).
4. Freigegebene Blöcke werden erst wieder vergeben, wenn die Freigabe fest ist (`Log::held`); solche, deren alter Inhalt noch
   an seinen Ort geschrieben werden könnte, erst nach dem nächsten `checkpoint` – darum braucht es keine Revoke-Einträge
   (die von Linux werden beim Nachholen beachtet). Fehlt Platz, holt `make_room` sie vorher zurück.
5. Nach zwei Sekunden ohne Änderung und vor dem Ausschalten wird das Journal geleert und das Dateisystem sauber vermerkt
   (`idle`, `settle`). Ein Kern von vor dem Journal schreibt nicht auf ein Dateisystem mit offenem Journal; ein
   **unbestätigter Probestart** (A/B) benutzt es deshalb nicht (`bootslot::unconfirmed`) und schreibt wie früher.

Der Superblock ändert sich nur in seinem ersten Sektor: seine Prüfsumme liegt im zweiten, vier unbenutzte Bytes des ersten
(`s_snapshot_id`) werden so gewählt, dass sie gleich bleibt (`journal::keep_crc`) – halb geschrieben gibt es ihn nicht mehr.
Grenzen: ein Dateisystem ohne Journal (`^has_journal`, unter 512 Journalblöcken, mit Fast-Commit) wird wie früher
geschrieben; eine Änderung über mehr als ein Viertel des Journals (eine Datei über Tausende Blockgruppen) geht in mehreren
Transaktionen, ein Stromausfall dazwischen lässt belegte Blöcke ohne Besitzer; was vor dem 23.12.2026 an solchen Resten
entstand, räumt nur `e2fsck -fy` auf. Schreibfehler im Journal: das Dateisystem ist ab da nur lesbar (`EIO`).

**Neue Blöcke in einem Durchgang (`journal.rs` `put_new`).** Daten einer neuen oder gewachsenen Datei gehen in Blöcke, die
noch niemand nennt, und der Commit flusht, bevor ein Name auf sie zeigt. Auf einer Datenpartition mit Prüfsummen brauchen
sie darum die Reihenfolge Marke – Flush – Daten nicht (`driver::write_new`, `ultar_integritaet::schreiben_neu`;
`installer-boot.md`, „Checksum per block“): Daten und Marken gehen zusammen hinaus. Nach einem Stromausfall vor dem Commit
sind höchstens Blöcke unlesbar, die frei sind. Ohne Journal, und für alles, was an seinem Ort überschrieben wird, bleibt der
geordnete Weg. Beleg: `tools/fuzz/kern` `journal_tests.rs` füllt nach jedem Abbruch die „neuen“ Sektoren mit Rauschen
(63 Tests, 25.12.2026, Linux).

**Wer zuerst darf (`fs_turns.rs`, 25.12.2026).** Eine Sperre (`MOUNTS`) deckt alle eingehängten Dateisysteme; wer liest oder
schreibt, hält sie, solange die Platte arbeitet. Als einfache Drehsperre gewann, wer sie zurückgab und sofort wieder nahm: am
G1 antwortete „Dateien“ während eines großen Schreibvorgangs erst nach 19,3 s, 300 `stat`-Prozesse brauchten 21,9 statt 2,0 s
(24./25.12.2026). Jetzt hält ein großer Zugriff sie höchstens für 1 MiB (Wechselplatten 256 KiB) und tritt dazwischen zurück
(`give_way`): vor denen, die warten, und vor denen, die binnen 300 µs nachkommen, höchstens 5 ms je Stück. Das gilt fürs
Lesen großer Dateien (`bigfile.rs`), das Speichern beim Schließen (`fs_long.rs` `store_ext4`, `store_rw`), das Überschreiben und
Anhängen (`fs_piece.rs`) und das stückweise Schreiben (`spool.rs`, Stücke zu 4 statt 32 MiB). Zwischen zwei Stücken holt
`proc/between.rs` nach, was der Systemaufruf mit gesperrten Unterbrechungen aufhielt: wartende Unterbrechungen, auf Kern 0
Tastatur, Zeiger und Netz.

**Umbenennen (`rename_file`).** Mit Journal wandert nur der Name, in einer Transaktion: eine Datei jeder Größe sofort, nach
einem Stromausfall der alte oder der neue Stand. Vorher wurde die Datei ganz gelesen und neu geschrieben (über 2 GiB
unmöglich). Ohne Journal bleibt die Kopie: sonst gäbe es einen Augenblick ohne beide Namen. Antworten wie Linux: ein Name,
den es nicht gibt, oder ein fehlender Ordner `ENOENT`, auf einen Ordner `EISDIR`, auf sich selbst nichts (`EIO` heißt nur
noch: die Platte). Programme verlassen sich darauf – der Starter schiebt vor jeder Installation einen Ordner beiseite, den es
meist nicht gibt.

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

**Extent-Baum so tief wie nötig (OFFEN-PLAN 3.14).** `extent_tree` legt bis 4 Läufe in die Inode (Tiefe 0), darüber Blätter zu je 340 Läufen (4-KiB-Blöcke; 84 bei 1 KiB) und darüber so viele Ebenen von Indexblöcken, bis die oberste in die Inode passt (`ultar_ext4::extent_levels`; Linux: höchstens Tiefe 5). Grenze ist die Zahl der Baumblöcke, die der eigene Leser abgeht (`EXTENT_NODES_MAX` = 1024 – ein Schutz gegen Bäume, die immer wieder auf denselben Block zeigen): darüber `Datei zu zerstückelt`. Vorher endete der Schreiber bei Tiefe 2 mit 4 Indexblöcken (1 KiB: 28 224 Läufe) und schrieb bei 4 KiB Bäume bis 1364 Blöcke, die er selbst nicht zurücklas. Ein Lauf fasst höchstens 32768 Blöcke (128 MiB); Tiefe 1 allein endete bei etwa 170 GiB je Datei (HW-8d7b36cb I3). Lesen, Löschen und Anhängen gingen schon vorher durch Bäume beliebiger Tiefe (`extent_walk`, `data_and_tree`). Beleg Tiefe 2: `ext4-gross.sh` (QEMU/TCG 11.12.2026); Tiefe 3: `writer_tests` (Linux 21.12.2026, 28 400 einzelne Blöcke, `debugfs ex` zeigt `0/ 3`, `e2fsck -fn` sauber).

**Einträge in indizierte Verzeichnisse (HTree, OFFEN-PLAN 3.15).** Vorher endete jeder neue Name in einem Verzeichnis mit Index-Flag mit `EIO` („Verzeichnis mit HTree-Index“; `mkdir`, Dateien, `link`, Wine-Präfixe). Jetzt (`ext4/dx.rs`, `htree_add`): der Hash des Namens (`ultar_ext4::htree::name_hash`, Art aus `dx_root_info`, Startwert `s_hash_seed`, signed oder unsigned nach `s_flags` – wie Linux `fs/ext4/hash.c`, Werte gegen `debugfs dx_hash` geprüft) wählt über Wurzel und Indexblöcke das Blatt; hat es Platz, kommt der Eintrag dorthin (Prüfsumme des Blatts). Ein volles Blatt wird an einer Hash-Grenze nahe der halben Bytezahl geteilt, der obere Teil kommt in einen neuen Block am Ende, der Indexblock darüber bekommt einen Eintrag (`dx_insert`); ein voller Indexblock unter der Wurzel wird halbiert, eine volle Wurzel bekommt eine Ebene darunter – bis zu den zwei Ebenen eines Verzeichnisses ohne `largedir`, wie Linux. Alles in einer neuen Kopie des Verzeichnisses (`set_data`: erst Blöcke, dann Inode, dann Freigabe); mit neu gerechneten `dx_tail`-Prüfsummen aller Indexblöcke. Geht es so nicht (Ebenen voll, Hash-Art unbekannt, `casefold`, kaputter Index), nimmt `unindex` den Index weg: Wurzel und Indexblöcke werden leere Verzeichnisblöcke mit Prüfsumme, dann fällt das Flag – Linux und e2fsck lesen das Verzeichnis linear, `e2fsck -D` indiziert es wieder. Verschlüsselte Verzeichnisse: abgewiesen. Entfernen aus einem indizierten Verzeichnis nimmt den Namen aus seinem Blatt (die Hash-Bereiche bleiben richtig). `set_data` behält das Index-Flag (es löschte es vorher stillschweigend). Behoben nebenbei: `rename_dir` in ein anderes Verzeichnis änderte `..` in der Wurzel eines indizierten Verzeichnisses, ohne deren Index-Prüfsumme neu zu rechnen („root node fails checksum“ in e2fsck, Gegenprobe 21.12.2026).

**`meta_bg` und `sparse_super2` (OFFEN-PLAN 3.14).** Leser und Schreiber nahmen die Gruppendeskriptoren immer als Tabelle direkt hinter dem Superblock an; mit `meta_bg` liegt der Deskriptorblock *n* (ab `s_first_meta_bg`) in der ersten Gruppe seiner Metagruppe – vorher las der Kern ab der zweiten Metagruppe falsche Deskriptoren. `ultar_ext4::Geometry` rechnet wie Linux (`descriptor_loc`, `ext4_bg_has_super`) und e2fsprogs (`ext2fs_super_and_bgd_loc2`): Deskriptorblock, Superblock-Kopien (`sparse_super`, mit `sparse_super2` nur die zwei aus `s_backup_bgs`) und die Blöcke, die eine Gruppe dafür braucht – auch für die Bitmap einer noch uninitialisierten Gruppe (`init_block_bitmap`, vorher für beide Layouts abgelehnt).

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
Abbruch (`spool_abort`) gibt nur die Reservierung zurück – seit 23.12.2026 auch dann, wenn die letzten Stücke
keinen Platz fanden (`ofile.rs` `finish` verwarf den Spool vorher ohne Rückgabe: nach einem zu großen Schreibvorgang
fehlte der ganze Platz bis zum Neustart, QEMU 510 von 512 MiB; Prüfung `apps-funktion.sh`, Teil „voll“). Vorher markierte jedes Stück seine Blöcke sofort: ein
Neustart mitten im Schreiben ließ sie belegt ohne Besitzer (Gerät 11.12., HW-3 I2: 193 GiB, `e2fsck`
„Block bitmap differences“, danach `ENOSPC`). Ein Stopp vor dem Abschluss lässt jetzt nichts auf der Platte zurück;
eine Partition mit altem Rest braucht einmal `e2fsck -fy`.

**`fsync` einer stückweise geschriebenen Datei (OFFEN-PLAN 3.9 (b)).** Vorher speicherte `fsync` nichts (`take_written` gibt bei einem Spool nichts her), die Daten waren erst mit `close` auf der Platte. Jetzt (`ofile/large.rs` `sync_spooled`): der Rest des Puffers und die Stücke werden die Datei (`finish`: Extent-Baum, Inode, Platten-Cache geleert), danach wird sie zum Wachsen am Ende wieder geöffnet (`spool_open`, ihr teilweise gefüllter letzter Block wird weiter gefüllt) – weitere Schreibvorgänge gehen dort weiter. Die Platte wird ohne die Sperre `PROCS` beschrieben.

**Wer liest, behält, was er geöffnet hat (`hold.rs`).** Eine große Datei wird nach ihren Blöcken gelesen (`bigfile.rs`),
auch nachdem sie gelöscht, ersetzt oder gekürzt wurde. Auf der Platte sind ihre Blöcke dann sofort frei – ein Stromausfall
lässt nichts ohne Besitzer zurück –, die Zuteilung übergeht sie aber, bis der letzte Leser schließt oder die Abbildung
endet. Vorher (bis 23.12.2026) sah er, was die nächste Datei hineinschrieb. Reicht der Platz nur mit solchen Blöcken, ist
es `ENOSPC`, wie unter Linux bei einer gelöschten offenen Datei; `df` zählt sie hier schon als frei.

**Große Dateien ändern (3.9 (a), `ofile/large.rs`).** Schreiben in die Mitte ändert die Blöcke an ihrem Ort
(`spool_overwrite`; ein Stromausfall lässt je Sektor Altes oder Neues, wie Linux), Schreiben hinter das Ende füllt die Lücke
mit Nullen (echte Blöcke, vorher Platz geprüft), `ftruncate` kürzt auf der Platte (`Ext4::truncate`) oder füllt auf;
`mmap` nimmt die Seiten aus der Datei, wenn sie berührt werden, geänderte gehen mit `msync`/`munmap` zurück
(`filemap.rs` `store_large`). Vorher `ESPIPE`, `EINVAL`, `ENOMEM`. Verschlüsselte und mit Prüfsummen versiegelte (`verity`) Dateien: `EPERM`.
Eine Datei, die nur an ihrem Ort überschrieben wurde, behält ihren Baum; `fsync` schreibt dann eine Inode (vorher den ganzen Baum neu). Ob
sie noch die geöffnete ist, sagen Größe und Wurzel der Inode (`Was`): die Blöcke des Baums sind wie die der Daten gehalten, ein
inzwischen neu geschriebener Baum hat also eine andere Wurzel (vorher las jedes Überschreiben den ganzen Baum noch einmal).

**Dateien ohne Extents: ext2, ext3 (3.9, seit 24.12.2026).** Gelesen wurden sie schon, das Schreiben war Schaden: eine überschriebene
Datei bekam einen Extent-Baum auf einem Dateisystem ohne dieses Merkmal (e2fsck leert so eine Datei), ihre alten Blöcke der zweiten und
dritten Ebene blieben belegt, neue Dateien und Namen gingen nicht, große waren `EFBIG`. Jetzt entscheidet das Merkmal `extent` des
Dateisystems (`gate::Form`), was eine neu geschriebene Datei bekommt: `put_inode_runs` legt einen Extent-Baum an (`tree.rs`) oder
Blocknummern (`ultar_ext4::blockmap`: 12 in der Inode, dann eine, zwei, drei Ebenen; eine Lücke braucht keinen Block). Alle Wege gehen
darüber – ganz speichern, stückweise, in Lücken schreiben, kürzen, Verzeichnisse –, das Journal eines ext3 wird benutzt (seine Inode hat
selbst Blocknummern; vorher blieb es liegen), Verzeichniseinträge haben ohne `filetype` keine Art. Alte Dateien eines ext4, das ein ext3 war,
behalten ihre Nummern, bis sie geschrieben werden; danach haben sie Extents, wie unter Linux. Grenzen: höchstens so groß, wie die
Nummern reichen (1 KiB Blöcke: 16 GiB), ohne `huge_file` 2 TiB, sonst `EFBIG`; ein Dateisystem der Revision 0 hält keine Datei ab 2 GiB; auf
anderen setzt die erste solche `large_file` (e2fsck vermisst es sonst). Gelesen wird höchstens, was 131072 Blöcke voll Nummern nennen
(512 GiB mit 4 KiB) – nie mehr Blöcke, als das Dateisystem hat, und nie mehr als 2^20 Stücke: ein gebauter Stick mit einer Karte, die
auf sich selbst zeigt, endet mit `EIO` statt mit einem Kern ohne Speicher.

**Inhalt im Inode (`inline_data`, seit 24.12.2026).** Vorher wurden nur die ersten 60 Bytes gelesen (der Rest war null), die Einträge eines
Ordners ab der falschen Stelle, Schreiben endete mit `EIO`. Jetzt liest `ext4/inline.rs` beide Teile (die Stelle der Blockkarte und das Attribut
`system.data` hinter den Feldern). Eine Datei, die neuen Inhalt bekommt, und ein Ordner, der einen neuen Namen bekommt, erhalten Blöcke; andere
Attribute bleiben. Ein Name wird aus so einem Ordner dort entfernt, wo er steht: auf einem vollen Datenträger gäbe es keinen Block für den
Ordner. Der Kern legt selbst keine solchen Inodes an.

**Was keine Datei ist, bekommt keinen Inhalt.** Geräteknoten, Rohre, Sockel und Verknüpfungen auf einem fremden ext4: `ENXIO` statt über ihre Inode
zu schreiben. Beim Löschen eines Geräteknotens wurde der Block mit der Nummer des Geräts freigegeben (`mknod b 8 1`: Block 2049) – belegte
Blöcke einer anderen Datei; unter einem neuen Namen bekamen sie die Art einer Datei. Ob das Ziel einer Verknüpfung in der Inode steht,
sagt `i_blocks` (wie Linux), nicht ihre Länge. Der Block mit den Attributen einer Inode (`i_file_acl`) zählt jetzt in `i_blocks` mit und wird mit der
letzten Inode frei, die ihn nennt (vorher blieb er belegt ohne Besitzer).

**Was der Schreiber nicht kennt, bleibt nur lesbar (`gate.rs`, seit 24.12.2026).** Vorher wurde jedes Dateisystem beschrieben, gleich was sein
Superblock sagt. Mit `bigalloc`, `quota`, `ea_inode`, `mmp`, `shared_blocks`, `read-only`, `compression`, `dirdata`, einem unbekannten Bit oder einer
Revision über 1 wird es jetzt nur gelesen, auch sein Journal bleibt liegen; eine Zeile nennt das Merkmal. Die Journalplatte eines anderen
Dateisystems (`journal_dev`) wird gar nicht eingehängt. Ein Extent-Baum mit einem kaputten oder nicht lesbaren Knoten ist `EIO`; vorher fehlte
der Teil darunter still (Nullen beim Lesen, und beim nächsten Schreiben war er weg).

**Ein Deskriptor steht für die Datei, nicht für ihren Pfad (seit 24.12.2026).** `flock`, `filemap.rs` (gemeinsame Abbildungen), `fstatfs` und das
Speichern beim Schließen gingen nach dem Pfad beim Öffnen: nach einem `rename` hielt eine Sperre die Datei, die den alten Namen
bekam, eine Abbildung brachte eine gelöschte Datei zurück oder überschrieb ihre Nachfolgerin. Jetzt gibt es je offener Datei einen
`Node` (`ofile/node.rs`): er kennt ihren jetzigen Namen, ihren Inhalt und ob es sie noch gibt. `rename`, `unlink` und das Umbenennen eines
Ordners ziehen ihn nach und schließen dabei das Speichern aus (`still`), ein Speichern geht immer an den jetzigen Namen, ohne Namen
nirgendwohin. Reihenfolge der Sperren: Inhalt, `Node::storing`, Tabelle `NODES`, Felder eines `Node`.
Sperren (`flock.rs`) gehören der offenen Beschreibung wie unter Linux (`dup` und `fork` teilen sie, zwei `open` nicht), `LOCK_SH` neben `LOCK_SH`, ohne
`LOCK_NB` wird gewartet. `/proc/self/fd/N` führt in Verzeichnisse hinein (`/proc/self/fd/N/name`), ist für `lstat` eine Verknüpfung und
öffnet die Datei selbst noch einmal (`ofile/again.rs`) – nicht mit mehr Rechten: eine Datei, die eine Zelle nur lesend sieht, geht auch
darüber nicht zum Schreiben auf (`EROFS`; vorher ja). `getdents64` nennt die Art jedes Eintrags. `noexec` gilt auch für
Dateien, die nicht ganz im Speicher liegen (vorher nur unter 64 MiB). Offen bleibt wie bisher: Satzsperren (`fcntl`) wirken nicht.

**Ordner im Speicher umbenennen (seit 24.12.2026).** `rename` eines Ordners mit Einträgen war in `/tmp`, `/run` und in jedem tmpfs `EXDEV`, als
lägen zwei Dateisysteme dazwischen. Jetzt bekommen die Einträge ihre neuen Pfade (`tmpfs::rename_dir`), Rechte, Zeiten,
Verknüpfungen, offene Deskriptoren und lauschende Sockel gehen mit; zwischen zwei Bäumen bleibt es `EXDEV`. Ein Ordner, in dem auf einem
ext4 noch etwas nur im Speicher liegt (ein Sockel), wird weiter kopiert.

**Große Dateien mit Lücken (3.9, seit 24.12.2026; vorher `EFBIG`).** `ultar_ext4::sparse::sparse_plan` macht aus den Extents
Läufe, in denen eine Lücke ein Lauf ohne Platz auf der Platte ist (`HOLE`). Lesen gibt dort Nullen; Schreiben belegt nur die
Blöcke, in die etwas anderes als Nullen kommt (`fill_hole`: eine gemeinsame Abbildung schreibt auch Seiten zurück, die nur
gelesen wurden), wie am Ende der Datei zuerst nur im Speicher reserviert und erst mit dem Extent-Baum auf der Platte
markiert. Belegte, nie geschriebene Blöcke (`fallocate`) gelten als Lücke; sie und Blöcke hinter dem Ende gibt der nächste
Abschluss zurück. Der Baum selbst (`ext4/tree.rs`) nennt je Eintrag den Ort in der Datei. Der Kern legt selbst keine Lücken an:
Schreiben hinter das Ende und `ftruncate` füllen weiter mit Nullen.

**`uninit_bg` ohne `metadata_csum` (seit 24.12.2026).** Die Prüfsumme der Gruppendeskriptoren ist dort CRC-16 statt CRC-32C
(`gd_csum`, `ultar_ext4::crc16`); vorher wurde so ein Dateisystem – auch jedes, das `volumed` selbst anlegt – nur lesend eingehängt.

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
- Linux (21.12.2026, Zweig `offen/fn3-kern`): `cargo test --manifest-path drivers/kernel/ext4/Cargo.toml` – 34 Tests
  (neu: Hash-Werte `debugfs dx_hash` für alle drei Arten, Indexblöcke, Teilen an einer Hash-Grenze, `extent_levels`,
  `Geometry`); `cargo test --manifest-path tools/fuzz/Cargo.toml -p ultar-fuzz-kern` – `writer_tests` (sieben Fälle
  mit `mke2fs`, `e2fsck -fn`, `debugfs`): indiziertes Verzeichnis mit `half_md4`, `tea` unsigned, `legacy` ohne
  Prüfsummen bei 4 KiB (je 400 neue Namen mit Umlauten, `mkdir`, `symlink`, `link`, 50 entfernt, `rename_dir` in einen
  anderen Ordner); zwei Indexebenen (3000 Namen + 300); volle Wurzel bekommt eine Ebene (4000 neue Namen); unbekannte
  Hash-Art → Index weg; Datei in 28 400 Stücken (Tiefe 3); `meta_bg` mit 64 Gruppen; `sparse_super2`; `fsync`-Folge
  (fertig, wieder öffnen, weiter). Sechs Läufe hintereinander grün (der Hash-Startwert von `mke2fs` ist jedes Mal
  anders). Gegenprobe mit dem alten `ext4.rs`: alle diese Fälle rot (`Verzeichnis mit HTree-Index`, `fragmented`,
  falsche Deskriptoren). QEMU und Gerät: nicht gelaufen.
- Am Gerät nicht gemessen: Unterbrechungen je `stat`, Rechenzeit von `ultar-voiced` (3.12); Spool-Reservierung (HW-3 I2). Eine Datei über 170 GiB: am Gerät 11.12. bis 199 GB ohne `ENOSPC` geschrieben (Tiefe 2, HW-5f70e717 I3); das Tempo mit der neuen Suche und das Vollschreiben bis `ENOSPC` sind am Gerät offen.

- Linux (23.12.2026, Zweig `offen/prod-kernfs`): `drivers/kernel/ext4` 40 Tests (neu 6: alle Journal-Formate, Umbruch,
  Revoke, beschädigter Block, Superblock); `ultar-fuzz-kern` `journal_tests`: je 250 Stromausfälle mit 1 KiB, 4 KiB und ohne
  Prüfsummen, jeder Sektor seit dem letzten Flush in zufälliger Fassung – e2fsck nach dem Nachholen ohne Befund, das eigene
  Nachholen (selbst einmal abgebrochen) ebenso, jede Datei mit einem geschriebenen Inhalt, nie älter als das letzte
  `sync`. Gegenprobe: eine Platte, die Flushes nicht beachtet, fällt auf. Eine neue kleine Datei mit `fsync` kostet zwei
  Flushes (`a_new_file_with_fsync_costs_two_flushes`).
- QEMU/KVM (server1, 23.12.2026): `stromausfall.sh` 60 Zustände, 0 unlesbar, 0 mit e2fsck-Befund, 59 mit offenem Journal (vorher 47 mit
  Befund); `ext4-durable.sh` mit 1 und 4 KiB, `ext4-gross.sh`, `ext4-grow.sh`, `rechte-ext4.sh`, `zell-ext4.sh`,
  `start-platte.sh`, `lebenszyklus.sh` (34 Punkte) und `apps-funktion.sh` ALLES OK. `ext4-gross.sh` Schritt 10
  (`grossdatei held`: 72 MiB lesen, während die Datei gelöscht, ersetzt und der Platz neu beschrieben wird) scheiterte an
  einem Kern, der die Blöcke beim Öffnen gleich wieder losließ, und besteht jetzt; Linux: `hold_tests.rs`, Gegenprobe ohne
  `mark_held` rot. Zeiten: `installer-boot.md`. Gerät: offen.

## Offen

- `OFFEN-PLAN.md` 3.12 (Messung am Gerät), 3.9, 3.11, 3.16, 7.35.

## Verlauf

- 23.12.2026: Journal, Nachholen beim Einhängen, Superblock in einem Sektor (7.35 (a)); Änderungen bis zum nächsten `fsync` in einer Transaktion (7.35 (b)); Umbenennen ohne Kopie, Schreiben in
  die Mitte, Kürzen und Abbilden großer Dateien (3.9 (a)).
- 24.12.2026: große Dateien mit Lücken beschreiben, abbilden, kürzen (3.9); `extent_tree` in `ext4/tree.rs`.
- 24.12.2026: ext2 und ext3 schreiben (3.9), Inhalt im Inode, unbekannte Merkmale nur lesen; Deskriptoren, Abbildungen und Sperren nach der Datei; Ordner im Speicher umbenennen.
- 05.12.2026: Zwischenspeicher für Metadaten-Blöcke (`CACHE`) und Zähler `/proc/ultar/ext4`; Dokument angelegt.
- 11.12.2026: Spool-Blöcke nur reserviert, erst beim Abschluss markiert (HW-3 I2).
- 11.12.2026: Extent-Bäume der Tiefe 2 beim Schreiben (HW-8d7b36cb I3); `/proc/mounts` nennt `rw`/`ro` je Einhängepunkt (ZB6).
- 16.12.2026: Änderungszeit des letzten Schreibens in `stat`, `utimensat`, `F_GETLK` meldet `F_UNLCK`.
- 11.12.2026: Suche nach freien Blöcken beginnt an der Stelle der letzten Zuteilung (HW-5f70e717 I3); zweite Zeile in `/proc/ultar/ext4`.
- 11.12.2026: Verzeichnisblöcke, Verzeichnisgröße und Inode-Tabellen aus der Platte ohne Index hinter den Block (`ultar_ext4::dirent`, K-07); `mkdir` weist Namen über 255 Bytes ab.
- 21.12.2026: Einträge in HTree-Verzeichnisse (3.15), Extent-Bäume jeder Tiefe bis zur Grenze des Lesers, `meta_bg` und `sparse_super2` (3.14), `fsync` großer Dateien (3.9 (b)); `rename_dir` rechnet die Index-Prüfsumme der Wurzel neu.
