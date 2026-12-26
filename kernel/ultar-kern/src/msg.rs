//! Texts of the kernel's own messages that are not shell words (the message module of ultar-check):
//! errors of the ext4 writer and boot lines. The language-dependent shell words stay in sprache.rs.

/// The ext4 writer found no room (the caller maps it to `ENOSPC`).
pub const EXT4_NO_SPACE: &str = "Datenträger voll";
/// The directory a new entry belongs to does not exist (the caller maps it to `ENOENT`).
pub const EXT4_NO_DIR: &str = "Verzeichnis fehlt";
/// The place a new entry belongs to is not a directory (the caller maps it to `ENOTDIR`).
pub const EXT4_NOT_DIR: &str = "kein Verzeichnis";
/// ext4: the entry is not there.
pub const EXT4_NOT_FOUND: &str = "nicht gefunden";
/// ext4: the entry exists.
pub const EXT4_EXISTS: &str = "existiert";
/// ext4: a directory where a file is meant.
pub const EXT4_IS_DIR: &str = "ist ein Verzeichnis";
/// ext4: a directory with entries.
pub const EXT4_NOT_EMPTY: &str = "Verzeichnis nicht leer";
/// A file whose blocks need more extent leaves than the writer builds.
pub const EXT4_FRAGMENTED: &str = "Datei zu zerstückelt";
/// A file without extents (ext2, ext3) with more blocks than block numbers can name.
pub const EXT4_TOO_BIG: &str = "Datei zu groß für dieses Dateisystem";
/// An empty name, one over 255 bytes or a symbolic link target that does not fit.
pub const EXT4_BAD_NAME: &str = "ungültiger Name";
/// The content of an encrypted file, or of one sealed with hashes (verity), is not written.
pub const EXT4_SEALED: &str = "verschlüsselte oder versiegelte Datei";
/// Content for what is no file (a link, a device, a pipe).
pub const EXT4_NOT_FILE: &str = "keine gewöhnliche Datei";
/// A large file was changed on the disk by another writer while it was open piece by piece.
pub const EXT4_CHANGED: &str = "Datei wurde inzwischen ersetzt";
/// A block of a file could not be read.
pub const EXT4_READ: &str = "Lesefehler";
/// A new name in an encrypted directory (the writer does not encrypt names).
pub const EXT4_ENCRYPTED: &str = "verschlüsseltes Verzeichnis";
/// A file system with a feature the writer does not know (named as `mke2fs -O` calls it) stays read-only.
pub fn ext4_feature_refused(disk: usize, what: &str) -> alloc::string::String {
    alloc::format!("Datenträger {disk}: Merkmal {what} – nur lesen")
}
/// The journal of an ext4 cannot be used and holds changes: the file system stays read-only.
pub fn ext4_journal_refused(disk: usize, why: &str) -> alloc::string::String {
    alloc::format!("Datenträger {disk}: Journal nicht verwendbar ({why}) – nur lesen")
}
/// The data partition is there and holds nothing that is known here (its superblock is gone): `/data` takes nothing.
pub const DATA_UNKNOWN: &str = "[fs] Datenpartition ohne lesbares Dateisystem: unter /data wird nichts gespeichert";
/// After a power cut: the committed changes were brought to their places.
pub fn ext4_journal_replayed(disk: usize, blocks: u64) -> alloc::string::String {
    alloc::format!("Datenträger {disk}: Journal nachgeholt ({blocks} Blöcke)")
}
/// A write to the journal failed: no change is made any more.
pub fn ext4_journal_broken(disk: usize) -> alloc::string::String {
    alloc::format!("Datenträger {disk}: Journal nicht schreibbar – ab jetzt nur lesen")
}
/// A block that a search for a free place needs cannot be read: its group is passed over until the next mount.
pub fn ext4_block_skipped(disk: usize, block: u64) -> alloc::string::String {
    alloc::format!("Datenträger {disk}: Block {block} nicht lesbar – dort kommt nichts Neues hin")
}
/// The session is not running: what the keys do (also on the serial line, `startseite::ende`).
pub const SESSION_END_KEYS: &str = "[sitzung] keine Sitzung: 1 = neu starten, 2 = ausschalten";
/// PID 1 ended while its services still ran: they are ended too, the session starts again.
pub const SESSION_INIT_GONE: &str = "[sitzung] PID 1 ist beendet: die übrigen Prozesse der Sitzung werden beendet";
/// The session ended: it starts again, `n` of at most `max` times in a row.
pub fn session_again(n: u32, max: u32) -> alloc::string::String {
    alloc::format!("[sitzung] beendet: Neustart der Sitzung {n} von {max}")
}
/// The session ended too often in a row: the kernel stops starting it.
pub fn session_given_up(max: u32) -> alloc::string::String {
    alloc::format!("[sitzung] nach {max} Neustarts wieder beendet: kein weiterer Versuch")
}

