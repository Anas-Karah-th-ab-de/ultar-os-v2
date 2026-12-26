# Ultar-Kern

Stand: 26.12.2026 · Grundlage: `main` bca20d3b8 und PR #238 · Für: Kernentwickler, Sicherheitsprüfer

## Zweck

Der Ultar-Kern ist ein eigener Kern in Rust für x86-64. Er verwaltet Speicher, Prozesse, Dateisysteme, Netz und Geräte und bietet
eine Linux-kompatible Schnittstelle, damit vorhandene Programme laufen. Er stammt nicht von Linux ab.

## Aufbau

| Thema | Ort in `kernel/ultar-kern/src` | Kernaussage |
|---|---|---|
| Systemaufrufe | `syscall.rs`, `sockopt.rs`, `fdcalls.rs` | Nummern wie Linux; Unbekanntes wird abgelehnt, nicht stillschweigend bestätigt |
| Speicher | `mem.rs`, `buddy.rs`, `paging/`, `oom.rs` | Speichermangel beendet den Verursacher, nicht das System |
| Prozesse | `proc.rs`, `signal.rs`, `waitkey.rs` | Warten je Objekt statt eines Zählers für alles |
| Gruppen | `groups/` | Speicher, Rechenzeit und Prozesszahl je App, Dienst und Zelle |
| Rechte und Zellen | `isolation/` | 20 Rechte-Bits, Namensräume, Systemaufruf-Filter |
| Dateisysteme | `ext4.rs`, `ext4/`, `fs_exfat.rs`, `fs_ntfs.rs` | ext4 mit Journal, auch ext2 und ext3; NTFS nur lesend. Was der Schreiber nicht kennt, bleibt nur lesbar. Einen Namen sucht der Kern in den Blöcken des Ordners, wo sie im Speicher liegen, ohne Liste aller Namen (`ext4/find.rs`). Was ein Pfad nennt, merkt er sich bis zur nächsten Änderung des Dateisystems (`ext4/paths.rs`), was hinter einem Namen steht, auch darüber hinaus (`ext4/names.rs`); Rechte, Sicht der Zelle und Verknüpfungen prüft er trotzdem bei jedem Schritt |
| Verschlüsselung | `crypt.rs`, `crypt_laufwerk.rs`, `verity.rs`; Logik in `drivers/kernel/krypto-ni` | `/data` verschlüsselt mit Prüfsumme je Block, mit AES-NI und SHA-Befehlen, wo vorhanden; System nur geprüft; [verschlüsselte Laufwerke](laufwerke.md) |
| Netz | `socket.rs`, `net.rs`, `ip6.rs`, `vpn.rs`, `firewall.rs`, `weiter.rs`; Logik in `drivers/kernel/tcp`, `ip6`, `firewall`, `nat` | IPv4; IPv6 gebaut, ab Werk aus; Tunnel über `/dev/net/tun`; Internet für andere Geräte weitergeben |
| Geräte | `pci.rs`, `iommu/`, `svcdev/`, `drivers/` | [treiber.md](treiber.md) |
| Fehlerfall | `panik.rs`, `wachhund.rs` | anhalten, protokollieren, neu starten |

## Rechte

Ein Prozess hat nur Rechte, die ihm gelassen wurden. Sie werden vererbt und können nur weniger werden. Benutzer 0 allein öffnet
nichts: Der Vorrang beim Dateizugriff ist ein eigenes Recht (`file_admin`).

| Recht | Erlaubt |
|---|---|
| `mount`, `set_id`, `manage_groups`, `cell_chown` | Zellen bauen |
| `file_admin`, `raw_device` | fremde Dateien, ganze Datenträger |
| `net_admin`, `set_time`, `reboot`, `kill_any` | Netz einstellen, Uhr, Neustart, fremde Prozesse beenden |
| `sound`, `camera`, `bluetooth`, `compute`, `input_inject`, `device_nodes` | je eine Geräteklasse |
| `device_handle` | ein zugewiesenes Gerät als Treiberprozess |
| `device_consent` | das Ja der Person zu einem Gerät an USB4 weitergeben; nur der Gerätedienst `devd` |
| `late_files` | `close` ohne Warten auf die Platte, nur für neue Dateien in einem unfertigen Ordner (`*.new`); nur der Dienst `foreign`, nur in der Zelle, die einen Bereich auspackt |
| `load_driver` | Kerncode laden; bekommt auch der erste Prozess nicht |

Ein Kennungsfenster begrenzt `set_id`, `kill_any` und `file_admin` zusätzlich auf einen Nummernbereich.
Ohne `kill_any` erreicht ein Signal nur den eigenen Prozess und seine Kinder. In der Zelle eines Linux-, Windows- oder Android-Programms erreicht es
auch dessen übrige Prozesse derselben Kennung, nicht aber den ersten Prozess der Zelle. Das schaltet nur ein, wer die Zelle baut, solange er dort allein
ist und `kill_any` hat (`PR_ULTAR_CELL_SIGNALS`, `isolation/signals.rs`, Entscheidung E-12).

## Schutz des Kerns

- Kein Speicher des Kerns ist zugleich schreibbar und ausführbar; die CI verlangt null solche Seiten. Für Programme gilt dasselbe
  (`schutztest`), seit 25.12.2026 auch für den Code von Bibliotheken unter 64 KiB (N-163, `winetest`).
- Programme und Kern liegen bei jedem Start an anderen Adressen.
- SMEP, SMAP, UMIP und NX sind Pflicht, KPTI läuft nur auf betroffenen Prozessoren.
- Zufall kommt aus einem ChaCha20-Generator, der erst nach ausreichender Entropie ausgibt.
- Unter jedem Kernstapel liegt eine Seite ohne Zugriff, auch in den Tabellen der Programme (`paging/guard.rs`): Ein Überlauf hält den
  Kern geordnet an. Der erste Prozessor wechselt dafür nach dem Start vom Stapel der Firmware auf einen eigenen (`main.rs`, `weiter`).

