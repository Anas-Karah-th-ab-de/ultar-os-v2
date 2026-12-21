//! Die Regeln der Grenzen je Prozess ohne Prozesstabelle: rein, auf dem Wirt getestet
//! (`tools/fuzz/kern`, Modul `rlimit_regel`), im Kern von `rlimit.rs`, `syscall.rs`, `memfd.rs` und
//! `prio.rs` benutzt. Vorbild ist jeweils Linux (Funktion in Klammern).

/// unbegrenzt (`RLIM_INFINITY`)
pub const INF: u64 = u64::MAX;

/// `RLIMIT_FSIZE` beim Ändern der Länge (`ftruncate`, `fallocate`; Linux `inode_newsize_ok`): eine
/// Datei darf nicht über den weichen Wert `grenze` wachsen; Kürzen und Gleichbleiben gehen immer.
/// `false` heißt `EFBIG` und `SIGXFSZ`.
pub fn laenge_erlaubt(grenze: u64, jetzt: u64, neu: u64) -> bool {
    neu <= jetzt || grenze == INF || neu <= grenze
}

/// `RLIMIT_FSIZE` beim Schreiben von `n` Bytes ab `start` (`write`, `pwrite`, `writev`; Linux
/// `generic_write_check_limits`): `Some(m)` mit `m ≤ n` (gekürzt bis zur Grenze), `None` = schon an oder
/// über der Grenze und `n > 0` (`EFBIG` und `SIGXFSZ`).
pub fn schreiben_kuerzen(grenze: u64, start: u64, n: usize) -> Option<usize> {
    if grenze == INF {
        return Some(n);
    }
    if start >= grenze {
        return if n > 0 { None } else { Some(0) };
    }
    Some(n.min((grenze - start).min(usize::MAX as u64) as usize))
}

/// Darf ein Prozess seine Nettigkeit von `alt` auf `neu` setzen (`setpriority`; Linux `can_nice`)?
/// Erhöhen (freundlicher werden) immer; senken nur bis `20 − RLIMIT_NICE`, oder mit dem Recht
/// (`darf`, wie `CAP_SYS_NICE`). `false` heißt `EACCES`.
pub fn nice_erlaubt(weich_nice: u64, alt: i8, neu: i8, darf: bool) -> bool {
    neu >= alt || darf || (20 - neu as i64) as u64 <= weich_nice
}

/// Echtzeit-Klassen (`SCHED_FIFO`, `SCHED_RR`).
fn echtzeit(policy: u8) -> bool {
    matches!(policy, 1 | 2)
}

/// Darf ein Prozess von Klasse `alt_policy` mit Echtzeit-Priorität `alt_rt` zu `policy`/`rt` wechseln
/// (`sched_setscheduler`, `sched_setparam`; Linux `__sched_setscheduler`, Teil ohne `CAP_SYS_NICE`)?
/// Ohne Recht: eine Echtzeit-Klasse nur mit `RLIMIT_RTPRIO` > 0, und nie höher als der alte Wert und
/// die Grenze zugleich. Klassen ohne Echtzeit gehen immer. `false` heißt `EPERM`.
pub fn echtzeit_erlaubt(weich_rtprio: u64, alt_policy: u8, alt_rt: u8, policy: u8, rt: u8, darf: bool) -> bool {
    if darf || !echtzeit(policy) {
        return true;
    }
    if policy != alt_policy && weich_rtprio == 0 {
        return false;
    }
    !(rt > alt_rt && rt as u64 > weich_rtprio)
}

/// Darf der Aufrufer Klasse oder Nettigkeit eines anderen Fadens ändern (Linux `check_same_owner`
/// bzw. `set_one_prio_perm`)? Ein Faden der eigenen Gruppe immer; sonst nur, wenn die wirksame
/// Kennung des Aufrufers die reale oder wirksame des Ziels ist, oder mit dem Recht. Alle Kennungen
/// nach außen (eine Zelle ist nicht root der Maschine). `false` heißt `EPERM`.
pub fn fremd_erlaubt(gleiche_gruppe: bool, ich_euid: u32, ziel_uid: u32, ziel_euid: u32, darf: bool) -> bool {
    gleiche_gruppe || darf || ich_euid == ziel_uid || ich_euid == ziel_euid
}

/// Größter Raum für den Hauptstapel (512 MiB): darunter bleibt die Lücke `vmplace::STACK_GAP`, die
/// Abbildungen enden 1 GiB unter dem Stapelende (`vmplace`). Linux begrenzt den Abstand ähnlich (5/6 des
/// Adressraums, mindestens 128 MiB); ein Programm mit unbegrenztem `RLIMIT_STACK` bekommt diesen Raum.
pub const STAPEL_RAUM_MAX: u64 = 512 << 20;

/// Raum des Hauptstapels für ein neues Programm (`execve`) aus dem weichen `RLIMIT_STACK`: auf ganze
/// Seiten gerundet, mindestens 128 KiB, höchstens [`STAPEL_RAUM_MAX`]. Wie bei Linux gilt der Wert beim
/// Start des Programms; ein späteres `setrlimit` kann den Stapel nur innerhalb dieses Raums verkleinern.
pub fn stapel_raum(weich: u64) -> u64 {
    (weich.min(STAPEL_RAUM_MAX).saturating_add(0xfff) & !0xfff).clamp(128 << 10, STAPEL_RAUM_MAX)
}

/// `RLIMIT_DATA` (Linux `may_expand_vm`, Teil Daten): darf der Datenanteil (privat und beschreibbar,
/// ohne Stapel: `brk` und private beschreibbare Abbildungen) von `jetzt` um `mehr` Bytes wachsen?
pub fn daten_erlaubt(grenze: u64, jetzt: u64, mehr: u64) -> bool {
    grenze == INF || mehr == 0 || jetzt.saturating_add(mehr) <= grenze
}