/// Boot line: the second low window belongs to processes.
pub const WINDOW_OPEN: &str = "[speicher] Fenster 0x7c000000-0x80000000 für feste Adressen (Wine, Windows-Programme): frei";
/// Boot line: firmware data, the framebuffer or device memory keeps the window closed.
pub const WINDOW_CLOSED: &str = "[speicher] Fenster 0x7c000000-0x80000000: Firmware oder Bildspeicher liegt dort – wer diese Adressen verlangt (Wine), bekommt sie in einer eigenen Sicht";
/// Status line: the third low window (room below 2 GiB for the Android runtime).
pub fn big_window(open: bool, low_mb: u64) -> alloc::string::String {
    let state = if open { "frei" } else { "zu (unter 4 GiB Speicher oder belegt)" };
    alloc::format!("[speicher] Fenster 0x10000000-0x50000000 für Speicher unter 2 GiB (Android-Laufzeit): {state}; unter 2 GiB am Stück: {low_mb} MB")
}

/// Device or firmware memory the kernel reaches lies in the third low window: it closes.
pub fn big_window_closes(start: u64, end: u64) -> alloc::string::String {
    alloc::format!("[speicher] {start:#x}-{end:#x} liegt im Fenster 0x10000000-0x50000000: Fenster zu")
}

/// A process made a mapping of its own memory object executable (a JIT's code heap).
pub fn own_code(name: &str, tgid: u64) -> alloc::string::String {
    alloc::format!("[speicher] {name} ({tgid}): eigener Speicher wird ausführbar (JIT)")
}

/// Boot line: no memory for the scheduler stack of a further core (the remaining cores stay off).
pub const NO_SCHED_STACK: &str = "kein Speicher für den Stapel eines weiteren Kerns – die übrigen Kerne bleiben aus";
/// Stop line of the start: no memory for the first core's own scheduler stack.
pub const NO_FIRST_STACK: &str = "kein Speicher für den eigenen Stapel des ersten Kerns – der Start endet hier";
/// Stop line: the fault lies in the guard page below a kernel stack.
pub const KSTACK_OVERRUN: &str = "Kernel-Stapel übergelaufen (Schutzseite getroffen)";
/// Boot line: no TCO timer of a known chipset.
pub const WATCHDOG_NONE: &str = "[wachhund] kein Hardware-Wachhund (TCO) gefunden";
/// Boot line: the previous start ended by the hardware watchdog.
pub const WATCHDOG_LAST: &str = "[wachhund] der letzte Start endete durch den Hardware-Wachhund (Kern hing)";
/// Boot line: the firmware or a strap keeps NO_REBOOT set.
pub const WATCHDOG_LOCKED: &str = "[wachhund] Neustart durch den Wachhund ist vom Chipsatz gesperrt (NO_REBOOT) – aus";
/// Boot line: the timer took no value or did not start.
pub const WATCHDOG_REFUSED: &str = "[wachhund] Zeitgeber nimmt keinen Wert an – aus";
/// Boot line: the watchdog is armed; followed by version, port and seconds.
pub const WATCHDOG_ARMED: &str = "[wachhund] Hardware-Wachhund aktiv: Neustart, wenn der Kern nicht mehr antwortet";

/// A block device refused a write of the ext4 writer: device, first sector, size and the device's reason.
pub fn ext4_device_write(disk: usize, lba: u64, len: usize, why: &str) -> alloc::string::String {
    alloc::format!("[ext4] Gerät {disk} LBA {lba} ({len} B): {why}")
}

/// W^X could not be set up: the kernel's own PE headers are not understood.
pub const WX_NO_IMAGE: &str = "[w^x] Kernabbild nicht lesbar: Kern bleibt schreib- und ausfuehrbar";
/// W^X is off (no NX or not set up).
pub const WX_OFF: &str = "w^x kern AUS";