## Prozesse, Speicher und Rechenzeit

- `fork` teilt die Seiten; kopiert wird erst beim Schreiben (`paging/cow.rs`).
- Speicher ohne Schreibrecht (`mmap` mit `PROT_NONE` oder `PROT_READ`) ist auch beim ersten Zugriff nicht beschreibbar. Die Schutzseite unter jedem
  Fadenstapel hält einen Überlauf deshalb auf (seit 25.12.2026, N-150). Dasselbe gilt für private Abbildungen von Dateien: Kleine blieben bis
  dahin auch ohne Schreibrecht beschreibbar, der Code einer kleinen Bibliothek war so schreibbar und ausführbar zugleich. `madvise` nimmt nur
  einen Rat an, den der Kern befolgt, sonst `EINVAL`. Prüfung: `stapeltest`, `winetest`.
- `cpu.weight` teilt die Rechenzeit unter Gruppen, die gleichzeitig rechnen wollen, `cpu.max` begrenzt sie. Untergruppen teilen auch
  unter einer gemeinsamen Höchstzeit nach Gewicht, nicht nach Zahl ihrer Prozesse (`groups/share.rs`).
- `memory.max` ist die feste Grenze. Ab `memory.high` bremst der Kern ein Programm; vorher holt er sich Zwischenspeicher zurück.
- Was ein Programm über eine geteilte Abbildung in eine Datei schreibt, speichert der Kern aus einem Objekt je Datei
  (`filemap.rs`). Das Elternteil erfährt vom Ende eines Prozesses erst, wenn dessen Dateien gespeichert und seine Sperren frei sind.
- Kinder eines Programms, das `SIGCHLD` ignoriert oder `SA_NOCLDWAIT` setzt, verschwinden mit ihrem Ende aus der Prozessliste, und `wait`
  endet mit `ECHILD`, wenn alle weg sind (`proc/grave.rs`, seit 25.12.2026; davor blieben sie stehen). Prüfung: `spawntest`.
- **Große Dateien** (`bigfile.rs`): Eine Datei unter 64 MiB liest der Kern beim Öffnen ganz, eine größere seitenweise. Reicht der Speicher
  für das Ganze nicht – eine kleine Gruppe, oder der freie Speicher liegt in Stücken –, geht es bei jeder Größe seitenweise (seit
  25.12.2026; davor `ENOMEM`). Ausgenommen ist eine Datei, die schon jemand offen hat: Ihre Bytes stehen im Speicher. Seit dem
  26.12.2026 gilt das auch für den Start eines Programms (`proc/source.rs`). Davor startete nach einigen Minuten Netzlast keines
  von 2 MiB mehr, obwohl 70 % des Speichers frei waren. Prüfung: `grenztest grenzen`.
- **Platz im Voraus** (`fallocate`, `fdcalls.rs`; auf ext4 seit 26.12.2026): Eine große Datei bekommt ihre Blöcke, ohne dass sie geschrieben
  werden; sie lesen sich als Nullen, und was hineingeschrieben wird, liegt darin. Der Platz ist sicher, solange die Datei offen ist. Nach
  `fsync` oder `close` gibt die nächste Änderung zurück, was noch leer ist. Auf ext3 und FAT werden Nullen geschrieben. Eine Datei, die ganz im
  Speicher liegt (unter 64 bis 256 MiB, je nach Gerät), bekommt ihren Platz erst beim Speichern; vorher wird nur geprüft, ob er da ist.
  Prüfung: `platztest` in `ext4-gross.sh`.
- **Feste Adressen** (`vmplace.rs`, `own_view_first`; `paging/sicht.rs`, seit 25.12.2026): In der Sicht, die alle Programme teilen, liegt unter
  16 TiB der Speicher der Maschine. Frei sind dort nur Fenster unter 2 GiB, und auch die nicht immer: eines belegt manche Firmware, eines öffnet
  erst ab 4 GiB Speicher. Besteht ein Programm auf einer Adresse, die es so nicht gibt (`MAP_FIXED`, `MAP_FIXED_NOREPLACE`, oder es ist selbst
  dorthin gebunden), bekommt es in dem Augenblick eine eigene Benutzer-Sicht, wie sie KPTI jedem gibt, mit allem, was es schon abgebildet hat.
  Das tun Wine (`0x10000`, `0x7ffe0000`, für die meisten 64-Bit-Programme `0x140000000`) und auf kleinen Maschinen die Android-Laufzeit. Alle
  anderen behalten die gemeinsame Sicht und ihre Zufallsadressen. Es geht nur, solange sonst niemand in dem Adressraum arbeitet, also kein
  zweiter Faden läuft; danach lehnt der Kern ab wie zuvor. Umgeschaltet wird je Systemaufruf, mit PCID, wo der Prozessor es hat.
  `/proc/ultar/kpti` nennt die Zahl der eigenen Sichten. Prüfung: `vorlader`, `winetest`.
- **Programmgrenze** (`brk`): Eine Abbildung, die ein Programm im noch freien Raum darüber verlangt, bekommt es, und die Grenze wächst nur bis
  dorthin (seit 25.12.2026; davor wuchs sie darüber hinweg). Prüfung: `winetest`.
- **Private Abbildungen einer Datei** (`shm.rs`, `lend` und `copy`), mit denen sich jedes Programm und jede Bibliothek lädt: Wird nur gelesen,
  teilen alle die Seiten der Datei; eine eigene Kopie entsteht, wenn `mprotect` sie schreibbar macht. Schreibbare werden stückweise kopiert.
  Bis 25.12.2026 brauchte jede ab 64 MiB einen Puffer ihrer Größe am Stück: Ultar Office (152 MiB) startete nach anderthalb Stunden mit
  3,9 GiB freiem Speicher nicht mehr. Prüfung: `grossdatei privat`.
- **Dauerhaft beim Schließen:** Ist `close` zurück, liegt die Datei auf der Platte; viele Programme fragen nicht mit `fsync`. Ausgenommen sind
  neue Dateien, die der Dienst für fremde Programme in `linux.new` auspackt (Recht `late_files`, `ofile/late.rs`, seit 25.12.2026): Sie stehen
  nur im Journal, in der Reihenfolge ihrer Entstehung. Vor dem Umbenennen holt der Dienst alles mit `syncfs` auf die Platte; lehnt sie etwas
  ab, wird der Bereich nicht eingebaut. Prüfung: Tor AUSPACKEN, `fdtest datei`.
- **Ein Abschluss des Journals** kostet zwei Flushes, vor und nach dem Abschlussblock, seit 25.12.2026 auch auf `/data` mit Prüfsumme je Block
  (`ext4/journal.rs`; davor vier: Die Marken machten je Auftrag einen eigenen). Nach einem Stromausfall darf dort das Ende des Journals unlesbar
  sein; der nächste Start nimmt es als Ende. Ein älterer Kern hält das für einen Schaden: Was da ist, bleibt lesbar, aber Neues nimmt er nur
  in den Speicher. Das endet, sobald ein Kern ab diesem Stand einmal gestartet hat. Prüfung: Tor STROMAUSFALL, `tools/fuzz/kern`.
- **Speicher eines Programms:** `/proc/<pid>/status` nennt `VmSize` und `VmRSS` und die Höchststände `VmPeak` und `VmHWM`, `getrusage` und
  `wait4` nennen `ru_maxrss` (`paging/peak.rs`, seit 26.12.2026; davor fehlten die Höchststände, und `ru_maxrss` kannte nur, was beim
  Verlassen eines Prozessors da war). `VmRSS` und `VmHWM` zählen die eigenen Seiten; was sich Programme teilen (Bibliotheken, `MAP_SHARED`),
  steht nur in `VmSize`. `VmHWM` beginnt mit `execve` neu, `ru_maxrss` gehört zum Prozess. Prüfung: `spitzentest`.
- **Last des Rechners:** `/proc/loadavg` und `sysinfo` nennen sie wie unter Linux (`proc/load.rs`, seit 26.12.2026; davor immer 0.00): alle fünf
  Sekunden die Fäden, die rechnen, es könnten oder in einem Warten stehen, das kein Signal beendet, gemittelt über 1, 5 und 15 Minuten. Die
  Zählung „laufend/gesamt“ und die letzte Nummer gelten für das, was der Leser sieht. Prüfung: `spitzentest`, `zelltest`.
- **Volle Platte:** Die Blöcke einer gelöschten Datei gibt der Kern erst weiter, wenn das Löschen auf der Platte steht. Ist sonst nichts
  mehr frei, bringt er es vorher dorthin; die nächste Datei geht also sofort (`ext4/journal.rs`, `make_room`). Sind alle Inodes vergeben,
  heißt die Antwort `ENOSPC` (seit 26.12.2026; davor `EIO`). Prüfung: `ext4-durable.sh`, `tools/fuzz/kern`.
- **Gebrauchte Platten:** Wohin niemand geschrieben hat, stehen dort alte Bytes, und hinter den Prüfsummen von `/data` sind sie nicht
  lesbar. Der Kern liest deshalb nichts, was nie geschrieben wurde: Ein Block der Inode-Tabelle ohne benutzten Inode beginnt mit Nullen
  (`ext4/inodes.rs`, N-157, seit 25.12.2026; davor nahm ein installiertes Gerät nach 32 768 Dateien auf `/data` keine neue mehr an). Ist
  bei der Suche nach einem freien Platz ein Block nicht lesbar, meldet der Kern ihn einmal und nimmt die nächste Gruppe. Prüfung: Tor
  GEBRAUCHT, `tools/fuzz/kern` (dort beginnt fast jede Schreibprüfung auf einer gebrauchten Platte).
- **Namen im Speicher:** Welche Datei hinter einem Namen steht, oder dass es ihn nicht gibt, weiß der Kern für höchstens 4096 Namen je
  Dateisystem (`ext4/names.rs`, seit 25.12.2026). Er vergisst sie alle, wenn eine Änderung zurückgenommen wird, das Journal ausfällt oder
  nachgeholt wird, jemand am Dateisystem vorbei schreibt oder der Maschine der Speicher ausgeht. Ein neuer oder gelöschter Name liest von
  der Platte nur den Block des Ordners, den er ändert (davor alle). 17 000 kleine Dateien packt der Kern damit in 55 s statt 199 s aus
  (QEMU/KVM, 25.12.2026, abwechselnd unter gleicher Last). Prüfung: `fdtest namen` (Tor GROSSDATEI), `tools/fuzz/kern`.
- `syncfs` meldet, was die Platte ablehnt (seit 25.12.2026; davor immer Erfolg). `sync` und `syncfs` speichern nicht, was in noch offenen
  Dateien steht; das tun `fsync` und `close`.