/// W^X is on: pages of the image by kind.
pub fn wx_on(code: u64, ro: u64, rw: u64) -> alloc::string::String {
    alloc::format!("[w^x] an: kern-code {code} seiten nur lesen+ausfuehren, {ro} nur lesen, {rw} schreiben ohne ausfuehren; rest des speichers nicht ausfuehrbar")
}

/// The line of `/proc/ultar/sicherheit`.
pub fn wx_state(code: u64, ro: u64, rw: u64, check: Result<(), &str>) -> alloc::string::String {
    let check = match check {
        Ok(()) => "pruefung ok".into(),
        Err(e) => alloc::format!("pruefung FEHLER {e}"),
    };
    alloc::format!("w^x kern an (code {code}, nur lesen {ro}, daten {rw} seiten; {check})")
}

/// Result of the W^X self-check at start-up.
pub fn wx_selfcheck(r: Result<(), &str>) -> alloc::string::String {
    match r {
        Ok(()) => "[w^x] selbsttest ok".into(),
        Err(e) => alloc::format!("[w^x] selbsttest FEHLER: {e}"),
    }
}

/// The processor has no NX (or the firmware hides it): the kernel refuses to start.
pub const NX_MISSING: &str = "[schutz] START VERWEIGERT: der Prozessor meldet kein NX (Execute Disable). Ohne NX gibt es kein W^X \
(keine Seite zugleich beschreibbar und ausfuehrbar) - der Ultar-Kern startet nicht. Abhilfe: in der Firmware \
\"Execute Disable Bit\" / \"NX\" / \"XD\" einschalten.";
/// W^X could not be set up: the kernel refuses to start.
pub const WX_REFUSED: &str = "[schutz] START VERWEIGERT: W^X liess sich nicht einrichten (Kernabbild nicht lesbar oder kein Speicher fuer Seitentabellen)";

/// The page-table walk of `/proc/ultar/sicherheit`.
pub fn wx_count(wx: u64, foreign_exec: u64, tables: u64) -> alloc::string::String {
    alloc::format!("w+x-seiten {wx} (ausfuehrbar ausserhalb des kernabbilds {foreign_exec}; {tables} seitentabellen durchlaufen)")
}

/// The firmware's runtime code under W^X (`paging/wx/firmware.rs`).
pub fn firmware_state(mat: u32, code: u64, data: u64, unknown: u64, calls: u64) -> alloc::string::String {
    let mat = if mat == 0 { alloc::string::String::from("keine MAT") } else { alloc::format!("MAT v{mat}") };
    alloc::format!(
        "efi-laufzeit ({mat}): code {code} seiten nur lesen, ausfuehrbar nur waehrend eines aufrufs; daten {data} seiten nie ausfuehrbar; \
ohne angabe {unknown} seiten (nur waehrend eines aufrufs schreib+ausfuehrbar); aufrufe {calls}"
    )
}

/// A page of the firmware's runtime code is not in the identity map (or no memory for its table).
pub fn firmware_unmapped(pa: u64) -> alloc::string::String {
    alloc::format!("[w^x] efi-laufzeit: seite {pa:#x} nicht einzustellen")
}

/// A probe of SMAP/SMEP (`schutzprobe.rs`) was caught.
pub fn probe_caught(what: &str, addr: u64, err: u64) -> alloc::string::String {
    alloc::format!("[schutz] {what}-verstoss gefangen: kern griff auf benutzeradresse {addr:#x} zu (seitenfehler {err:#x}) - gemeldet, system laeuft weiter")
}

/// A probe of SMAP/SMEP found the protection missing.
pub fn probe_missing(what: &str) -> alloc::string::String {
    alloc::format!("[schutz] {what} UNGESCHUETZT: der kern erreichte eine benutzerseite ohne fehler")
}

/// The developer access is up: port, process, its user and the ids its rights reach (`ssh-e2e.sh` reads this line).
pub fn ssh_open(port: u16, pid: u64, user: u32, window: (u32, u32)) -> alloc::string::String {
    alloc::format!("[entwickler] SSH-Zugang: Port {port} offen (nur Schlüssel), Prozess {pid} als Nutzer {user}, Kennungsfenster {}-{}", window.0, window.1)
}
/// No network card has a driver.
pub const NO_NIC: &str = "[netz] kein Netzwerkgerät mit Treiber";