- **Umbenennen** ändert auf ext4, FAT und exFAT nur den Eintrag, auch bei einer offenen Datei (`fs.rs`; FAT und exFAT seit 25.12.2026,
  davor wurde jede Datei kopiert). Trägt auf FAT schon eine andere Datei den neuen Namen, kopiert der Kern: Sie bleibt ganz, bis die neue es
  ist. Nach einem harten Halt zwischen beiden Namen lässt die Reparatur beim Einhängen einen stehen. Prüfung: `stick-schreiben.sh`.
  Verlangt ein Programm „nur, wenn dort nichts steht“ (`renameat2`), bleibt, was dort steht (seit 25.12.2026; davor wurde es ersetzt).
  Zwei Namen tauschen kann der Kern nicht (`EINVAL`).
- **Benannte Rohre** (`mkfifo`, `mknod`; `fifo.rs`, seit 26.12.2026): Wer ein Ende öffnet, wartet, bis jemand das andere öffnet; mit `O_NONBLOCK`
  und mit `O_RDWR` nicht. Was niemand las, ist mit dem letzten Griff weg. Geräteknoten legt nur der Kern an (`EPERM`). Prüfung: `fifotest`.
- **Sockets und benannte Rohre liegen nur im Speicher** (`uds.rs`), auch unter einem Ordner auf der Platte, und bleiben nach dem Ende ihres
  Programms stehen. Verbinden kann man sich mit einem Socket erst, wenn er lauscht (seit 26.12.2026; davor ab `bind`).
  Beim Umbenennen eines Ordners gehen sie mit, samt Rechten, Zeiten und denen, die dort lauschen (`fs.rs`, `isolation/tmpfs.rs`, seit
  25.12.2026; davor `EXDEV`: Hatte eine App einen hinterlassen, konnte sich niemand sonst anmelden, N-158).
  `EXDEV` heißt nur noch „anderes Dateisystem“. Prüfung: `fdtest datei`, `stick-schreiben.sh`, `personen.sh`.
- **Wo nichts geschrieben werden kann, sagen es alle gleich** (`syscall/statfs.rs`, `fs_late.rs`, seit 25.12.2026; davor meldete `statfs` jeden
  Ort als beschreibbar, N-159): `EROFS` beim Versuch und bei `access`, `ST_RDONLY` in `statfs` und `fstatfs`, `ro` in `/proc/mounts`. Das gilt für
  Laufwerke anderer Systeme, für nur lesbare Einhängungen einer Zelle, für ein ext4, dessen Journal sich nicht mehr schreiben lässt, und für die
  Startpartition `/boot/efi` (seit 26.12.2026): Sie schreibt nur der Kern, auf dem Installationsmedium auch der Installer seine vorbereiteten
  Dateien. Nur über `/`, dem versiegelten System, liegt eine Schicht im Speicher. `ST_NOEXEC` gilt je Einhängung; `ST_NOSUID` und `ST_NODEV`
  meldet der Kern nicht. `fstatfs` nennt die Einhängung, durch die geöffnet wurde. `/proc/<pid>/mountinfo` sagt dasselbe wie `/proc/mounts`, dazu
  Gerät und Ordner; einer Zelle nennt es keinen Ordner des Wirts (`procfs/places.rs`, seit 26.12.2026). Prüfung: `fdtest nurlesen`,
  `zelltest`, `platten-fehler.sh`.
- **Lässt sich `/data` nicht schreiben**, ist es nur lesbar, nie ein Ordner im Speicher (`fs.rs`, `data_mount`, seit 26.12.2026). Das trifft ein ext4
  mit einem Merkmal, das der Kern nicht kennt, und eines, dessen Journal beschädigt ist. Ist die Datenpartition noch verschlüsselt oder gar nicht
  zu lesen, ist `/data` leer und nimmt auch nichts an; nur der erste Prozess (`ultar-init`) legt dort Ordner an, damit die Dienste starten, und
  auch in ihnen entsteht keine Datei (`folder_of_init`). Davor galten neue Dateien als gespeichert und waren nach dem Neustart weg. Das System
  startet trotzdem, wer zuletzt da war, kann sich anmelden, und `ultar-volumed` sagt der Person, dass nichts mehr gespeichert wird. Was dann
  geht und was nicht, steht in [dienste-und-bus.md](dienste-und-bus.md). Prüfung: Tore PLATTEN-FEHLER, CRYPTTEST, DATEN-NUR-LESEN.
- **Sperren:** `flock` gilt je geöffneter Datei (`flock.rs`), `fcntl` für Bereiche einer Datei je Prozess oder je geöffneter Datei
  (`reclock.rs`, seit 25.12.2026; davor gelang jede Anfrage). Je Benutzer höchstens 1024 von jeder Art. Prüfung: `fdtest`.
- **Signale:** Ein Faden nimmt Signale, die er sperrt, selbst entgegen (`rt_sigtimedwait`, `syscall/sigwait.rs`, seit 25.12.2026). Ein Signal an
  einen Faden, der es sperrt, wartet bei ihm, auch wenn andere Fäden es durchlassen; davor beendete es das ganze Programm. PID 1
  beendet und hält niemand an, auch root nicht: Was `ultar-init` nicht selbst behandelt, gilt als geschickt und tut nichts, `SIGKILL` und
  `SIGSTOP` immer (`isolation/signals.rs`, seit 26.12.2026; davor beendete `kill -9 1` die Sitzung). Für den ersten Prozess eines eigenen
  PID-Raums gilt das bei Signalen von innen. Prüfung: `weckertest`, `rechtetest` als PID 1, `zelltest`.
- **Eigene Zeitgeber eines Programms** (`timer_create` und Verwandte, `ptimer.rs`, seit 26.12.2026; davor endete `timeout` aus dem
  Ubuntu-Bereich sofort mit 125 und startete nichts): bis zu 128 je Prozess, mit Laufzeit oder Uhrzeit, einmal oder wiederholt. Ihr Signal
  geht an den Prozess oder einen Faden und nennt Zeitgeber, Wort und verpasste Male. Ein Kind und ein mit `execve` gestartetes Programm
  haben keinen. Zeitgeber für Rechenzeit lehnt der Kern ab (`EINVAL`). Prüfung: `weckertest`.
- **Anhalten und weiterlaufen** (`signal/stop.rs`, seit 26.12.2026; davor geschah bei diesen Signalen nichts, N-168): `SIGSTOP` und, wenn das
  Programm nichts anderes will, `SIGTSTP`, `SIGTTIN` und `SIGTTOU` halten einen Prozess mit allen Fäden an. `SIGCONT` lässt ihn weiterlaufen,
  `SIGKILL` beendet ihn, wie er steht, alles andere wartet. Er bekommt keinen Prozessor (`T` in `/proc`) und nimmt keine Sperre des Kerns mit:
  Ein Aufruf läuft zu Ende, ein Warten geht darunter weiter. Sein Elternteil erfährt es wie unter Linux (`SIGCHLD`, `wait4`, `waitid`).
  `setsid` beginnt eine Sitzung, und in eine Gruppe kommt nur, wer zu ihrer Sitzung gehört. `/dev/tty` ist das Terminal der Sitzung (davor
  immer die Kernkonsole), `ttyname` nennt es (davor keines). Am Pseudoterminal hält Strg+Z den Vordergrund an; wer aus dem Hintergrund liest
  oder das Terminal umstellt, wird angehalten. So gehen `fg` und `bg` einer Shell. Strenger als Linux, wie bei `kill`: Dieses Anhalten und
  das `SIGHUP` am Ende einer Shell treffen nur, was sie gestartet hat, nicht jeden in derselben Gruppe. Ein
  angehaltener Treiber bedient einen Kern, der auf ihn wartet, trotzdem. `ultar-init` schickt einem Dienst nach `SIGTERM` auch `SIGCONT`.
  Schließt die andere Seite des Terminals (das Fenster, die Verbindung), bekommt die Shell `SIGHUP`; endet sie, bekommt es, wer im Vordergrund
  steht. Darum nimmt sich nur, wer eine Sitzung führt, ein Terminal für sie, eines und nur ein freies (`TIOCSCTTY`, sonst `EPERM`; davor jedes
  Programm jedes). Nach `stty tostop` hält auch an, wer aus dem Hintergrund schreibt. Wer eine Gruppe führt, kann keine Sitzung beginnen
  (`setsid`: `EPERM`; alles seit 26.12.2026). Prüfung: `halttest`, Tor SSH.
- **Programmlader:** Sein Name in der Programmdatei endet am ersten Nullbyte, wie unter Linux (`proc/loader.rs`).
- **Warten auf ein Wort im Speicher:** `futex` wie unter Linux, auch zwei Wörter auf einmal, Umhängen und Masken (`syscall/futex.rs`);
  Sperren, die Vorrang vererben, lehnt der Kern ab. Endet der Halter einer Sperre der C-Bibliothek, erfährt es der Nächste
  (`proc/robust.rs`). Prüfung: `weckertest`.
- **Zeiten von Dateien und Ordnern** (`ftime.rs`, `perm/times.rs`, seit 25.12.2026; davor nahm der Kern jede Zeit an und verwarf sie):
  `utimensat`, `futimens`, `futimesat`, `utimes` und `utime` wie unter Linux. ext4 hält sie auf die Nanosekunde im Inode, über das Journal
  (`ext4/times.rs`), exFAT auf 10 ms, FAT auf 2 s (beide in UTC), Speicherbäume bis zum Neustart. Jede Zeit setzt der Besitzer, `file_admin`
  und eine Zelle auf ihren eigenen Einhängungen, „jetzt“ auch, wer schreiben darf; auf einem Laufwerk der Person genügt das für jede Zeit.
  Ein Ordner trägt die Zeit seiner letzten Namensänderung. Lesen ändert nichts. Endet eine Abbildung, schreibt der Kern nur, was die Datei
  noch nicht hat: Eine vorher gesetzte Zeit bleibt (`ofile/node.rs`, `ofile/large.rs`). Was gleichzeitig ein `write` schreibt, geht
  dabei nicht verloren. Prüfung: `fdtest zeit`, `abbildtest`, `grossdatei append`, `tools/fuzz/kern`.
- **Ordner und Dateien beobachten** (`inotify`, `notify.rs`, seit 25.12.2026): wie unter Linux 6.18, auch in der Reihenfolge; `poll` und
  `epoll` wecken. Eine Beobachtung folgt der Datei beim Umbenennen und endet, wenn die gelöschte zuletzt geschlossen wird. Gerät sie aus der
  Sicht einer Zelle, endet sie für diese, und kein Name von dort kommt mehr an. Wer nur liest, wird nur in derselben Sicht und beim Wirt
  gehört: Den Ordner des Linux-Bausteins haben alle Apps. Grenzen: 64 Instanzen und 32768 Beobachtungen je Prozess, 128 und 65536 je Benutzer,
  dazu eine für alle. Was noch niemand gelesen hat, zählt beim Beobachter; wird es zu viel, steht dort einmal `IN_Q_OVERFLOW`. Anders als Linux:
  Von mehreren Namen einer Datei zählt der beobachtete, ein Programmstart ist kein `IN_OPEN`, `/proc`, `/sys` und `/dev` melden nichts.
  Prüfung: `fdtest`, `zelltest`, `grenztest grenzen`, `tools/fuzz/kern`.
- **Daten weiterreichen** (`splice`, `tee`, `vmsplice`, `syscall/splice.rs`, seit 25.12.2026): Das Programm fasst sie nicht an, der Kern
  kopiert sie einmal, höchstens 256 KiB je Aufruf. Prüfung: `fdtest`. `capget` sagt jedem Programm, dass es keine Linux-Rechte hat, und
  `capset` nimmt nur das an (`syscall/caps.rs`): Rechte vergibt Ultar anders. Prüfung: `fremdtest`.
- Wer eine Datei oder ein Laufwerk als Ganzes schreibt, hält die Sperre der Datenträger nur für ein Stück: 1 MiB, auf Laufwerken, die man
  abziehen kann, 128 oder 256 KiB. Dazwischen kommen alle anderen dran (`fs_turns.rs`, `rawpart.rs`). Prüfung: Tor APPS-FUNKTION, „Formatieren“.
  Was der Kern selbst in eine Datei der Startpartition schreibt (Protokoll des Selbsttests und des Ferntests), geht in Aufträgen bis
  64 KiB hinaus, nicht Cluster für Cluster (`Fat::overwrite`). Prüfung: Tor KONSOLE-ZU, langsame Platte.
- Dateien, die der Kern macht (`/proc`, `/sys`, Gruppen), gehören dem, der sie öffnet: eigene Bytes je `open`, neu gemacht beim Lesen von
  vorn (`ofile/made.rs`). Kein Programm sieht darin, was ein anderes gefragt hat, auch nicht über Zellen hinweg.
- Gezählt werden die Last je Prozessor (`/proc/stat`) und Lesen, Schreiben und Zeit je Datenträger, Prozess und Gruppe
  (`/proc/diskstats`, `/proc/<pid>/io`, `io.stat`). Davon lebt die Seite „Leistung“ der App Aufgaben.
- Ein `tmpfs` gehört dem, der es einhängt, wenn die Angaben keinen Besitzer nennen (seit 25.12.2026; davor root). Anders als unter Linux
  hat seine Wurzel ohne `mode=` nicht `1777`, sondern `0755`. Prüfung: `rechtetest`, `zelltest`.
- Anders als Linux: `epoll` in `epoll` meldet nichts, und `mprotect` macht eine nur lesend geteilte Dateiabbildung nicht nachträglich
  schreibbar (`EACCES`).

## Netz

- **IPv6 ist ab Werk aus** (Einstellung `network.ipv6`). Bis dahin gibt es keinen Socket und keine Adresse. Eingeschaltet kommen Adressen vom
  Router, über DHCPv6 oder fest. Brandmauer und Netzsperre der Zellen gelten für beide Protokolle, weil alle Stellen denselben Adresstyp
  `Ip` verlangen.
- **VPN:** `ultar-vpnd` spricht WireGuard, auch mit IPv6 im Tunnel. Bei einem vollen Tunnel lässt der Kern nur den Tunnel, den Server und
  das eigene Netz hinaus. Die Sperre bleibt, wenn der Dienst abstürzt, und gilt schon ab dem Einschalten: Der Kern liest vor dem ersten
  Paket die Firmware-Variable `UltarVpnSperre`. Nur „VPN aus“ oder das Löschen des Tunnels öffnet sie; einen Schalter „ohne Sperre“
  gibt es nicht. Ein Tunnel, der nicht starten konnte, steht deshalb weiter als eingeschaltet da, und die Einstellungen sagen, dass das
  Gerät vom Internet getrennt ist (bis 26.12.2026 stand der Schalter auf „aus“, und niemand sah, warum nichts mehr ging).
- **Netz ringsum:** Eine App mit „nur Internet“ erreicht nichts, was am Netz einer Karte hängt, auch dann nicht, wenn dort öffentliche
  Adressen vergeben sind (bei IPv6 der Normalfall). Hinter dem Router beginnt das Internet (`isolation/net.rs`, `zell-netz-e2e.sh`).
- **Internet teilen:** Der Kern gibt Geräten hinter einer zweiten Karte seinen Weg ins Internet (NAT, `weiter.rs`), ins eigene Netz nur
  mit Erlaubnis. Sperren und VPN gelten mit. Ab Werk aus.
- **Netzwechsel:** Welches Gerät im eigenen Netz eine IPv4-Adresse hat (ARP), merkt sich der Kern je Karte und fragt nach 30 s neben dem
  nächsten Paket nach; nach einem Wechsel von Kabel, WLAN oder Adresse fragt er gleich (`socket/arp.rs`, `ip6/src/neigh.rs`). Bis zum
  26.12.2026 galt die erste Antwort bis zum Neustart: In einem anderen Netz, dessen Router dieselbe Adresse hat (etwa zwei FRITZ!Boxen ab
  Werk), oder nach dem Tausch des Routers kam über IPv4 nichts mehr zurück. Prüfung: Tor DHCP-KONFLIKT.
- **Verlust:** TCP schickt verlorene Segmente einzeln nach (SACK, Zeitstempel).
- **Fälschung:** Wer nur Adressen und Ports einer Verbindung kennt, bringt nichts hinein: Ein Segment gilt nur mit passender Bestätigung (RFC 5961)
  und ohne Zeitangabe weit in der Zukunft (seit 25.12.2026). Prüfung: Tor TCP-VERLUST.
- **Gegenseite ohne Strom:** `SO_KEEPALIVE`, `TCP_KEEPIDLE`, `TCP_KEEPINTVL`, `TCP_KEEPCNT` und `TCP_USER_TIMEOUT` wirken wie unter Linux
  (ab Werk 7200 s, 75 s, 9 Fragen, keine Frist; `socket/alive.rs`). Antwortet niemand mehr, endet die Verbindung mit `ETIMEDOUT`. Ohne diese
  Wünsche fragt der Kern nicht nach: Ein Dienst, der lange still verbunden bleibt, muss sie setzen oder eigene Lebenszeichen schicken.

## Verhalten bei einem Kernstopp

Andere Kerne halten an, der Grund kommt in die UEFI-Variable `UltarAbsturz`, nach 10 Sekunden folgt der Neustart. Nach drei Stopps in
Folge bleibt das Gerät stehen. Der Grund steht danach in `/proc/ultar/absturz`.

Hängt der erste Prozessor, startet der Wachhund des Chipsatzes das Gerät nach 60 bis 120 Sekunden neu (`wachhund.rs`). Als Lebenszeichen gelten
der Zeitgeber und jede fertige Anfrage an eine Platte, auch während der erste Prozessor nur auf den schreibenden wartet: Eine große
Datei auf einem langsamen Stick ist kein Hänger. Wartet er auf einen, der hängt, startet das Gerät neu.

Tastatur, Zeiger und Netz liest der erste Prozessor bei jedem Takt. Hält ihn ein langer Systemaufruf auf, etwa weil er neben einem
langsamen Stick auf die Sperre der Dateisysteme wartet, liest sie nach einem Takt ein anderer (`proc/between.rs`). Die längste Zeit, in
der niemand las, steht als `takt_pause_us` in `/proc/ultar/zeitplan`, je eine für die letzten acht Spannen von zehn Sekunden. Hat kein
anderer Prozessor Zeit, ist sie so lang wie das Schreiben eines Stücks; ein langsames Laufwerk bekommt deshalb kleinere Stücke, bis
herunter zu 64 KiB (`fs_long.rs`).

Von den Fäden eines Programms arbeitet im Kern immer nur einer (`paging/mark.rs`). Schreibt einer lange an einer Datei, wartet ein
zweiter mit seinem Systemaufruf oder dem Zugriff auf eine fehlende Seite 0,3 ms auf seinem Prozessor und gibt ihn dann her: Er steht wie
jeder bereite Faden vor dem Aufruf, bis er an der Reihe ist. Wer 2 ms gewartet hat, geht einem Faden vor, der einen langen Aufruf nach
dem anderen macht, und dieser überlässt den anderen nach jedem davon ein Achtel der Zeit, solange sie etwas vorhaben. Ein Faden, der nur
rechnet, wartet nicht. Nur eine Ausnahme des Prozessors (etwa eine Division durch null) wartet auf der Stelle.

## Belegt und offen

| Aussage | Beleg |
|---|---|
| Stapel, Schutz, Wecker, eigene `/tmp`, große Dateien, mehrere Kerne | Gerät, 25.12.2026 (Prüfprogramme auf Laborabbild 9018) |
| `fork` ohne Kopie, Schutzseite im Systemaufruf, geteilte Dateiabbildungen, private Abbildungen großer Dateien, Rechenzeit nach Gewicht | QEMU/KVM, 25.12.2026; Lauf am Gerät offen (OFFEN-PLAN 3.16, 7.7) |
| ext2 und ext3 schreiben; 60 Stromausfälle ohne Befund | QEMU/KVM, 25.12.2026 |
| Eigene Bytes je geöffneter Kerndatei, auch zwischen Zellen; Last je Prozessor vollständig, auch wenn Arbeit wandert | QEMU/KVM, 25.12.2026 (`fdtest`, `zelltest`, `dienste-e2e.sh`) |
| Ordner beobachten, Daten weiterreichen, `capget`: dieselben Prüfungen bestehen unverändert unter Linux 6.18 | QEMU/KVM, 25.12.2026 (`fdtest`, `zelltest`, `fremdtest`); Gerät offen |
| Gesetzte Zeiten nach hartem Halt und neuem Einhängen gleich, auf ext4, FAT und exFAT; `e2fsck` und `fsck` ohne Befund | QEMU/KVM, 25.12.2026 (`ext4-durable.sh`, `stick-schreiben.sh`); Gerät offen |
| Internet teilen | über WLAN: Gerät, 25.12.2026; über ein zweites Kabel: QEMU/KVM, 25.12.2026 |
| IPv6, Sperre des VPN, TCP mit Verlust | QEMU/KVM, 24. und 25.12.2026. Am Gerät ließ sich IPv6 ein- und ausschalten und bildete seine eigene Adresse; ein Anschluss mit IPv6 fehlt dort (OFFEN-PLAN 3.18), VPN und Verlust sind offen (8.3, 8.5) |
| In einem Netz, dessen Router die Adresse des vorigen hat, geht IPv4 gleich weiter; nach dem Tausch des Routers bei stehendem Kabel nach gut 30 s | QEMU/KVM, 26.12.2026 (`dhcp-konflikt.sh`); WLAN am Gerät offen |
| Präparierte USB-Geräte, Sticks, Funkrahmen und Segmente halten den Kern nicht an (N-57 bis N-80) | QEMU/KVM und Rechner-Tests, 25.12.2026; Gerät offen |
| Ein Ordner mit Sockets zieht um, auch beim Wechsel der Person (N-158) | QEMU/KVM, 25.12.2026 (`fdtest`, `stick-schreiben.sh`, `personen.sh`); Gerät offen |
| „Nur lesbar“ sagen `statfs`, `/proc/mounts` und `EROFS` gleich, auch bei einem ext4, dessen Journal nicht mehr schreibt (N-159) | QEMU/KVM, 25.12.2026 (`fdtest`, `zelltest`, `fremd-platten.sh`, `platten-fehler.sh`); Gerät offen |
| Neben einem Laufwerk mit 750 kB/s kommt eine Taste nach 10 ms beim Programm an (längste 37 ms), auch während ein stummes USB-Gerät eingerichtet wird, und mit zwei Prozessoren auch neben einem Programm, dessen zweiter Faden auf den schreibenden wartet | QEMU/KVM, 25.12.2026 (`nebenher.sh`); Gerät offen |
| Große Dateien an jeder Stelle ändern | Gerät, 25.12.2026 (Phase `geraet`, OFFEN-PLAN 3.9) |
| Platz im Voraus (`fallocate`) auf ext4 und ext3, auch nach hartem Stopp | QEMU/KVM, 26.12.2026 (`platztest`, Tor GROSSDATEI); Gerät offen |
| Anhalten und Weiterlaufen mit allen Fäden, aus dem Warten, in Gruppen und am Terminal; Strg+C, Strg+Z, `jobs`, `bg` und `fg` über SSH mit bash und busybox (N-168). `halttest` besteht unverändert unter Linux 6.18 | QEMU/KVM, 26.12.2026 (`halttest`, `ssh-e2e.sh`); Gerät offen |
| Speicher eines Programms: Größe, Belegung und Höchststand stimmen nach Abbilden, Halde, Verschieben, `fork` und `execve`; die Last steigt mit rechnenden Programmen. `spitzentest` besteht unverändert unter Linux 6.18 | QEMU/KVM, 26.12.2026 (`spitzentest`); Gerät offen |

## Grenzen

- Keine ladbaren Module, kein ARM64, kein Schlafzustand. Warten zwei Prozesse mit `fcntl` aufeinander, wird das nicht erkannt; ein Signal beendet das Warten.
- Ein 32-Bit-Programm bekommt höchstens 1,2 GiB am Stück, und das erst ab 4 GiB Speicher (OFFEN-PLAN 3.16).
- Der ausgelieferte Kern enthält keine Konsole; die Prüfungen fahren einen Testkern mit dem Bau-Feature `konsole`.
- `fallocate` kennt nur das gewöhnliche Belegen, keine Löcher (`EOPNOTSUPP`; `posix_fallocate` geht).

| Bekannte Lücke | Nummer |
|---|---|
| ext4 schreibt jede Datei beim Schließen sofort auf die Platte, zwei Flushes je neue Datei. Ausgenommen ist das Auspacken fremder Programme: Der Baustein mit 14 842 Dateien (2,6 GB) braucht auf `/data` mit Prüfsummen 118 s statt 409 s und 1 401 statt 56 331 Flushes (QEMU/KVM, NVMe, 25.12.2026) | OFFEN-PLAN 3.34 |
| Unter Last zerfällt der freie Speicher in Stücke: In QEMU mit 1 GiB fand sich nach gut zwei Minuten Netzlast und Programmstarts kein freier Block von 4 MiB mehr, bei 718 MB frei. Was mehr am Stück braucht, etwa eine große Datei zum Schreiben, kann dann mit `ENOMEM` scheitern | – |
| ext4 mit `bigalloc` oder verschlüsselten Ordnern bleibt nur lesbar | – |
| Fragt ein Faden den Kern ständig, kommt ein zeitkritischer Faden desselben Programms zu selten dran: der Tonfaden von `ultar-audiod` am G1 nur etwa alle 50 ms (25.12.2026, abgeleitet aus 20 Aussetzern je Sekunde). Ein Dienst mit so einem Faden fragt den Kern daneben selten und hält Vorrat (aufgefallen bei N-166) | – |

## Prüfen

```bash
tools/kern-test/ci.sh                 # alle Kernprüfungen
tools/kern-test/fork-kopie.sh         # fork, Dateien über Abbildungen
tools/kern-test/ext4-gross.sh         # große Dateien, auch ext3
tools/kern-test/stromausfall.sh       # Stromausfall beim Schreiben
tools/kern-test/auspacken.sh          # Stromausfall und volle Platte beim Auspacken eines Bereichs
tools/kern-test/panik-test.sh         # Kernstopp, Stapelschutz, Wachhund
tools/kern-test/angriff-test.sh       # Netzangriffe
tools/kern-test/dauerlast.sh          # Dauerlast
tools/kern-test/ipv6-e2e.sh           # IPv6
tools/kern-test/vpn-sperre.sh         # Sperre am Tunnel vorbei
tools/kern-test/hotspot-e2e.sh        # Internet teilen
bash tools/fuzz/run.sh                # Parser mit Zufallseingaben
```

Diagnose im laufenden System: `/proc/ultar/sicherheit`, `/proc/ultar/cpu-schutz`, `/proc/ultar/geraet`, `/proc/ultar/rechenzeit`,
`/proc/ultar/gruppen`. Am Gerät liest `tools/kern-test/geraet-ablesen.sh` die Schutzmaßnahmen ab, ohne etwas zu ändern.

## Vertiefung im Archiv

[Isolation](../archiv/integration/kernel-isolation.md) · [Kennungen](../archiv/integration/kernel-identities.md) ·
[Speichergruppen](../archiv/integration/kernel-memory-groups.md) · [ASLR](../archiv/integration/kernel-aslr.md) ·
[CPU-Schutz](../archiv/integration/kernel-cpu-schutz.md) · [ext4](../archiv/integration/kernel-ext4.md) ·
[TCP](../archiv/integration/kernel-tcp.md) · [Kernstopp](../archiv/integration/kernel-stopp.md) ·
[Netz der Zellen](../archiv/integration/zell-netz.md) · [IPv6](../archiv/integration/ipv6.md) ·
[VPN-Sperre](../archiv/integration/vpn-sperre.md) · [Wine auf dem Kern](../archiv/integration/kern-wine.md)
